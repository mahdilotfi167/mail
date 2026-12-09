import { z } from 'zod';
import { CODEX_AUTH } from '../config';
import { providerFetch, ProviderError } from '../network';

// Device handshake mirrors the public Codex CLI.
export const CODEX_CLIENT_ID = 'app_EMoamEEZ73f0CkXaXp7hrann';
// Pin to a released CLI version: /models filters models by minimum client version.
// https://github.com/openai/codex/releases/tag/rust-v0.174.0
export const CODEX_CLIENT_VERSION = '0.174.0';
export const CODEX_SESSION_KEY = 'owaagent:codex-session:v1';
export const CODEX_PENDING_KEY = 'owaagent:codex-pending:v1';
export const CODEX_STATUS_KEY = 'owaagent:codex-status:v1';
export const CODEX_ALARM = 'owaagent:codex-poll';

export type CodexStatus =
  | { phase: 'signed-out' }
  | { phase: 'pending'; userCode: string; expiresAt: number; intervalMs: number }
  | { phase: 'connected'; email?: string; plan?: string }
  | { phase: 'error'; error: string };

export interface CodexAccess {
  accessToken: string;
  accountId: string;
  loginId: string;
  revision: string;
}

export type CodexCommand =
  | { action: 'start' | 'poll' | 'cancel' | 'disconnect' | 'status' }
  | { action: 'access'; stale?: CodexRevision }
  | { action: 'reject'; stale: CodexRevision };

export type CodexRevision = Pick<CodexAccess, 'loginId' | 'revision'>;

export function authPost(path: string, body: Record<string, string>, signal?: AbortSignal) {
  const form = path === '/oauth/token';
  return providerFetch(`${CODEX_AUTH}${path}`, {
    method: 'POST', signal,
    headers: { 'Content-Type': form ? 'application/x-www-form-urlencoded' : 'application/json' },
    body: form ? new URLSearchParams(body) : JSON.stringify(body),
  }, { maxBytes: 256 * 1024 });
}

export const deviceGrantSchema = z.object({
  device_auth_id: z.string().min(1),
  user_code: z.string().min(1).optional(),
  usercode: z.string().min(1).optional(),
  interval: z.coerce.number().positive().optional(),
  expires_in: z.coerce.number().positive().optional(),
});

export const approvedGrantSchema = z.object({
  authorization_code: z.string().min(1),
  code_verifier: z.string().min(1),
});

const tokenSchema = z.object({
  id_token: z.string().min(1).optional(),
  access_token: z.string().min(1),
  refresh_token: z.string().min(1).optional(),
  expires_in: z.coerce.number().positive().optional(),
});

const claimsSchema = z.object({
  exp: z.number().positive().optional(),
  email: z.string().optional(),
  'https://api.openai.com/auth': z.object({
    chatgpt_account_id: z.string().regex(/^[\w-]+$/).optional(),
    chatgpt_plan_type: z.string().optional(),
  }).optional(),
  'https://api.openai.com/profile': z.object({ email: z.string().optional() }).optional(),
});

function displayClaims(jwt?: string) {
  try {
    const encoded = jwt?.split('.')[1];
    if (!encoded) return undefined;
    const binary = atob(encoded.replace(/-/g, '+').replace(/_/g, '/'));
    return claimsSchema.parse(JSON.parse(new TextDecoder().decode(Uint8Array.from(binary, char => char.charCodeAt(0)))));
  } catch {
    return undefined;
  }
}

export interface CodexCredentials extends CodexAccess {
  refreshToken: string;
  expiresAt: number;
  email?: string;
  plan?: string;
}

export function parseTokens(value: unknown, previous?: CodexCredentials): CodexCredentials {
  const tokens = tokenSchema.parse(value);
  // These are claims from the fixed TLS token endpoint, used for display and routing only.
  const id = displayClaims(tokens.id_token);
  const access = displayClaims(tokens.access_token);
  const idAuth = id?.['https://api.openai.com/auth'];
  const accessAuth = access?.['https://api.openai.com/auth'];
  const accountId = idAuth?.chatgpt_account_id ?? accessAuth?.chatgpt_account_id ?? previous?.accountId;
  const refreshToken = tokens.refresh_token ?? previous?.refreshToken;
  if (!accountId || !refreshToken || (previous && accountId !== previous.accountId)) throw new ProviderError('codexExchange');
  return {
    accessToken: tokens.access_token, refreshToken, accountId,
    loginId: previous?.loginId ?? crypto.randomUUID(), revision: crypto.randomUUID(),
    expiresAt: tokens.expires_in ? Date.now() + tokens.expires_in * 1000 : access?.exp ? access.exp * 1000 : Date.now() + 55 * 60_000,
    email: id?.email ?? access?.['https://api.openai.com/profile']?.email ?? previous?.email,
    plan: idAuth?.chatgpt_plan_type ?? accessAuth?.chatgpt_plan_type ?? previous?.plan,
  };
}

export async function oauthErrorCode(response: Response): Promise<string | undefined> {
  const body: unknown = await response.json().catch(() => undefined);
  const parsed = z.object({
    error: z.union([z.string(), z.object({ code: z.string().optional() })]).optional(),
    code: z.string().optional(),
  }).safeParse(body);
  if (!parsed.success) return;
  return typeof parsed.data.error === 'string' ? parsed.data.error : parsed.data.error?.code ?? parsed.data.code;
}
