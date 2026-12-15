import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdtemp, rm, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { authFormVisible, privateRun, waitFor, writePrivate } from './common.mjs';
import { isMailboxUrl, parseCount, parseInboxOracle } from './web.mjs';
import { syncDiagnostics } from './sync-diagnostics.mjs';

const exec = promisify(execFile);

test('sync diagnostics retain cursor evidence without tags or raw errors', () => {
  const events = [];
  const consume = syncDiagnostics((event) => events.push(event));
  consume('[sync 1] sync-all: first_sync=false\n[sy');
  consume('nc 2] folder test-tag inbox=true: cursor=true pages=1 items +2 -1 new_unread=1 restarted=false 20ms\n');
  consume('[sync 3] folder test-tag inbox=false: cursor=false failed: do-not-log\n');
  consume('x'.repeat(2049));
  consume('[sync 4] sync-all: first_sync=true\n[Fake log with private content]\n');
  assert.deepEqual(events, [
    { event: 'sync-all', at: 1, firstSync: false },
    { event: 'folder', at: 2, inbox: true, cursor: true, pages: 1, upserts: 2, deletes: 1, newUnread: 1, restarted: false, ms: 20 },
    { event: 'folder-failed', at: 3, inbox: false, cursor: false },
  ]);
});

test('Outlook URL guard rejects sign-in, external origins and malformed URLs', () => {
  assert.equal(isMailboxUrl('https://email.bluteam.ir/owa/#path=/mail'), true);
  for (const url of ['https://email.bluteam.ir/owa/auth/logon.aspx', 'https://email.bluteam.ir/owa/logoff.owa',
    'https://email.bluteam.ir.evil.test/owa/', 'https://user:pass@email.bluteam.ir/owa/',
    'http://email.bluteam.ir/owa/', 'invalid']) assert.equal(isMailboxUrl(url), false);
});

test('oracle count must be numeric, including Persian and Arabic-Indic counts', () => {
  for (const value of ['1,409', '۱٬۴۰۹', '١٤٠٩', '1409']) assert.equal(parseCount(value), 1409);
  for (const value of ['62 Unread', '12 34', '1,09', '']) assert.throws(() => parseCount(value));
});

test('Outlook oracle requires the expected account and exact distinguished Inbox', () => {
  const inbox = { DistinguishedFolderId: 'inbox', TotalCount: 1411, UnreadCount: 62 };
  const folders = [{ DisplayName: 'Inbox', TotalCount: 999, UnreadCount: 0 }, inbox];
  const boot = { owaUserConfig: { SessionSettings: { UserPrincipalName: 'me.lotfi@example.test' } },
    findFolders: { Body: { ResponseMessages: { Items: [{ RootFolder: { Folders: folders } }] } } } };
  assert.deepEqual(parseInboxOracle(boot, 'B'), { total: 1411, unread: 62 });
  assert.throws(() => parseInboxOracle(boot, 'C'), /expected account/);
  folders.push(inbox);
  assert.throws(() => parseInboxOracle(boot, 'B'), /one valid Inbox total/);
});

test('checks visible credential inputs without reading their values', () => {
  const form = Function('document', 'getComputedStyle', `return (${authFormVisible})();`);
  const input = { getClientRects: () => [1], get value() { throw new Error('must not read field value'); } };
  assert.equal(form({ querySelectorAll: () => [input] }, () => ({ visibility: 'visible' })), true);
  assert.equal(form({ querySelectorAll: () => [input] }, () => ({ visibility: 'hidden' })), false);
});

test('wait budgets and artifacts are bounded and private', async (t) => {
  await assert.rejects(() => waitFor(() => false, 5), /Timed out/);
  assert.equal(await waitFor(() => 'ready', 5), 'ready');
  const dir = await mkdtemp(join(tmpdir(), 'e2e-harness-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  assert.equal(await privateRun(dir), dir);
  const file = join(dir, 'snapshot.json');
  await writePrivate(file, '{}');
  assert.equal((await stat(file)).mode & 0o777, 0o600);
  await assert.rejects(() => writePrivate(file, '{}'), { code: 'EEXIST' });
});

test('A commands attach across CLI invocations and block writes/screenshots at login', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'e2e-harness-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  let login = false;
  let calls = [];
  const server = createServer(async (req, res) => {
    let data = '';
    for await (const chunk of req) data += chunk;
    const body = data ? JSON.parse(data) : null;
    calls.push({ method: req.method, url: req.url, body });
    let value;
    if (req.url.endsWith('/execute/sync')) {
      value = body.script.includes('hasAttribute') ? { text: 'Fixture Inbox', nodes: [] }
        : { native: true, mounted: true, inboxView: !login, authForm: login };
    } else if (req.url.endsWith('/execute/async')) value = { ok: true, value: { status: 'ok' } };
    else if (req.url.endsWith('/elements')) value = [{ 'element-6066-11e4-a52e-4f735466cecf': 'fixture' }];
    else value = null;
    res.setHeader('content-type', 'application/json');
    res.end(JSON.stringify({ value }));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => server.close(resolve)));
  await writeFile(join(dir, 'session-a.json'), JSON.stringify({ port: server.address().port, sessionId: 'fixture' }), { mode: 0o600 });
  const a = async (command, ...args) => {
    try { return JSON.parse((await exec(process.execPath, [fileURLToPath(new URL('./a.mjs', import.meta.url)), command, dir, ...args])).stdout); }
    catch (error) { return JSON.parse(error.stdout); }
  };
  assert.equal((await a('status')).inboxView, true);
  assert.equal((await a('snapshot')).snapshot.text, 'Fixture Inbox');
  assert.equal((await a('click', '#read-row')).ok, true);
  assert.ok(calls.some(({ url }) => url.endsWith('/element/fixture/click')));
  assert.equal((await a('key', 'Control+q')).ok, true);
  assert.ok(calls.some(({ method, url }) => method === 'DELETE' && url.endsWith('/actions')));
  assert.deepEqual((await a('invoke', '{"op":"ping"}')).value, { status: 'ok' });
  calls = [];
  assert.equal((await a('invoke', '{"op":"send_message","password":"do-not-log"}')).ok, false);
  assert.ok(calls.every(({ url }) => !url.endsWith('/execute/async')));
  login = true;
  assert.equal((await a('screenshot', join(dir, 'login.png'))).ok, false);
  assert.ok(calls.every(({ url }) => !url.endsWith('/screenshot')));
});
