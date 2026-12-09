#!/usr/bin/env node
/**
 * Native desktop smoke test.
 *
 * Launches an already-built Tauri app through tauri-driver + WebKitWebDriver,
 * waits for the webview to mount, then exercises the real native IPC:
 *
 *   1. app binary is present (required with --require-app)
 *   2. Tauri window and UI root mount
 *   3. `bootstrap` returns the documented accounts/folders shape
 *   4. a mock Exchange server is started with `--none`, `connect_mock` points
 *      the runtime at it, and the seeded inbox lists at least one item
 *   5. when the runtime exposes a demo pending approval, the trusted approval
 *      window is opened and `approval_decide` is exercised
 *
 * The harness never builds the app or the mock. Point it at binaries produced
 * by CI or the desktop packaging workstream:
 *   --app / --mock-server, or DESKTOP_SMOKE_APP / DESKTOP_SMOKE_MOCK_SERVER.
 */
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { AppDiscoveryError, discoverAppBinary } from './discover.mjs';
import { MockExchangeProcess, discoverMockBinary } from './mock-exchange.mjs';
import { TauriDriver, WebDriverClient, WebDriverError, getFreePort } from './webdriver.mjs';

const delay = (ms) => new Promise((done) => setTimeout(done, ms));
const DEFAULT_TIMEOUT_SECONDS = 60;

function usage() {
  return `Native WebDriver smoke for the Tauri app.

Usage:
  node tools/desktop-smoke/run.mjs [options]

Options:
  --app PATH                 Built app binary. Default: discover under
                             apps/desktop/src-tauri/target/{debug,release}
                             or target/{debug,release}, or DESKTOP_SMOKE_APP.
  --driver PATH              tauri-driver binary (default: tauri-driver on PATH).
  --native-driver PATH       WebKitWebDriver / msedgedriver path (default: find
                             WebKitWebDriver or msedgedriver.exe on PATH).
  --mock-server PATH         mock-exchange binary. Default: discover under
                             target/{debug,release} or
                             tools/mock-exchange/target/{debug,release}, or
                             DESKTOP_SMOKE_MOCK_SERVER.
  --mock-endpoint URL        Use an already-running mock instead of spawning one.
  --timeout SECONDS          Startup and script timeout (default: ${DEFAULT_TIMEOUT_SECONDS}).
  --require-app              Fail instead of exiting 2 when no app is found.
  --require-mock             Fail when no mock server/binary is available.
  --require-inbox            Fail when connect_mock does not list a seeded inbox.
  --require-approval         Fail when no demo approval is pending.
  --approval-decision MODE   approve or deny (default: deny).
  --allow-missing-bootstrap  Local bring-up only; CI must not use this.
  --verbose                  Stream tauri-driver and mock output.
  -h, --help                 Show this help.

Exit codes: 0 pass (optional skips allowed), 1 failure,
            2 app not found and not required.
`;
}

function parseArgs(argv) {
  const options = {
    app: undefined,
    driver: 'tauri-driver',
    nativeDriver: undefined,
    mockServer: undefined,
    mockEndpoint: undefined,
    timeoutSeconds: DEFAULT_TIMEOUT_SECONDS,
    requireApp: false,
    requireMock: false,
    requireInbox: false,
    requireApproval: false,
    approvalDecision: 'deny',
    allowMissingBootstrap: false,
    verbose: false,
    help: false,
  };

  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    const next = () => {
      const value = argv[index + 1];
      if (!value || value.startsWith('--')) throw new Error(`${arg} needs a value`);
      index += 1;
      return value;
    };
    switch (arg) {
      case '--app': options.app = next(); break;
      case '--driver': options.driver = next(); break;
      case '--native-driver': options.nativeDriver = next(); break;
      case '--mock-server': options.mockServer = next(); break;
      case '--mock-endpoint': options.mockEndpoint = next(); break;
      case '--timeout': {
        const seconds = Number(next());
        if (!Number.isFinite(seconds) || seconds <= 0) throw new Error('--timeout must be a positive number');
        options.timeoutSeconds = seconds;
        break;
      }
      case '--approval-decision': {
        const value = next();
        if (value !== 'approve' && value !== 'deny') {
          throw new Error('--approval-decision must be approve or deny');
        }
        options.approvalDecision = value;
        break;
      }
      case '--require-app': options.requireApp = true; break;
      case '--require-mock': options.requireMock = true; break;
      case '--require-inbox': options.requireInbox = true; break;
      case '--require-approval': options.requireApproval = true; break;
      case '--allow-missing-bootstrap': options.allowMissingBootstrap = true; break;
      case '--verbose': options.verbose = true; break;
      case '-h':
      case '--help': options.help = true; break;
      default:
        throw new Error(`unknown option: ${arg}`);
    }
  }
  return options;
}

