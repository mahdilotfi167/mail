import { randomUUID } from 'node:crypto';
import { address, asText, list, stable, type } from './import.mjs';
import { bodyPlain, compileSearch, fold, labelOf } from './search.mjs';

const ok = fields => ({ ResponseClass: 'Success', ResponseCode: 'NoError', ...fields });
const error = code => ({ ResponseClass: 'Error', ResponseCode: code });
const multi = Items => ({ ResponseMessages: { Items } });
const itemRef = item => ({ ItemId: item.ItemId });
const summary = ({ Body, UniqueBody, Attachments, ToRecipients, CcRecipients, BccRecipients, ReplyTo, RequiredAttendees, OptionalAttendees, ...item }) => item;
const byDate = (a, b) => String(b.DateTimeReceived ?? b.DateTimeSent ?? '').localeCompare(String(a.DateTimeReceived ?? a.DateTimeSent ?? '')) || a.ItemId.Id.localeCompare(b.ItemId.Id);
const paged = (entries, paging, key, max = 100) => {
  const offset = Number.isSafeInteger(paging?.Offset) && paging.Offset >= 0 ? paging.Offset : 0;
  const limit = Number.isSafeInteger(paging?.MaxEntriesReturned) ? Math.min(max, Math.max(1, paging.MaxEntriesReturned)) : max;
  const page = entries.slice(offset, offset + limit);
  return { [key]: page, TotalItemsInView: entries.length, IndexedPagingOffset: offset + page.length, IncludesLastItemInRange: offset + page.length >= entries.length };
};
const isMail = item => item.__type !== 'CalendarItem:#Exchange';
const windowsZones = new Map([['UTC', 'UTC'], ['Iran Standard Time', 'Asia/Tehran'], ['GMT Standard Time', 'Europe/London'], ['Eastern Standard Time', 'America/New_York']]);
function localClock(timeZone) {
  const f = new Intl.DateTimeFormat('sv-SE', { timeZone, year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' });
  return value => f.format(new Date(value)).replace(' ', 'T');
}
const defaultOOF = () => ({ OofState: 'Disabled', ExternalAudience: 'None', InternalReply: { Message: '' }, ExternalReply: { Message: '' } });
const validRange = (start, end) => Number.isFinite(Date.parse(start)) && Number.isFinite(Date.parse(end)) && Date.parse(start) < Date.parse(end);
class Rejected extends Error {}
const reject = code => { throw new Rejected(code); };

export const wireActions = {
  GetFolder: ['Exchange2013', 'header'], FindFolder: ['Exchange2013', 'header'], FindItem: ['Exchange2016', 'header'],
  GetItem: ['Exchange2015', 'header'], GetConversationItems: ['V2017_08_18', 'header'], FindPeople: ['Exchange2013', 'header'],
  GetCalendarView: ['V2017_08_18', 'header'], ExecuteSearch: ['V2016_06_15', 'header'],
  CreateItem: ['V2015_10_15', 'body'], SendItem: ['Exchange2013', 'body'],
  MoveItem: ['Exchange2013', 'body'], UpdateItem: ['Exchange2013', 'body'], GetAttachment: ['Exchange2013', 'header'],
  GetMailboxAutoReplyConfiguration: ['Exchange2013', 'header'], SetMailboxAutoReplyConfiguration: ['Exchange2013', 'body'],
};

export function createMailbox(seed) {
  let items, oof, writes, revision, generation = 0;
  const reset = () => {
    items = new Map(seed.items);
    oof = defaultOOF();
    writes = [];
    revision = 1;
    generation++;
  };
  reset();
  const changeKey = () => `mock-key-${generation}-${++revision}`;
  const folderId = selector => {
    const ref = selector?.FolderId ?? selector?.DistinguishedFolderId ?? selector;
    const id = ref?.__type === 'DistinguishedFolderId:#Exchange' ? seed.distinguished.get(ref.Id) : ref?.Id;
    if (!seed.folders.has(id)) reject('ErrorFolderNotFound');
    return id;
  };
  const special = name => seed.distinguished.get(name);
  const load = (reference, requireKey = false) => {
    const item = items.get(reference?.Id);
    if (!item) reject('ErrorItemNotFound');
    if ((requireKey || reference.ChangeKey) && reference.ChangeKey !== item.ItemId.ChangeKey) reject('ErrorInvalidChangeKey');
    return item;
  };
  const update = (item, fields) => {
    const updated = { ...item, ...fields, ItemId: { ...item.ItemId, ChangeKey: changeKey() } };
    items.set(updated.ItemId.Id, updated);
    return updated;
  };
  const record = (action, item, extra = {}) => {
    writes.push({ action, id: item?.ItemId.Id, at: new Date().toISOString(), ...extra });
  };
  const createItem = (parent, name, fields) => {
    const id = `mock-${randomUUID()}`, now = new Date().toISOString();
    const item = type(name, { ...fields, ItemId: { Id: id, ChangeKey: changeKey() }, ParentFolderId: { Id: parent },
      ConversationId: fields.ConversationId ?? { Id: stable('conversation', id) }, DateTimeReceived: now });
    items.set(id, item);
    return item;
  };
  const getFolder = (id, counts) => {
    const folder = seed.folders.get(id), count = counts.get(id) ?? { total: 0, unread: 0 };
    return type('Folder', { FolderId: { Id: id, ChangeKey: 'mock-folder-key' }, ParentFolderId: folder.parent ? { Id: folder.parent } : undefined,
      DisplayName: folder.name, FolderClass: folder.folderClass, TotalCount: count.total, UnreadCount: count.unread });
  };
  const counts = () => {
    const lookup = new Map();
    for (const item of items.values()) {
      const id = item.ParentFolderId.Id;
      const entry = lookup.get(id) ?? { total: 0, unread: 0 };
      entry.total++;
      if (item.IsRead === false) entry.unread++;
      lookup.set(id, entry);
    }
    return lookup;
  };
  const under = (folder, parent, deep) => {
    let node = folder.parent;
    while (node) {
      if (node === parent) return true;
      if (!deep) break;
      node = seed.folders.get(node)?.parent;
    }
    return false;
  };
  const batch = (refs, action) => {
    if (!refs.length || refs.length > 100) reject('ErrorInvalidRequest');
    return multi(refs.map(ref => {
      try { return ok(action(ref)); }
      catch (err) { if (err instanceof Rejected) return error(err.message); throw err; }
    }));
  };
  const actions = {
    GetFolder(fields) {
      const lookup = counts();
      return batch(list(fields.FolderIds), value => ({ Folders: [getFolder(folderId(value), lookup)] }));
    },
    FindFolder(fields) {
      const roots = list(fields.ParentFolderIds).map(folderId), lookup = counts();
      const folders = [...seed.folders.values()].filter(folder => roots.some(root => under(folder, root, fields.Traversal === 'Deep')))
        .sort((a, b) => a.path.localeCompare(b.path)).map(folder => getFolder(folder.id, lookup));
      return multi([ok({ RootFolder: paged(folders, fields.Paging, 'Folders') })]);
    },
    FindItem(fields) {
      const parents = new Set(list(fields.ParentFolderIds).map(folderId));
      const matching = [...items.values()].filter(item => parents.has(item.ParentFolderId.Id)).sort(byDate);
      const result = paged(matching, fields.Paging, 'Items');
      result.Items = result.Items.map(summary);
      return multi([ok({ RootFolder: result })]);
    },
    GetItem(fields) {
      const includeBody = list(fields.ItemShape?.AdditionalProperties).some(entry => entry?.FieldURI === 'Body');
      return batch(list(fields.ItemIds), value => { const item = load(value); return { Items: [includeBody ? item : summary(item)] }; });
    },
    GetConversationItems(fields) {
      const take = Number.isSafeInteger(fields.MaxItemsToReturn) ? Math.max(1, Math.min(5, fields.MaxItemsToReturn)) : 1;
      return batch(list(fields.Conversations), value => {
        const id = value?.ConversationId?.Id;
        const thread = [...items.values()].filter(item => isMail(item) && item.ConversationId.Id === id).sort(byDate);
        if (!thread.length) reject('ErrorItemNotFound');
        return { Conversation: { ConversationId: { Id: id }, ConversationNodes: thread.slice(0, take).map(item => ({ Items: [item] })) } };
      });
    },
    ExecuteSearch(fields) {
      const id = fields.SearchSessionId;
      if (typeof id !== 'string' || id.length < 1 || id.length > 128) reject('ErrorInvalidRequest');
      const base = list(fields.SearchScope)[0];
      if (fields.ApplicationId !== 'Owa' || fields.SortOrder !== 'DateTime' || fields.ItemTypes !== 'MailConversations' ||
          base?.__type !== 'PrimaryMailboxSearchScopeType:#Exchange' ||
          base.FolderScope?.__type !== 'SearchFolderScopeType:#Exchange' ||
          folderId(base.FolderScope.BaseFolderId) !== special('msgfolderroot')) reject('ErrorInvalidRequest');
      const query = asText(fields.Query);
      if (!query || query.length > 350) reject('ErrorInvalidRequest');
      let match;
      try { match = compileSearch(query, id => seed.folders.get(id)?.path); }
      catch { reject('ErrorInvalidRequest'); }
      const threads = new Map();
      for (const item of [...items.values()].filter(isMail).sort(byDate)) {
        if (fields.IncludeDeleted === false && item.ParentFolderId.Id === special('deleteditems')) continue;
        const id = item.ConversationId.Id;
        const entry = threads.get(id) ?? { matches: [], total: 0, unread: 0 };
        entry.total++;
        if (item.IsRead === false) entry.unread++;
        if (match(item)) entry.matches.push(item);
        threads.set(id, entry);
      }
      const matches = [...threads.values()].filter(entry => entry.matches.length).sort((a, b) => byDate(a.matches[0], b.matches[0]));
      const page = paged(matches, { Offset: fields.ResultRowOffset, MaxEntriesReturned: fields.ResultRowCount }, 'matches', 20);
      const Conversations = page.matches.map(({ matches: [first, ...others], total, unread }) => ({
        ConversationId: first.ConversationId, ItemIds: [first, ...others].slice(0, 15).map(item => item.ItemId), ConversationTopic: first.ConversationTopic || first.Subject,
        LastDeliveryTime: first.DateTimeReceived ?? first.DateTimeSent, From: first.From ?? first.Sender, Preview: first.Preview, MessageCount: total, UnreadCount: unread,
      }));
      return ok({ SearchResults: { Conversations, SearchResultsCount: matches.length, MoreResultsAvailable: !page.IncludesLastItemInRange } });
    },
    GetCalendarView(fields, header) {
      const id = folderId(fields.CalendarId);
      const zone = windowsZones.get(header.TimeZoneContext?.TimeZoneDefinition?.Id);
      const start = asText(fields.RangeStart).slice(0, 19), end = asText(fields.RangeEnd).slice(0, 19);
      if (!zone || !validRange(`${start}Z`, `${end}Z`)) reject('ErrorInvalidRequest');
      const local = localClock(zone);
      const matching = [...items.values()].filter(item => !isMail(item) && item.ParentFolderId.Id === id && item.Start && item.End &&
        local(item.Start) < end && local(item.End) > start);
      return ok({ Items: matching.sort((a, b) => a.Start.localeCompare(b.Start)).slice(0, 200).map(summary) });
    },
    FindPeople(fields) {
      const id = folderId(fields.ParentFolderId);
      const query = fold(fields.QueryString).trim().split(/\s+/);
      const matches = id === special('contacts') ? [...seed.people.entries()].filter(([, person]) => query.every(term => fold(labelOf(person)).includes(term))) : [];
      const rows = matches.map(([email, person]) => ({ PersonaId: { Id: stable('person', email) }, DisplayName: person.Name || person.EmailAddress,
        EmailAddress: person, EmailAddresses: [person] }));
      return ok({ ResultSet: paged(rows, fields.IndexedPageItemView, 'items').items, TotalNumberOfPeopleInView: rows.length });
    },
    async GetAttachment(fields) {
      if (list(fields.AttachmentIds).length !== 1) reject('ErrorInvalidRequest');
      const item = seed.attachments.get(fields.AttachmentIds[0]?.Id);
      if (!item) reject('ErrorInvalidAttachmentId');
      let file;
      if (/^text\/plain(?:\s*;|$)/i.test(item.attachment.ContentType) && item.path) {
        try { file = await seed.attachmentReader(item.path); } catch { /* Missing/unsafe files yield metadata only. */ }
      }
      return multi([ok({ Attachments: [{ ...item.attachment, Content: file?.toString('base64') }] })]);
    },
    CreateItem(fields) {
      return batch(list(fields.Items), entry => {
        const body = entry.Body ?? entry.NewBodyContent ?? type('BodyContentType', { BodyType: 'Text', Value: '' });
        if (entry.__type === 'CalendarItem:#Exchange') {
          if (fields.MessageDisposition !== 'SaveOnly' || !validRange(entry.Start, entry.End)) reject('ErrorInvalidRequest');
          const id = fields.SavedItemFolderId ? folderId(fields.SavedItemFolderId) : special('calendar');
          if (seed.folders.get(id).folderClass !== 'IPF.Appointment') reject('ErrorInvalidFolderType');
          const attendeeList = list(entry.RequiredAttendees);
          const item = createItem(id, 'CalendarItem', { Subject: entry.Subject, Body: body, Start: entry.Start, End: entry.End, Location: entry.Location,
            RequiredAttendees: attendeeList, IsAllDayEvent: false, IsCancelled: false, CalendarItemType: 'Single', IsMeeting: attendeeList.length > 0,
            Organizer: seed.owner ? { Mailbox: seed.owner } : undefined });
          record('create_event', item, { invitations: fields.SendMeetingInvitations === 'SendToAllAndSaveCopy' ? attendeeList.length : 0 });
          return { Items: [itemRef(item)] };
        }
        const mode = new Map([['AcceptItem:#Exchange', 'Accept'], ['TentativelyAcceptItem:#Exchange', 'Tentative'], ['DeclineItem:#Exchange', 'Decline']]).get(entry.__type);
        if (mode) {
          if (fields.MessageDisposition !== 'SendAndSaveCopy') reject('ErrorInvalidRequest');
          const meeting = load(entry.ReferenceItemId, true);
          if (!['CalendarItem:#Exchange', 'MeetingRequestMessageType:#Exchange', 'MeetingRequest:#Exchange'].includes(meeting.__type)) reject('ErrorInvalidItemForOperation');
          const related = isMail(meeting) ? [...items.values()].find(item => !isMail(item) && item.ConversationId.Id === meeting.ConversationId.Id) : meeting;
          const updated = update(meeting, { ResponseType: mode, IsRead: isMail(meeting) ? true : undefined });
          if (related && related !== meeting) update(related, { ResponseType: mode });
          const recipient = (meeting.Organizer ?? meeting.From)?.Mailbox;
          createItem(special('sentitems'), 'MeetingResponse', { Subject: `${mode}: ${meeting.Subject ?? ''}`, Body: body, IsDraft: false,
            IsRead: true, ToRecipients: recipient ? [recipient] : [], ConversationId: meeting.ConversationId, DateTimeSent: new Date().toISOString() });
          record('respond_to_meeting', updated, { response: mode });
          return { Items: [itemRef(updated)] };
        }
        if (fields.MessageDisposition !== 'SaveOnly' || !['Message:#Exchange', 'ReplyToItem:#Exchange', 'ReplyAllToItem:#Exchange', 'ForwardItem:#Exchange'].includes(entry.__type)) reject('ErrorInvalidRequest');
        const reference = entry.__type === 'Message:#Exchange' ? undefined : load(entry.ReferenceItemId, true);
        const forward = entry.__type === 'ForwardItem:#Exchange', all = entry.__type === 'ReplyAllToItem:#Exchange';
        const defaultRecipient = list(reference?.ReplyTo).length ? reference.ReplyTo : [reference?.From?.Mailbox ?? reference?.Sender?.Mailbox];
        const seen = new Set([address(seed.owner), '']);
        const unique = values => values.filter(value => {
          const key = address(value);
          if (seen.has(key)) return false;
          seen.add(key);
          return true;
        });
        const to = reference && !forward ? unique([...defaultRecipient, ...(all ? list(reference.ToRecipients) : [])]) : [];
        const cc = all ? unique(list(reference.CcRecipients)) : [];
        const item = createItem(special('drafts'), 'Message', { Subject: entry.Subject ?? (reference ? `${forward ? 'Fw' : 'Re'}: ${reference.Subject}` : ''),
          Body: body, From: seed.owner ? { Mailbox: seed.owner } : undefined, ToRecipients: entry.ToRecipients ?? to, CcRecipients: entry.CcRecipients ?? cc,
          BccRecipients: entry.BccRecipients ?? [], IsRead: true, IsDraft: true, Categories: [], ConversationId: reference?.ConversationId,
          Attachments: forward ? list(reference.Attachments) : [], HasAttachments: forward && !!reference.HasAttachments });
        item.Preview = bodyPlain(item).trim().slice(0, 500);
        record('create_draft', item, { mode: entry.__type.split(':')[0] });
        return { Items: [itemRef(item)] };
      });
    },
    SendItem(fields) {
      const id = folderId(fields.SavedItemFolderId);
      if (fields.SaveItemToFolder !== true || id !== special('sentitems')) reject('ErrorInvalidRequest');
      return batch(list(fields.ItemIds), ref => {
        const draft = load(ref, true);
        const recipients = [...list(draft.ToRecipients), ...list(draft.CcRecipients), ...list(draft.BccRecipients)];
        if (draft.IsDraft !== true || !recipients.some(address)) reject('ErrorInvalidRecipients');
        const updated = update(draft, { ParentFolderId: { Id: id }, IsDraft: false, IsRead: true, DateTimeSent: new Date().toISOString() });
        record('send_message', updated, { recipients: recipients.length });
        return { Items: [itemRef(updated)] };
      });
    },
    MoveItem(fields) {
      const destination = folderId(fields.ToFolderId);
      if (seed.folders.get(destination).folderClass !== 'IPF.Note') reject('ErrorInvalidFolderType');
      return batch(list(fields.ItemIds), ref => {
        const item = load(ref, true);
        if (!isMail(item)) reject('ErrorInvalidItemForOperation');
        const updated = update(item, { ParentFolderId: { Id: destination } });
        record(destination === special('deleteditems') ? 'delete_messages' : destination === special('archive') ? 'archive' : 'move_messages', updated);
        return { Items: [itemRef(updated)] };
      });
    },
    UpdateItem(fields) {
      if (fields.ConflictResolution !== 'NeverOverwrite' || fields.MessageDisposition !== 'SaveOnly') reject('ErrorInvalidRequest');
      return batch(list(fields.ItemChanges), change => {
        const item = load(change.ItemId, true), patch = {}, changed = [];
        if (!isMail(item) || !list(change.Updates).length) reject('ErrorInvalidRequest');
        for (const update of change.Updates) {
          const field = update?.Path?.FieldURI, value = update?.Item?.[field];
          if (update?.__type !== 'SetItemField:#Exchange') reject('ErrorInvalidRequest');
          if (field === 'IsRead' && typeof value === 'boolean') changed.push('mark_read');
          else if (field === 'Flag' && ['Flagged', 'Complete', 'NotFlagged'].includes(value?.FlagStatus)) changed.push('set_flag');
          else if (field === 'Categories' && Array.isArray(value) && value.every(category => typeof category === 'string')) changed.push('set_categories');
          else reject('ErrorInvalidPropertySet');
          patch[field] = value;
        }
        const updated = update(item, patch);
        for (const action of changed) record(action, updated);
        return { Items: [itemRef(updated)] };
      });
    },
    GetMailboxAutoReplyConfiguration() { return ok({ OofSettings: structuredClone(oof) }); },
    SetMailboxAutoReplyConfiguration(fields) {
      const value = fields.OofSettings;
      if (!['Disabled', 'Enabled', 'Scheduled'].includes(value?.OofState) || !['None', 'Known', 'All'].includes(value?.ExternalAudience) ||
        (value.OofState === 'Scheduled' && !validRange(value.Duration?.StartTime, value.Duration?.EndTime))) reject('ErrorInvalidRequest');
      oof = structuredClone(value);
      record('set_auto_reply');
      return ok();
    },
  };

  return {
    reset,
    touch(id) { return update(load({ Id: id }), {}).ItemId; },
    getItem(id) { return items.get(id); },
    stats() { const messages = [...items.values()].filter(isMail).length; return { messages, events: items.size - messages, folders: seed.folders.size - 1, attachments: seed.attachments.size, people: seed.people.size }; },
    outbox: () => writes.slice(),
    folders() { return [...seed.folders.values()].filter(folder => folder.parent).sort((a, b) => a.path.localeCompare(b.path)); },
    browse(id) { return [...items.values()].filter(item => item.ParentFolderId.Id === id).sort(byDate).map(summary); },
    defaultFolder: () => special('inbox'),
    async dispatch(action, envelope) {
      if (!Object.hasOwn(actions, action)) return { Body: error('ErrorInvalidRequest') };
      try {
        const Body = await actions[action](envelope.Body, envelope.Header);
        return { Header: { MockMailbox: true, ServerVersionInfo: { MajorVersion: 15, MinorVersion: 2, MajorBuildNumber: 0, MinorBuildNumber: 0 } }, Body };
      } catch (err) { if (err instanceof Rejected) return { Body: error(err.message) }; throw err; }
    },
  };
}
