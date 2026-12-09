/**
 * Production Exchange sign-in helpers.
 *
 * These values are deliberately non-secret. Passwords and tokens never enter
 * the webview (PLAN-platform.md §5.1 and §8), so there is no password field or
 * credential helper here. The native runtime resolves the Exchange password
 * from the OS keychain after `connect_exchange` is dispatched.
 */

export type EwsEndpointCheck =
  | { ok: true; url: string }
  | { ok: false; reason: 'required' | 'invalid' | 'insecure' };

export function isMailboxAddress(value: string): boolean {
  return /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(value.trim());
}

/** Production EWS must use TLS; the local mock has its own loopback path. */
export function checkEwsEndpoint(value: string): EwsEndpointCheck {
  const trimmed = value.trim();
  if (!trimmed) return { ok: false, reason: 'required' };
  let endpoint: URL;
  try {
    endpoint = new URL(trimmed);
  } catch {
    return { ok: false, reason: 'invalid' };
  }
  if (endpoint.username || endpoint.password) return { ok: false, reason: 'invalid' };
  if (endpoint.protocol !== 'https:') return { ok: false, reason: 'insecure' };
  if (!endpoint.hostname) return { ok: false, reason: 'invalid' };
  return { ok: true, url: endpoint.toString() };
}

export interface ConnectExchangeInput {
  mailbox: string;
  endpoint: string;
  username: string;
  domain?: string;
}

/**
 * Build the non-secret `connect_exchange` fields. The native layer resolves the
 * NTLM password from the OS keychain; no credential or method field is sent.
 */
export function connectExchangeFields(input: ConnectExchangeInput) {
  const mailbox = input.mailbox.trim();
  const username = input.username.trim();
  const domain = input.domain?.trim();
  return {
    endpoint: input.endpoint.trim(),
    username,
    ...(domain ? { domain } : {}),
    ...(mailbox ? { mailbox } : {}),
  };
}
