import { mkdtemp, mkdir, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { createClient, envelope, parseResponse } from '../src/owa/client';
import { operate } from '../src/owa/operations';
import { writeNames } from '../src/owa/protocol';
// Test-only Playwright support ships as native Node ESM, not in the extension.
// @ts-expect-error No declaration file for the standalone mock.
import { buildSeed, importDump, stable, type } from '../scripts/owa-mock/import.mjs';
// @ts-expect-error No declaration file for the standalone mock.
import { createMailbox, wireActions } from '../scripts/owa-mock/mailbox.mjs';
// @ts-expect-error No declaration file for the standalone mock.
import { decodeWire } from '../scripts/owa-mock/routes.mjs';
// @ts-expect-error No declaration file for the standalone mock.
import { serveMailbox } from '../scripts/owa-mock/server.mjs';

const options = { timeZone: 'Asia/Tehran' };
const sender = { name: 'S. Example', email: 'sender@example.invalid' };
const message = { schema: 'outlook-ai.message/1', id: 'm1', folder: 'Inbox', conversation_id: 'thread', subject: 'بهای كالا ۱۴۰۵',
  sender, is_read: false, datetime_received: '2026-03-08T10:00:00Z', body: { type: 'Text', text: 'Original invoice text' } };
const nextMessage = { ...message, id: 'm2', folder: 'Inbox/Projects', subject: 'Re: invoice', datetime_received: '2026-03-09T10:00:00Z', is_read: true };
const event = { schema: 'outlook-ai.calendar-event/1', id: 'e1', folder: 'Calendar', subject: 'Mock meeting', organizer: sender,
  start: '2026-03-09T21:00:00Z', end: '2026-03-09T22:00:00Z', is_meeting: true };
const id = stable('message', message.id), conversationId = stable('conversation', 'thread');

function fixture() {
  const seed = buildSeed([{ ...message, attachments: [{ name: 'note.txt', content_type: 'text/plain', exported: true, path: 'note.txt' },
    { name: 'binary.pdf', content_type: 'application/pdf', exported: true, path: 'binary.pdf' }] }, nextMessage, event], {
    owner: { EmailAddress: 'owner@example.invalid' }, attachmentReader: async (name: string) => {
      expect(name).toBe('note.txt');
      return Buffer.from('Offline attachment text');
    },
  });
  const mailbox = createMailbox(seed);
  const seen = new Set<string>();
  const call = createClient('http://127.0.0.1:8787', () => 'synthetic-cookie', async (url, init) => {
    const action = new URL(String(url)).searchParams.get('action')!;
    const headers = Object.fromEntries(new Headers(init?.headers).entries());
    const payload = decodeWire(action, init?.method, headers, init?.body);
    expect(payload, action).toBeDefined();
    seen.add(action);
    return Response.json(await mailbox.dispatch(action, payload));
  });
  return { mailbox, seed, call, seen };
}

describe('offline OWA mailbox', () => {
  it('serves real HTTP on loopback, refuses cross-origin access, and starts clean after restart', async () => {
    const seed = buildSeed([message]);
    const start = () => serveMailbox(createMailbox(seed), 0);
    const server = await start();
    const url = `${server.origin}/owa/service.svc?action=CreateItem`;
    let cookie: string, canary: string;
    try {
      const page = await fetch(`${server.origin}/owa/`);
      expect(page.status).toBe(200);
      cookie = page.headers.get('set-cookie')!.split(';')[0]!;
      canary = cookie.slice(cookie.indexOf('=') + 1);
      const body = JSON.stringify(envelope('CreateItem', { MessageDisposition: 'SaveOnly', Items: [type('Message', { Subject: 'test only' })] }, 'UTC'));
      const headers = { origin: server.origin, action: 'CreateItem', 'content-type': 'application/json', 'x-owa-canary': canary, cookie };
      expect((await fetch(url, { method: 'POST', headers: { ...headers, origin: 'https://other.example.test' }, body })).status).toBe(403);
      expect((await fetch(url, { method: 'POST', headers: { ...headers, cookie: '' }, body })).status).toBe(449);
      expect(parseResponse(await (await fetch(url, { method: 'POST', headers, body })).json()).entries).toHaveLength(1);
      expect(await (await fetch(`${server.origin}/owa/`)).text()).toContain('Simulated writes (1)');
    } finally { await server.close(); }
    const restarted = await start();
    try {
      expect(await (await fetch(`${restarted.origin}/owa/`)).text()).toContain('Simulated writes (0)');
      expect((await fetch(`${restarted.origin}/owa/service.svc?action=CreateItem`, { method: 'POST', headers: { cookie, 'x-owa-canary': canary } })).status).toBe(449);
      expect(seed.items.size).toBe(1);
    } finally { await restarted.close(); }
  });
  it('uses the production client for all read operations and normalizes search results', async () => {
    const { call, mailbox, seed } = fixture();
    const folderResults = await operate('list_folders', {}, call, options);
    expect(folderResults).toMatchObject({ folders: expect.arrayContaining([expect.objectContaining({ name: 'Projects', parentId: mailbox.defaultFolder() })]) });
    expect(await operate('list_messages', { limit: 1 }, call, options)).toMatchObject({ messages: [{ id, isRead: false }], nextOffset: null });
    expect(await operate('read_message', { id }, call, options)).toMatchObject({ id, body: { text: 'Original invoice text' } });
    expect(await operate('read_conversation', { id: conversationId }, call, options)).toMatchObject({ latestOnly: true, messages: [{ id: stable('message', nextMessage.id) }] });
    expect(await operate('search_mail', { query: '(subject:"بهای کالا 1405" OR from:missing) is:unread received:2026-03-01..2026-03-31' }, call, options))
      .toMatchObject({ total: 1, conversations: [{ id: conversationId, items: [{ id }], count: 2, unread: 1 }], more: false });
    expect(await operate('search_mail', { query: 'subject:missing' }, call, options)).toMatchObject({ total: 0, conversations: [] });
    expect(await operate('find_people', { query: 'sender' }, call, options)).toMatchObject({ people: [{ email: { address: 'sender@example.invalid' } }] });
    expect(await operate('list_calendars', {}, call, options)).toMatchObject({ calendars: [{ id: seed.distinguished.get('calendar') }] });
    expect(await operate('list_calendar', { start: '2026-03-10T00:00:00', end: '2026-03-11T00:00:00' }, call, options))
      .toMatchObject({ events: [{ id: stable('event', event.id), start: new Date(event.start).toISOString(), end: new Date(event.end).toISOString() }] });
    const [text, binary] = [...seed.attachments.keys()];
    expect(await operate('read_attachment_text', { id: text }, call, options)).toEqual({ text: 'Offline attachment text', truncated: false });
    await expect(operate('read_attachment_text', { id: binary }, call, options)).rejects.toMatchObject({ code: 'attachment' });
    expect(await call('GetMailboxAutoReplyConfiguration', {})).toMatchObject({ entries: [{ OofSettings: { OofState: 'Disabled' } }] });
  });

  it('simulates every write, changes revisions, and resets without modifying the seed', async () => {
    const { call, mailbox, seed } = fixture();
    const reference = () => ({ id, changeKey: mailbox.getItem(id).ItemId.ChangeKey });
    const update = (operation: 'mark_read' | 'set_flag' | 'set_categories', args: object) => operate(operation, { items: [reference()], ...args }, call, options);
    const create = (mode: string, extra = {}) => operate('create_draft', { mode, subject: 'Draft', body: 'Mock body', ...extra }, call, options) as Promise<{ item: { id: string; changeKey: string } }>;
    const stale = reference();
    await update('mark_read', { isRead: true });
    await expect(operate('mark_read', { items: [stale], isRead: false }, call, options)).rejects.toMatchObject({ code: 'stale' });
    await update('set_flag', { status: 'Flagged' });
    await update('set_categories', { categories: ['Synthetic'] });
    expect(mailbox.getItem(id)).toMatchObject({ IsRead: true, Flag: { FlagStatus: 'Flagged' }, Categories: ['Synthetic'] });
    const projects = mailbox.folders().find((folder: { name: string }) => folder.name === 'Projects')!.id;
    await operate('move_messages', { items: [reference()], destinationId: projects }, call, options);
    await operate('archive', { items: [reference()], archiveFolderId: seed.distinguished.get('archive') }, call, options);
    await operate('delete_messages', { items: [reference()] }, call, options);
    expect(mailbox.getItem(id).ParentFolderId.Id).toBe(seed.distinguished.get('deleteditems'));
    for (const mode of ['reply', 'reply_all', 'forward']) {
      const { item } = await create(mode, { reference: reference(), ...(mode === 'forward' && { to: ['other@example.invalid'] }) });
      const draft = mailbox.getItem(item.id);
      expect(draft).toMatchObject({ IsDraft: true, ConversationId: { Id: conversationId },
        ToRecipients: [{ EmailAddress: mode === 'forward' ? 'other@example.invalid' : sender.email }] });
    }
    const { item } = await create('new', { to: [sender.email] });
    await call('SendItem', { ItemIds: [{ Id: item.id, ChangeKey: item.changeKey }], SaveItemToFolder: true, SavedItemFolderId: type('DistinguishedFolderId', { Id: 'sentitems' }) });
    expect(mailbox.getItem(item.id)).toMatchObject({ IsDraft: false, ParentFolderId: { Id: seed.distinguished.get('sentitems') } });
    const created = await operate('create_event', { subject: 'Meeting', start: event.start, end: event.end, attendees: [sender.email] }, call, options) as { item: { id: string; changeKey: string } };
    for (const response of ['tentative', 'accept', 'decline']) {
      const { Id, ChangeKey } = mailbox.getItem(created.item.id).ItemId;
      await operate('respond_to_meeting', { meeting: { id: Id, changeKey: ChangeKey }, response }, call, options);
    }
    expect(mailbox.getItem(created.item.id).ResponseType).toBe('Decline');
    await operate('set_auto_reply', { state: 'Scheduled', start: event.start, end: event.end, internalReply: 'Away' }, call, options);
    expect(await call('GetMailboxAutoReplyConfiguration', {})).toMatchObject({ entries: [{ OofSettings: { OofState: 'Scheduled', InternalReply: { Message: 'Away' } } }] });
    expect(new Set(mailbox.outbox().map((entry: { action: string }) => entry.action))).toEqual(new Set(writeNames));
    expect(seed.items.get(id)).toMatchObject({ IsRead: false, Categories: [], ParentFolderId: { Id: mailbox.defaultFolder() } });
    mailbox.reset();
    expect(mailbox.getItem(item.id)).toBeUndefined();
    expect(mailbox.getItem(id)).toEqual(seed.items.get(id));
    expect(mailbox.outbox()).toEqual([]);
  });

  it('rejects unknown actions, incorrect transports, missing search sessions and stale item revisions', async () => {
    const { mailbox, call } = fixture();
    for (const [action, config] of Object.entries(wireActions) as [Parameters<typeof envelope>[0], string[]][]) {
      const fields = envelope(action, {}, 'UTC'), json = JSON.stringify(fields), headers = { action, 'content-type': 'application/json' };
      expect(decodeWire(action, 'POST', config[1] === 'header' ? { ...headers, 'x-owa-urlpostdata': encodeURIComponent(json) } : headers,
        config[1] === 'body' ? json : null)).toEqual(fields);
      expect(decodeWire(action, 'GET', headers, json)).toBeUndefined();
    }
    expect(decodeWire('HardDelete', 'POST', {}, '{}')).toBeUndefined();
    await expect(call('ExecuteSearch', { SearchSessionId: 'missing', Query: 'invoice' })).rejects.toMatchObject({ code: 'exchange' });
    const prior = mailbox.getItem(id).ItemId;
    mailbox.touch(id);
    const response = await mailbox.dispatch('MoveItem', { Body: { ItemIds: [prior], ToFolderId: type('DistinguishedFolderId', { Id: 'deleteditems' }) } });
    expect(response.Body.ResponseMessages.Items[0].ResponseCode).toBe('ErrorInvalidChangeKey');
    expect(() => parseResponse(response)).toThrow(/rejected/);
    expect(mailbox.getItem(id).ParentFolderId.Id).toBe(mailbox.defaultFolder());
  });

  it('imports only export indexes and safely resolves attachment paths under the dump', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'mailbox-mock-unit-'));
    const root = join(dir, 'dump');
    try {
      const mail = join(root, 'mail', 'Inbox');
      await mkdir(mail, { recursive: true });
      await writeFile(join(mail, 'messages.jsonl'), `${JSON.stringify(message)}\n\n${JSON.stringify(message)}\n`);
      await writeFile(join(mail, 'individual.json'), JSON.stringify(nextMessage));
      await writeFile(join(root, 'within.txt'), 'small');
      await writeFile(join(dir, 'outside.txt'), 'outside');
      await symlink(join(dir, 'outside.txt'), join(root, 'escaped.txt'));
      const seed = await importDump(root);
      expect(seed.items.size).toBe(1);
      expect(String(await seed.attachmentReader('within.txt'))).toBe('small');
      await expect(seed.attachmentReader('escaped.txt')).rejects.toThrow();
      await expect(seed.attachmentReader('../outside.txt')).rejects.toThrow();
    } finally { await rm(dir, { recursive: true, force: true }); }
  });
});
