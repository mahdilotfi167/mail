import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium } from 'playwright';

const calls = [];
let closedEarly = false;
let recovered = false;
const server = createServer(async (req, res) => {
  if (req.url === '/v1/models') {
    res.setHeader('content-type', 'application/json');
    return res.end(JSON.stringify({ data: [{ id: 'local-test', name: 'Local test', context_length: 4096 }] }));
  }
  if (req.url !== '/v1/chat/completions') return res.writeHead(404).end();
  let raw = '';
  for await (const chunk of req) raw += chunk;
  const body = JSON.parse(raw);
  calls.push({ body, authorization: req.headers.authorization, cookie: req.headers.cookie });
  const prompt = body.messages.at(-1)?.content;
  if (prompt === 'fail once' && !recovered) {
    recovered = true;
    return res.writeHead(429, { 'content-type': 'application/json' }).end(JSON.stringify({ error: { message: 'do not display the test secret' } }));
  }
  res.writeHead(200, { 'content-type': 'text/event-stream; charset=utf-8', 'cache-control': 'no-cache' });
  const write = (delta, finish_reason = null, usage) => res.write(`data: ${JSON.stringify({
    id: 'completion-id', model: 'local-test', created: 1700000000, object: 'chat.completion.chunk',
    choices: [{ index: 0, delta, finish_reason }], ...(usage ? { usage } : {}),
  })}\n\n`);
  const finish = (reason = 'stop') => {
    write({}, reason, { prompt_tokens: 40, completion_tokens: 12, total_tokens: 52 });
    res.end('data: [DONE]\n\n');
  };
  if (body.tools?.length) {
    write({ role: 'assistant', tool_calls: [{ index: 0, id: 'test_call', type: 'function', function: { name: 'connection_test', arguments: '{"word":"ok"}' } }] });
    return finish('tool_calls');
  }
  if (prompt === 'Reply with the single word OK.') { write({ role: 'assistant', content: 'OK' }); return finish(); }
  if (prompt === 'fail once') { write({ role: 'assistant', content: 'Recovered!' }); return finish(); }
  if (prompt === 'stop early') {
    write({ role: 'assistant', content: 'A partial response' });
    res.on('close', () => { closedEarly = !res.writableEnded; });
    return;
  }
  write({ role: 'assistant', reasoning_content: 'A short reasoning summary' });
  write({ content: 'First streamed chunk' });
  const timer = setTimeout(() => {
    write({ content: [
      'پاسخ آزمایشی',
      '- نوشتن یا ویرایش ایمیل\n- خلاصه‌سازی پیام‌ها\n  - Nested English item',
      '8. نخستین مورد\n9. دومین مورد\n10. سومین مورد',
      '- English list item\n- یک مورد فارسی',
      '```js\nconst x = 1;\n```',
      '![not fetched](https://image.test/pixel)',
      'Final streamed chunk',
    ].map(block => `\n\n${block}`).join('') });
    finish();
  }, 1300);
  res.on('close', () => clearTimeout(timer));
});