function nativeDriverOnPath() {
  if (process.platform === 'win32') {
    for (const candidate of ['msedgedriver.exe', 'C:\\tools\\msedgedriver.exe']) {
      if (existsSync(candidate)) return resolve(candidate);
    }
    const result = spawnSync('where', ['msedgedriver.exe'], { encoding: 'utf8' });
    return result.status === 0 ? result.stdout.trim().split(/\r?\n/)[0] : null;
  }
  for (const candidate of ['/usr/bin/WebKitWebDriver', '/usr/local/bin/WebKitWebDriver']) {
    if (existsSync(candidate)) return candidate;
  }
  const result = spawnSync('which', ['WebKitWebDriver'], { encoding: 'utf8' });
  return result.status === 0 ? result.stdout.trim().split(/\r?\n/)[0] : null;
}

function commandAvailable(command) {
  const result = spawnSync(command, ['--help'], { stdio: 'ignore' });
  return !result.error;
}

const UI_SCRIPT = `return (() => {
  const root = document.querySelector('#root');
  return {
    readyState: document.readyState,
    title: document.title,
    rootChildren: root ? root.childElementCount : null,
    text: document.body && document.body.innerText ? document.body.innerText.trim().slice(0, 240) : '',
  };
})();`;

function invokeScript(command, args = {}) {
  return `
const done = arguments[arguments.length - 1];
const internals = window.__TAURI_INTERNALS__;
if (!internals || typeof internals.invoke !== 'function') {
  done({ ok: false, stage: 'invoke-missing', error: 'window.__TAURI_INTERNALS__.invoke is not available' });
  return;
}
internals.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})
  .then((value) => done({ ok: true, value }))
  .catch((error) => done({ ok: false, stage: ${JSON.stringify(command)}, error: String((error && error.message) || error) }));
`;
}

async function invoke(webdriver, command, args, timeoutMs) {
  try {
    return await webdriver.executeAsync(invokeScript(command, args), [], timeoutMs);
  } catch (error) {
    return { ok: false, stage: command, error: describeError(error) };
  }
}

async function mail(webdriver, request, timeoutMs) {
  return invoke(webdriver, 'mail_command', { request }, timeoutMs);
}

async function waitForUi(webdriver, deadline) {
  let last = null;
  while (Date.now() < deadline) {
    try {
      last = await webdriver.execute(UI_SCRIPT);
    } catch (error) {
      last = { error: error instanceof Error ? error.message : String(error) };
    }
    const mounted =
      last &&
      last.readyState === 'complete' &&
      ((last.rootChildren !== null && last.rootChildren > 0) || (last.rootChildren === null && last.text));
    if (mounted) return last;
    await delay(400);
  }
  const error = new Error(`UI did not mount before timeout; last state: ${JSON.stringify(last)}`);
  error.last = last;
  throw error;
}

