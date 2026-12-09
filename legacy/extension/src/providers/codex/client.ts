import { CODEX_BASE } from '../config';
import { ERRORS, providerFetch, ProviderError, rejectHTTP, STREAM_LIMITS } from '../network';
import { CODEX_CLIENT_VERSION, type CodexAccess, type CodexCommand, type CodexRevision, type CodexStatus } from './protocol';

export async function codexCommand(command: { action: 'access'; stale?: CodexRevision }): Promise<CodexAccess>;
export async function codexCommand(command: { action: 'status' }): Promise<CodexStatus>;
export async function codexCommand(command: { action: 'start' | 'poll' | 'cancel' | 'disconnect' } | { action: 'reject'; stale: CodexRevision }): Promise<void>;
export async function codexCommand(command: CodexCommand) {
  const reply = await chrome.runtime.sendMessage({ type: 'owaagent:codex', command });
  if (reply?.ok === true) return reply.value;
  const message: unknown = reply?.error;
  throw new Error(typeof message === 'string' && Object.values<string>(ERRORS).includes(message) ? message : ERRORS.codexBackend);
}

export function rewriteCodexBody(raw: string): string {
  const body = JSON.parse(raw) as Record<string, unknown>;
  const instructions: string[] = typeof body.instructions === 'string' ? [body.instructions] : [];
  const input = Array.isArray(body.input) ? body.input.filter((item: { role?: string; content?: unknown } | null) => {
    if (item?.role !== 'system' && item?.role !== 'developer') return true;
    if (typeof item.content === 'string') instructions.push(item.content);
    else if (Array.isArray(item.content)) {
      for (const part of item.content) if (typeof part?.text === 'string') instructions.push(part.text);
    }
    return false;
  }) : typeof body.input === 'string' ? [{ role: 'user', content: body.input }] : [];
  // Allowlist request fields rather than forwarding incompatible Responses options.
  const { model, tools, tool_choice, parallel_tool_calls, reasoning, include, text } = body;
  return JSON.stringify({
    model, input, tools: tools ?? [], tool_choice: tool_choice ?? 'auto',
    parallel_tool_calls: parallel_tool_calls ?? false, reasoning, include: include ?? [], text,
    instructions: instructions.join('\n\n') || 'You are a helpful assistant.',
    store: false, stream: true,
  });
}

async function authenticatedCodexFetch(url: string, init: RequestInit, catalog = false) {
  init.signal?.throwIfAborted();
  const request = (session: CodexAccess) => {
    const headers = new Headers(init.headers);
    headers.set('Authorization', `Bearer ${session.accessToken}`);
    headers.set('ChatGPT-Account-Id', session.accountId);
    headers.set('OpenAI-Beta', 'responses=experimental');
    headers.set('originator', 'codex_cli_rs');
    headers.set('version', CODEX_CLIENT_VERSION);
    headers.set('Accept', catalog ? 'application/json' : 'text/event-stream');
    init.signal?.throwIfAborted();
    return providerFetch(url, { ...init, headers }, catalog ? undefined : STREAM_LIMITS);
  };
  const current = await codexCommand({ action: 'access' });
  let response = await request(current);
  if (response.status === 401) {
    void response.body?.cancel().catch(() => undefined);
    init.signal?.throwIfAborted();
    const { loginId, revision } = current;
    const refreshed = await codexCommand({ action: 'access', stale: { loginId, revision } });
    response = await request(refreshed);
    if (response.status === 401) {
      void response.body?.cancel().catch(() => undefined);
      await codexCommand({ action: 'reject', stale: { loginId: refreshed.loginId, revision: refreshed.revision } });
      throw new ProviderError('codexSession');
    }
  }
  rejectHTTP(response, 'codexBackend');
  return response;
}

export const codexFetch: typeof fetch = (input, init) => {
  const endpoint = `${CODEX_BASE}/responses`;
  if (String(input) !== endpoint || init?.method !== 'POST' || typeof init.body !== 'string') {
    throw new ProviderError('codexBackend');
  }
  return authenticatedCodexFetch(endpoint, { ...init, body: rewriteCodexBody(init.body) });
};

export function fetchCodexCatalog(signal?: AbortSignal) {
  return authenticatedCodexFetch(`${CODEX_BASE}/models?client_version=${CODEX_CLIENT_VERSION}`, { signal }, true);
}
