import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const liveOrigin = 'https://email.bluteam.ir';
const live = process.argv[2] === '--live';
const handoff = live && process.argv[3] === '--handoff' && process.argv.length === 4;
if ((!handoff && process.argv.length !== 3) || (!live && process.argv[2] !== '--mock')) {
  console.log('Usage: node scripts/owa-smoke/run.mjs --mock|--live [--handoff]');
  process.exit(2);
}

const sources = fileURLToPath(new URL('.', import.meta.url));
const resultPattern = /^OWA_S2_RESULT (?:connected|conversation-ok|conversation-marker-missing|conversation-body-missing|invalid-conversation-payload|login-page|service-redirect|sign-in|canary-missing|canary-rejected|http-error|exchange-error|invalid-response|network-error|no-tab|bridge-unavailable)(?: [1-5]\d{2})?$/;

async function localMock() {
  const fixture = JSON.parse(await readFile(new URL('../../tests/fixtures/owa/2026-12-04T16-16-28-422Z/GetFolder.default.52.json', import.meta.url), 'utf8'));
  const conversation = JSON.parse(await readFile(new URL('../../tests/fixtures/owa/2026-12-04T16-16-28-422Z/GetConversationItems.default.4.json', import.meta.url), 'utf8'));
  const conversationJson = JSON.stringify(conversation.request.body);
  const conversationPayload = encodeURIComponent(conversationJson).replace('%3A', '%3a');
  const conversationResponse = conversation.response.body;
  let requests = 0;
  let replyMode = 'connected';
  let requestError;
  let followedRedirect = false;
  let loadedMailResource = false;
  const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    if (url.pathname === '/owa/' && req.method === 'GET') {
      res.writeHead(200, { 'Content-Type': 'text/html', 'Set-Cookie': 'X-OWA-CANARY=synthetic-canary; Path=/owa; SameSite=Strict' });
      return res.end('<!doctype html><title>Mock OWA</title><p>Mock mailbox</p><div hidden><input type="password"></div>');
    }
    if (url.pathname === '/owa/auth/logon.aspx' && req.method === 'GET') {
      res.writeHead(200, { 'Content-Type': 'text/html', 'Set-Cookie': 'X-OWA-CANARY=; Path=/owa; Max-Age=0' });
      return res.end('<!doctype html><title>Mock OWA sign-in</title><input type="password" aria-label="Password">');
    }
    if (url.pathname === '/owa/redirect-target') followedRedirect = true;
    if (url.pathname === '/owa/mail-resource') loadedMailResource = true;
    if (url.pathname !== '/owa/service.svc') return res.writeHead(404).end();
    requests++;
    const isConversation = url.searchParams.get('action') === 'GetConversationItems';
    try {
      assert.equal(req.method, 'POST');
      const expected = isConversation ? 'GetConversationItems' : 'GetFolder';
      assert.equal(url.searchParams.get('action'), expected);
      assert.equal(req.headers.action, expected);
      assert.equal(req.headers['x-owa-canary'], 'synthetic-canary');
      assert.match(req.headers.cookie, /(?:^|;\s*)X-OWA-CANARY=synthetic-canary(?:;|$)/);
      assert.equal(req.headers['content-length'] ?? '0', '0');
      assert.match(req.headers['x-owa-urlpostdata'], /^%7B/);
      const body = JSON.parse(decodeURIComponent(req.headers['x-owa-urlpostdata']));
      const recorded = isConversation ? conversation.request.body : fixture.request.body;
      assert.equal(body.__type, recorded.__type);
      assert.equal(body.Header.RequestServerVersion, recorded.Header.RequestServerVersion);
      assert.equal(body.Body.__type, recorded.Body.__type);
      if (isConversation) {
        assert.deepEqual(body, recorded);
        assert.equal(req.headers['x-owa-urlpostdata'], replyMode === 'connected' ? conversationPayload : encodeURIComponent(conversationJson));
      } else {
        assert.deepEqual(body.Body.FolderIds, [{ __type: 'DistinguishedFolderId:#Exchange', Id: 'inbox' }]);
        assert.deepEqual(body.Body.FolderShape, { __type: 'FolderResponseShape:#Exchange', BaseShape: 'IdOnly' });
      }
    } catch (error) {
      requestError = error;
      return res.writeHead(400).end();
    }
    if (replyMode === 'expire') return res.writeHead(440).end();
    if (replyMode === 'redirect') return res.writeHead(302, { Location: '/owa/redirect-target' }).end();
    if (replyMode === 'canary') return res.writeHead(449).end();
    let body = replyMode === 'exchange'
      ? { Body: { ResponseMessages: { Items: [{ ResponseClass: 'Error', ResponseCode: 'ErrorFolderNotFound' }] } } }
      : fixture.response.body;
    if (isConversation && replyMode !== 'exchange') {
      body = structuredClone(conversationResponse);
      const result = body.Body.ResponseMessages.Items[0].Conversation;
      const item = result.ConversationNodes[0].Items[0];
      if (replyMode === 'wrong-id') result.ConversationId.Id = 'different-id';
      if (replyMode === 'no-body') delete item.UniqueBody;
      else item.UniqueBody.Value = replyMode === 'no-marker'
        ? '<p>mock-private-body</p><script>OWA-S2-SYNTHETIC-READ-8472</script>'
        : '<p>mock-private-body <b>OWA-S2-SYNTHETIC-READ-8472</b></p><img src="/owa/mail-resource">';
    }
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify(body));
  });
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  return {
    origin: `http://127.0.0.1:${server.address().port}`, server, conversationJson, conversationPayload,
    get requests() { return requests; },
    get requestError() { return requestError; },
    get followedRedirect() { return followedRedirect; },
    get loadedMailResource() { return loadedMailResource; },
    use(mode) { replyMode = mode; },
  };
}

