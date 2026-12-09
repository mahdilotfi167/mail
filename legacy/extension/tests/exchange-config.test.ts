import { afterEach, describe, expect, it, vi } from 'vitest';
import { connect, invoke } from '../src/owa/bridge';
import { exchangePermission, EXCHANGE_KEY, isExchangePage, normalizeExchangeURL, parseExchangeServer } from '../src/owa/server-config';
import { randomOwaId } from '../src/owa/random-id';

const origin = 'http://127.0.0.1:8787';
const server = { origin, revision: '6a6814c2-9d79-4632-8d75-3db5b8a2c6e7' };
const session = '08815753-5984-47f0-b256-6edd951551d6';
const tab = { id: 2, url: `${origin}/owa/`, active: false, lastAccessed: 0 };

function fixture() {
  const get = vi.fn(async (): Promise<Record<string, unknown>> => ({ [EXCHANGE_KEY]: server }));
  const query = vi.fn(async (): Promise<Array<Pick<chrome.tabs.Tab, 'id' | 'url' | 'active' | 'windowId' | 'lastAccessed'>>> => [{ ...tab, windowId: 1 }]);
  const getTab = vi.fn(async (id: number) => ({ ...tab, id }));
  const contains = vi.fn(async () => true);
  const executeScript = vi.fn(async () => [{ documentId: 'document-1' }]);
  const sendMessage = vi.fn(async () => ({ ok: true, value: { session, mailboxId: 'mock-inbox', mock: true } }));
  vi.stubGlobal('chrome', { storage: { local: { get } }, tabs: { query, get: getTab, sendMessage }, permissions: { contains }, scripting: { executeScript } });
  return { get, query, contains, executeScript, sendMessage };
}

afterEach(() => vi.unstubAllGlobals());

describe('Exchange URL and tab routing', () => {
  it('accepts HTTP and HTTPS and saves only the origin', () => {
    expect(normalizeExchangeURL(' https://MAIL.example.test:8443/owa/ ')).toBe('https://mail.example.test:8443');
    expect(normalizeExchangeURL('http://mail.example.test:8080/owa/mail?view=inbox#top')).toBe('http://mail.example.test:8080');
    expect(normalizeExchangeURL('http://localhost:8787')).toBe('http://localhost:8787');
    expect(normalizeExchangeURL('http://[::1]:8787/owa')).toBe('http://[::1]:8787');
    expect(exchangePermission(origin)).toBe('http://127.0.0.1/*');
    expect(parseExchangeServer(server)).toEqual(server);
    expect(parseExchangeServer(undefined)).toBeUndefined();
    expect(parseExchangeServer({ ...server, origin: 'http://example.test' })?.origin).toBe('http://example.test');
    expect(parseExchangeServer({ ...server, origin: 'ftp://example.test' })).toBeUndefined();
  });

  it('rejects credentials, malformed addresses and non-HTTP schemes', () => {
    for (const url of ['', 'mail.example.test', 'https://x@y.example.test', 'https://@x.example.test',
      'https:///owa', 'http://x.example.test:99999', 'https://x example.test', 'file:///owa/']) {
      expect(() => normalizeExchangeURL(url), url).toThrow();
    }
  });

  it('generates UUIDs when only getRandomValues is available, as on remote HTTP pages', () => {
    const getRandomValues = vi.fn((bytes: Uint8Array) => bytes.fill(255));
    vi.stubGlobal('crypto', { getRandomValues });
    expect(randomOwaId()).toBe('ffffffff-ffff-4fff-bfff-ffffffffffff');
    expect(getRandomValues).toHaveBeenCalledOnce();
  });

  it('requires both configuration and access before inspecting tabs', async () => {
    const { get, contains, query } = fixture();
    get.mockResolvedValueOnce({});
    contains.mockResolvedValueOnce(false);
    await expect(connect()).rejects.toMatchObject({ code: 'configure' });
    await expect(connect()).rejects.toMatchObject({ code: 'access' });
    expect(query).not.toHaveBeenCalled();
  });

  it('checks the exact port and rejects other pages on the granted host', async () => {
    const { query, executeScript, sendMessage } = fixture();
    const otherPort = { ...tab, id: 1, windowId: 1, active: true, url: 'http://127.0.0.1:8788/owa/' };
    const otherPath = { ...tab, id: 3, windowId: 1, active: true, url: `${origin}/anything` };
    expect(isExchangePage(`${origin}/owa/auth/logon.aspx`, origin)).toBe(true);
    query.mockResolvedValueOnce([otherPort, otherPath]);
    await expect(connect()).rejects.toMatchObject({ code: 'noTab' });
    expect(executeScript).not.toHaveBeenCalled();
    query.mockResolvedValueOnce([otherPort, otherPath, { ...tab, windowId: 1 }]);
    const result = await connect();
    expect(result).toMatchObject({ binding: { tabId: tab.id, documentId: 'document-1', origin, revision: server.revision, session, mailboxId: 'mock-inbox' }, mock: true });
    expect(sendMessage).toHaveBeenCalledWith(tab.id, expect.objectContaining({ action: 'health', origin }), { documentId: 'document-1' });
  });

  it('searches all windows and picks the most recently used matching Outlook tab', async () => {
    const { query } = fixture();
    query.mockResolvedValueOnce([
      { ...tab, windowId: 1, lastAccessed: 100, active: true },
      { ...tab, id: 4, windowId: 2, lastAccessed: 200 },
    ]);
    await expect(connect()).resolves.toMatchObject({ binding: { tabId: 4 } });
    expect(query).toHaveBeenCalledWith({ url: exchangePermission(origin) });
  });

  it('won’t send a bound write after the saved server changes', async () => {
    const { get, sendMessage } = fixture();
    const { binding } = await connect();
    get.mockResolvedValue({ [EXCHANGE_KEY]: { ...server, origin: 'https://new.example.test' } });
    await expect(invoke(binding, 'create_draft', { mode: 'new', subject: '', body: '' }, { timeZone: 'UTC' }, session))
      .rejects.toMatchObject({ code: 'stale' });
    expect(sendMessage).toHaveBeenCalledTimes(1);
  });
});
