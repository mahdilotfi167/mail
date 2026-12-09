import assert from 'node:assert/strict';
import { access, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { chromium } from 'playwright';
import { importDump } from './owa-mock/import.mjs';
import { createMailbox } from './owa-mock/mailbox.mjs';
import { serveMailbox } from './owa-mock/server.mjs';
import { scriptedProvider, SCRIPTED } from './owa-mock/provider.mjs';

const { values } = parseArgs({ options: { dump: { type: 'string', default: 'dump' }, 'local-url': { type: 'string' }, model: { type: 'string' },
  'self-test': { type: 'boolean' }, help: { type: 'boolean', short: 'h' } } });
if (values.help) {
  console.log('Usage: node scripts/mock-owa.mjs [--dump PATH] [--local-url http://127.0.0.1:11434/v1 --model ID] [--self-test]');
  process.exit(0);
}

function localOrigin(baseURL) {
  const url = new URL(baseURL);
  if (url.protocol !== 'http:' || !['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname) || url.username || url.password ||
      url.search || url.hash || !['/v1', '/v1/'].includes(url.pathname)) throw new Error('Use an HTTP loopback OpenAI-compatible /v1 URL; hosted providers are blocked.');
  return url.origin;
}

async function selfTest({ context, tab, panel, mailbox, origin }) {
  const log = panel.getByRole('log');
  const composer = panel.getByRole('textbox', { name: 'Message the assistant…' });
  const send = async text => {
    await panel.waitForFunction(() => document.querySelector('[aria-label="New chat"]')?.disabled === false);
    await composer.fill(text);
    await composer.press('Enter');
  };
  const check = () => panel.getByRole('button', { name: 'Check Outlook connection' }).click();
  const step = async (label, run) => {
    try { await run(); }
    catch (error) { if (error?.name === 'TimeoutError') throw new Error(`Self-test timed out: ${label}.`); throw error; }
  };
  await step('mailbox connection', () => panel.getByText('Connected to mock Outlook', { exact: true }).waitFor({ timeout: 6000 }));
  await send('list folders');
  await step('list folders', () => log.getByText('Tool completed: list_folders', { exact: true }).waitFor({ timeout: 6000 })).catch(async error => {
    const notices = await panel.getByRole('alert').allTextContents();
    const safe = notices.find(value => /^(Could not reach the provider|The provider returned an unsupported response|The provider rejected your credentials|Could not save or load local data)[^.]*\./.test(value));
    throw new Error(safe?.match(/^[^.]+\./)?.[0] ?? error.message);
  });
  const first = mailbox.browse(mailbox.defaultFolder())[0];
  if (first) {
    await tab.goto(`${origin}/owa/?ItemID=${encodeURIComponent(first.ItemId.Id)}#path=/mail`);
    await send('summarize the open email');
    await step('read selected message', () => log.getByText('Tool completed: read_message', { exact: true }).waitFor({ timeout: 6000 }));
  }
  await send('search is:unread');
  await step('search exported mail', () => log.getByText('Tool completed: search_mail', { exact: true }).waitFor());
  await send('/tool get_auto_reply');
  await step('read automatic replies', () => log.getByText('Tool completed: get_auto_reply', { exact: true }).waitFor());
  const cmd = '/tool create_draft {"mode":"new","subject":"Synthetic draft","body":"Local smoke test","to":["nobody@example.invalid"]}';
  const approval = panel.getByRole('group', { name: 'Create draft' });
  await send(cmd);
  await step('draft denial', async () => {
    await approval.getByRole('button', { name: 'Deny' }).click();
    await log.getByText('Not executed').last().waitFor();
  });
  assert.equal(mailbox.outbox().length, 0);
  await send(cmd);
  await step('draft approval', async () => {
    await approval.getByRole('button', { name: 'Approve' }).click();
    await log.getByText('Tool completed: create_draft', { exact: true }).waitFor();
  });
  const [write] = mailbox.outbox();
  assert.equal(write.action, 'create_draft');
  const { Id: id, ChangeKey: changeKey } = mailbox.getItem(write.id).ItemId;
  await send(`/tool send_message ${JSON.stringify({ draft: { id, changeKey } })}`);
  const sendApproval = panel.getByRole('group', { name: 'Send message' });
  await step('send review', () => sendApproval.getByText('nobody@example.invalid', { exact: true }).waitFor());
  assert.equal(mailbox.outbox().length, 1);
  await sendApproval.getByRole('button', { name: 'Approve' }).click();
  await step('simulated send', () => log.getByText('Tool completed: send_message', { exact: true }).waitFor());
  assert.deepEqual(mailbox.outbox().map(write => write.action), ['create_draft', 'send_message']);
  await step('expire session', async () => {
    await tab.getByRole('button', { name: 'Expire session' }).click();
    await tab.getByText('expired', { exact: true }).waitFor();
  });
  await check();
  await step('detect expired session', () => panel.getByText('Sign in to Outlook Web App and try again.', { exact: true }).waitFor());
  await step('reject canary', async () => {
    await tab.getByRole('button', { name: 'Reject canary' }).click();
    await tab.getByText('canary rejected', { exact: true }).waitFor();
    await check();
    await panel.getByText('Outlook rejected the session. Reload the tab or sign in again.', { exact: true }).waitFor();
  });
  await step('reset mailbox', async () => {
    await tab.getByRole('button', { name: 'Reset mailbox' }).click();
    await tab.getByText('Simulated writes (0)', { exact: true }).waitFor();
  });
  await check();
  await panel.getByText('Connected to mock Outlook', { exact: true }).waitFor();
  assert.equal(mailbox.getItem(id), undefined);
  assert.equal((await context.request.get(`${origin}/ews/exchange.asmx`)).status(), 404);
}

async function main() {
  if (Boolean(values['local-url']) !== Boolean(values.model)) throw new Error('Pass --local-url and --model together.');
  if (values['self-test'] && values.model) throw new Error('The self-test requires the scripted provider.');
  const local = values['local-url'] ? localOrigin(values['local-url']) : undefined;
  const dist = resolve('dist');
  await access(join(dist, 'manifest.json')).catch(() => { throw new Error('The extension is not built. Run npm run build first.'); });
  const mailbox = createMailbox(await importDump(resolve(values.dump)));
  const { messages, events, folders } = mailbox.stats();
  console.log(`Loaded ${messages} messages, ${events} calendar entries and ${folders} folders into memory.`);
  const temp = process.env.TMPDIR ?? (await access('/tmp/opencode').then(() => '/tmp/opencode', () => tmpdir()));
  await mkdir(temp, { recursive: true });
  const profile = await mkdtemp(join(temp, 'mail-agent-mock-'));
  let context, server, exchange;
  const close = () => { void context?.close().catch(() => undefined); };
  process.on('SIGINT', close);
  process.on('SIGTERM', close);
  try {
    if (!local) server = await scriptedProvider();
    exchange = await serveMailbox(mailbox, 0);
    const providerOrigin = local ?? server.origin;
    context = await chromium.launchPersistentContext(profile, {
      channel: 'chromium', executablePath: process.env.CHROMIUM_EXECUTABLE, headless: Boolean(values['self-test']),
      args: [`--disable-extensions-except=${dist}`, `--load-extension=${dist}`, '--accept-lang=en-US', '--no-proxy-server',
        '--disable-background-networking', '--disable-quic', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1, EXCLUDE [::1]'],
    });
    await context.routeWebSocket(/.*/, route => route.close());
    await context.route(/^https?:\/\//, route => {
      const url = new URL(route.request().url());
      return url.origin === exchange.origin || (url.origin === providerOrigin && ['/v1/models', '/v1/chat/completions'].includes(url.pathname)) ? route.continue() : route.abort('blockedbyclient');
    });
    const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker', { timeout: 10_000 });
    const extension = worker.url().replace(/\/background\.js$/, '');
    const hostname = new URL(providerOrigin).hostname;
    const settings = await context.newPage();
    await settings.goto('chrome://extensions/');
    await settings.evaluate(async ({ id, origins }) => {
      for (const origin of origins) await chrome.developerPrivate.addHostPermission(id, origin);
    }, { id: new URL(extension).hostname, origins: [...new Set([`http://${hostname}/*`, 'http://127.0.0.1/*'])] });
    await settings.close();
    const tab = context.pages()[0] ?? await context.newPage();
    if (values['self-test']) tab.setDefaultTimeout(7_000);
    await tab.goto(`${exchange.origin}/owa/#path=/mail`);
    const panel = await context.newPage();
    if (values['self-test']) panel.setDefaultTimeout(7_000);
    await panel.goto(`${extension}/sidepanel.html`);
    await panel.evaluate(async ({ baseURL, model, hostname }) => {
      if (!await chrome.permissions.request({ origins: [`http://${hostname}/*`] })) throw new Error('Mock provider host permission was not granted');
      await chrome.storage.local.set({
        'owaagent:ai-providers:v1': { selectedProvider: 'custom' },
        'owaagent:ai-provider:custom:v1': { baseURL, model, apiKey: '', savedAt: Date.now() },
        'owaagent:agent-settings:v1': { instructions: '', timeZone: 'UTC', maxSteps: 12,
          calendar: 'auto', digits: 'auto' },
      });
    }, { baseURL: `${providerOrigin}/v1`, model: values.model ?? SCRIPTED, hostname });
    if (values['self-test']) {
      await panel.getByRole('heading', { name: 'Connect your mailbox' }).waitFor();
      const options = await context.newPage();
      await options.goto(`${extension}/options.html#exchange`);
      const field = options.getByLabel('Exchange server URL');
      assert.equal(await field.inputValue(), '');
      await field.fill(`${exchange.origin}/owa/`);
      await options.getByRole('button', { name: 'Save Exchange server' }).click();
      await options.getByText('Exchange server saved. Open Outlook and check the connection.', { exact: true }).waitFor();
      await options.close();
    } else await panel.evaluate(origin => chrome.storage.local.set({ 'owaagent:exchange:v1': { origin, revision: crypto.randomUUID() } }), exchange.origin);
    await panel.reload();
    if (values['self-test']) {
      await selfTest({ context, tab, panel, mailbox, origin: exchange.origin });
      console.log('Mock Outlook browser self-test passed.');
    } else {
      console.log(local ? 'Using the supplied loopback model. Confirm that it does not forward prompts to a hosted service.' : 'Scripted provider ready. Try “list folders”, “search is:unread”, or /tool NAME {JSON}.');
      console.log('The browser is isolated from live Exchange. Close it or press Ctrl+C to discard the mock mailbox and chat profile.');
      await context.waitForEvent('close', { timeout: 0 });
    }
  } finally {
    process.off('SIGINT', close);
    process.off('SIGTERM', close);
    await context?.close().catch(() => undefined);
    await server?.close();
    await exchange?.close();
    await rm(profile, { recursive: true, force: true, maxRetries: 3 });
  }
}

await main().catch(error => {
  // Avoid Playwright call logs/stack traces that might include real message content.
  const message = error?.name === 'TimeoutError' ? 'Mock browser timed out waiting for the extension or test UI.' :
    error?.name === 'AssertionError' ? 'A browser self-test assertion failed.' : error?.message?.split('\n')[0] || 'Unknown launcher error.';
  console.error(`Mock Outlook: ${message}`);
  process.exitCode = 1;
});
