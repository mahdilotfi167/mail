import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const origin = 'https://email.bluteam.ir';
const actions = new Set(`FindFolder GetFolder FindItem GetItem GetItemParts FindConversation
  GetConversationItems ExecuteSearch FindPeople ResolveNames GetCalendarView GetCalendarItems
  GetCalendarFolders CreateItem`.split(/\s+/));
const maxBytes = 2 * 1024 * 1024;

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
  Item Folder ReferenceItem ItemChange AttachmentsCount ConversationLastDeliveryTime`.split(/\s+/));

const enums = new Set(`Default IdOnly AllProperties Shallow Deep SoftDeleted Associated
  Beginning End Ascending Descending Success Warning Error NoError HTML Html Text Best
  Normal Low High Personal Private Confidential SaveOnly SendOnly SendAndSaveCopy
  SendToNone SendOnlyToAll SendToAllAndSaveCopy SMTP EX Mailbox PublicDL PrivateDL
  Contact PublicFolder OneOff Unknown Single Occurrence Exception RecurringMaster
  Free Tentative Busy OOF WorkingElsewhere NoData Organizer Accept Tentative Decline
  NoResponseReceived NotResponded Focused Other NotFlagged Flagged Complete IPM.Note
  IPM.Appointment IPF.Note IPF.Appointment IPF.Contact IPF.Task`.split(/\s+/));
const distinguished = new Set(`root msgfolderroot inbox sentitems drafts deleteditems junkemail
  archive archiveroot calendar contacts tasks outbox searchfolders recoverableitemsroot
  recoverableitemsdeletions`.split(/\s+/));
const enumFields = new Set(`BaseShape DefaultShapeNames Traversal BasePoint Order ResponseClass
  ResponseCode BodyType RequestedBodyType BodyFormat Importance Sensitivity MessageDisposition
  SendMeetingInvitations RoutingType MailboxType ItemClass FolderClass CalendarItemType
  LegacyFreeBusyStatus MyResponseType ResponseType InferenceClassification FlagStatus`.split(/\s+/));
const numericFields = new Set(`MajorVersion MinorVersion MajorBuildNumber MinorBuildNumber
  IndexedPagingOffset Offset MaxEntriesReturned MaximumBodySize MaximumRecipientsToReturn
  NextPageOffset`.split(/\s+/));
const opaqueFields = new Set(`MimeContent Content ContentId InstanceKey LegacyDN MailboxGuid
  SearchSessionId SearchSessionID RequestId CorrelationId ClientId ClientInfo ApplicationId`.split(/\s+/));

const aliases = new Map();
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
    if (['FieldURI', 'FieldUri'].includes(key) && /^(?:item|folder|message|calendar|contacts?|conversation|persona|meeting|task):[A-Z][A-Za-z0-9]{0,60}$/.test(value)) return value;
    if (key === 'Id' && parentType.startsWith('DistinguishedFolderId:') && distinguished.has(value)) return value;
    if (/^(?:TimeZoneId|Id)$/.test(key) && (parentType.startsWith('TimeZoneDefinition:') || key === 'TimeZoneId') &&
        Intl.supportedValuesOf('timeZone').includes(value)) return value;
    if (key === 'Id' || key === 'ChangeKey' || /Ids?$/.test(key)) return alias(value);
    if (['Address', 'EmailAddress', 'SmtpAddress'].includes(key)) return 'fixture@example.invalid';
    if (key === 'InternetMessageId') return '<fixture@example.invalid>';
    if (key === 'DisplayName' || key === 'Name') return 'Fixture name';
    if (key === 'Subject' || key === 'NormalizedSubject') return 'OWA spike test';
    if (/^(?:DateTime|LastModifiedTime|LastDeliveryTime|StartDate|EndDate)/.test(key) && /^\d{4}-\d{2}-\d{2}T/.test(value)) return '2026-01-01T12:00:00Z';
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
  try { return parseJson(decodeURIComponent(text)) ?? parseJson(text); }
  catch { return parseJson(text); }
}

function classify(action, body, status) {
  if (status >= 400) return `http-${status}`;
  const keys = new Set(Object.keys(body?.Body ?? body ?? {}));
  if (action === 'FindItem' || action === 'FindConversation') {
    if (['QueryString', 'Query', 'SearchQuery', 'QueryText', 'SearchScope'].some((key) => keys.has(key))) return 'search';
    if (keys.has('CalendarView')) return 'calendar';
  }
  if (action === 'CreateItem') {
    // Never persist send/reply traffic, even if the user sends during the session.
    return body?.Body?.MessageDisposition === 'SaveOnly' ? 'draft' : null;
  }
  return 'default';
}

async function main() {
  const dir = fileURLToPath(new URL('../tests/fixtures/owa/', import.meta.url));
  const run = new Date().toISOString().replaceAll(/[:.]/g, '-');
  const out = `${dir}${run}`;
  const browser = await chromium.launch({ headless: false, ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}) });
  try {
    const context = await browser.newContext({ acceptDownloads: false, viewport: null });
    const jobs = new Set();
    const saved = new Set();
    let closing = false;
    const capture = async (response) => {
      const request = response.request();
      const url = new URL(request.url());
      if (url.origin !== origin || url.pathname.toLowerCase() !== '/owa/service.svc' || request.method() !== 'POST') return;
      const headers = request.headers();
      const action = url.searchParams.get('action') ?? headers.action;
      if (!actions.has(action)) return;
      const status = response.status();
      if (status >= 300 && status < 400) return;
      const headerBody = headers['x-owa-urlpostdata'];
      const postBody = request.postData();
      const body = parseHeader(headerBody) ?? parseJson(postBody);
      const variant = classify(action, body, status);
      const key = `${action}.${variant}`;
      if (!variant || saved.has(key) || !body) return;
      const responseHeaders = response.headers();
      if (!/\bjson\b/i.test(responseHeaders['content-type'] ?? '') || Number(responseHeaders['content-length']) > maxBytes) return;
      const data = parseJson(await response.text());
      if (!data || saved.has(key)) return;
      saved.add(key);
      const headerNames = ['action', 'content-type', 'x-owa-canary', 'x-owa-urlpostdata',
        'x-owa-urlpostdataencryption', 'x-owa-sessionid', 'x-owa-correlationid', 'x-owa-clientbuildversion',
        'x-req-source', 'x-requested-with', 'x-owa-hosted-ux'].filter((name) => Object.hasOwn(headers, name));
      const fixture = {
        request: {
          method: 'POST', path: '/owa/service.svc', action, actionInQuery: url.searchParams.has('action'),
          payloadMode: headerBody && postBody ? 'both' : headerBody ? 'url-post-data-header' : 'body',
          headerNames, body: sanitize(body),
        },
        response: { status, body: sanitize(data) },
      };
      try {
        await mkdir(out, { recursive: true, mode: 0o700 });
        await writeFile(`${out}/${key}.json`, `${JSON.stringify(fixture, null, 2)}\n`, { flag: 'wx', mode: 0o600 });
        console.log(`Saved ${key}.json (${status})`);
      } catch {
        saved.delete(key);
        console.error('Could not write an OWA fixture.');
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
    });
    const page = await context.newPage();
    console.log(`Recording approved service.svc actions only. Output: ${out}`);
    try { await page.goto(`${origin}/owa/`, { waitUntil: 'commit', timeout: 15_000 }); }
    catch { console.warn('OWA did not load automatically. Use the Chromium address bar to retry.'); }
    await done;
    closing = true;
    await Promise.allSettled(jobs);
    console.log(`Capture ended: ${saved.size} fixture(s).`);
  } finally {
    await browser.close();
  }
}

main().catch(() => {
  console.error('Could not start Chromium or initialize the recorder.');
  process.exitCode = 1;
});
