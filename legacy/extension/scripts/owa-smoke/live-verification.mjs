// Start only after sign-in and explicit handoff. Never print raw server data.
async function probe(tab, action, version, fields, marker = '', timeZone = 'UTC') {
  return tab.evaluate(async ({ action, version, fields, marker, timeZone }) => {
    if (location.origin !== 'https://email.bluteam.ir' || !/^\/owa\//.test(location.pathname)) return { code: 'wrong-page' };
    if (!['FindFolder', 'FindItem', 'GetItem', 'GetCalendarView', 'FindPeople', 'StartSearchSession', 'ExecuteSearch', 'EndSearchSession'].includes(action)) return { code: 'disallowed-action' };
    const canary = document.cookie.match(/(?:^|;\s*)x-owa-canary=([^;]+)/i)?.[1];
    if (!canary) return { code: 'canary-missing' };
    const payload = {
      __type: `${action}JsonRequest:#Exchange`,
      Header: { __type: 'JsonRequestHeaders:#Exchange', RequestServerVersion: version,
        TimeZoneContext: { __type: 'TimeZoneContext:#Exchange', TimeZoneDefinition: { __type: 'TimeZoneDefinitionType:#Exchange', Id: timeZone } } },
      Body: { __type: `${action}Request:#Exchange`, ...fields },
    };
    try {
      const response = await fetch(`/owa/service.svc?action=${action}`, { method: 'POST', credentials: 'same-origin',
        mode: 'same-origin', redirect: 'error', signal: AbortSignal.timeout(8_000), headers: {
          Action: action, 'Content-Type': 'application/json; charset=utf-8', 'X-Requested-With': 'XMLHttpRequest',
          'X-OWA-CANARY': canary, 'X-OWA-UrlPostData': encodeURIComponent(JSON.stringify(payload)),
        } });
      if (!response.ok) return { http: response.status };
      if (action === 'StartSearchSession' || action === 'EndSearchSession') {
        return { http: response.status };
      }
      const reader = response.body?.getReader();
      if (!reader) return { http: response.status, code: 'no-body' };
      let raw = '', size = 0;
      const decoder = new TextDecoder();
      try {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          size += value.byteLength;
          if (size > 128 * 1024) return { http: response.status, code: 'too-large' };
          raw += decoder.decode(value, { stream: true });
        }
      } finally { await reader.cancel().catch(() => {}); }
      const body = JSON.parse(raw + decoder.decode())?.Body;
      const entry = body?.ResponseMessages?.Items?.[0] ?? body;
      const success = entry?.ResponseClass === 'Success' && entry.ResponseCode === 'NoError';
      if (!success) return { http: response.status, success: false };
      if (action === 'FindFolder') return { http: response.status, success, folders: Array.isArray(entry.RootFolder?.Folders) ? entry.RootFolder.Folders.length : null,
        offset: Number.isSafeInteger(entry.RootFolder?.IndexedPagingOffset) ? entry.RootFolder.IndexedPagingOffset : null,
        lastPage: entry.RootFolder?.IncludesLastItemInRange === true };
      if (action === 'FindItem') return { http: response.status, success, items: Array.isArray(entry.RootFolder?.Items) ? entry.RootFolder.Items.length : null,
        marker: Boolean(marker) && Array.isArray(entry.RootFolder?.Items) && entry.RootFolder.Items.some((item) => item?.Subject === marker || item?.Preview?.includes?.(marker)),
        offset: Number.isSafeInteger(entry.RootFolder?.IndexedPagingOffset) ? entry.RootFolder.IndexedPagingOffset : null,
        lastPage: entry.RootFolder?.IncludesLastItemInRange === true };
      if (action === 'GetCalendarView') return { http: response.status, success, items: Array.isArray(entry.Items) ? entry.Items.length : null };
      if (action === 'FindPeople') return { http: response.status, success, hits: Array.isArray(entry.ResultSet) ? entry.ResultSet.length : null };
      if (action === 'ExecuteSearch') return { http: response.status, success,
        conversations: Array.isArray(entry.SearchResults?.Conversations) ? entry.SearchResults.Conversations.length : null,
        zero: entry.SearchResults?.SearchResultsCount === 0 };
      const item = entry.Items?.[0];
      const returnedBody = item?.UniqueBody ?? item?.Body ?? item?.NormalizedBody;
      const content = typeof returnedBody?.Value === 'string' ? returnedBody.Value : '';
      return { http: response.status, success, ordinary: item?.__type === 'Message:#Exchange', marker: Boolean(marker) && content.includes(marker) };
    } catch { return { code: 'network-or-invalid-response' }; }
  }, { action, version, fields, marker, timeZone });
}

