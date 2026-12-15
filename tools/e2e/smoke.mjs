#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { attach, appStatus, invoke } from './a.mjs';
import { cli, CliError, privateRun, requireArgs, waitFor } from './common.mjs';
import { connect, inboxCount, mailboxIdentity, tab, webStatus } from './web.mjs';

const usage = `smoke.mjs --self-test | --status RUN | --spike RUN | --live RUN B_TAB C_TAB`;

async function liveApp(client) {
  const state = await appStatus(client, 3000);
  if (!state?.native || !state.mounted || state.authForm || !state.inboxView) return null;
  const boot = await invoke(client, { op: 'bootstrap' });
  const account = boot.accounts?.find((a) => /^exchange-/.test(a.id) && a.status === 'ok' &&
    /^me\.lotfi@[^@]+$/i.test(a.email) && /^(?:https:\/\/)?email\.bluteam\.ir(?::443)?(?:\/|$)/i.test(a.server));
  const inbox = account && boot.folders?.find((f) => f.accountId === account.id && f.kind === 'inbox');
  if (!inbox || !Number.isSafeInteger(inbox.total) || !Number.isSafeInteger(inbox.unread)) return null;
  const inboxRoute = await client.execute(`
    const inbox = '#/mail/' + encodeURIComponent(arguments[0]);
    return !location.hash || location.hash === '#/mail/f-inbox' || location.hash === inbox ||
      location.hash.startsWith(inbox + '/') || location.hash.startsWith('#/mail/f-inbox/');`, [inbox.id]);
  if (!inboxRoute) return null;
  return { account, inbox, settings: boot.settings, sync: boot.sync?.status };
}

async function spike(dir, client, live) {
  if (!live || live.settings?.markRead !== 'never') throw new CliError('Spike requires the live Inbox and markRead=never');
  const { account, inbox } = live;
  const list = await invoke(client, { op: 'list_conversations', accountId: account.id, folderId: inbox.id, limit: 50 });
  const rows = await client.execute(`
    return [...document.querySelectorAll('[role="option"][data-message-id]')]
      .filter(el => el.getClientRects().length && arguments[0].includes(el.getAttribute('data-message-id')))
      .map(el => el.getAttribute('data-message-id'));`, [list.items.filter((item) => item.unreadCount === 0 && item.messageCount === 1).map((item) => item.id)]);
  if (!rows.length) throw new CliError('No already-read visible single-message row; not opening unread mail');
  const runA = (...args) => {
    let response;
    try { response = JSON.parse(execFileSync(process.execPath, [fileURLToPath(new URL('./a.mjs', import.meta.url)), args[0], dir, ...args.slice(1)], {
      encoding: 'utf8', timeout: 12_000, stdio: ['ignore', 'pipe', 'ignore'],
    })); } catch { throw new CliError(`A ${args[0]} failed during spike`); }
    return response;
  };
  const view = runA('snapshot');
  const shadow = 'section[data-message-id] [aria-label="Message content"]';
  const iframe = 'section[data-message-id] iframe[sandbox=""][srcdoc]';
  const opened = [];
  for (const row of rows.slice(0, 5)) {
    const selector = `[role="option"][data-message-id="${row.replace(/["\\]/g, '\\$&')}"]`;
    runA('click', selector);
    opened.push(row);
    let bodyCommand;
    try {
      bodyCommand = await waitFor((ms) => client.request('POST', `/session/${client.sessionId}/execute/sync`, {
        script: `if (document.querySelector(arguments[2])?.getAttribute('aria-selected') !== 'true') return null;
          return document.querySelectorAll(arguments[0]).length === 1 &&
            document.querySelector(arguments[0]).shadowRoot?.querySelector('[data-mail-design]')?.innerText.trim() ?
            'shadow-text' : document.querySelectorAll(arguments[1]).length === 1 ? 'frame-text' : null;`,
        args: [shadow, iframe, selector],
      }, Math.max(ms, 250)), 4000);
    } catch (error) {
      if (error instanceof CliError) continue; // An already-read row may be image-only.
      throw error;
    }
    const body = runA(bodyCommand, bodyCommand === 'shadow-text' ? shadow : iframe);
    if (!body.text?.trim()) continue;
    const after = await invoke(client, { op: 'list_conversations', accountId: account.id, folderId: inbox.id, limit: 50 });
    if (opened.some((id) => after.items.find((item) => item.id === id)?.unreadCount !== 0)) {
      throw new CliError('Cannot confirm unchanged read state after opening the message');
    }
    return { nativeInbox: true, snapshotNodes: view.snapshot.nodes.length, readerTextLength: body.text.trim().length, readStateUnchanged: true };
  }
  throw new CliError('Reader did not render text for the sampled already-read rows');
}

async function sessionStatus(which, id) {
  try {
    return await connect(which, async (context) => {
      if (!id) return webStatus(context, which);
      const page = await tab(context, id);
      const state = { connected: true, ...(await mailboxIdentity(page, which)) };
      if (state.expectedAccount && state.inboxVisible) {
        try { state.count = await inboxCount(page, which); }
        catch (error) { state.countError = error instanceof CliError ? error.message : 'Could not read the Outlook Inbox count'; }
      }
      return state;
    });
  } catch (error) {
    return { connected: false, error: error instanceof CliError ? error.message : 'Outlook check failed' };
  }
}

const [command, ...args] = process.argv.slice(2);
await cli(command, async () => {
  if (!command || command === '--help') return { usage };
  if (command === '--self-test') {
    requireArgs(args, 0);
    try {
      execFileSync(process.execPath, ['--test', fileURLToPath(new URL('./harness.test.mjs', import.meta.url))],
        { timeout: 25_000, stdio: 'pipe' });
    } catch { throw new CliError('Self-test failed; run node --test tools/e2e/harness.test.mjs for details'); }
    return { selfTest: 'passed', liveMailboxUsed: false };
  }
  requireArgs(args, command === '--live' ? 3 : 1);
  const dir = await privateRun(args[0]);
  const client = await attach(dir);
  if (command === '--spike') return spike(dir, client, await liveApp(client));
  if (command !== '--status' && command !== '--live') throw new CliError('Unknown smoke command; see --help');
  const [a, b, c] = await Promise.all([liveApp(client), sessionStatus('B', args[1]), sessionStatus('C', args[2])]);
  if (!a) throw new CliError('A is not displaying the expected live Inbox (mock and onboarding are not accepted)');
  const result = { a: { nativeInbox: true, total: a.inbox.total, unread: a.inbox.unread, sync: a.sync }, b, c };
  if (command === '--live') {
    if (!b.inboxVisible || !b.expectedAccount || !c.inboxVisible || !c.expectedAccount || !b.count || !c.count) {
      throw new CliError(`Live gate blocked: ${JSON.stringify(result)}`);
    }
    if (b.count.total !== a.inbox.total || b.count.unread !== a.inbox.unread) {
      throw new CliError(`Inbox counts differ (A total/unread=${a.inbox.total}/${a.inbox.unread}, B=${b.count.total}/${b.count.unread})`);
    }
    result.liveGate = 'passed';
  }
  return result;
});
