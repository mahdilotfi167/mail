#!/usr/bin/env node
import { access, mkdir, readFile, rmdir, unlink } from 'node:fs/promises';
import { constants } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { TauriDriver, WebDriverClient, getFreePort } from '../desktop-smoke/webdriver.mjs';
import { authFormVisible, cli, CliError, parseJson, privateRun, requireArgs, snapshot, timeoutMs, waitFor, writePrivate } from './common.mjs';
import { syncDiagnostics } from './sync-diagnostics.mjs';

const usage = `a.mjs serve RUN APP | status RUN | snapshot RUN [CSS] | click RUN CSS
type RUN CSS TEXT | key RUN KEY | wait-text RUN TEXT [MS] [CSS]
shadow-text RUN HOST_CSS | frame-text RUN IFRAME_CSS | screenshot RUN PATH | invoke RUN REQUEST_JSON`;
const identifier = 'ir.bluteam.mailagent';
const readOps = new Set(['ping', 'bootstrap', 'list_conversations', 'get_conversation', 'get_message', 'search', 'list_calendar_events']);
const keyCodes = {
  Backspace: '\uE003', Tab: '\uE004', Enter: '\uE007', Escape: '\uE00C', Space: '\uE00D',
  PageUp: '\uE00E', PageDown: '\uE00F', End: '\uE010', Home: '\uE011', ArrowLeft: '\uE012',
  ArrowUp: '\uE013', ArrowRight: '\uE014', ArrowDown: '\uE015', Delete: '\uE017',
  Shift: '\uE008', Control: '\uE009', Alt: '\uE00A', Meta: '\uE03D',
};

export function makeClient(port, sessionId = null, requestTimeoutMs = 10_000) {
  const client = new WebDriverClient({ baseUrl: `http://127.0.0.1:${port}`, requestTimeoutMs });
  client.sessionId = sessionId;
  return client;
}

export async function attach(dir) {
  const info = parseJson(await readFile(join(dir, 'session-a.json'), 'utf8'));
  if (!Number.isInteger(info.port) || info.port < 1024 || info.port > 65535 ||
      typeof info.sessionId !== 'string' || !/^[\w-]+$/.test(info.sessionId)) {
    throw new CliError('Invalid A session file');
  }
  return makeClient(info.port, info.sessionId);
}

function send(client, method, path, body) {
  return client.request(method, `/session/${client.sessionId}${path}`, body);
}

export async function appStatus(client, ms = client.requestTimeoutMs) {
  return client.request('POST', `/session/${client.sessionId}/execute/sync`, {
    script: `return { native: typeof window.__TAURI_INTERNALS__?.invoke === 'function',
      mounted: !!document.querySelector('#root')?.childElementCount,
      authForm: (${authFormVisible})(), inboxView: !!document.querySelector('[role="listbox"]') };`, args: [],
  }, ms);
}

export async function invoke(client, request) {
  if (!request || !readOps.has(request.op)) throw new CliError('Only allowlisted read-only mail_command operations are supported');
  await requireApp(client);
  const response = await client.executeAsync(`
    const done = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke('mail_command', { request: arguments[0] })
      .then(value => done({ ok: true, value }), () => done({ ok: false }));`, [request], 10_000);
  if (!response?.ok) throw new CliError('Native mail_command rejected the request');
  return response.value;
}

async function requireApp(client) {
  const status = await appStatus(client);
  if (!status.native || !status.mounted || status.authForm) throw new CliError('A is not at a mounted, non-login app view');
  return status;
}

async function find(client, selector) {
  // Refuse ambiguous selectors instead of silently clicking the first match.
  const result = await send(client, 'POST', '/elements', { using: 'css selector', value: selector });
  if (result?.length !== 1) throw new CliError('CSS selector must match exactly one element');
  const id = result[0]['element-6066-11e4-a52e-4f735466cecf'];
  if (!id) throw new CliError('Driver returned no W3C element reference');
  return { id: encodeURIComponent(id), ref: result[0] };
}

async function serve(dir, app) {
  const file = join(dir, 'session-a.json');
  const lock = join(dir, '.a-supervisor');
  const binary = resolve(app);
  await access(binary, constants.X_OK);
  await mkdir(lock, { mode: 0o700 }).catch(() => { throw new CliError('A supervisor already running, or stale lock'); });
  let driver, client, stage = 'creating isolated directories', published = false;
  let finish;
  const stop = new Promise((resolve) => { finish = resolve; });
  process.once('SIGINT', finish);
  process.once('SIGTERM', finish);
  try {
    for (const name of ['data', 'config', 'cache']) {
      process.env[`XDG_${name.toUpperCase()}_HOME`] = join(dir, 'desktop', name);
      await mkdir(process.env[`XDG_${name.toUpperCase()}_HOME`], { recursive: true, mode: 0o700 });
    }
    delete process.env.EWS_PASSWORD;
    process.umask(0o077);
    const port = await getFreePort();
    let nativePort;
    do { nativePort = await getFreePort(); } while (nativePort === port);
    stage = 'starting tauri-driver';
    const onStderr = process.env.MAIL_AGENT_SYNC_LOG === '1' ? syncDiagnostics((event) => {
      process.stderr.write(`${JSON.stringify({ diagnostic: 'sync', ...event })}\n`);
    }) : undefined;
    driver = new TauriDriver({ port, nativePort, nativeDriver: '/usr/bin/WebKitWebDriver', onStderr });
    await driver.start(6000);
    stage = 'creating WebDriver session';
    client = makeClient(port, null, 15_000);
    await client.createSession(binary);
    await client.setTimeouts({ script: 8000, pageLoad: 10_000 });
    stage = 'waiting for native UI mount';
    await waitFor(async (remaining) => {
      const state = await appStatus(client, remaining);
      return state.mounted && state.native;
    }, 5000);
    stage = 'publishing session';
    await writePrivate(file, JSON.stringify({ port, sessionId: client.sessionId }));
    published = true;
    console.log(JSON.stringify({ ok: true, serving: 'A', pid: process.pid, sessionFile: file,
      dataDir: join(process.env.XDG_DATA_HOME, identifier) }));
    await Promise.race([stop, new Promise((resolve) => {
      if (driver.exited) resolve();
      else driver.child.once('exit', resolve);
    })]);
    if (driver.exited) throw new CliError('A driver exited unexpectedly');
    return { stopped: 'A' };
  } catch (error) {
    if (error instanceof CliError) throw error;
    // Keep driver output and remote response details out of the run log.
    const status = /-> HTTP (\d{3})/.exec(error.message ?? '')?.[1];
    throw new CliError(`A failed while ${stage}${status ? ` (HTTP ${status})` : ''}`);
  } finally {
    if (published) await unlink(file);
    if (client) await client.quit();
    if (driver) await driver.stop();
    await rmdir(lock);
    process.removeListener('SIGINT', finish);
    process.removeListener('SIGTERM', finish);
  }
}

