#!/usr/bin/env node
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { authFormVisible, cli, CliError, requireArgs, snapshot, timeoutMs, waitFor, writePrivate } from './common.mjs';

const ports = { B: 9232, C: 9233 };
const expected = {
  B: { label: /(?:\blotfi\b|لطف[یي])/i, upn: /^me\.lotfi@[^@]+$/i },
  C: { label: /(?:\bsedighi\b|صد[یي]ق[یي])/i, upn: /^a\.sedighi@[^@]+$/i },
};
const origin = 'https://email.bluteam.ir';
const home = `${origin}/owa/`;
const usage = `web.mjs B|C status | open | close TAB | snapshot TAB [CSS] | text TAB CSS
click TAB CSS | type TAB CSS TEXT | key TAB KEY | wait-text TAB TEXT [MS] [CSS]
screenshot TAB PATH | inbox-count TAB [CSS] (run help without B/C)`;

export function isMailboxUrl(raw) {
  try {
    const url = new URL(raw);
    return url.origin === origin && !url.username && !url.password &&
      /^\/owa(?:\/|$)/i.test(url.pathname) &&
      !/^\/owa\/(?:auth|logon|logoff)(?:[/.]|$)/i.test(url.pathname);
  } catch { return false; }
}

export async function connect(which, run) {
  if (!Object.hasOwn(ports, which)) throw new CliError('Choose Outlook session B or C');
  let browser;
  try {
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${ports[which]}`, { timeout: 4000, noDefaults: true });
  } catch { throw new CliError(`Cannot attach to Chrome session ${which}`); }
  try {
    const context = browser.contexts()[0];
    if (!context) throw new CliError('No existing Chrome profile context');
    context.setDefaultTimeout(5000);
    return await run(context);
  } finally {
    // Disconnect this client, not the browser or its signed-in default context.
    await browser.close();
  }
}

async function targetId(context, page) {
  const cdp = await context.newCDPSession(page);
  try {
    return (await cdp.send('Target.getTargetInfo')).targetInfo.targetId;
  } finally { await cdp.detach(); }
}

export async function tab(context, id) {
  if (!/^[\da-f]{32}$/i.test(id)) throw new CliError('Use the tab ID returned by open');
  for (const page of context.pages()) {
    // Only the harness's named tabs are addressable, not the operator's login tab.
    if (!isMailboxUrl(page.url())) continue;
    if (await targetId(context, page) === id && await page.evaluate(() => window.name === 'mail-agent-e2e')) return page;
  }
  throw new CliError('Tester tab is closed, no longer in Outlook, or logged out');
}

export async function requireMailbox(page) {
  if (!isMailboxUrl(page.url()) || await page.evaluate(authFormVisible) || !isMailboxUrl(page.url())) {
    throw new CliError('Outlook is not signed in; stop if unexpected');
  }
}

async function inboxVisible(page) {
  if (!isMailboxUrl(page.url()) || await page.evaluate(authFormVisible)) return false;
  for (const locator of [page.getByText('Inbox', { exact: true }), page.getByText('صندوق ورودی', { exact: true }),
    page.getByLabel('Inbox', { exact: true })]) {
    for (const match of await locator.all()) if (await match.isVisible()) return true;
  }
  return false;
}

export async function mailboxIdentity(page, which) {
  if (!(await inboxVisible(page))) return { inboxVisible: false, expectedAccount: false };
  // Only inspect the root folder label (not sender names or message text).
  const labels = await page.locator('[role="treeitem"][aria-level="0"]').evaluateAll((nodes) =>
    nodes.filter((el) => el.getClientRects().length).map((el) => el.innerText.trim()));
  const matches = labels.filter((label) => expected[which].label.test(label));
  return { inboxVisible: true, expectedAccount: labels.length === 1 && matches.length === 1 };
}

export async function webStatus(context, which) {
  const pages = context.pages();
  const list = await Promise.all(pages.map((page) => mailboxIdentity(page, which).catch(() => null)));
  return { connected: true, inboxVisible: list.some((view) => view?.inboxVisible),
    expectedAccount: list.some((view) => view?.expectedAccount) };
}

export function parseCount(text) {
  const normalized = text.trim().replace(/[۰-۹٠-٩]/g, (digit) => String(digit.charCodeAt(0) & 15));
  if (!/^(?:\d+|\d{1,3}(?:[,٬]\d{3})+)$/.test(normalized)) {
    throw new CliError('Count selector must target a numeric count only');
  }
  const value = Number(normalized.replace(/[,٬]/g, ''));
  if (!Number.isSafeInteger(value)) throw new CliError('Count outside safe integer range');
  return value;
}

export function parseInboxOracle(data, which) {
  const identity = data?.owaUserConfig?.SessionSettings?.UserPrincipalName;
  if (typeof identity !== 'string' || !expected[which]?.upn.test(identity)) {
    throw new CliError('Outlook startup response is not for the expected account');
  }
  const groups = data.findFolders?.Body?.ResponseMessages?.Items;
  const folders = Array.isArray(groups) ? groups.flatMap((group) => group?.RootFolder?.Folders ?? []) : [];
  const inboxes = folders.filter((folder) => String(folder?.DistinguishedFolderId?.Id ?? folder?.DistinguishedFolderId).toLowerCase() === 'inbox');
  const [inbox] = inboxes;
  if (inboxes.length !== 1 || !Number.isSafeInteger(inbox.TotalCount) || inbox.TotalCount < 0 ||
      !Number.isSafeInteger(inbox.UnreadCount) || inbox.UnreadCount < 0 || inbox.UnreadCount > inbox.TotalCount) {
    throw new CliError('Outlook startup response did not contain one valid Inbox total');
  }
  return { total: inbox.TotalCount, unread: inbox.UnreadCount };
}

export async function inboxCount(page, which, selector) {
  await requireMailbox(page);
  if (!(await mailboxIdentity(page, which)).expectedAccount) throw new CliError('Expected Outlook Inbox not visible');
  if (selector) {
    const count = page.locator(selector);
    if (await count.count() !== 1 || !(await count.isVisible())) throw new CliError('Count selector must match one visible element');
    return { total: parseCount(await count.innerText()) };
  }
  // Observe the response of Outlook's own bootstrap in this tester tab; no
  // custom requests, headers/cookies, full responses or credentials are logged.
  const [response] = await Promise.all([
    page.waitForResponse((response) => {
      const url = new URL(response.url());
      return url.origin === origin && url.pathname === '/owa/sessiondata.ashx' && response.ok();
    }, { timeout: 8000 }),
    page.reload({ waitUntil: 'domcontentloaded', timeout: 8000 }),
  ]);
  if (!isMailboxUrl(page.url())) throw new CliError('Outlook logged out while reading Inbox total');
  return parseInboxOracle(await response.json(), which);
}

async function run(which, command, args) {
  if (!which || which === 'help' || which === '--help') return { usage };
  if (command === 'help') return { usage };
  return connect(which, async (context) => {
    if (command === 'status') {
      requireArgs(args, 0);
      return webStatus(context, which);
    }
    if (command === 'open') {
      requireArgs(args, 0);
      if (!(await webStatus(context, which)).expectedAccount) throw new CliError('Sign in to the expected account and open Inbox before creating tester tabs');
      const page = await context.newPage();
      try {
        await page.goto(home, { waitUntil: 'domcontentloaded', timeout: 8000 });
        await waitFor(async () => {
          if (!isMailboxUrl(page.url())) throw new CliError('New tab redirected away from signed-in Outlook');
          return (await mailboxIdentity(page, which)).expectedAccount;
        }, 12_000);
        await page.evaluate(() => { window.name = 'mail-agent-e2e'; });
        return { session: which, tab: await targetId(context, page) };
      } catch (error) {
        await page.close().catch(() => {});
        throw error;
      }
    }
    requireArgs(args, 1, 4);
    const [id, ...rest] = args;
    const page = await tab(context, id);
    await requireMailbox(page);
    if (command !== 'close' && !(await mailboxIdentity(page, which)).expectedAccount) {
      throw new CliError('Tester tab is not showing the expected mailbox');
    }
    switch (command) {
      case 'close':
        requireArgs(rest, 0);
        await page.close();
        return {};
      case 'snapshot': {
        requireArgs(rest, 0, 1);
        const view = await page.evaluate(snapshot, rest[0]);
        await requireMailbox(page);
        if (!view) throw new CliError('Snapshot scope is not visible');
        return { snapshot: view };
      }
      case 'text': {
        requireArgs(rest, 1);
        const text = await page.locator(rest[0]).innerText();
        await requireMailbox(page);
        return { text };
      }
      case 'click':
        requireArgs(rest, 1);
        await page.locator(rest[0]).click();
        return {};
      case 'type':
        requireArgs(rest, 2);
        await page.locator(rest[0]).and(page.locator(':not([type="password"], [autocomplete~="current-password"], [autocomplete~="one-time-code"])')).fill(rest[1]);
        return {};
      case 'key':
        requireArgs(rest, 1);
        await page.keyboard.press(rest[0]);
        return {};
      case 'wait-text':
        requireArgs(rest, 1, 3);
        await waitFor(async () => {
          await requireMailbox(page);
          const locator = page.locator(rest[2] || 'body');
          return await locator.count() === 1 && await locator.evaluate((el, text) => !!el.innerText?.includes(text), rest[0]);
        }, timeoutMs(rest[1]));
        return { matched: true };
      case 'screenshot': {
        requireArgs(rest, 1);
        if (!(await inboxVisible(page))) throw new CliError('Screenshot requires visible Outlook Inbox navigation');
        const png = await page.screenshot({ type: 'png' });
        await requireMailbox(page);
        await writePrivate(rest[0], png);
        return { path: resolve(rest[0]) };
      }
      case 'inbox-count':
        requireArgs(rest, 0, 1);
        return { count: await inboxCount(page, which, rest[0]) };
      default: throw new CliError('Unknown Outlook command; see help');
    }
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [which, command, ...args] = process.argv.slice(2);
  await cli(command, () => run(which, command, args));
}
