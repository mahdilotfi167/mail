import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { open, opendir, realpath, readFile } from 'node:fs/promises';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { createInterface } from 'node:readline';

const MAX_FILE = 64 * 1024;
export const MAX_BODY = 128 * 1024;
export const type = (name, fields = {}) => ({ ...fields, __type: `${name}:#Exchange` });
export const stable = (kind, key) => `${kind}-${createHash('sha256').update(key).digest('hex').slice(0, 32)}`;
export const list = value => Array.isArray(value) ? value : [];
export const asText = value => typeof value === 'string' ? value : '';

const inside = (root, path) => {
  const rel = relative(root, path);
  return rel && !isAbsolute(rel) && rel !== '..' && !rel.startsWith(`..${sep}`);
};

async function* indexes(dir) {
  for await (const entry of await opendir(dir)) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* indexes(path);
    if (entry.isFile() && ['messages.jsonl', 'events.jsonl'].includes(entry.name)) yield path;
  }
}

async function* rows(path) {
  const stream = createReadStream(path, { encoding: 'utf8' });
  const lines = createInterface({ input: stream, crlfDelay: Infinity });
  try {
    for await (const line of lines) if (line.trim()) {
      try { yield JSON.parse(line); }
      catch { throw new Error('Invalid JSONL in mailbox export.'); }
    }
  } finally { lines.close(); stream.destroy(); }
}