const report = (label, result) => console.log(`OWA_S2_EXTRA ${label} ${JSON.stringify(result)}`);
const page = (offset, max) => ({ __type: 'IndexedPageView:#Exchange', BasePoint: 'Beginning', Offset: offset, MaxEntriesReturned: max });
const distinguished = (name) => ({ __type: 'DistinguishedFolderId:#Exchange', Id: name });
const isAction = (response, action) => {
  const url = new URL(response.url());
  return url.origin === 'https://email.bluteam.ir' && url.pathname === '/owa/service.svc' && url.searchParams.get('action') === action;
};

async function nativeRequest(response) {
  const header = await response.request().headerValue('x-owa-urlpostdata');
  const payload = header ?? response.request().postData();
  if (!payload || payload.length > 12_000) return null;
  try { return JSON.parse(payload.startsWith('{') ? payload : decodeURIComponent(payload)); }
  catch { return null; }
}

async function checkCalendar(tab) {
  const destination = tab.getByRole('button', { name: /^(Calendar|تقویم)$/i }).or(tab.getByRole('link', { name: /^(Calendar|تقویم)$/i }))
    .or(tab.locator('[title="Calendar" i], a[href*="path=/calendar"]')).filter({ visible: true });
  const pending = tab.waitForResponse((response) => isAction(response, 'GetCalendarView'), { timeout: 6_000 }).catch(() => null);
  if (await destination.count() === 1) await destination.click({ timeout: 5_000 });
  else {
    await tab.goto('https://email.bluteam.ir/owa/#path=/calendar', { waitUntil: 'domcontentloaded', timeout: 6_000 });
    await tab.reload({ waitUntil: 'domcontentloaded', timeout: 8_000 });
  }
  const response = await pending;
  if (!response) return report('calendar-native', { observed: false });
  report('calendar-native', { http: response.status() });
  if (!response.ok()) return;
  const request = await nativeRequest(response);
  const timeZone = request?.Header?.TimeZoneContext?.TimeZoneDefinition?.Id;
  const { RangeStart, RangeEnd } = request?.Body ?? {};
  const date = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?$/;
  if (typeof timeZone !== 'string' || !/^[A-Za-z0-9 /_+()-]{1,80}$/.test(timeZone) || !date.test(RangeStart) || !date.test(RangeEnd)) {
    return report('calendar-range', { recognized: false });
  }
  report('calendar-range', { additionalFieldCount: Object.keys(request.Body).filter((key) => !['__type', 'RangeStart', 'RangeEnd'].includes(key)).length,
    utc: timeZone === 'UTC' });
  const { __type, ...calendarFields } = request.Body;
  const knownFields = ['FolderId', 'FolderIds', 'CalendarId', 'CalendarIds', 'CalendarFolderId', 'CalendarFolderIds', 'SharedFolderIds', 'ReturnItemIds', 'RequestedCalendars', 'Calendars'];
  const selector = calendarFields.CalendarId;
  const knownTypes = ['FolderId:#Exchange', 'TargetFolderId:#Exchange', 'DistinguishedFolderId:#Exchange', 'ItemId:#Exchange'];
  report('calendar-selector-shape', { knownFields: knownFields.filter((key) => Object.hasOwn(calendarFields, key)),
    type: knownTypes.includes(selector?.__type) ? selector.__type : null,
    childType: Object.values(selector ?? {}).find((part) => knownTypes.includes(part?.__type))?.__type ?? null });
  report('calendar-with-native-selector', await probe(tab, 'GetCalendarView', 'V2017_08_18', calendarFields, '', timeZone));
}

async function checkPeople(tab) {
  const pending = tab.waitForResponse((response) => isAction(response, 'FindPeople') && response.ok(), { timeout: 6_000 }).catch(() => null);
  await tab.goto('https://email.bluteam.ir/owa/#path=/people', { waitUntil: 'domcontentloaded', timeout: 6_000 });
  const response = await pending;
  if (!response) return report('people-native', { observed: false });
  const native = await nativeRequest(response);
  const folder = native?.Body?.ParentFolderId;
  const zone = native?.Header?.TimeZoneContext?.TimeZoneDefinition?.Id;
  const pick = (obj) => obj && typeof obj === 'object' && !Array.isArray(obj) ? Object.values(obj) : [];
  const types = ['AddressListId:#Exchange', 'FolderId:#Exchange', 'DistinguishedFolderId:#Exchange'];
  const inner = pick(folder).find((value) => types.includes(value?.__type));
  report('people-native', { http: response.status(), selector: types.includes(inner?.__type) ? inner.__type : null });
  if (!inner || typeof zone !== 'string' || !/^[A-Za-z0-9 /_+()-]{1,80}$/.test(zone)) return;
  report('people-constructed-no-hit', await probe(tab, 'FindPeople', 'Exchange2013', {
    ParentFolderId: folder, QueryString: 'OWA-S2-SYNTHETIC-READ-8472', IndexedPageItemView: page(0, 3),
    PersonaShape: { __type: 'PersonaResponseShape:#Exchange', BaseShape: 'Default' },
  }, '', zone));
}

