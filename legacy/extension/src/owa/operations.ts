import { array, bool, distinguished, folderId, itemId, num, obj, paging, property, records, str, target, typed, windowsZone, type Json, type OwaCall } from './client';
import { bodyText, conversation, detail, event, folder, mail, person, ref, requireRef, safeText } from './normalize';
import { MailboxError, schemas, type Input, type MailboxOptions, type Operation } from './protocol';
import { randomOwaId } from './random-id';

const first = (result: Awaited<ReturnType<OwaCall>>) => result.entries[0] ?? {};
const idOnly = typed('ItemResponseShape', { BaseShape: 'IdOnly' });
const selector = (id: string | undefined, fallback: string) => id ? folderId(id) : distinguished(fallback);
const html = (value: string) => value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\r\n?|\n/g, '<br>');
const content = (value: string) => typed('BodyContentType', { BodyType: 'HTML', Value: html(value) });
const recipient = (EmailAddress: string) => ({ Name: EmailAddress, EmailAddress, RoutingType: 'SMTP', MailboxType: 'Mailbox', RelevanceScore: 1 });
const recipients = (values: string[] | undefined) => values?.map(recipient);

function next(root: Json, offset: number) {
  if (root.IncludesLastItemInRange === true) return null;
  const index = num(root.IndexedPagingOffset);
  if (root.IncludesLastItemInRange !== false || index === undefined || !Number.isSafeInteger(index) || index <= offset) throw new MailboxError('response');
  return index;
}

export async function health(call: OwaCall) {
  const result = await call('GetFolder', { FolderShape: typed('FolderResponseShape', { BaseShape: 'IdOnly' }),
    FolderIds: [distinguished('inbox')], ShapeName: null });
  const { id: mailboxId } = requireRef(array(first(result).Folders)[0]?.FolderId);
  return { mailboxId, version: result.version, mock: result.mock === true };
}

function context() {
  const hash = location.hash;
  const route = /^#path=\/(mail|calendar|people)(?:\/|\?|&|$)/i.exec(hash)?.[1]?.toLowerCase();
  const candidates = [new URL(location.href).searchParams.get('ItemID'),
    new URLSearchParams(hash.slice(1).replace('?', '&')).get('ItemID')];
  const id = candidates.find(value => value && /^[A-Za-z0-9+/_=-]{1,512}$/.test(value));
  // Don't guess from DOM text/IDs (can be supplied by a message). The selected item is not always in the URL.
  return { view: route ?? 'owa', itemId: id ?? null };
}

async function getItem(call: OwaCall, id: string, fields: string[]) {
  const response = await call('GetItem', { ItemShape: { ...idOnly, BodyType: 'HTML', FilterHtmlContent: true,
    AdditionalProperties: fields.map(property) }, ItemIds: [itemId({ id })], InternetMessageId: null });
  const value = array(first(response).Items)[0];
  if (!value || requireRef(value.ItemId).id !== id) throw new MailboxError('response');
  return value;
}

async function checkItem(call: OwaCall, item: Input<'send_message'>['draft'], fields: string[] = []) {
  const value = await getItem(call, item.id, fields);
  if (requireRef(value.ItemId).changeKey !== item.changeKey) throw new MailboxError('stale');
  return value;
}

async function checkMessage(call: OwaCall, item: Input<'send_message'>['draft']) {
  const value = await checkItem(call, item);
  if (!['Message:#Exchange', 'MeetingRequestMessageType:#Exchange', 'MeetingRequest:#Exchange',
    'MeetingCancellation:#Exchange', 'MeetingResponse:#Exchange'].includes(str(value.__type) ?? '')) throw new MailboxError('input');
}

const draftProperties = ['Subject', 'Body', 'IsDraft', 'ToRecipients', 'CcRecipients', 'BccRecipients', 'HasAttachments'];
export async function inspectDraft(call: OwaCall, input: Input<'send_message'>) {
  const raw = await checkItem(call, input.draft, draftProperties);
  const draft = detail(raw);
  const counts = [raw.ToRecipients, raw.CcRecipients, raw.BccRecipients].map(v => Array.isArray(v) ? v.length : 0);
  if (draft.isDraft !== true || raw.__type !== 'Message:#Exchange' || !draft.body || typeof raw.Subject !== 'string' ||
      !counts.some(Boolean) || counts.some(count => count > 100) ||
      [draft.to, draft.cc, draft.bcc].some(group => group?.some(entry => !entry.address))) throw new MailboxError('response');
  return { subject: draft.subject, body: draft.body, to: draft.to, cc: draft.cc, bcc: draft.bcc, hasAttachments: draft.hasAttachments };
}