async function main() {
  const tmp = await mkdtemp('/tmp/opencode/owa-s2-');
  const ext = join(tmp, 'extension');
  let context;
  let mock;
  try {
    mock = live ? null : await localMock();
    const origin = mock?.origin ?? liveOrigin;
    const { protocol, hostname } = new URL(origin);
    const match = `${protocol}//${hostname}`;
    await mkdir(ext);
    for (const file of ['background.js', 'check.html', 'check.js', 'content.js']) {
      await cp(join(sources, file), join(ext, file));
    }
    await writeFile(join(ext, 'config.js'), `globalThis.OWA_SMOKE_ORIGIN = ${JSON.stringify(origin)};\n`);
    await writeFile(join(ext, 'manifest.json'), JSON.stringify({
      manifest_version: 3,
      name: 'OWA S2 Connection Check — Test Only',
      version: '0.1.0',
      action: { default_title: 'Open OWA S2 check' },
      background: { service_worker: 'background.js' },
      host_permissions: [`${match}/*`],
      content_scripts: [{ matches: [`${match}/owa/*`], js: ['config.js', 'content.js'], run_at: 'document_idle' }],
    }));
    context = await chromium.launchPersistentContext(join(tmp, 'profile'), {
      headless: !live, acceptDownloads: false, viewport: null,
      ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}),
      args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
    });
    const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker', { timeout: 15_000 });
    const checkUrl = `chrome-extension://${new URL(worker.url()).hostname}/check.html`;
    const tab = context.pages()[0] ?? await context.newPage();
    const diag = await context.newPage();
    diag.on('console', (message) => {
      if (message.type() === 'info' && resultPattern.test(message.text())) console.log(message.text());
    });
    if (live) {
      let handoffRun = 0;
      let handoffBusy = false;
      const onHandoff = async () => {
        if (handoffBusy) return;
        handoffBusy = true;
        try {
          const task = new URL('./live-verification.mjs', import.meta.url);
          task.searchParams.set('run', String(++handoffRun));
          const { verify } = await import(task.href);
          await verify({ tab, diag });
        } catch {
          // Automation errors can include selectors, page URLs, and text. Do not log them.
          console.log('OWA_S2_HANDOFF verification-error');
        } finally {
          handoffBusy = false;
        }
      };
      const done = new Promise((resolve) => {
        context.once('close', resolve);
        process.once('SIGTERM', resolve);
        process.once('SIGINT', resolve);
        const watch = (page) => page.once('close', () => { if (!context.pages().length) resolve(); });
        context.pages().forEach(watch);
        context.on('page', watch);
      });
      await diag.goto(checkUrl);
      await tab.bringToFront();
      if (handoff) process.on('SIGUSR2', onHandoff);
      console.log(handoff ? `Dedicated Chromium window ready for sign-in. Waiting for handoff (PID ${process.pid}).` :
        'Dedicated Chromium window ready. Sign in in the OWA tab; use the other tab to run the check.');
      try { await tab.goto(`${origin}/owa/`, { waitUntil: 'commit', timeout: 15_000 }); }
      catch { console.log(`If OWA did not load, open ${origin}/owa/ in the first tab.`); }
      await done;
      if (handoff) process.off('SIGUSR2', onHandoff);
      return;
    }

    await tab.goto(`${origin}/owa/`);
    await diag.goto(checkUrl);
    const button = diag.locator('#run');
    async function check(expected, payload) {
      if (payload === undefined) await button.click();
      else {
        await diag.locator('#conversation-payload').fill(payload);
        await diag.locator('#run-conversation').click();
        assert.equal(await diag.locator('#conversation-payload').inputValue(), '');
      }
      await diag.waitForSelector(`#status[data-result="${expected}"]`, { timeout: 5_000 });
    }
    await check('connected');
    await check('conversation-ok', mock.conversationPayload);
    mock.use('no-marker');
    await check('conversation-marker-missing', mock.conversationJson);
    mock.use('no-body');
    await check('conversation-body-missing', mock.conversationJson);
    mock.use('wrong-id');
    await check('invalid-response', mock.conversationJson);
    await check('invalid-conversation-payload', mock.conversationJson.replace('"SyncState":""', '"SyncState":"incremental"'));
    await check('invalid-conversation-payload', mock.conversationJson.replaceAll('GetConversationItems', 'CreateItem'));
    await check('invalid-conversation-payload', 'X-OWA-CANARY: synthetic-canary');
    mock.use('expire');
    await check('sign-in');
    mock.use('redirect');
    await check('service-redirect');
    mock.use('canary');
    await check('canary-rejected');
    mock.use('exchange');
    await check('exchange-error');
    await tab.goto(`${origin}/owa/auth/logon.aspx`);
    await check('login-page');
    assert.equal(mock.requestError, undefined);
    assert.equal(mock.requests, 9, 'Invalid input and the signed-out page must not send a request');
    assert.equal(mock.followedRedirect, false);
    assert.equal(mock.loadedMailResource, false);
    assert.doesNotMatch(await diag.locator('body').innerText(), /fixture-id-|synthetic-canary|mock-private-body/);
    console.log('Mock OWA checks passed.');
  } finally {
    await context?.close();
    if (mock) await new Promise((resolve) => mock.server.close(resolve));
    await rm(tmp, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(live ? 'The live test window could not start or ended unexpectedly.' : error);
  process.exitCode = 1;
});
