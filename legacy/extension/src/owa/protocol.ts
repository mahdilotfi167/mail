import { z } from 'zod';

export const OWA_MESSAGE = 'owaagent:mailbox';
export const writeNames = [
  'create_draft', 'send_message', 'move_messages', 'archive', 'delete_messages',
  'mark_read', 'set_flag', 'set_categories', 'create_event', 'respond_to_meeting', 'set_auto_reply',
] as const;
export type WriteName = typeof writeNames[number];
export const isWrite = (name: string): name is WriteName => (writeNames as readonly string[]).includes(name);

const id = z.string().regex(/^[A-Za-z0-9+/_=-]{1,512}$/);
const item = z.object({ id, changeKey: id });
const items = z.array(item).min(1).max(25).refine(values => new Set(values.map(value => value.id)).size === values.length, 'Item IDs must be unique.');
const text = z.string().max(12_000);
const label = z.string().max(255);
const address = z.email().max(254);
const recipients = z.array(address).max(20).optional();
const offset = z.number().int().min(0).max(20_000).optional();
const query = z.string().trim().min(1).max(350);
const local = z.iso.datetime({ local: true }).refine(value => !value.endsWith('Z'), 'Use a local timestamp without a UTC suffix.');
const instant = z.iso.datetime({ offset: true });
const draftFields = { subject: label.optional(), body: text, to: recipients, cc: recipients, bcc: recipients };

export const schemas = {
  list_folders: z.object({ offset }),
  list_messages: z.object({ folderId: id.optional(), offset, limit: z.number().int().min(1).max(20).optional() }),
  search_mail: z.object({ query }),
  read_message: z.object({ id }),
  read_conversation: z.object({ id }),
  get_current_context: z.object({}),
  list_calendars: z.object({}),
  list_calendar: z.object({ calendarId: id.optional(), start: local, end: local }),
  find_people: z.object({ query, contactsFolderId: id.optional() }),
  read_attachment_text: z.object({ id }),
  get_auto_reply: z.object({}),
  create_draft: z.discriminatedUnion('mode', [
    z.object({ mode: z.literal('new'), ...draftFields, subject: label }),
    z.object({ mode: z.literal('reply'), ...draftFields, reference: item }),
    z.object({ mode: z.literal('reply_all'), ...draftFields, reference: item }),
    z.object({ mode: z.literal('forward'), ...draftFields, reference: item, to: z.array(address).min(1).max(20) }),
  ]),
  send_message: z.object({ draft: item }),
  move_messages: z.object({ items, destinationId: id }),
  archive: z.object({ items, archiveFolderId: id }),
  delete_messages: z.object({ items }),
  mark_read: z.object({ items, isRead: z.boolean() }),
  set_flag: z.object({ items, status: z.enum(['NotFlagged', 'Flagged', 'Complete']) }),
  set_categories: z.object({ items, categories: z.array(label.min(1)).max(20) }),
  create_event: z.object({ calendarId: id.optional(), subject: label.min(1), start: instant, end: instant,
    body: text.optional(), location: label.optional(), attendees: recipients }),
  respond_to_meeting: z.object({ meeting: item, response: z.enum(['accept', 'tentative', 'decline']), body: text.optional() }),
  set_auto_reply: z.object({ state: z.enum(['Disabled', 'Enabled', 'Scheduled']), internalReply: text.optional(), externalReply: text.optional(),
    externalAudience: z.enum(['None', 'Known', 'All']).optional(), start: instant.optional(), end: instant.optional() }),
};

export type Operation = keyof typeof schemas;
export type Input<K extends Operation> = z.infer<(typeof schemas)[K]>;
export const optionsSchema = z.object({ timeZone: z.string().min(1).max(80) });
export type MailboxOptions = z.infer<typeof optionsSchema>;
export const bindingSchema = z.object({ tabId: z.number().int().nonnegative(), documentId: z.string().min(1), session: z.uuid(), origin: z.string(), revision: z.uuid(), mailboxId: z.string().min(1) });
export type Binding = z.infer<typeof bindingSchema>;

export const failures = {
  configure: 'Set an Exchange server URL in Options to use the assistant.',
  access: 'Allow Chrome site access for the Exchange server in Options.',
  noTab: 'Open a tab for the configured Outlook server.',
  noBridge: 'Could not connect to the Outlook tab. Reload it and try again.',
  signIn: 'Sign in to Outlook Web App and try again.',
  canary: 'Outlook rejected the session. Reload the tab or sign in again.',
  network: 'Could not reach Outlook Web App.',
  exchange: 'Exchange rejected the mailbox request.',
  response: 'Outlook returned an unexpected response.',
  limit: 'The mailbox request or response exceeded its limit.',
  busy: 'Outlook is busy. Try again shortly.',
  input: 'The mailbox tool received invalid arguments.',
  stale: 'The mailbox session or item changed. Ask for a fresh approval.',
  approval: 'This action needs a new, explicit approval.',
  uncertain: 'Outlook did not confirm the write. Check the mailbox before trying again.',
  attachment: 'Only small plain-text attachments are supported by this tool.',
  timeZone: 'Choose UTC, Tehran, London, or New York in Agent settings to use calendar views.',
} as const;
export type Failure = keyof typeof failures;
export class MailboxError extends Error {
  constructor(readonly code: Failure) { super(failures[code]); }
}
export type Reply<T> = { ok: true; value: T } | { ok: false; code: Failure };
