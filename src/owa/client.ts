import { MailboxError } from './protocol';

export type Json = Record<string, unknown>;
export const obj = (value: unknown): Json => value && typeof value === 'object' && !Array.isArray(value) ? value as Json : {};
export const str = (v: unknown) => typeof v === 'string' ? v : undefined;
export const num = (v: unknown) => typeof v === 'number' && Number.isFinite(v) ? v : undefined;
export const bool = (v: unknown) => typeof v === 'boolean' ? v : undefined;
export const records = (v: unknown) => Array.isArray(v) ? v.map(obj) : undefined;
export function array(v: unknown) {
  const entries = records(v);
  if (!entries) throw new MailboxError('response');
  return entries;
}
export const typed = (name: string, fields: Json = {}) => ({ ...fields, __type: `${name}:#Exchange` });
export const distinguished = (name: string) => typed('DistinguishedFolderId', { Id: name });
export const folderId = (id: string) => typed('FolderId', { Id: id });
export const target = (folder: Json) => typed('TargetFolderId', { [folder.__type === 'DistinguishedFolderId:#Exchange' ? 'DistinguishedFolderId' : 'FolderId']: folder });
export const itemId = ({ id, changeKey }: { id: string; changeKey?: string }) => typed('ItemId', { Id: id, ChangeKey: changeKey });
export const property = (FieldURI: string) => typed('PropertyUri', { FieldURI });
export const paging = (Offset: number, MaxEntriesReturned: number) => typed('IndexedPageView', { BasePoint: 'Beginning', Offset, MaxEntriesReturned });

const variants = {
  GetFolder: ['Exchange2013', 'header'], FindFolder: ['Exchange2013', 'header'], FindItem: ['Exchange2016', 'header'],
  GetItem: ['Exchange2015', 'header'], GetConversationItems: ['V2017_08_18', 'header'],
  FindPeople: ['Exchange2013', 'header'], GetCalendarView: ['V2017_08_18', 'header'],
  StartSearchSession: ['V2016_06_15', 'header'], ExecuteSearch: ['V2016_06_15', 'header'], EndSearchSession: ['V2016_06_15', 'header'],
  CreateItem: ['V2015_10_15', 'body'], SendItem: ['Exchange2013', 'body'], MoveItem: ['Exchange2013', 'body'],
  UpdateItem: ['Exchange2013', 'body'], GetAttachment: ['Exchange2013', 'header'],
  GetMailboxAutoReplyConfiguration: ['Exchange2013', 'header'], SetMailboxAutoReplyConfiguration: ['Exchange2013', 'body'],
} as const;
export type Action = keyof typeof variants;

// For calendar reads use UTC semantics only where explicitly requested. Do not silently use the wrong zone.
const windowsZones: Record<string, string> = {
  UTC: 'UTC', 'Etc/UTC': 'UTC', 'Etc/GMT': 'UTC', 'Asia/Tehran': 'Iran Standard Time',
  'Europe/London': 'GMT Standard Time', 'America/New_York': 'Eastern Standard Time',
};
export function windowsZone(zone: string) { return Object.hasOwn(windowsZones, zone) ? windowsZones[zone] : undefined; }
export function envelope(action: Action, fields: Json, timeZone: string) {
  return typed(`${action}JsonRequest`, {
    Header: typed('JsonRequestHeaders', { RequestServerVersion: variants[action][0],
      TimeZoneContext: typed('TimeZoneContext', { TimeZoneDefinition: typed('TimeZoneDefinitionType', { Id: timeZone }) }) }),
    Body: typed(`${action}Request`, fields),
  });
}

export async function boundedJson(response: Response, maxBytes: number) {
  if (!response.body) throw new MailboxError('response');
  if (Number(response.headers.get('content-length')) > maxBytes) {
    void response.body.cancel().catch(() => undefined);
    throw new MailboxError('limit');
  }
  const reader = response.body.getReader(), decoder = new TextDecoder();
  let bytes = 0, text = '';
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      if ((bytes += value.byteLength) > maxBytes) throw new MailboxError('limit');
      text += decoder.decode(value, { stream: true });
    }
    try { return JSON.parse(text + decoder.decode()) as unknown; }
    catch { throw new MailboxError('response'); }
  } finally { void reader.cancel().catch(() => undefined); }
}