export async function verify({ tab, diag }) {
  await diag.locator('#run').click({ timeout: 5_000 });
  await diag.waitForSelector('#status[data-result]', { timeout: 15_000 });
  if (await diag.locator('#status').getAttribute('data-result') !== 'connected') return;
  if (new URL(tab.url()).origin !== 'https://email.bluteam.ir') return;
  try { await checkCalendar(tab); } catch { report('calendar-navigation', { completed: false }); }
  try { await checkPeople(tab); } catch { report('people-navigation', { completed: false }); }
  if (!/#path=\/mail\b/.test(new URL(tab.url()).hash)) {
    await tab.goto('https://email.bluteam.ir/owa/#path=/mail', { waitUntil: 'domcontentloaded', timeout: 6_000 });
  }
  await tab.reload({ waitUntil: 'domcontentloaded', timeout: 8_000 });
  const inbox = distinguished('inbox');
  const tree = {
    FolderShape: { __type: 'FolderResponseShape:#Exchange', BaseShape: 'Default' },
    ParentFolderIds: [distinguished('msgfolderroot')], Traversal: 'Deep',
  };
  const folders = await probe(tab, 'FindFolder', 'Exchange2013', { ...tree, Paging: page(0, 10) });
  report('folder-tree-first-page', folders);
  let folderPage = folders;
  for (let n = 1, previousOffset = 0; n < 6 && folderPage.success && folderPage.offset > previousOffset && !folderPage.lastPage; n++) {
    previousOffset = folderPage.offset;
    folderPage = await probe(tab, 'FindFolder', 'Exchange2013', { ...tree, Paging: page(previousOffset, 10) });
    report('folder-tree-next-page', folderPage);
  }
  report('folder-tree-termination', { observed: folderPage.success && folderPage.lastPage });
  const listFields = {
    ItemShape: { __type: 'ItemResponseShape:#Exchange', BaseShape: 'IdOnly' },
    ParentFolderIds: [inbox], Traversal: 'Shallow',
  };
  const first = await probe(tab, 'FindItem', 'Exchange2016', { ...listFields, Paging: page(0, 1) });
  report('inbox-first-page', first);
  if (first.success && first.offset > 0 && !first.lastPage) {
    report('inbox-next-page', await probe(tab, 'FindItem', 'Exchange2016', { ...listFields, Paging: page(first.offset, 1) }));
  }
  const marker = 'OWA-S2-SYNTHETIC-READ-8472';
  const input = tab.locator('input:is([aria-label*="search" i], [title*="search" i], [placeholder*="search" i], [type="search"], [role="searchbox"], [id*="search" i], [class*="search" i], [aria-label*="جستجو"], [aria-label*="جست‌وجو"])').filter({ visible: true });
  const sessionStarted = tab.waitForResponse((response) => isAction(response, 'StartSearchSession'), { timeout: 12_000 }).catch(() => null);
  if (!await input.count()) {
    const search = tab.locator('button[aria-label*="search" i], button[aria-label*="جستجو"], button[aria-label*="جست‌وجو"]').filter({ visible: true });
    const target = search.or(input).first();
    try { await target.waitFor({ state: 'visible', timeout: 6_000 }); }
    catch { report('search-entry', { available: false }); return; }
    if (!await input.count() && await search.count() === 1) await search.click({ timeout: 5_000 });
  }
  try { await input.first().waitFor({ state: 'visible', timeout: 5_000 }); }
  catch { report('search-input', { available: false }); return; }
  if (await input.count() !== 1) {
    console.log('OWA_S2_HANDOFF search-ambiguous');
    return;
  }
  const nativeSearch = tab.waitForResponse(async (response) => {
    const url = new URL(response.url());
    if (url.origin !== 'https://email.bluteam.ir' || url.pathname !== '/owa/service.svc' || url.searchParams.get('action') !== 'ExecuteSearch') return false;
    if (!response.ok()) return true;
    const body = await response.json().catch(() => null);
    return Boolean(body?.Body?.SearchResults);
  }, { timeout: 8_000 }).catch(() => null);
  await input.fill(`subject:"${marker}"`, { timeout: 5_000 });
  await input.press('Enter', { timeout: 5_000 });
  const response = await nativeSearch;
  if (!response) {
    console.log('OWA_S2_HANDOFF native-search-not-observed');
    return;
  }
  console.log(`OWA_S2_HANDOFF native-search-http ${response.status()}`);
  if (!response.ok()) return;
  const data = await response.json();
  const results = data?.Body?.SearchResults;
  const candidates = Array.isArray(results?.Conversations) ? results.Conversations : [];
  const items = Array.isArray(results?.Items) ? results.Items : [];
  const matches = [...candidates, ...items].filter((item) =>
    [item?.Subject, item?.NormalizedSubject, item?.ConversationTopic, item?.Topic].includes(marker) ||
    (typeof item?.Preview === 'string' && item.Preview.includes(marker)));
  const reportedZero = results?.SearchResultsCount === 0;
  console.log(`OWA_S2_HANDOFF native-search-conversations ${candidates.length} items ${items.length} synthetic-matches ${matches.length} server-count-zero ${reportedZero}`);
  const searchRequest = await nativeRequest(response);
  const session = await sessionStarted;
  if (session?.ok()) {
    const request = await nativeRequest(session);
    const body = await session.json().catch(() => null);
    const id = searchRequest?.Body?.SearchSessionId;
    const knownFields = ['ApplicationId', 'SearchSessionId', 'SearchSessionID', 'SearchScope', 'MailboxScope', 'Query', 'SearchRefiners', 'SortOrder'];
    report('start-search-session', { http: session.status(), requestFields: knownFields.filter((field) => Object.hasOwn(request?.Body ?? {}, field)),
      matchesExecution: typeof id === 'string' && [request?.Body?.SearchSessionId, request?.Body?.SearchSessionID, body?.Body?.SearchSessionId, body?.Body?.SearchSessionID].includes(id),
      headerPayload: Boolean(await session.request().headerValue('x-owa-urlpostdata')) });
    const startZone = request?.Header?.TimeZoneContext?.TimeZoneDefinition?.Id;
    const executeZone = searchRequest?.Header?.TimeZoneContext?.TimeZoneDefinition?.Id;
    const startVersion = request?.Header?.RequestServerVersion;
    const executeVersion = searchRequest?.Header?.RequestServerVersion;
    const supportedVersion = (version) => typeof version === 'string' && /^(?:Exchange20\d{2}|V20\d{2}_\d{2}_\d{2})$/.test(version);
    const validZone = (zone) => typeof zone === 'string' && /^[A-Za-z0-9 /_+()-]{1,80}$/.test(zone);
    if (matches.length === 1 && typeof id === 'string' && id === request?.Body?.SearchSessionId &&
        /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(id) &&
        supportedVersion(startVersion) && supportedVersion(executeVersion) && validZone(startZone) && validZone(executeZone)) {
      const { __type: _startType, ...startFields } = request.Body;
      const { __type: _executeType, ...executeFields } = searchRequest.Body;
      const newSession = crypto.randomUUID();
      const started = await probe(tab, 'StartSearchSession', startVersion, { ...startFields, SearchSessionId: newSession }, '', startZone);
      report('constructed-start-search', started);
      if (started.http === 200) {
        try {
          report('constructed-execute-search', await probe(tab, 'ExecuteSearch', executeVersion,
            { ...executeFields, SearchSessionId: newSession }, '', executeZone));
        } finally {
          report('constructed-end-search', await probe(tab, 'EndSearchSession', startVersion,
            { ApplicationId: startFields.ApplicationId, SearchSessionId: newSession }, '', startZone));
        }
      }
    } else report('constructed-search-session', { attempted: false });
  } else {
    report('start-search-session', { observed: Boolean(session), http: session?.status() ?? null });
  }

  // Open only the uniquely identifiable test message, not the top search result.
  const subject = tab.getByText(marker, { exact: true }).filter({ visible: true });
  try { await subject.first().waitFor({ state: 'visible', timeout: 5_000 }); }
  catch { console.log('OWA_S2_HANDOFF synthetic-subject-not-visible'); return; }
  if (await subject.count() !== 1) {
    console.log('OWA_S2_HANDOFF synthetic-subject-ambiguous');
    return;
  }
  const knownIds = new Set(matches.map((item) => item?.ConversationId?.Id).filter((id) => typeof id === 'string'));
  const nativeRead = tab.waitForResponse(async (reply) => {
    const url = new URL(reply.url());
    if (url.origin !== 'https://email.bluteam.ir' || url.pathname !== '/owa/service.svc' ||
        url.searchParams.get('action') !== 'GetConversationItems' || !reply.ok()) return false;
    const body = await reply.json().catch(() => null);
    const messages = body?.Body?.ResponseMessages?.Items;
    return Array.isArray(messages) && messages.some(({ Conversation, ResponseClass }) =>
      ResponseClass === 'Success' && Conversation && (
        knownIds.has(Conversation.ConversationId?.Id) ||
        Conversation.ConversationNodes?.some((node) => node?.Items?.some((item) => item?.Subject === marker))));
  }, { timeout: 8_000 }).catch(() => null);
  await subject.click({ timeout: 5_000 });
  const read = await nativeRead;
  if (!read) {
    console.log('OWA_S2_HANDOFF native-synthetic-read-not-observed');
    return;
  }
  console.log('OWA_S2_HANDOFF native-synthetic-read 200');
  const readData = await read.json();
  const conversation = readData?.Body?.ResponseMessages?.Items?.[0]?.Conversation;
  const conversationId = conversation?.ConversationId?.Id;
  const testItem = conversation?.ConversationNodes?.flatMap((node) => node?.Items ?? [])
    .find((item) => item?.Subject === marker && item?.__type === 'Message:#Exchange');
  if (typeof testItem?.ItemId?.Id === 'string') {
    const itemFields = {
      ItemShape: { __type: 'ItemResponseShape:#Exchange', BaseShape: 'IdOnly' },
      ItemIds: [{ __type: 'ItemId:#Exchange', Id: testItem.ItemId.Id }], InternetMessageId: null,
    };
    const idOnly = await probe(tab, 'GetItem', 'Exchange2015', itemFields);
    report('ordinary-get-item-id-only', idOnly);
    if (idOnly.success) report('ordinary-get-item-body', await probe(tab, 'GetItem', 'Exchange2015', {
      ...itemFields,
      ItemShape: { ...itemFields.ItemShape, BodyType: 'HTML', FilterHtmlContent: true,
        AdditionalProperties: [{ __type: 'PropertyUri:#Exchange', FieldURI: 'Body' }] },
    }, marker));
  } else report('synthetic-item-id', { available: false });
  const payload = await read.request().headerValue('x-owa-urlpostdata');
  if (!payload || payload.length > 12_000) {
    console.log('OWA_S2_HANDOFF native-synthetic-payload-unavailable');
    return;
  }
  await diag.locator('#conversation-payload').fill(payload, { timeout: 5_000 });
  await diag.locator('#run-conversation').click({ timeout: 5_000 });
  await diag.waitForSelector('#status[data-result]', { timeout: 15_000 });
  if (typeof conversationId !== 'string' || await diag.locator('#status').getAttribute('data-result') !== 'conversation-ok') return;

  const native = JSON.parse(payload.startsWith('{') ? payload : decodeURIComponent(payload));
  const shapeName = 'ItemPart';
  const nativeZone = native?.Header?.TimeZoneContext?.TimeZoneDefinition?.Id;
  report('native-shape', { itemPart: native?.Body?.ShapeName === shapeName,
    hasAdditionalProperties: Array.isArray(native?.Body?.ItemShape?.AdditionalProperties),
    nativeZoneIsUtc: nativeZone === 'UTC' });
  const independent = {
    __type: 'GetConversationItemsJsonRequest:#Exchange',
    Header: { __type: 'JsonRequestHeaders:#Exchange', RequestServerVersion: 'V2017_08_18',
      TimeZoneContext: { __type: 'TimeZoneContext:#Exchange', TimeZoneDefinition: { __type: 'TimeZoneDefinitionType:#Exchange', Id: 'UTC' } } },
    Body: { __type: 'GetConversationItemsRequest:#Exchange',
      Conversations: [{ __type: 'ConversationRequestType:#Exchange', ConversationId: { __type: 'ItemId:#Exchange', Id: conversationId }, SyncState: '' }],
      ItemShape: { __type: 'ItemResponseShape:#Exchange', BaseShape: 'IdOnly', FilterHtmlContent: true, MaximumBodySize: 16384 },
      ShapeName: shapeName, SortOrder: 'DateOrderDescending', MaxItemsToReturn: 1 },
  };
  console.log('OWA_S2_EXTRA independent-conversation-start');
  await diag.locator('#conversation-payload').fill(JSON.stringify(independent), { timeout: 5_000 });
  await diag.locator('#run-conversation').click({ timeout: 5_000 });
  await diag.waitForSelector('#status[data-result]', { timeout: 15_000 });
}
