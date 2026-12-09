import { appendFile, mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const origin = 'https://email.bluteam.ir';
const actions = new Set(`FindFolder GetFolder FindItem GetItem GetItemParts FindConversation
  GetConversationItems ExecuteSearch FindPeople ResolveNames GetCalendarView GetCalendarItems
  GetCalendarFolders CreateItem GetSearchResults GetSearchSuggestions FindSearchSuggestions
  GetFolderHierarchy GetFolderTree GetClutterFolder GetItemPreview GetConversationPreview
  GetPersona GetPeopleFilters GetFavorites GetFavoriteFolders GetSearchFolder GetSearchFolderResults
  GetAddressLists GetCalendarFolder GetCalendarGroup`.split(/\s+/));
// Bootstrapping and notifications can contain account configuration. Record action/status only.
const metadataOnly = new Set(`GetOwaUserConfiguration Subscribe Unsubscribe GetNotifications
  GetNotification SubscribeToNotification GetPendingEvents`.split(/\s+/));
const maxBytes = 2 * 1024 * 1024;
const maxTimelineEntries = 350;
const maxSamplesPerVariant = 4;

// Copy protocol field names only. Keys in arbitrary server-provided maps can also be private.
const fields = new Set(`__type Header Headers Body RequestVersion RequestServerVersion ServerVersionInfo
  MajorVersion MinorVersion MajorBuildNumber MinorBuildNumber Version ResponseMessages Items
  ResponseClass ResponseCode MessageText MessageXml DescriptiveLinkKey RootFolder
  IncludesLastItemInRange IndexedPagingOffset TotalItemsInView TotalCount Offset MaxEntriesReturned
  BasePoint FolderShape ItemShape ConversationShape PersonaShape BaseShape AdditionalProperties
  PropertyPath FieldURI FieldUri PropertyTag PropertyType DistinguishedPropertySetId PropertyId
  PropertyName PropertySetId ExtendedProperty ExtendedProperties Values Value DefaultShapeNames
  TimeZoneContext TimeZoneDefinition TimeZone TimeZoneId TimeZoneName Id TimeZoneTransitionGroups
  ParentFolderIds FolderIds FolderId ParentFolderId DistinguishedFolderId FolderClass Folders
  ChildFolderCount TotalCount UnreadCount DisplayName ChangeKey Mailbox MailboxType RoutingType
  Name EmailAddress Address SmtpAddress LegacyDN MailboxGuid InstanceKey SortOrder Order Field
  Traversal IndexedPageView CalendarView GroupBy Grouping QueryString Query QueryText SearchQuery
  Restriction SearchScope SearchScopeType SearchFolderScope SearchSessionId SearchSessionID
  StartDate EndDate Start End DateTimeCreated DateTimeReceived DateTimeSent LastModifiedTime
  ItemId ItemIds ReferenceItemId ConversationId ConversationIds ConversationNodes ConversationNode
  ParentInternetMessageId InternetMessageId Subject NormalizedSubject ItemClass Importance Sensitivity
  From Sender ToRecipients CcRecipients BccRecipients ReplyTo UniqueRecipients UniqueSenders
  Recipients Organizer RequiredAttendees OptionalAttendees Attendees Resources Location IsAllDayEvent
  IsMeeting IsCancelled IsRecurring CalendarItemType LegacyFreeBusyStatus MeetingRequestType
  BodyType UniqueBody TextBody NormalizedBody Preview Content Value Size HasAttachments
  Attachments AttachmentId ContentId ContentType IsInline IsRead IsDraft IsSubmitted Categories
  Flag FlagStatus InferenceClassification IconIndex MessageDisposition SendMeetingInvitations
  SavedItemFolderId OutboundCharset PersistInSentItems ReturnNewItemIds ReturnOnlyIds
  ClientSupportsIrm ClientSupportsIrmForCurrentUser BlockExternalImages FilterHtmlContent
  AddBlankTargetToLinks MaximumBodySize MaximumRecipientsToReturn RequestedBodyType
  BodyFormat InlineImageUrlTemplate BlockedImageUrlTemplate SafeHtml IncludeMimeContent MimeContent
  ClientId ClientInfo ApplicationId Locale Culture ClientCulture RequestId CorrelationId
  Result ResultCode Results People Personas Persona PersonaId PersonaType PersonaObjectStatus
  GivenName Surname CompanyName Department Title EmailAddresses PhoneNumbers ImAddress
  Conversations Conversation MailTips RecipientType RelevanceScore LastDeliveryTime GlobalItemIds
  GlobalUnreadCount GlobalMessageCount MessageCount DraftItemIds ItemParts ItemPart
  IgnoreClutter Filter ViewFilter FocusedViewFilter TimeZoneId QueryOptions ReturnHighlightTerms
  HighlightTerms HighlightTerm Scope ScopeType SearchSortOrder SearchRefiners Refiners
  SearchSuggestions IsSearchInProgress NextPageOffset HasMoreResults MoreResultsAvailable
  CalendarItems CalendarItem Events Event Recurrence RecurrenceId AppointmentState
  IsOrganizer MyResponseType ResponseType IsResponseRequested IsAssociated
  Item Folder ReferenceItem ItemChange AttachmentsCount ConversationLastDeliveryTime
  Paging Index PagingInfo IndexedPageItemView IndexedPageFolderView IndexedPageViewItem
  IndexedPageViewFolder IndexedPageViewPeople IndexedPagePersonaView PageSize MaxItemsToReturn
  FolderIdOrDistinguishedFolderId TargetFolderId FolderIdsToIgnore FoldersToIgnore
  DistinguishedFolderIdName ChildFolders MailboxFolders FolderHierarchy FolderTree FolderType
  Favorites FavoriteFolders FolderList SearchFolder SearchFolderId PublicFolderId
  SearchResults SearchResultsList SearchResultsCount ResultCount ResultRows ResultItems
  SearchResult SearchResultItems SearchResultRows SearchResultType ResultType SearchResultSets
  ResultSets ResultSet ResultGroups ResultGroup SearchHits Hits Hit SearchItem RefinementResults
  BodyContent ItemType SortBy SortDirection SortDefinition Path PropertyUri Fields ShapeName
  MailboxScope SyncState QueryId SearchId SearchRequest SearchOptions SearchFilters SearchFilter
  QueryFilter QueryOptions SearchResultsPaging PageOffset MailboxSearchScope ScopeId
  SearchFolderIds FolderScopes FolderScope MailboxSearchLocation PeopleResults TotalNumberOfPeopleInView
  FirstMatchingRowIndex FirstLoadedRowIndex SmtpEmailAddress EmailAddress1 EmailAddress2 EmailAddress3
  AddressListId AddressLists AddressList Resolutions Resolution ResolutionSet ContactSource
  CalendarFolderIds CalendarFolderId CalendarFolders CalendarFolder CalendarGroups CalendarGroup
  CalendarGroupsList CalendarFolderList Calendars RangeStart RangeEnd StartTime EndTime
  RangeStartDate RangeEndDate CalendarEntry CalendarEntries CalendarType RecurringMasterItemId
  TimeZoneOffset Bias StandardTime DaylightTime`.split(/\s+/));

const enums = new Set(`Default IdOnly AllProperties Shallow Deep SoftDeleted Associated
  Beginning End Ascending Descending Success Warning Error NoError HTML Html Text Best
  Normal Low High Personal Private Confidential SaveOnly SendOnly SendAndSaveCopy
  SendToNone SendOnlyToAll SendToAllAndSaveCopy SMTP EX Mailbox PublicDL PrivateDL
  Contact PublicFolder OneOff Unknown Single Occurrence Exception RecurringMaster
  Free Tentative Busy OOF WorkingElsewhere NoData Organizer Accept Tentative Decline
  NoResponseReceived NotResponded Focused Other NotFlagged Flagged Complete IPM.Note
  IPM.Appointment IPF.Note IPF.Appointment IPF.Contact IPF.Task TreeOrderDescending
  TreeOrderAscending DateOrderDescending DateOrderAscending All Unread Flagged HasAttachment
  ToOrCcMe Mentioned ToMe Active PrimaryOnly ArchiveOnly AllMailboxes`.split(/\s+/));
const distinguished = new Set(`root msgfolderroot inbox sentitems drafts deleteditems junkemail
  archive archiveroot calendar contacts tasks outbox searchfolders recoverableitemsroot
  recoverableitemsdeletions`.split(/\s+/));
const enumFields = new Set(`BaseShape DefaultShapeNames Traversal BasePoint Order ResponseClass
  ResponseCode BodyType RequestedBodyType BodyFormat Importance Sensitivity MessageDisposition
  SendMeetingInvitations RoutingType MailboxType ItemClass FolderClass CalendarItemType
  LegacyFreeBusyStatus MyResponseType ResponseType InferenceClassification FlagStatus
  SortOrder SortDirection ViewFilter FocusedViewFilter MailboxScope`.split(/\s+/));
const numericFields = new Set(`MajorVersion MinorVersion MajorBuildNumber MinorBuildNumber
  IndexedPagingOffset Offset MaxEntriesReturned MaximumBodySize MaximumRecipientsToReturn
  NextPageOffset PageSize PageOffset MaxItemsToReturn`.split(/\s+/));
const opaqueFields = new Set(`MimeContent Content ContentId InstanceKey LegacyDN MailboxGuid
  SearchSessionId SearchSessionID RequestId CorrelationId ClientId ClientInfo ApplicationId`.split(/\s+/));

const aliases = new Map();
const timeZones = new Set(['UTC', 'Iran Standard Time', ...Intl.supportedValuesOf('timeZone')]);
function alias(value) {
  if (!aliases.has(value)) aliases.set(value, `fixture-id-${aliases.size + 1}`);
  return aliases.get(value);
}

function sanitize(value, key = '', parentType = '') {
  if (value === null || typeof value === 'boolean') return value;
  if (typeof value === 'number') return numericFields.has(key) ? value : Number(value !== 0);
  if (typeof value === 'string') {
    if (value === '') return '';
    if (key === '__type' && /^[A-Z][A-Za-z0-9]{0,80}:#Exchange$/.test(value)) return value;
    if (['Version', 'RequestServerVersion', 'RequestVersion'].includes(key) &&
        /^(?:Exchange20\d{2}(?:_SP\d|_\d)?|V20\d{2}(?:_\d{1,2}){2,4}|\d{1,5}(?:\.\d{1,5}){1,4})$/.test(value)) return value;
    if (enumFields.has(key) && (enums.has(value) || (key === 'ResponseCode' && /^Error[A-Z][A-Za-z0-9]{1,70}$/.test(value)))) return value;
    if (['FieldURI', 'FieldUri', 'PropertyUri'].includes(key) && /^(?:(?:item|folder|message|calendar|contacts?|conversation|persona|meeting|task):[A-Z][A-Za-z0-9]{0,60}|(?:Item|Folder|Message|Calendar|Contact|Conversation|Persona|Meeting|Task)[A-Z][A-Za-z0-9]{0,60})$/.test(value)) return value;
    if (key === 'Id' && parentType.startsWith('DistinguishedFolderId:') && distinguished.has(value)) return value;
    if (/^(?:TimeZoneId|Id)$/.test(key) && (parentType.startsWith('TimeZoneDefinition:') || key === 'TimeZoneId') &&
        timeZones.has(value)) return value;
    if (key === 'Id' || key === 'ChangeKey' || /Ids?$/.test(key)) return alias(value);
    if (['Address', 'EmailAddress', 'SmtpAddress'].includes(key)) return 'fixture@example.invalid';
    if (key === 'InternetMessageId') return '<fixture@example.invalid>';
    if (key === 'DisplayName' || key === 'Name') return 'Fixture name';
    if (key === 'Subject' || key === 'NormalizedSubject') return 'OWA spike test';
    if (/^(?:DateTime\w*|LastModifiedTime|LastDeliveryTime|(?:Range)?(?:Start|End)(?:Date|Time)?)$/.test(key)) {
      // Preserve the wire format but not the original date, time or offset.
      const iso = /^\d{4}-\d{2}-\d{2}(?:([T ])\d{2}:\d{2}(?::(\d{2})(\.\d{1,9})?)?(Z|[+-]\d{2}:?\d{2})?)?$/.exec(value);
      if (iso) return `2026-01-01${iso[1] ? `${iso[1]}12:00${iso[2] ? ':00' : ''}${iso[3] ? `.${'0'.repeat(iso[3].length - 1)}` : ''}${iso[4] === 'Z' ? 'Z' : iso[4]?.includes(':') ? '+00:00' : iso[4] ? '+0000' : ''}` : ''}`;
      const dotNet = /^\/Date\(-?\d+(?:([+-])\d{4})?\)\/$/.exec(value);
      if (dotNet) return `/Date(1767268800000${dotNet[1] ? '+0000' : ''})/`;
    }
    return '[redacted]';
  }
  if (Array.isArray(value)) return value.slice(0, 3).map((child) => sanitize(child, key, parentType));
  if (typeof value === 'object') {
    const type = typeof value.__type === 'string' ? value.__type : '';
    return Object.fromEntries(Object.entries(value)
      .filter(([name]) => fields.has(name))
      .map(([name, child]) => [name, opaqueFields.has(name) ? '[redacted]' : sanitize(child, name, type)]));
  }
  return null;
}

function parseJson(text) {
  if (!text || Buffer.byteLength(text) > maxBytes) return null;
  try { return JSON.parse(text); } catch { return null; }
}

function parseHeader(text) {
  if (!text || Buffer.byteLength(text) > maxBytes) return null;
  const raw = parseJson(text);
  if (raw !== null) return { encoding: 'raw-json', body: raw };
  try {
    const body = parseJson(decodeURIComponent(text));
    return body === null ? null : { encoding: 'percent-encoded-json', body };
  } catch { return null; }
}

function classify(action, body, status) {
  const params = body?.Body ?? body;
  if (action === 'CreateItem') return params?.MessageDisposition === 'SaveOnly' ? 'draft' : null;
  if (status >= 400) return `http-${status}`;
  if (action === 'FindItem' || action === 'FindConversation') {
    if (['QueryString', 'Query', 'SearchQuery', 'QueryText', 'SearchScope'].some((key) => params?.[key])) return 'search';
    if (params?.CalendarView) return 'calendar';
    const target = params?.ParentFolderIds?.[0] ?? params?.ParentFolderId?.DistinguishedFolderId ?? params?.ParentFolderId;
    if (target?.__type === 'DistinguishedFolderId:#Exchange' && distinguished.has(target.Id)) return target.Id;
  }
  if (action === 'FindPeople') return params?.QueryString ? 'query' : 'no-query';
  return 'default';
}

async function main() {
  const dir = fileURLToPath(new URL('../tests/fixtures/owa/', import.meta.url));
  const run = new Date().toISOString().replaceAll(/[:.]/g, '-');
  const out = `${dir}${run}`;
  const browser = await chromium.launch({ headless: false, ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}) });
  try {
    const context = await browser.newContext({ acceptDownloads: false, viewport: null });
    await mkdir(out, { recursive: true, mode: 0o700 });
    const started = Date.now();
    const jobs = new Set();
    const samples = new Map();
    const seen = new WeakMap();
    let sequence = 0;
    let saved = 0;
    let canaryChecked = false;
    let timeline = Promise.resolve();
    const addTimeline = (record) => {
      timeline = timeline.then(() => appendFile(`${out}/timeline.jsonl`, `${JSON.stringify(record)}\n`, { mode: 0o600 }));
      return timeline;
    };
    let closing = false;
    context.on('request', (request) => {
      if (closing || sequence >= maxTimelineEntries) return;
      const url = new URL(request.url());
      if (url.origin !== origin || url.pathname.toLowerCase() !== '/owa/service.svc' || request.method() !== 'POST') return;
      const headers = request.headers();
      const action = url.searchParams.get('action') ?? headers.action;
      // Follow previously unknown actions only at the metadata level, and only if
      // the same fixed-format operation is present in both protocol slots.
      if (!actions.has(action) && !metadataOnly.has(action) &&
          !(action && action === headers.action && /^[A-Z][A-Za-z0-9]{0,59}$/.test(action))) return;
      if (action === 'CreateItem' && classify(action, parseJson(request.postData()), 0) !== 'draft') return;
      if (/^(?:Send|Delete|Move|Update|Set|Create)/.test(action) && action !== 'CreateItem') return;
      const entry = { sequence: ++sequence, elapsedMs: Date.now() - started, action };
      seen.set(request, entry);
      void addTimeline({ event: 'request', ...entry }).catch(() => {});
    });
    const capture = async (response) => {
      const request = response.request();
      const entry = seen.get(request);
      if (!entry) return;
      const { action } = entry;
      const status = response.status();
      await addTimeline({ event: 'response', ...entry, elapsedMs: Date.now() - started, status });
      if (!actions.has(action)) return;
      if (status >= 300 && status < 400) return;
      const headers = request.headers();
      const headerBody = headers['x-owa-urlpostdata'];
      const postBody = request.postData();
      const parsedHeader = parseHeader(headerBody);
      const body = parsedHeader?.body ?? parseJson(postBody);
      const variant = classify(action, body, status);
      const key = `${action}.${variant}`;
      if (!variant || (samples.get(key) ?? 0) >= maxSamplesPerVariant || !body) return;
      const responseHeaders = response.headers();
      if (!/\bjson\b/i.test(responseHeaders['content-type'] ?? '') || Number(responseHeaders['content-length']) > maxBytes) return;
      const data = parseJson(await response.text());
      const count = samples.get(key) ?? 0;
      if (!data || count >= maxSamplesPerVariant) return;
      samples.set(key, count + 1);
      const headerNames = ['action', 'content-type', 'x-owa-canary', 'x-owa-urlpostdata',
        'x-owa-urlpostdataencryption', 'x-owa-sessionid', 'x-owa-correlationid', 'x-owa-clientbuildversion',
        'x-req-source', 'x-requested-with', 'x-owa-hosted-ux'].filter((name) => Object.hasOwn(headers, name));
      const url = new URL(request.url());
      const fixture = {
        sequence: entry.sequence,
        request: {
          method: 'POST', path: '/owa/service.svc', action, actionInQuery: url.searchParams.has('action'),
          payloadMode: headerBody && postBody ? 'both' : headerBody ? 'url-post-data-header' : 'body',
          ...(headerBody ? { headerEncoding: parsedHeader?.encoding ?? 'unrecognized' } : {}),
          headerNames, body: sanitize(body),
        },
        response: { status, body: sanitize(data) },
      };
      try {
        const file = `${key}.${entry.sequence}.json`;
        await writeFile(`${out}/${file}`, `${JSON.stringify(fixture, null, 2)}\n`, { flag: 'wx', mode: 0o600 });
        saved++;
        console.log(`Saved ${file} (${status})`);
      } catch {
        console.error('Could not write an OWA fixture.');
      }
      if (!canaryChecked && status === 200 && headerNames.includes('x-owa-canary')) {
        try {
          const canaryVisible = await request.frame().evaluate((allowedOrigin) => location.origin === allowedOrigin
            ? /(?:^|;\s*)x-owa-canary=/i.test(document.cookie)
            : null, origin);
          if (canaryVisible !== null && !canaryChecked) {
            canaryChecked = true;
            await addTimeline({ event: 'session-check', canaryVisibleToPage: canaryVisible });
            console.log(`Canary cookie name visible to page JavaScript: ${canaryVisible ? 'yes' : 'no'}`);
          }
        } catch { /* The frame may have navigated. Try another response. */ }
      }
    };
    context.on('response', (response) => {
      if (closing) return;
      const job = capture(response).catch(() => {}).finally(() => jobs.delete(job));
      jobs.add(job);
    });
    const done = new Promise((resolve) => {
      browser.once('disconnected', resolve);
      process.once('SIGINT', resolve);
      process.once('SIGTERM', resolve);
      context.on('page', (tab) => tab.once('close', () => {
        if (context.pages().length === 0) resolve();
      }));
    });
    const page = await context.newPage();
    console.log(`Recording sanitized service.svc evidence. Output: ${out}`);
    try { await page.goto(`${origin}/owa/`, { waitUntil: 'commit', timeout: 15_000 }); }
    catch { console.warn('OWA did not load automatically. Use the Chromium address bar to retry.'); }
    await done;
    closing = true;
    await Promise.allSettled(jobs);
    await timeline;
    console.log(`Capture ended: ${saved} fixture(s), ${sequence} indexed request(s).`);
  } finally {
    await browser.close();
  }
}

main().catch(() => {
  console.error('Could not start Chromium or initialize the recorder.');
  process.exitCode = 1;
});