export const standardFolders = {
  msgfolderroot: '', inbox: 'Inbox', drafts: 'Drafts', sentitems: 'Sent Items', deleteditems: 'Deleted Items',
  archive: 'Archive', junkemail: 'Junk Email', outbox: 'Outbox', calendar: 'Calendar', contacts: 'Contacts',
};
const classFor = name => name === 'calendar' ? 'IPF.Appointment' : name === 'contacts' ? 'IPF.Contact' : 'IPF.Note';
const body = value => {
  const text = asText(value?.text);
  const html = asText(value?.html) || (value?.type === 'HTML' ? asText(value?.raw) : '');
  return type('BodyContentType', { BodyType: html ? 'HTML' : 'Text', Value: (html || text || asText(value?.raw)).slice(0, MAX_BODY) });
};
export const address = value => asText(value?.EmailAddress).toLowerCase();
export function mailbox(value) {
  if (!value) return undefined;
  const email = asText(typeof value === 'string' ? value : value.email).slice(0, 254);
  const name = asText(value.name).slice(0, 255);
  return email || name ? { Name: name, EmailAddress: email, RoutingType: asText(value.routing_type) || 'SMTP', MailboxType: asText(value.mailbox_type) || 'Mailbox' } : undefined;
}
const recipients = values => list(values).map(mailbox).filter(Boolean).slice(0, 100);
const wrapped = value => value ? { Mailbox: value } : undefined;
const date = value => Number.isFinite(Date.parse(value)) ? new Date(value).toISOString() : undefined;
const meetingType = record => {
  const headers = list(record.headers);
  const content = headers.filter(header => ['content-type', 'content-class'].includes(asText(header?.name).toLowerCase())).map(header => asText(header.value)).join(' ');
  if (/method\s*=\s*"?cancel\b|calendarmessage.*cancel/i.test(content)) return 'MeetingCancellation';
  if (/method\s*=\s*"?reply\b|calendarmessage.*resp/i.test(content)) return 'MeetingResponse';
  return /method\s*=\s*"?request\b|calendarmessage/i.test(content) ? 'MeetingRequestMessageType' : 'Message';
};

export function buildSeed(records, { folderPaths = [], owner, attachmentReader = async () => { throw new Error('Attachment not available'); } } = {}) {
  const folders = new Map(), items = new Map(), attachments = new Map(), people = new Map();
  const distinguished = new Map(), folderKeys = new Map();
  const addFolder = (path, folderClass, known) => {
    path = path.split('/').filter(Boolean).join('/');
    const key = `${folderClass}:${path.toLowerCase()}`;
    if (folderKeys.has(key)) return folderKeys.get(key);
    const id = stable('folder', key);
    const parent = path.includes('/') ? addFolder(path.slice(0, path.lastIndexOf('/')), folderClass) : path ? distinguished.get('msgfolderroot') : undefined;
    folders.set(id, { id, parent, path, name: path.split('/').at(-1) || 'Mailbox', folderClass });
    folderKeys.set(key, id);
    if (known) distinguished.set(known, id);
    return id;
  };
  for (const [name, path] of Object.entries(standardFolders)) addFolder(path, classFor(name), name);
  const canonicalPath = path => path.replace(/^Sent(?=\/|$)/i, 'Sent Items').replace(/^Junk(?=\/|$)/i, 'Junk Email');
  for (const { path, kind } of folderPaths) if (typeof path === 'string' && path) addFolder(canonicalPath(path), classFor(kind));
  const indexPerson = value => {
    const key = address(value);
    if (key && key !== address(owner) && (!people.has(key) || !people.get(key).Name)) people.set(key, value);
  };
  for (const row of records) {
    const calendar = row?.schema === 'outlook-ai.calendar-event/1';
    if ((!calendar && row?.schema !== 'outlook-ai.message/1') || !asText(row.id)) continue;
    const id = stable(calendar ? 'event' : 'message', row.id);
    if (items.has(id)) continue;
    const folder = addFolder(canonicalPath(asText(row.folder) || (calendar ? 'Calendar' : 'Inbox')), classFor(calendar ? 'calendar' : 'mail'));
    const metadata = list(row.attachments).slice(0, 100).map((entry, index) => {
      const attachmentId = stable('attachment', `${id}:${index}`);
      const attachment = type('FileAttachment', { AttachmentId: { Id: attachmentId }, Name: asText(entry?.name).slice(0, 255),
        ContentType: asText(entry?.content_type) || 'application/octet-stream', Size: Number.isSafeInteger(entry?.size) ? entry.size : undefined,
        IsInline: entry?.is_inline === true });
      attachments.set(attachmentId, { attachment, path: entry?.exported === true ? asText(entry.path) : '' });
      return attachment;
    });
    const common = { Subject: asText(row.subject).slice(0, 255), Body: body(row.body),
      Preview: asText(row.body?.text).replace(/\s+/gu, ' ').trim().slice(0, 500), HasAttachments: metadata.length > 0, Attachments: metadata,
      Categories: list(row.categories).filter(value => typeof value === 'string').slice(0, 30), ParentFolderId: { Id: folder },
      ConversationId: { Id: stable('conversation', asText(row.conversation_id) || row.id) } };
    let item;
    if (calendar) {
      const organizer = mailbox(row.organizer);
      const attendees = values => recipients(values).map(Mailbox => type('Attendee', { Mailbox }));
      item = type('CalendarItem', { ...common, Start: date(row.start), End: date(row.end), IsAllDayEvent: row.is_all_day === true,
        IsCancelled: row.is_cancelled === true, IsMeeting: row.is_meeting === true, IsRecurring: row.is_recurring === true,
        CalendarItemType: asText(row.type) || 'Single', ResponseType: asText(row.my_response_type), Location: asText(row.location), Organizer: wrapped(organizer),
        RequiredAttendees: attendees(row.required_attendees), OptionalAttendees: attendees(row.optional_attendees) });
      indexPerson(organizer);
      for (const attendee of [...item.RequiredAttendees, ...item.OptionalAttendees]) indexPerson(attendee.Mailbox);
    } else {
      const sender = mailbox(row.sender), from = mailbox(row.author) ?? sender;
      item = type(meetingType(row), { ...common, Sender: wrapped(sender), From: wrapped(from), ToRecipients: recipients(row.to),
        CcRecipients: recipients(row.cc), BccRecipients: recipients(row.bcc), ReplyTo: recipients(row.reply_to),
        DateTimeReceived: date(row.datetime_received), DateTimeSent: date(row.datetime_sent), ConversationTopic: asText(row.conversation_topic),
        IsRead: row.is_read === true, IsDraft: row.is_draft === true, Flag: type('Flag', { FlagStatus: 'NotFlagged' }),
        UniqueBody: row.body?.unique ? body(row.body.unique) : undefined });
      for (const person of [sender, from, ...item.ToRecipients, ...item.CcRecipients, ...item.ReplyTo]) indexPerson(person);
    }
    items.set(id, { ...item, ItemId: { Id: id, ChangeKey: 'mock-key-1' } });
  }
  return { folders, items, attachments, people, distinguished, owner, attachmentReader };
}

export async function importDump(directory) {
  const root = await realpath(directory).catch(() => { throw new Error('Mailbox export directory not found. Use --dump PATH.'); });
  const paths = [];
  for (const dir of ['mail', 'calendar']) {
    const path = await realpath(join(root, dir)).catch(() => null);
    if (path && inside(root, path)) for await (const file of indexes(path)) paths.push(file);
  }
  if (!paths.length) throw new Error('No messages.jsonl or events.jsonl found under the export mail/ or calendar/ folders.');
  const records = [];
  for (const path of paths.sort()) for await (const row of rows(path)) records.push(row);
  const manifestPath = await realpath(join(root, 'manifest.json')).catch(() => null);
  let manifest;
  if (manifestPath && inside(root, manifestPath)) {
    try { manifest = JSON.parse(await readFile(manifestPath, 'utf8')); }
    catch { throw new Error('Invalid manifest.json in mailbox export.'); }
  }
  return buildSeed(records, {
    folderPaths: [...list(manifest?.mail_folders), ...list(manifest?.calendar_folders)], owner: mailbox(manifest?.source?.mailbox),
    async attachmentReader(path) {
      if (!path || isAbsolute(path) || path.split(/[\\/]/).includes('..')) throw new Error('Invalid attachment path');
      const canonical = await realpath(resolve(root, path));
      if (!inside(root, canonical)) throw new Error('Invalid attachment path');
      const handle = await open(canonical, 'r');
      try {
        const info = await handle.stat();
        if (!info.isFile() || info.size === 0 || info.size > MAX_FILE) throw new Error('Invalid attachment size');
        const buffer = Buffer.alloc(MAX_FILE + 1);
        const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0);
        if (bytesRead !== info.size) throw new Error('Attachment size changed');
        return buffer.subarray(0, bytesRead);
      } finally { await handle.close(); }
    },
  });
}
