import { createHash } from 'node:crypto';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CODEX_BASE, normalizeBaseURL, providerOrigins } from '../src/providers/config';
import { authorizeURL, callbackCode, createPkce } from '../src/providers/openrouter';
import { codexFetch, rewriteCodexBody } from '../src/providers/codex/client';
import { providerFetch } from '../src/providers/network';
import { listModels, testConnection, normalizeCatalog } from '../src/providers/registry';
import { catalogKey, providerKey, readSettings, saveCatalog } from '../src/storage/settings';
import { CODEX_CLIENT_VERSION } from '../src/providers/codex/protocol';

afterEach(() => vi.unstubAllGlobals());

describe('provider transport', () => {
  it('scopes permissions and validates the exact configured base', () => {
    expect(normalizeBaseURL('http://127.0.0.1:1234/v1/')).toBe('http://127.0.0.1:1234/v1');
    expect(providerOrigins('custom', 'http://127.0.0.1:1234/v1')).toEqual(['http://127.0.0.1/*']);
    for (const url of ['http://example.test', 'https://user:pass@example.test', 'https://example.test/v1?key=x', 'https://example.test/#', 'https://mail.example.test/owa']) {
      expect(() => normalizeBaseURL(url)).toThrow();
    }
  });

  it('omits cookies, refuses redirects, and enforces the byte cap on chunked bodies', async () => {
    const fetch = vi.fn(async () => new Response(new TextEncoder().encode('1234')));
    vi.stubGlobal('fetch', fetch);
    const result = await providerFetch('https://example.test', {}, { maxBytes: 3 });
    expect(fetch).toHaveBeenCalledWith('https://example.test', expect.objectContaining({ redirect: 'error', credentials: 'omit' }));
    await expect(result.text()).rejects.toMatchObject({ code: 'size' });
  });

  it('normalizes known catalog capabilities without guessing unknown ones', () => {
    expect(normalizeCatalog('codex', { models: [{ slug: 'x', display_name: 'X', context_window: 128 }, { slug: 'y', visibility: 'hide' }] })).toEqual([
      { id: 'x', name: 'X', contextWindow: 128, tools: undefined, description: undefined },
    ]);
    expect(normalizeCatalog('openrouter', { data: [{ id: 'no', supported_parameters: [] }, { id: 'yes', supported_parameters: ['tools'] }] })
      .map(row => [row.id, row.tools])).toEqual([['yes', true], ['no', false]]);
  });

  it('uses the current version for Codex discovery and reports an empty upstream catalog', async () => {
    vi.stubGlobal('chrome', {
      permissions: { contains: async () => true },
      runtime: { sendMessage: async () => ({ ok: true, value: { accessToken: 'token', accountId: 'account', loginId: 'login', revision: 'a' } }) },
    });
    const fetch = vi.fn(async (url: string, init: RequestInit) => {
      const { searchParams, pathname, origin } = new URL(url);
      expect(`${origin}${pathname}`).toBe(`${CODEX_BASE}/models`);
      expect(searchParams.get('client_version')).toBe('0.174.0');
      expect(new Headers(init.headers).get('chatgpt-account-id')).toBe('account');
      expect(new Headers(init.headers).get('version')).toBe(CODEX_CLIENT_VERSION);
      return Response.json({ models: [] });
    });
    vi.stubGlobal('fetch', fetch);
    await expect(listModels('codex')).rejects.toMatchObject({ code: 'codexEmptyCatalog' });
    expect(fetch).toHaveBeenCalledTimes(1);
    fetch.mockResolvedValueOnce(Response.json({ models: [
      { slug: 'gpt-6.2-sol', display_name: 'GPT-6.2 Sol', minimal_client_version: '0.166.0', visibility: 'list', context_window: 500000 },
    ] }));
    await expect(listModels('codex')).resolves.toMatchObject([{ id: 'gpt-6.2-sol', contextWindow: 500000 }]);
  });

  it('replaces stale Codex discovery cache without removing authorization or the saved model', async () => {
    const key = catalogKey('codex');
    const values: Record<string, unknown> = {
      [key]: { baseURL: '', models: [] },
      [providerKey('codex')]: { model: 'my-saved-model', baseURL: '', apiKey: '', savedAt: 1 },
    };
    const status = { phase: 'connected', plan: 'plus' };
    vi.stubGlobal('chrome', {
      storage: { local: { get: async () => values, set: async (change: object) => { Object.assign(values, change); } } },
      permissions: { contains: async () => true },
      runtime: { sendMessage: async () => ({ ok: true, value: status }) },
    });
    const first = await readSettings();
    expect(first.codex).toEqual(status);
    expect(first.profiles.codex.model).toBe('my-saved-model');
    expect(first.profiles.codex.catalog).toBeUndefined();
    const freshModels = [{ id: 'gpt-6.2-sol', name: 'GPT-6.2 Sol' }];
    await saveCatalog('codex', '', freshModels);
    await saveCatalog('codex', '', []);
    expect((await readSettings()).profiles.codex.catalog).toEqual(freshModels);
    expect(values[key]).toMatchObject({ clientVersion: CODEX_CLIENT_VERSION });
  });

  it('uses OpenRouter S256 PKCE and rejects mismatched callbacks', async () => {
    const { verifier, challenge } = await createPkce();
    expect(createHash('sha256').update(verifier).digest('base64url')).toBe(challenge);
    const callback = 'https://abcdef.chromiumapp.org/openrouter';
    const url = new URL(authorizeURL(callback, challenge, 'nonce'));
    expect(url.searchParams.get('code_challenge_method')).toBe('S256');
    expect(url.searchParams.get('state')).toBe('nonce');
    expect(url.searchParams.get('callback_url')).toBe(callback);
    expect(callbackCode(`${callback}?code=abc&state=nonce`, callback, 'nonce')).toBe('abc');
    for (const value of [`${callback}?code=abc&state=other`, `${callback}/foo?code=abc&state=nonce`, 'https://example.test/?code=abc&state=nonce']) {
      expect(() => callbackCode(value, callback, 'nonce')).toThrow();
    }
  });

  it('keeps only Responses-compatible settings and hoists system content', () => {
    expect(JSON.parse(rewriteCodexBody(JSON.stringify({
      model: 'gpt-test', temperature: 0.1, max_output_tokens: 100, instructions: 'Top level',
      previous_response_id: 'resp_old', store: true, stream: false,
      input: [{ role: 'developer', content: [{ type: 'input_text', text: 'System' }] }, { role: 'user', content: 'hi' }],
      tools: [{ type: 'function', name: 'connection_test' }],
    })))).toEqual({ model: 'gpt-test', store: false, stream: true, instructions: 'Top level\n\nSystem', input: [{ role: 'user', content: 'hi' }], tools: [{ type: 'function', name: 'connection_test' }], tool_choice: 'auto', parallel_tool_calls: false, include: [] });
  });

  it('sends Codex tokens only to its fixed endpoint and uses a single forced refresh on a 401', async () => {
    const sendMessage = vi.fn(async ({ command }) => ({ ok: true, value: {
      accessToken: command.stale ? 'new' : 'old', accountId: 'account', loginId: 'login', revision: command.stale ? 'b' : 'a',
    } }));
    vi.stubGlobal('chrome', { runtime: { sendMessage } });
    const fetch = vi.fn().mockResolvedValueOnce(new Response('', { status: 401 })).mockResolvedValueOnce(new Response('data: [DONE]\n\n'));
    vi.stubGlobal('fetch', fetch);
    const init = { method: 'POST', body: '{"model":"test"}' };
    expect(() => codexFetch('https://example.test/responses', init)).toThrow();
    expect(sendMessage).not.toHaveBeenCalled();
    await expect((await codexFetch(`${CODEX_BASE}/responses`, init)).text()).resolves.toContain('[DONE]');
    expect(sendMessage.mock.calls.map(([event]) => event.command)).toEqual([
      { action: 'access' }, { action: 'access', stale: { loginId: 'login', revision: 'a' } },
    ]);
    expect(fetch.mock.calls.map(([url, request]) => [url, request.headers.get('authorization'), request.headers.get('chatgpt-account-id')])).toEqual([
      [`${CODEX_BASE}/responses`, 'Bearer old', 'account'], [`${CODEX_BASE}/responses`, 'Bearer new', 'account'],
    ]);
  });

  it('streams both text and a typed function call through the Codex Responses SDK adapter', async () => {
    vi.stubGlobal('chrome', {
      storage: { local: { get: async () => ({ [providerKey('codex')]: { model: 'gpt-5.4', apiKey: '', baseURL: '', savedAt: 1 } }) } },
      permissions: { contains: async () => true },
      runtime: { sendMessage: async () => ({ ok: true, value: { accessToken: 'token', accountId: 'account', loginId: 'login', revision: 'a' } }) },
    });
    const request = vi.fn(async (url: string, init: RequestInit) => {
      expect(url).toBe(`${CODEX_BASE}/responses`);
      const body = JSON.parse(String(init.body));
      expect(body).toMatchObject({ stream: true, store: false, instructions: expect.any(String) });
      expect(body.max_output_tokens).toBeUndefined();
      const tool = { type: 'function_call', id: 'fc_test', name: 'connection_test', call_id: 'call_test', arguments: '' };
      const output = body.tools?.length ? [
        { type: 'response.output_item.added', output_index: 0, item: tool },
        { type: 'response.function_call_arguments.delta', item_id: tool.id, output_index: 0, delta: '{"word":"ok"}' },
        { type: 'response.output_item.done', output_index: 0, item: { ...tool, status: 'completed', arguments: '{"word":"ok"}' } },
      ] : [
        { type: 'response.output_item.added', output_index: 0, item: { type: 'message', id: 'msg_1' } },
        { type: 'response.output_text.delta', item_id: 'msg_1', output_index: 0, content_index: 0, delta: 'OK' },
        { type: 'response.output_item.done', output_index: 0, item: { type: 'message', id: 'msg_1', role: 'assistant', content: [{ type: 'output_text', text: 'OK', annotations: [] }] } },
      ];
      const events = [
        { type: 'response.created', response: { id: 'resp_1', model: 'gpt-5.4', created_at: 1700000000 } },
        ...output, { type: 'response.completed', response: { usage: { input_tokens: 8, output_tokens: 2, total_tokens: 10 } } },
      ];
      return new Response(events.map(event => `data: ${JSON.stringify(event)}\n\n`).join(''), { headers: { 'content-type': 'text/event-stream' } });
    });
    vi.stubGlobal('fetch', request);
    await expect(testConnection('codex')).resolves.toBeUndefined();
    expect(request).toHaveBeenCalledTimes(2);
  });

  it('uses the OpenRouter Chat Completions adapter only with the OpenRouter key', async () => {
    vi.stubGlobal('chrome', {
      storage: { local: { get: async () => ({ [providerKey('openrouter')]: { model: 'router/test', apiKey: 'router-key', baseURL: '', savedAt: 1 } }) } },
      permissions: { contains: async () => true },
    });
    const request = vi.fn(async (url: string, init: RequestInit) => {
      expect(url).toBe('https://openrouter.ai/api/v1/chat/completions');
      expect(new Headers(init.headers).get('authorization')).toBe('Bearer router-key');
      const body = JSON.parse(String(init.body));
      const tools = body.tools?.length;
      const chunk = (delta: unknown, finish_reason: string | null) => `data: ${JSON.stringify({
        id: 'router-test', model: 'router/test', created: 1700000000, object: 'chat.completion.chunk',
        choices: [{ index: 0, delta, finish_reason }],
      })}\n\n`;
      const delta = tools ? { tool_calls: [{ index: 0, id: 'call', type: 'function', function: { name: 'connection_test', arguments: '{"word":"ok"}' } }] } : { content: 'OK' };
      return new Response(chunk({ role: 'assistant', ...delta }, null) + chunk({}, tools ? 'tool_calls' : 'stop') + 'data: [DONE]\n\n', {
        headers: { 'content-type': 'text/event-stream' },
      });
    });
    vi.stubGlobal('fetch', request);
    await expect(testConnection('openrouter')).resolves.toBeUndefined();
    expect(request).toHaveBeenCalledTimes(2);
  });
});