async function search(call: OwaCall, query: string) {
  // The live one-shot mail search accepts a fresh ID without start/end calls.
  const limit = 20;
  const result = first(await call('ExecuteSearch', {
    ApplicationId: 'Owa', SearchSessionId: randomOwaId(),
    SearchScope: [typed('PrimaryMailboxSearchScopeType', {
      FolderScope: typed('SearchFolderScopeType', { BaseFolderId: distinguished('msgfolderroot') }),
    })],
    Query: query, SearchRefiners: null, SearchRestrictions: null, IdFormat: 'EwsId', RetrieveRefiners: false,
    MaxRefinersCountPerRefinerType: 5, ItemTypes: 'MailConversations', ResultRowOffset: 0, ResultRowCount: limit,
    MaxResultsCountHint: 250, MaxPreviewLength: 60, PropertySetName: 'Owa16', SortOrder: 'DateTime', IncludeDeleted: false, Scenario: 'MailSearch',
  }));
  const results = obj(result.SearchResults), total = num(results.SearchResultsCount);
  const hits = results.Conversations == null && total === 0 ? [] : array(results.Conversations);
  return { conversations: hits.slice(0, limit).map(conversation), total,
    more: bool(results.MoreResultsAvailable) === true || (total ?? hits.length) > limit || hits.length > limit };
}

async function update(call: OwaCall, items: Input<'mark_read'>['items'], field: string, value: unknown) {
  // Verify the exact ChangeKeys before submitting any part of the batch. Never overwrite a conflict.
  for (const item of items) await checkMessage(call, item);
  return confirmedBatch(await call('UpdateItem', { ConflictResolution: 'NeverOverwrite', MessageDisposition: 'SaveOnly', SuppressReadReceipts: true,
    SendMeetingInvitationsOrCancellations: 'SendToNone', ItemChanges: items.map(item => typed('ItemChange', { ItemId: itemId(item),
      Updates: [typed('SetItemField', { Path: property(field), Item: typed('Message', { [field]: value }) })] })) }), items.length);
}

function confirmedBatch(response: Awaited<ReturnType<OwaCall>>, expected: number) {
  if (response.entries.length !== expected) throw new MailboxError('uncertain');
  return { affected: expected, items: response.entries.flatMap(entry => records(entry.Items)?.map(item => ref(item.ItemId)).filter(Boolean) ?? []) };
}

async function move(call: OwaCall, items: Input<'move_messages'>['items'], destination: Json) {
  for (const item of items) await checkMessage(call, item);
  return confirmedBatch(await call('MoveItem', { ToFolderId: target(destination), ItemIds: items.map(itemId), ReturnNewItemIds: true }), items.length);
}

async function create(call: OwaCall, value: Json, extra: Json = {}, requireId = true) {
  const result = await call('CreateItem', { Items: [value], ClientSupportsIrm: true, OutboundCharset: 'UTF-8', MessageDisposition: 'SaveOnly', ...extra });
  if (result.entries.length !== 1) throw new MailboxError('uncertain');
  const item = ref(records(first(result).Items)?.[0]?.ItemId);
  if (requireId && !item) throw new MailboxError('uncertain');
  return { created: true, item };
}

function range(start: string, end: string, maxDays = 366) {
  const duration = Date.parse(end) - Date.parse(start);
  if (!Number.isFinite(duration) || duration <= 0 || duration > maxDays * 86_400_000) throw new MailboxError('input');
}