await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const baseURL = `http://127.0.0.1:${server.address().port}/v1`;
const profileDir = await mkdtemp(join(tmpdir(), 'mail-agent-ai-'));
const dist = resolve('dist');
let browser;
const pageErrors = [];
try {
  browser = await chromium.launchPersistentContext(profileDir, {
    channel: 'chromium', executablePath: process.env.CHROMIUM_EXECUTABLE, headless: true,
    args: [`--disable-extensions-except=${dist}`, `--load-extension=${dist}`, '--accept-lang=en-US'],
  });
  const worker = browser.serviceWorkers()[0] ?? await browser.waitForEvent('serviceworker', { timeout: 10_000 });
  const origin = new URL(worker.url()).href.replace(/\/background\.js$/, '');
  // Headless Chromium cannot accept the native permission dialog. Record user
  // consent through Chromium's own extension settings for this temporary profile;
  // the app still has to call permissions.request() to activate the grant.
  const chromeSettings = await browser.newPage();
  await chromeSettings.goto('chrome://extensions/');
  await chromeSettings.evaluate(id => chrome.developerPrivate.addHostPermission(id, 'http://127.0.0.1/*'), new URL(origin).hostname);
  await chromeSettings.close();
  const options = await browser.newPage();
  const panel = await browser.newPage();
  await panel.setViewportSize({ width: 360, height: 720 });
  for (const page of [options, panel]) {
    page.setDefaultTimeout(10_000);
    page.on('pageerror', error => pageErrors.push(error.message));
    page.on('console', message => { if (/Content Security Policy|WebAssembly.*disallowed/i.test(message.text())) pageErrors.push(message.text()); });
  }
  let imageRequests = 0;
  await browser.route('https://image.test/**', route => { imageRequests++; return route.abort(); });
  await panel.goto(`${origin}/sidepanel.html`);
  await panel.getByText('Set up your AI to chat', { exact: true }).waitFor();
  await options.goto(`${origin}/options.html#providers/custom`);
  const providerCombo = options.getByRole('combobox', { name: 'Provider', exact: true });
  const selectProvider = async name => {
    await providerCombo.click();
    await options.getByRole('option', { name: new RegExp(name) }).click();
  };
  const saved = () => options.getByText('Provider settings saved.', { exact: true }).waitFor();
  await options.getByLabel('Provider base URL').fill(`${baseURL}/`);
  await options.getByLabel('API key (optional)', { exact: true }).fill('test-key');
  assert.equal(await options.evaluate(() => chrome.permissions.contains({ origins: ['http://127.0.0.1/*'] })), false);
  await options.getByRole('button', { name: 'Load models', exact: true }).click();
  await options.getByRole('option', { name: /Local test/ }).click();
  assert.equal(await options.evaluate(async () => (await chrome.storage.local.get('owaagent:ai-provider:custom:v1'))['owaagent:ai-provider:custom:v1']), undefined);
  await options.getByRole('button', { name: 'Save provider', exact: true }).click();
  await saved();
  await options.getByRole('button', { name: 'Test connection', exact: true }).click();
  await options.getByText(/The model answered and called a test tool/).waitFor();
  assert.equal(calls.length, 2);
  assert.ok(calls.every(call => call.authorization === 'Bearer test-key' && call.cookie === undefined));

  await selectProvider('OpenRouter');
  await options.getByRole('button', { name: 'Sign in with OpenRouter', exact: true }).waitFor();
  await selectProvider('Custom OpenAI-compatible');
  assert.equal(await options.getByLabel('Provider base URL').inputValue(), baseURL);
  await options.getByLabel('Instructions', { exact: true }).fill('Use a clear and concise style.');
  await options.getByRole('button', { name: 'Save agent settings', exact: true }).click();
  await options.getByText('Agent settings saved.', { exact: true }).waitFor();

  const composer = panel.getByRole('textbox', { name: 'Message the assistant…' });
  const send = async text => { await composer.fill(text); await composer.press('Enter'); };
  await send('Hello from the extension');
  await panel.getByText('First streamed chunk', { exact: true }).waitFor();
  assert.equal(await panel.getByText('Final streamed chunk', { exact: true }).count(), 0);
  await panel.getByRole('button', { name: 'Stop generating', exact: true }).waitFor();
  await panel.getByText('Final streamed chunk', { exact: true }).waitFor();
  await panel.getByRole('button', { name: 'Reasoning', exact: true }).click();
  await panel.getByText('A short reasoning summary', { exact: true }).waitFor();
  const code = panel.getByText('const x = 1;', { exact: true });
  await code.waitFor();
  assert.equal(await code.evaluate(element => getComputedStyle(element).direction), 'ltr');
  assert.equal(await panel.getByText('پاسخ آزمایشی', { exact: true }).evaluate(element => getComputedStyle(element).direction), 'rtl');
  const checkChatLayout = async () => {
    const layout = await panel.getByRole('log').evaluate(log => {
      const lists = Array.from(log.querySelectorAll('.agent-markdown :is(ul, ol)'));
      return {
        horizontalOverflow: log.scrollWidth - log.clientWidth,
        lists: lists.map(list => {
          const items = Array.from(list.querySelectorAll(':scope > li'));
          const [item] = items;
          const dir = getComputedStyle(list).direction;
          const bounds = list.getBoundingClientRect();
          const itemBounds = item.getBoundingClientRect();
          return {
            dir,
            markerDirections: items.map(item => getComputedStyle(item).direction),
            indent: dir === 'rtl' ? bounds.right - itemBounds.right : itemBounds.left - bounds.left,
            start: list.getAttribute('start'),
          };
        }),
      };
    });
    assert.equal(layout.horizontalOverflow, 0, 'Mixed-direction chat must not scroll horizontally');
    assert.deepEqual(layout.lists.map(list => list.dir), ['rtl', 'ltr', 'rtl', 'ltr']);
    assert.ok(layout.lists.every(list => list.indent >= 16), 'List markers need space on the inline-start side');
    assert.ok(layout.lists.every(list => list.markerDirections.every(dir => dir === list.dir)), 'List markers stay on the same side when item languages differ');
    assert.equal(layout.lists[2].start, '8', 'Preserve ordered list start numbers');
  };
  await checkChatLayout();
  const scroll = await panel.getByRole('log').evaluate(log => {
    const previousTop = log.scrollTop;
    const bottom = log.scrollHeight - log.clientHeight;
    log.scrollTop = bottom;
    const atBottom = Math.abs(log.scrollTop - bottom) < 1;
    log.scrollTop = previousTop;
    return { bottom, atBottom };
  });
  assert.ok(scroll.bottom > 0 && scroll.atBottom, 'Long replies still scroll vertically');
  assert.equal(imageRequests, 0, 'Markdown must not issue an image request');
  assert.match(calls[2].body.messages[0].content, /Use a clear and concise style\./);
  assert.equal(calls[2].body.tools, undefined);
  await panel.getByRole('button', { name: 'Context', exact: true }).click();
  await panel.getByText(/Reported tokens in this thread:/).waitFor();
  await composer.press('Escape');

  await send('stop early');
  await panel.getByText('A partial response', { exact: true }).waitFor();
  assert.ok(await providerCombo.isDisabled(), 'Provider switch is disabled while streaming');
  const cancelled = panel.waitForEvent('requestfailed', { predicate: request => request.url().endsWith('/chat/completions'), timeout: 5000 });
  await panel.getByRole('button', { name: 'Stop generating', exact: true }).click();
  await panel.getByRole('button', { name: 'Regenerate response', exact: true }).waitFor();
  await cancelled;
  assert.equal(closedEarly, true, 'Stop cancels the provider request');
  assert.deepEqual(calls[3].body.messages.map(message => message.role), ['system', 'user', 'assistant', 'user']);

  await send('fail once');
  await panel.getByText(/The provider reported a rate or usage limit/).waitFor();
  assert.equal(await panel.getByText('do not display the test secret').count(), 0);
  await panel.getByRole('button', { name: 'Retry', exact: true }).click();
  await panel.getByText('Recovered!', { exact: true }).waitFor();
  await panel.getByRole('button', { name: 'Regenerate response', exact: true }).waitFor();
  await panel.reload();
  await panel.getByText('Recovered!', { exact: true }).waitFor();
  await composer.fill('Draft survives the language switch');
  await panel.getByRole('button', { name: 'Interface language' }).press('Enter');
  await panel.getByRole('button', { name: 'فارسی' }).press('Enter');
  await panel.waitForFunction(() => document.documentElement.dir === 'rtl');
  await checkChatLayout();
  assert.equal(await panel.locator('[data-slot="composer-input"]').inputValue(), 'Draft survives the language switch');
  await panel.getByText('Recovered!', { exact: true }).waitFor();
  await panel.getByRole('button', { name: 'زبان برنامه' }).press('Enter');
  await panel.getByRole('button', { name: 'English' }).press('Enter');
  await options.waitForFunction(() => document.documentElement.lang === 'en');

  await options.getByRole('button', { name: 'Disconnect provider', exact: true }).click();
  await options.getByRole('dialog').getByRole('button', { name: 'Disconnect provider', exact: true }).click();
  await options.getByText('Provider disconnected. Chat history is untouched.', { exact: true }).waitFor();
  assert.equal(await options.evaluate(() => chrome.permissions.contains({ origins: ['http://127.0.0.1/*'] })), false);
  await panel.getByText('Recovered!', { exact: true }).waitFor();
  await options.getByRole('button', { name: 'Clear chat history', exact: true }).click();
  await options.getByRole('dialog').getByRole('button', { name: 'Clear history', exact: true }).click();
  await panel.getByText('Set up your AI to chat', { exact: true }).waitFor();
  assert.deepEqual(pageErrors, []);
  console.log('AI extension smoke test passed.');
} finally {
  await browser?.close();
  server.closeAllConnections();
  await new Promise(resolve => server.close(resolve));
  await rm(profileDir, { recursive: true, force: true });
}
