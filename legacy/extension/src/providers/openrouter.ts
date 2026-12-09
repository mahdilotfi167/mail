import { OPENROUTER_BASE } from './config';
import { assertProviderAccess, providerFetch, ProviderError, rejectHTTP } from './network';

export function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export async function createPkce() {
  const verifier = base64url(crypto.getRandomValues(new Uint8Array(32)));
  const challenge = base64url(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))));
  return { verifier, challenge };
}

export function authorizeURL(callback: string, challenge: string, state: string) {
  const url = new URL('https://openrouter.ai/auth');
  url.search = new URLSearchParams({
    callback_url: callback, code_challenge: challenge, code_challenge_method: 'S256',
    key_label: 'AI Mail Agent', state,
  }).toString();
  return url.href;
}

export function callbackCode(result: string | undefined, callback: string, state: string) {
  if (!result) throw new ProviderError('oauth');
  const url = new URL(result);
  const expected = new URL(callback);
  const code = url.searchParams.get('code');
  if (url.origin !== expected.origin || url.pathname !== expected.pathname ||
      url.searchParams.get('state') !== state || url.searchParams.has('error') || !code) {
    throw new ProviderError('oauth');
  }
  return code;
}

export async function authorizeOpenRouter() {
  await assertProviderAccess('openrouter');
  const callback = chrome.identity.getRedirectURL('openrouter');
  const state = base64url(crypto.getRandomValues(new Uint8Array(32)));
  const { verifier, challenge } = await createPkce();
  const result = await chrome.identity.launchWebAuthFlow({ url: authorizeURL(callback, challenge, state), interactive: true });
  const code = callbackCode(result, callback, state);
  const response = await providerFetch(`${OPENROUTER_BASE}/auth/keys`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ code, code_verifier: verifier, code_challenge_method: 'S256' }),
  });
  rejectHTTP(response, 'oauth');
  const { key } = await response.json() as { key?: unknown };
  if (typeof key !== 'string' || !key) throw new ProviderError('oauth');
  return key;
}