async function waitForTauri(webdriver, deadline) {
  let last = null;
  const script = `return {
    readyState: document.readyState,
    hasInvoke: typeof window.__TAURI_INTERNALS__ !== 'undefined'
      && typeof window.__TAURI_INTERNALS__.invoke === 'function',
  };`;
  while (Date.now() < deadline) {
    try {
      last = await webdriver.execute(script);
    } catch (error) {
      last = { error: error instanceof Error ? error.message : String(error) };
    }
    if (last && last.readyState === 'complete' && last.hasInvoke) return last;
    await delay(250);
  }
  throw new Error(`window did not expose the Tauri IPC bridge; last state: ${JSON.stringify(last)}`);
}

async function waitForNewWindow(webdriver, mainHandle, deadline) {
  let handles = [];
  while (Date.now() < deadline) {
    handles = await webdriver.getWindowHandles();
    const other = handles.find((handle) => handle !== mainHandle);
    if (other) return other;
    await delay(300);
  }
  throw new Error(`no new window appeared; handles: ${JSON.stringify(handles)}`);
}

function describeError(error) {
  if (error instanceof WebDriverError && error.detail) {
    return `${error.message}\n      ${JSON.stringify(error.detail).slice(0, 600)}`;
  }
  return error instanceof Error ? error.message : String(error);
}

function validBootstrap(value) {
  return Boolean(
    value &&
      typeof value === 'object' &&
      Array.isArray(value.accounts) &&
      Array.isArray(value.folders),
  );
}

function connectSucceeded(value) {
  if (!value || typeof value !== 'object') return false;
  if (typeof value.status === 'string' && value.status !== 'ok') return false;
  return Boolean(value.account || value.inboxId);
}

function accountAndInbox(bootstrap, connectValue) {
  const accounts = bootstrap?.accounts ?? [];
  const folders = bootstrap?.folders ?? [];
  const connectAccountId = connectValue?.account?.id;
  const account =
    accounts.find((candidate) => candidate?.id === connectAccountId) ?? accounts[0] ?? null;
  const inboxId =
    (typeof connectValue?.inboxId === 'string' && connectValue.inboxId) ||
    folders.find(
      (folder) =>
        folder?.kind === 'inbox' && (!account || !folder.accountId || folder.accountId === account.id),
    )?.id ||
    null;
  return { account, inboxId };
}