function status(entry: Json, required: boolean) {
  if (!required && entry.ResponseClass === undefined && entry.ResponseCode === undefined) return;
  if (entry.ResponseClass === 'Warning' || entry.ResponseClass === 'Error' ||
      (typeof entry.ResponseCode === 'string' && entry.ResponseCode !== 'NoError')) throw new MailboxError('exchange');
  if (entry.ResponseClass !== 'Success' || entry.ResponseCode !== 'NoError') throw new MailboxError('response');
}

export function parseResponse(raw: unknown, optionalStatus = false) {
  const response = obj(raw), body = obj(response.Body);
  if (!Object.hasOwn(response, 'Body') || !response.Body || typeof response.Body !== 'object' || Array.isArray(response.Body)) throw new MailboxError('response');
  const messages = body.ResponseMessages === undefined ? undefined : array(obj(body.ResponseMessages).Items);
  status(body, !messages && !optionalStatus);
  if (messages && !messages.length) throw new MailboxError('response');
  messages?.forEach(message => status(message, true));
  const version = obj(obj(response.Header).ServerVersionInfo);
  const parts = ['MajorVersion', 'MinorVersion', 'MajorBuildNumber', 'MinorBuildNumber'].map(key => num(version[key]));
  return { entries: messages ?? [body], version: parts.every(part => part !== undefined) ? parts.join('.') : undefined,
    mock: obj(response.Header).MockMailbox === true };
}

export function canaryCookie(cookie: string) { return cookie.match(/(?:^|;\s*)x-owa-canary=([^;]+)/i)?.[1]; }

export function createClient(origin: string, getCanary: () => string, fetcher = fetch) {
  return async (action: Action, fields: Json, zone = 'UTC') => {
    const url = new URL('/owa/service.svc', origin);
    url.searchParams.set('action', action);
    const headers: Record<string, string> = { Action: action, 'Content-Type': 'application/json; charset=utf-8',
      'X-Requested-With': 'XMLHttpRequest', 'X-OWA-CANARY': getCanary() };
    const json = JSON.stringify(envelope(action, fields, zone));
    const inHeader = variants[action][1] === 'header';
    if (inHeader) {
      const encoded = encodeURIComponent(json);
      if (encoded.length > 7_000) throw new MailboxError('limit');
      headers['X-OWA-UrlPostData'] = encoded;
    }
    const sessionControl = action === 'StartSearchSession' || action === 'EndSearchSession';
    try {
      const response = await fetcher(url, { method: 'POST', credentials: 'same-origin', mode: 'same-origin',
        redirect: 'manual', cache: 'no-store', signal: AbortSignal.timeout(10_000), headers, body: inHeader ? undefined : json });
      if (response.type === 'opaqueredirect' || response.redirected || (response.status >= 300 && response.status < 400) ||
          response.status === 401 || response.status === 440) throw new MailboxError('signIn');
      if (response.status === 449) throw new MailboxError('canary');
      if (response.status === 429 || response.status === 503) throw new MailboxError('busy');
      if (!response.ok) throw new MailboxError('network');
      if (sessionControl && (response.status === 204 || response.headers.get('content-length') === '0')) return { entries: [{}] as Json[], version: undefined, mock: false };
      const contentType = response.headers.get('content-type') ?? '';
      if (/text\/html/i.test(contentType)) throw new MailboxError('signIn');
      if (!/\bjson\b/i.test(contentType)) throw new MailboxError('response');
      return parseResponse(await boundedJson(response, 2 * 1024 * 1024), sessionControl);
    } catch (error) {
      if (error instanceof MailboxError) throw error;
      throw new MailboxError('network');
    }
  };
}

export type OwaCall = ReturnType<typeof createClient>;