type Handler<K extends Operation> = (input: Input<K>, call: OwaCall, options: MailboxOptions) => unknown | Promise<unknown>;
export const handlers: { [K in Operation]: Handler<K> } = {
  get_current_context: () => context(),
  async list_folders({ offset = 0 }, call) {
    const folders = [];
    const start = offset;
    // Parent IDs allow reconstructing the tree across pages without losing disconnected roots.
    for (let page = 0; page < 6; page++) {
      const root = obj(first(await call('FindFolder', { FolderShape: typed('FolderResponseShape', { BaseShape: 'Default' }),
        ParentFolderIds: [distinguished('msgfolderroot')], Traversal: 'Deep', Paging: paging(offset, 10) })).RootFolder);
      folders.push(...array(root.Folders).map(folder));
      const cursor = next(root, offset);
      if (cursor === null) return { folders, offset: start, nextOffset: null };
      offset = cursor;
    }
    return { folders, offset: start, nextOffset: offset };
  },
  async list_messages({ folderId, offset = 0, limit = 10 }, call) {
    const root = obj(first(await call('FindItem', { ItemShape: { ...idOnly, AdditionalProperties: [property('Subject')] },
      ParentFolderIds: [selector(folderId, 'inbox')],
      Traversal: 'Shallow', Paging: paging(offset, limit) })).RootFolder);
    const items = array(root.Items);
    if (items.length > limit) throw new MailboxError('response');
    return { messages: items.map(mail), nextOffset: next(root, offset) };
  },
  search_mail: ({ query }, call) => search(call, query),
  async read_message({ id }, call) { return detail(await getItem(call, id, ['Body'])); },
  async read_conversation({ id }, call) {
    const response = first(await call('GetConversationItems', { ShapeName: 'ItemPart', ItemShape: idOnly,
      Conversations: [typed('ConversationRequestType', { ConversationId: itemId({ id }), SyncState: '' })], SortOrder: 'DateOrderDescending', MaxItemsToReturn: 1 }));
    const result = obj(response.Conversation);
    if (requireRef(result.ConversationId).id !== id) throw new MailboxError('response');
    const items = array(result.ConversationNodes).flatMap(node => records(node.Items) ?? []);
    return { id, messages: items.slice(0, 1).map(detail), latestOnly: true };
  },
  async list_calendars(_input, call) {
    // Resolve the default via GetFolder rather than guessing GetCalendarFolders' unrecorded request.
    const result = first(await call('GetFolder', { FolderShape: typed('FolderResponseShape', { BaseShape: 'Default' }),
      FolderIds: [distinguished('calendar')], ShapeName: null }));
    return { calendars: array(result.Folders).map(folder) };
  },
  async list_calendar({ calendarId, start, end }, call, options) {
    range(`${start}Z`, `${end}Z`, 93);
    const zone = windowsZone(options.timeZone);
    if (!zone) throw new MailboxError('timeZone');
    const selected = calendarId ?? requireRef(array(first(await call('GetFolder', { FolderShape: typed('FolderResponseShape', { BaseShape: 'IdOnly' }),
      FolderIds: [distinguished('calendar')], ShapeName: null })).Folders)[0]?.FolderId).id;
    const items = array(first(await call('GetCalendarView', { CalendarId: target(folderId(selected)), RangeStart: start, RangeEnd: end }, zone)).Items);
    return { events: items.slice(0, 35).map(event), truncated: items.length > 35, timeZone: options.timeZone };
  },
  async find_people({ query, contactsFolderId }, call) {
    const id = contactsFolderId ?? requireRef(array(first(await call('GetFolder', { FolderShape: typed('FolderResponseShape', { BaseShape: 'IdOnly' }),
      FolderIds: [distinguished('contacts')], ShapeName: null })).Folders)[0]?.FolderId).id;
    const result = first(await call('FindPeople', { ParentFolderId: target(folderId(id)), QueryString: query,
      IndexedPageItemView: paging(0, 15), PersonaShape: typed('PersonaResponseShape', { BaseShape: 'Default' }) }));
    return { people: array(result.ResultSet).slice(0, 15).map(person), total: num(result.TotalNumberOfPeopleInView) };
  },
  async read_attachment_text({ id }, call) {
    const value = array(first(await call('GetAttachment', { AttachmentIds: [typed('AttachmentId', { Id: id })] })).Attachments)[0];
    const b64 = str(value?.Content), type = str(value?.ContentType);
    if (!b64 || !/^text\/plain(?:\s*;|$)/i.test(type ?? '') || b64.length > 90_000) throw new MailboxError('attachment');
    try {
      const text = safeText(new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(atob(b64), value => value.charCodeAt(0))));
      return { text: text.slice(0, 8_000), truncated: text.length > 8_000 };
    } catch { throw new MailboxError('attachment'); }
  },
  async create_draft(input, call) {
    const fields = { Subject: input.subject, ToRecipients: recipients(input.to), CcRecipients: recipients(input.cc), BccRecipients: recipients(input.bcc) };
    if (input.mode === 'new') return create(call, typed('Message', { ...fields, Body: content(input.body), Importance: 'Normal',
      From: null, ToRecipients: fields.ToRecipients ?? [], CcRecipients: fields.CcRecipients ?? [], BccRecipients: fields.BccRecipients ?? [], Sensitivity: 'Normal' }));
    await checkMessage(call, input.reference);
    const type = { reply: 'ReplyToItem', reply_all: 'ReplyAllToItem', forward: 'ForwardItem' }[input.mode];
    return create(call, typed(type, { ...fields, ReferenceItemId: itemId(input.reference), NewBodyContent: content(input.body) }));
  },
  async send_message(input, call) {
    await inspectDraft(call, input);
    return confirmedBatch(await call('SendItem', { ItemIds: [itemId(input.draft)], SaveItemToFolder: true, SavedItemFolderId: target(distinguished('sentitems')) }), 1);
  },
  move_messages: ({ items, destinationId }, call) => move(call, items, folderId(destinationId)),
  archive: ({ items, archiveFolderId }, call) => move(call, items, folderId(archiveFolderId)),
  delete_messages: ({ items }, call) => move(call, items, distinguished('deleteditems')),
  mark_read: ({ items, isRead }, call) => update(call, items, 'IsRead', isRead),
  set_flag: ({ items, status }, call) => update(call, items, 'Flag', typed('Flag', { FlagStatus: status })),
  set_categories: ({ items, categories }, call) => update(call, items, 'Categories', categories),
  create_event({ calendarId, subject, start, end, body, location, attendees }, call) {
    range(start, end);
    const zone = typed('TimeZoneDefinitionType', { Id: 'UTC' });
    return create(call, typed('CalendarItem', { Subject: subject, Start: new Date(start).toISOString(), End: new Date(end).toISOString(),
      StartTimeZone: zone, EndTimeZone: zone, Body: body !== undefined ? content(body) : undefined, Location: location,
      RequiredAttendees: attendees?.map(email => typed('Attendee', { Mailbox: recipient(email) })) }),
    { SavedItemFolderId: target(selector(calendarId, 'calendar')), SendMeetingInvitations: attendees?.length ? 'SendToAllAndSaveCopy' : 'SendToNone' });
  },
  async respond_to_meeting({ meeting, response, body }, call) {
    const value = await checkItem(call, meeting);
    if (!['MeetingRequestMessageType:#Exchange', 'MeetingRequest:#Exchange', 'CalendarItem:#Exchange'].includes(str(value.__type) ?? '')) throw new MailboxError('input');
    const type = { accept: 'AcceptItem', tentative: 'TentativelyAcceptItem', decline: 'DeclineItem' }[response];
    return create(call, typed(type, { ReferenceItemId: itemId(meeting), NewBodyContent: body === undefined ? undefined : content(body) }),
      { MessageDisposition: 'SendAndSaveCopy' }, false);
  },
  async get_auto_reply(_input, call) {
    const value = obj(first(await call('GetMailboxAutoReplyConfiguration', {})).OofSettings);
    if (!['Disabled', 'Enabled', 'Scheduled'].includes(str(value.OofState) ?? '')) throw new MailboxError('response');
    const message = (v: unknown) => bodyText({ BodyType: 'HTML', Value: obj(v).Message });
    return { state: value.OofState, externalAudience: str(value.ExternalAudience), start: str(obj(value.Duration).StartTime),
      end: str(obj(value.Duration).EndTime), internalReply: message(value.InternalReply), externalReply: message(value.ExternalReply) };
  },
  async set_auto_reply({ state, externalAudience = 'None', start, end, internalReply, externalReply }, call) {
    if (state === 'Scheduled') { if (!start || !end) throw new MailboxError('input'); range(start, end); }
    if (state !== 'Disabled' && (!internalReply?.trim() || (externalAudience !== 'None' && !externalReply?.trim()))) throw new MailboxError('input');
    return confirmedBatch(await call('SetMailboxAutoReplyConfiguration', { OofSettings: typed('UserOofSettings', { OofState: state, ExternalAudience: externalAudience,
      Duration: state === 'Scheduled' ? { StartTime: new Date(start!).toISOString(), EndTime: new Date(end!).toISOString() } : undefined,
      InternalReply: { Message: html(internalReply ?? '') }, ExternalReply: { Message: html(externalReply ?? '') } }) }), 1);
  },
};

export function operate<K extends Operation>(name: K, input: unknown, call: OwaCall, options: MailboxOptions) {
  // Both maps are keyed by operation. The schema validates the input for this handler.
  return handlers[name](schemas[name].parse(input) as Input<K>, call, options);
}
