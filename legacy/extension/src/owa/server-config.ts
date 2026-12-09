export const EXCHANGE_KEY = 'owaagent:exchange:v1';

export type ExchangeServer = { origin: string; revision: string };

export const isLoopback = (hostname: string) => ['localhost', '127.0.0.1', '[::1]'].includes(hostname);

export function normalizeExchangeURL(input: string): string {
  const value = input.trim();
  const authority = /^https?:\/\/([^/?#\\]+)/i.exec(value)?.[1];
  if (!authority || /[\s@]/u.test(authority) || /[\u0000-\u0020\\]/u.test(value)) throw new Error('Invalid Exchange URL');
  const url = new URL(value);
  if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) throw new Error('Invalid Exchange URL');
  // Pasted Outlook links may include a path, query, or fragment. Only persist the server origin.
  return url.origin;
}

export function parseExchangeServer(value: unknown): ExchangeServer | undefined {
  if (!value || typeof value !== 'object') return;
  const { origin, revision } = value as Partial<ExchangeServer>;
  if (typeof origin !== 'string' || typeof revision !== 'string' || !/^[\da-f-]{36}$/i.test(revision)) return;
  try { if (normalizeExchangeURL(origin) === origin) return { origin, revision }; } catch { /* Invalid stored value. */ }
}

// Chrome match patterns do not scope to a port; callers also compare the exact URL origin.
export const exchangePermission = (origin: string) => {
  const url = new URL(origin);
  return `${url.protocol}//${url.hostname}/*`;
};

export const isExchangePage = (url: string, origin: string) => {
  try {
    const parsed = new URL(url);
    return parsed.origin === origin && /^\/owa(?:\/|$)/i.test(parsed.pathname);
  } catch { return false; }
};

export async function savedExchangeServer() {
  return parseExchangeServer((await chrome.storage.local.get(EXCHANGE_KEY))[EXCHANGE_KEY]);
}