async function run(command, args) {
  if (!command || command === 'help' || command === '--help') return { usage };
  requireArgs(args, 1, 4);
  const [path, ...rest] = args;
  const dir = await privateRun(path);
  if (command === 'serve') {
    requireArgs(rest, 1);
    return serve(dir, rest[0]);
  }
  const client = await attach(dir);
  if (command === 'status') {
    requireArgs(rest, 0);
    return appStatus(client);
  }
  const status = await requireApp(client);
  switch (command) {
    case 'snapshot': {
      requireArgs(rest, 0, 1);
      const result = await client.execute(`return (${snapshot})(arguments[0]);`, rest);
      if (!result) throw new CliError('Snapshot scope is not visible');
      return { snapshot: result };
    }
    case 'click': {
      requireArgs(rest, 1);
      const { id } = await find(client, rest[0]);
      await send(client, 'POST', `/element/${id}/click`, {});
      return {};
    }
    case 'type': {
      requireArgs(rest, 2);
      const { id, ref } = await find(client, rest[0]);
      if (!(await client.execute(`return !arguments[0].matches('input[type="password"], input[autocomplete~="one-time-code"]');`, [ref]))) {
        throw new CliError('Refusing to type into a credential field');
      }
      await send(client, 'POST', `/element/${id}/value`, { text: rest[1] });
      return {};
    }
    case 'key': {
      requireArgs(rest, 1);
      const keys = rest[0] === '+' ? ['+'] : rest[0].split('+');
      const codes = keys.map((key) => keyCodes[key] || ([...key].length === 1 ? key : null));
      if (codes.some((code) => !code)) throw new CliError('Unknown key; use W3C key names or a single character');
      try {
        await send(client, 'POST', '/actions', { actions: [{ type: 'key', id: 'tester-keyboard', actions: [
          ...codes.map((value) => ({ type: 'keyDown', value })),
          ...codes.toReversed().map((value) => ({ type: 'keyUp', value })),
        ] }] });
      } finally { await send(client, 'DELETE', '/actions'); }
      return {};
    }
    case 'wait-text': {
      requireArgs(rest, 1, 3);
      await waitFor((ms) => client.request('POST', `/session/${client.sessionId}/execute/sync`, {
        script: `return !(${authFormVisible})() && !!document.querySelector(arguments[1] || 'body')?.innerText.includes(arguments[0]);`,
        args: [rest[0], rest[2] ?? null],
      }, ms), timeoutMs(rest[1]));
      return { matched: true };
    }
    case 'shadow-text': {
      requireArgs(rest, 1);
      const { ref } = await find(client, rest[0]);
      const text = await client.execute(`return arguments[0].shadowRoot?.querySelector('[data-mail-design]')?.innerText.slice(0, 50000) ?? null;`, [ref]);
      if (text === null) throw new CliError('No rendered message body in this shadow host');
      return { text };
    }
    case 'frame-text': {
      requireArgs(rest, 1);
      const { ref } = await find(client, rest[0]);
      if (!(await client.execute(`return arguments[0].matches('iframe[sandbox=""][srcdoc]');`, [ref]))) {
        throw new CliError('Only the app’s sandboxed inline message frames are supported');
      }
      await send(client, 'POST', '/frame', { id: ref });
      try {
        return { text: await client.execute(`return (${authFormVisible})() ? null : document.body?.innerText.slice(0, 50000);`) };
      } finally { await send(client, 'POST', '/frame', { id: null }); }
    }
    case 'screenshot': {
      requireArgs(rest, 1);
      if (!status.inboxView) throw new CliError('Screenshots are restricted to A’s mail list view');
      const png = await send(client, 'GET', '/screenshot');
      if (!(await requireApp(client)).inboxView) throw new CliError('A navigated away from the mail list during capture');
      await writePrivate(rest[0], Buffer.from(png, 'base64'));
      return { path: resolve(rest[0]) };
    }
    case 'invoke':
      requireArgs(rest, 1);
      return { value: await invoke(client, parseJson(rest[0])) };
    default: throw new CliError('Unknown A command; see help');
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command, ...args] = process.argv.slice(2);
  await cli(command, () => run(command, args));
}