async function exerciseApproval(webdriver, bootstrap, mainHandle, options, timeoutMs, record) {
  let approval = bootstrap?.agent?.approval;
  let source = 'bootstrap';
  let reason = 'no pending approval in bootstrap';

  if (!approval?.id) {
    const created = await mail(webdriver, { op: 'agent_new_thread' }, timeoutMs);
    if (!created?.ok) {
      reason = `agent_new_thread: ${created?.error ?? 'no response'}`;
    } else {
      const threadId = created.value?.thread?.id;
      if (!threadId) {
        reason = 'agent_new_thread returned no thread id';
      } else {
        const sent = await mail(
          webdriver,
          {
            op: 'agent_fixture_draft',
            threadId,
          },
          timeoutMs,
        );
        if (!sent?.ok) {
          reason = `agent_fixture_draft: ${sent?.error ?? 'no response'}`;
        } else if (sent.value?.pendingApproval?.id) {
          approval = sent.value.pendingApproval;
          source = 'agent_fixture_draft';
        } else {
          reason = 'fixture draft did not produce a pending approval';
        }
      }
    }
  }

  if (!approval?.id) {
    record(options.requireApproval ? 'FAIL' : 'SKIP', 'demo approval', reason);
    return;
  }

  const opened = await invoke(webdriver, 'open_approval_window', {}, timeoutMs);
  if (!opened?.ok) {
    record('FAIL', 'demo approval', `open_approval_window: ${opened?.error ?? 'no response'}`);
    return;
  }

  let approvalHandle;
  try {
    approvalHandle = await waitForNewWindow(webdriver, mainHandle, Date.now() + Math.min(timeoutMs, 15_000));
  } catch (error) {
    record('FAIL', 'demo approval', describeError(error));
    return;
  }

  await webdriver.switchToWindow(approvalHandle);
  try {
    await waitForTauri(webdriver, Date.now() + Math.min(timeoutMs, 15_000));
    const listed = await invoke(webdriver, 'approval_list', {}, timeoutMs);
    if (!listed?.ok) {
      record('FAIL', 'demo approval', `approval_list: ${listed?.error ?? 'no response'}`);
      return;
    }
    const approvals = listed.value?.approvals;
    if (!Array.isArray(approvals)) {
      record('FAIL', 'demo approval', 'approval_list did not return an approvals array');
      return;
    }
    const target = approvals.find((item) => item?.id === approval.id);
    if (!target?.id) {
      record(
        options.requireApproval ? 'FAIL' : 'SKIP',
        'demo approval',
        'approval window has no pending approval',
      );
      return;
    }

    const decided = await invoke(
      webdriver,
      'approval_decide',
      { approvalId: target.id, decision: options.approvalDecision },
      timeoutMs,
    );
    if (!decided?.ok) {
      record('FAIL', 'demo approval', `approval_decide: ${decided?.error ?? 'no response'}`);
      return;
    }
    const status = decided.value?.status;
    const expectedStatus = options.approvalDecision === 'approve' ? 'approved' : 'denied';
    if (status === expectedStatus) {
      record('PASS', 'demo approval', `${status} ${target.id} (from ${source})`);
      return;
    }
    record(
      options.requireApproval ? 'FAIL' : 'SKIP',
      'demo approval',
      `decision returned ${String(status)}`,
    );
  } finally {
    try {
      await webdriver.switchToWindow(mainHandle);
    } catch {
      /* best effort; the session quits next */
    }
  }
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (error) {
    console.error(`error: ${error.message}\n\n${usage()}`);
    return 1;
  }
  if (options.help) {
    process.stdout.write(usage());
    return 0;
  }

  const root = process.cwd();
  const timeoutMs = Math.round(options.timeoutSeconds * 1000);
  const results = [];
  const record = (status, name, detail = '') => {
    results.push({ status, name, detail });
    console.log(`[${status}] ${name}${detail ? `: ${detail}` : ''}`);
  };
  const finish = () => {
    const passed = results.filter((item) => item.status === 'PASS').length;
    const skipped = results.filter((item) => item.status === 'SKIP').length;
    const failed = results.filter((item) => item.status === 'FAIL').length;
    console.log(`\n${passed} passed, ${skipped} skipped, ${failed} failed`);
    return failed === 0 ? 0 : 1;
  };

  let app;
  try {
    app = discoverAppBinary({ root, explicit: options.app });
  } catch (error) {
    record('FAIL', 'app binary', error instanceof AppDiscoveryError ? error.message : describeError(error));
    return finish();
  }
  if (!app) {
    const searched = 'apps/desktop/src-tauri/target/{debug,release} and target/{debug,release}';
    const detail = `no executable found under ${searched}. Build the app or pass --app/DESKTOP_SMOKE_APP.`;
    record(options.requireApp ? 'FAIL' : 'SKIP', 'app binary', detail);
    const code = finish();
    return options.requireApp ? code : 2;
  }
  record('PASS', 'app binary', `${app.path} (${app.source})`);

  if (!commandAvailable(options.driver)) {
    record('FAIL', 'tauri-driver', `not found: ${options.driver}. Install it with: cargo install tauri-driver --locked --version 2.2.0`);
    return finish();
  }

  let nativeDriver = options.nativeDriver;
  if (nativeDriver && !existsSync(nativeDriver)) {
    record('FAIL', 'native WebDriver', `not found: ${nativeDriver}`);
    return finish();
  }
  if (!nativeDriver) nativeDriver = nativeDriverOnPath();
  if (!nativeDriver) {
    const hint = process.platform === 'win32'
      ? 'Install msedgedriver.exe and put it on PATH, or pass --native-driver.'
      : 'Install the system WebDriver (Debian/Ubuntu: webkit2gtk-driver), or pass --native-driver.';
    record('FAIL', 'native WebDriver', `WebKitWebDriver/msedgedriver not found. ${hint}`);
    return finish();
  }

  let mockBinary = null;
  let mockEndpoint = options.mockEndpoint || process.env.DESKTOP_SMOKE_MOCK_ENDPOINT;
  try {
    if (!mockEndpoint) {
      mockBinary = discoverMockBinary({ root, explicit: options.mockServer });
    }
  } catch (error) {
    record('FAIL', 'mock Exchange', describeError(error));
    return finish();
  }
  if (!mockEndpoint && !mockBinary) {
    const required = options.requireMock || options.requireInbox;
    const detail = 'no mock-exchange binary or --mock-endpoint. Build it with: cargo build -p mock-exchange';
    record(required ? 'FAIL' : 'SKIP', 'mock Exchange', detail);
    if (required) return finish();
  }

  const port = await getFreePort();
  let nativePort = await getFreePort();
  if (nativePort === port) nativePort = await getFreePort();
  const driver = new TauriDriver({
    driver: options.driver,
    nativeDriver,
    port,
    nativePort,
    cwd: root,
    verbose: options.verbose,
  });
  const webdriver = new WebDriverClient({ baseUrl: `http://127.0.0.1:${port}`, requestTimeoutMs: timeoutMs });
  let mock = null;

  try {
    try {
      await driver.start(Math.min(30_000, timeoutMs));
      record('PASS', 'tauri-driver', `127.0.0.1:${port} -> ${nativeDriver}`);
    } catch (error) {
      record('FAIL', 'tauri-driver', describeError(error));
      return finish();
    }

    try {
      await webdriver.createSession(app.path);
    } catch (error) {
      record('FAIL', 'WebDriver session', describeError(error));
      return finish();
    }
    record('PASS', 'WebDriver session', 'Tauri window created');
    const mainHandle = await webdriver.getWindowHandle();
    await webdriver.setTimeouts({ script: timeoutMs, pageLoad: timeoutMs, implicit: 0 });

    let ui;
    try {
      ui = await waitForUi(webdriver, Date.now() + timeoutMs);
    } catch (error) {
      record('FAIL', 'UI bootstrap', describeError(error));
      return finish();
    }
    const title = typeof ui.title === 'string' && ui.title.trim() ? ui.title.trim() : '(untitled)';
    const mounted = ui.rootChildren === null ? 'body text mounted' : `#root has ${ui.rootChildren} child element(s)`;
    record('PASS', 'UI bootstrap', `${title}; ${mounted}`);

    const initialBootstrap = await mail(webdriver, { op: 'bootstrap' }, timeoutMs);
    if (!initialBootstrap?.ok) {
      const detail = initialBootstrap?.error ? `${initialBootstrap.stage || 'bootstrap'}: ${initialBootstrap.error}` : 'no response';
      record(options.allowMissingBootstrap ? 'SKIP' : 'FAIL', 'native mail_command bootstrap', detail);
      if (!options.allowMissingBootstrap) return finish();
    } else if (!validBootstrap(initialBootstrap.value)) {
      const detail = 'bootstrap did not return arrays for accounts and folders';
      record(options.allowMissingBootstrap ? 'SKIP' : 'FAIL', 'native mail_command bootstrap', detail);
      if (!options.allowMissingBootstrap) return finish();
    } else {
      record(
        'PASS',
        'native mail_command bootstrap',
        `${initialBootstrap.value.accounts.length} account(s), ${initialBootstrap.value.folders.length} folder(s)`,
      );
    }

    let connectedBootstrap = null;
    if (mockEndpoint || mockBinary) {
      try {
        mock = new MockExchangeProcess({ binary: mockBinary, endpoint: mockEndpoint, verbose: options.verbose });
        const endpoint = await mock.start(Math.min(15_000, timeoutMs));
        record(
          'PASS',
          'mock Exchange',
          mockEndpoint ? `using ${endpoint}` : `started with --none at ${endpoint}`,
        );

        const connect = await mail(webdriver, { op: 'connect_mock', endpoint }, timeoutMs);
        if (!connect?.ok) {
          record('FAIL', 'connect_mock', connect?.error ?? 'no response');
          return finish();
        }
        if (!connectSucceeded(connect.value)) {
          record('FAIL', 'connect_mock', `unexpected response: ${JSON.stringify(connect.value).slice(0, 400)}`);
          return finish();
        }
        const inboxIdFromConnect = connect.value?.inboxId;
        const encrypted = connect.value?.encrypted;
        record(
          'PASS',
          'connect_mock',
          `${inboxIdFromConnect ? `inboxId=${inboxIdFromConnect}` : 'connected'}${typeof encrypted === 'boolean' ? `, encrypted=${encrypted}` : ''}`,
        );
        if (encrypted === false) {
          record('FAIL', 'connect_mock store', 'the runtime reported an unencrypted store');
          return finish();
        }

        const connected = await mail(webdriver, { op: 'bootstrap' }, timeoutMs);
        if (!connected?.ok || !validBootstrap(connected.value)) {
          record(
            'FAIL',
            'connected bootstrap',
            connected?.error ?? 'bootstrap did not return accounts and folders',
          );
          return finish();
        }
        connectedBootstrap = connected.value;
        const { account, inboxId } = accountAndInbox(connectedBootstrap, connect.value);
        if (!connectedBootstrap.accounts.length) {
          record('FAIL', 'connected bootstrap', 'connect_mock returned no account');
          return finish();
        }
        if (!account || !inboxId) {
          record(
            options.requireInbox ? 'FAIL' : 'SKIP',
            'seeded inbox',
            'connected account has no inbox folder',
          );
          return finish();
        }
        record('PASS', 'connected account', `${account.id} (${account.server})`);

        const listed = await mail(
          webdriver,
          { op: 'list_conversations', accountId: account.id, folderId: inboxId, limit: 50 },
          timeoutMs,
        );
        if (!listed?.ok) {
          record('FAIL', 'seeded inbox', `list_conversations: ${listed?.error ?? 'no response'}`);
          return finish();
        }
        const items = listed.value?.items;
        if (!Array.isArray(items)) {
          record('FAIL', 'seeded inbox', 'list_conversations did not return an items array');
          return finish();
        }
        if (items.length === 0) {
          record(
            options.requireInbox ? 'FAIL' : 'SKIP',
            'seeded inbox',
            'list_conversations returned no items',
          );
          return finish();
        }
        const first = items[0];
        if (!first?.id || typeof first.subject !== 'string') {
          record('FAIL', 'seeded inbox', 'conversation summary is missing id/subject');
          return finish();
        }
        record(
          'PASS',
          'seeded inbox',
          `${items.length} item(s), first subject ${JSON.stringify(first.subject)}, total=${String(listed.value.total)}`,
        );
      } catch (error) {
        record('FAIL', 'mock/connect', describeError(error));
        return finish();
      }
    } else {
      record('SKIP', 'connect_mock', 'no mock server; bootstrap-only mode');
    }

    if (connectedBootstrap) {
      await exerciseApproval(webdriver, connectedBootstrap, mainHandle, options, timeoutMs, record);
    } else if (options.requireApproval) {
      record('FAIL', 'demo approval', 'no connected runtime to create an approval');
    }

    return finish();
  } finally {
    try {
      await webdriver.quit();
    } finally {
      try {
        if (mock) await mock.stop();
      } finally {
        await driver.stop();
      }
    }
  }
}

main()
  .then((code) => {
    process.exitCode = code;
  })
  .catch((error) => {
    console.error(`[FAIL] smoke harness: ${error instanceof Error ? error.stack || error.message : String(error)}`);
    process.exitCode = 1;
  });
