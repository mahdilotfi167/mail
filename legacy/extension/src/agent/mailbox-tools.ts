import { tool, type ToolApprovalConfiguration } from 'ai';
import { z } from 'zod';
import { connect, invoke, prepare, type Permit } from '@/owa/bridge';
import type { ExchangeServer } from '@/owa/server-config';
import { untrusted } from '@/owa/normalize';
import { isWrite, MailboxError, schemas, type Binding, type Input, type MailboxOptions, type Operation } from '@/owa/protocol';

export const descriptions: Record<Operation, string> = {
  list_folders: 'List mailbox folders with parent IDs and item counts. Pass nextOffset to continue.',
  list_messages: 'List one page of messages in a folder (default Inbox), using the returned nextOffset. Use these IDs to read or update individual items. The server controls sort order; missing metadata is not evidence that a field is empty.',
  search_mail: 'Search the primary mailbox using an OWA search query. Returns up to 20 conversation hits with item IDs and a more-results indicator; continuation is not implemented.',
  read_message: 'Read one message by exact item ID, including body and available attachment metadata. The body may be truncated.',
  read_conversation: 'Read only the latest item in a conversation by conversation ID. Use message IDs from a search result to read other items separately.',
  get_current_context: 'Get the view of the Outlook tab and an item ID only if present in its URL. A null item ID means the open message cannot be determined.',
  list_calendars: 'Resolve the default calendar ID. Other appointment folders may appear in list_folders.',
  list_calendar: 'List events in the selected or default calendar. Use local ISO date-times without an offset or Z in the configured time zone (UTC, Tehran, London, or New York); end is exclusive and no more than 93 days later.',
  find_people: 'Search the default contacts folder or an explicit contacts folder by name or address. This is not a GAL-wide search.',
  read_attachment_text: 'Read a small UTF-8 text/plain file attachment by attachment ID. Does not support PDF or other binary formats.',
  get_auto_reply: 'Read mailbox automatic reply settings.',
  create_draft: 'Save a plain-text draft, never send. For a new draft specify the subject. Reply, reply-all and forward require a reference with its exact ID and change key.',
  send_message: 'Send an existing draft by ID and change key. Draft content and recipients are read back for review. Requires separate approval even if saving the draft was approved.',
  move_messages: 'Move up to 25 messages to an explicit destination folder ID. Supply each exact ID and change key.',
  archive: 'Move up to 25 messages to an existing, explicitly identified Archive folder. Do not guess its ID. This is not an online archive mailbox operation.',
  delete_messages: 'Move up to 25 messages to Deleted Items, never permanently delete. Requires IDs and change keys.',
  mark_read: 'Mark up to 25 messages read or unread. Requires IDs and change keys.',
  set_flag: 'Set the follow-up flag status on up to 25 messages. Requires IDs and change keys.',
  set_categories: 'Replace the full categories list on up to 25 messages. An empty list clears categories. Requires IDs and change keys.',
  create_event: 'Create a calendar event with ISO date-times including an offset or Z. If attendees are provided, this sends invitations on approval.',
  respond_to_meeting: 'Send an accept, tentative accept, or decline response to a meeting, using its item ID and change key.',
  set_auto_reply: 'Replace automatic reply configuration. For Scheduled provide start and end with offsets or Z. External replies default to None; provide the relevant reply text when enabling.',
};

export const toolLabels: Record<Operation, string> = {
  list_folders: 'List mailbox folders', list_messages: 'List messages', search_mail: 'Search mailbox', read_message: 'Read message',
  read_conversation: 'Read conversation', get_current_context: 'Get current Outlook view', list_calendars: 'List calendars',
  list_calendar: 'List calendar events', find_people: 'Find people', read_attachment_text: 'Read attachment', get_auto_reply: 'Read automatic replies',
  create_draft: 'Create draft', send_message: 'Send message', move_messages: 'Move messages', archive: 'Archive messages', delete_messages: 'Move to Deleted Items',
  mark_read: 'Change read status', set_flag: 'Set flag', set_categories: 'Set categories', create_event: 'Create calendar event',
  respond_to_meeting: 'Respond to meeting', set_auto_reply: 'Set automatic replies',
};
export const isOperation = (name: string): name is Operation => Object.hasOwn(schemas, name);
export type Grants = Record<string, Permit>;

export function mailboxTools(options: MailboxOptions, authorized: Grants = {}, pinned?: Binding, server?: ExchangeServer) {
  let connection: Promise<Binding> | undefined;
  let bound = pinned;
  const binding = () => bound ? Promise.resolve(bound) : connection ??= connect(server).then(value => (bound = value.binding), error => {
    connection = undefined;
    throw error;
  });
  const pending: Grants = Object.create(null);
  const failure = (error: unknown) => ({ ok: false as const, error: (error instanceof MailboxError ? error.code : 'response') });
  let writeQueue = Promise.resolve();
  const entries = <K extends Operation>(name: K) => tool({
    description: descriptions[name], inputSchema: schemas[name] as unknown as z.ZodType<Input<K>>,
    async execute(input, { toolCallId, abortSignal }) {
      try {
        abortSignal?.throwIfAborted();
        if (isWrite(name)) {
          const permit = Object.hasOwn(authorized, toolCallId) ? authorized[toolCallId] : undefined;
          if (!permit || permit.expiresAt <= Date.now()) throw new MailboxError('approval');
          delete authorized[toolCallId];
          const task = writeQueue.then(() => {
            abortSignal?.throwIfAborted();
            return invoke(permit.binding, name, input, options, permit.ticket);
          });
          writeQueue = task.then(() => undefined, () => undefined);
          const data = await task;
          return { ok: true as const, data: untrusted(data) };
        }
        const target = await binding();
        abortSignal?.throwIfAborted();
        return { ok: true as const, data: untrusted(await invoke(target, name, input, options)) };
      } catch (error) { return failure(error); }
    },
  });
  const tools = {
    list_folders: entries('list_folders'), list_messages: entries('list_messages'), search_mail: entries('search_mail'),
    read_message: entries('read_message'), read_conversation: entries('read_conversation'), get_current_context: entries('get_current_context'),
    list_calendars: entries('list_calendars'), list_calendar: entries('list_calendar'), find_people: entries('find_people'),
    read_attachment_text: entries('read_attachment_text'), get_auto_reply: entries('get_auto_reply'), create_draft: entries('create_draft'),
    send_message: entries('send_message'), move_messages: entries('move_messages'), archive: entries('archive'), delete_messages: entries('delete_messages'),
    mark_read: entries('mark_read'), set_flag: entries('set_flag'), set_categories: entries('set_categories'), create_event: entries('create_event'),
    respond_to_meeting: entries('respond_to_meeting'), set_auto_reply: entries('set_auto_reply'),
  };
  const toolApproval: ToolApprovalConfiguration<typeof tools, never> = async ({ toolCall }) => {
    const { toolName, toolCallId, input } = toolCall;
    if (!isWrite(toolName)) return 'not-applicable';
    if (Object.hasOwn(authorized, toolCallId)) return 'user-approval'; // The approved call is revalidated by the SDK; don't mint a new ticket.
    try {
      pending[toolCallId] = await prepare(await binding(), toolName, input, options);
      return 'user-approval';
    } catch (error) {
      // SDK records the reason when an approval cannot be prepared; no write is dispatched.
      return { type: 'denied', reason: error instanceof MailboxError ? error.message : new MailboxError('response').message };
    }
  };
  return { tools, toolApproval, pending, boundMailboxId: () => bound?.mailboxId };
}
