import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CODEX_ALARM, CODEX_PENDING_KEY, CODEX_SESSION_KEY, CODEX_STATUS_KEY, type CodexCredentials } from '../src/providers/codex/protocol';
import { handleCodex, restoreCodexAlarm } from '../src/providers/codex/worker';

const fakeJwt = `header.${Buffer.from(JSON.stringify({ email: 'test@example.test', 'https://api.openai.com/auth': { chatgpt_account_id: 'account', chatgpt_plan_type: 'plus' } })).toString('base64url')}.signature`;
const tokenReply = () => Response.json({ id_token: fakeJwt, access_token: 'access-2', refresh_token: 'refresh-2', expires_in: 3600 });
const grantReply = () => Response.json({ device_auth_id: 'device-1', user_code: 'TEST-CODE', interval: '1' });
const approvalReply = () => Response.json({ authorization_code: 'code', code_verifier: 'pkce' });

let state: Record<string, unknown>;
const network = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();
const alarms = new Map<string, { periodInMinutes: number }>();

beforeEach(() => {
  state = {};
  network.mockReset();
  alarms.clear();
  let queue = Promise.resolve<unknown>(undefined);
  vi.stubGlobal('navigator', { locks: { request: (_name: string, callback: () => Promise<unknown>) => {
    const result = queue.then(callback);
    queue = result.catch(() => undefined);
    return result;
  } } });
  vi.stubGlobal('chrome', {
    storage: { local: {
      get: async (key: string) => ({ [key]: structuredClone(state[key]) }),
      set: async (patch: Record<string, unknown>) => Object.assign(state, structuredClone(patch)),
      remove: async (key: string) => { delete state[key]; },
      setAccessLevel: async () => undefined,
    } },
    permissions: { contains: async () => true },
    alarms: { create: async (name: string, alarm: { periodInMinutes: number }) => alarms.set(name, alarm), get: async (name: string) => alarms.get(name), clear: async (name: string) => alarms.delete(name) },
  });
  vi.stubGlobal('fetch', network);
  vi.useFakeTimers({ toFake: ['Date'] });
});

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

async function begin() {
  network.mockResolvedValueOnce(grantReply());
  await handleCodex({ action: 'start' });
  vi.setSystemTime(Date.now() + 1001);
}

describe('Codex device flow and refresh', () => {
  it('creates a display-safe pending status, restores the alarm, respects polling interval, then installs tokens', async () => {
    await begin();
    expect(await handleCodex({ action: 'status' })).toEqual({ phase: 'pending', userCode: 'TEST-CODE', expiresAt: expect.any(Number), intervalMs: 1000 });
    alarms.clear();
    await restoreCodexAlarm();
    expect(alarms.has(CODEX_ALARM)).toBe(true);
    network.mockResolvedValueOnce(Response.json({ error: 'authorization_pending' }, { status: 403 }));
    await handleCodex({ action: 'poll' });
    await handleCodex({ action: 'poll' });
    expect(network).toHaveBeenCalledTimes(2);
    vi.setSystemTime(Date.now() + 1001);
    network.mockResolvedValueOnce(approvalReply()).mockResolvedValueOnce(tokenReply());
    await handleCodex({ action: 'poll' });
    expect(network.mock.calls[3]?.[0]).toBe('https://auth.openai.com/oauth/token');
    expect(String(network.mock.calls[3]?.[1]?.body)).toContain('redirect_uri=https%3A%2F%2Fauth.openai.com%2Fdeviceauth%2Fcallback');
    expect(state[CODEX_PENDING_KEY]).toBeUndefined();
    expect(alarms.has(CODEX_ALARM)).toBe(false);
    expect(await handleCodex({ action: 'status' })).toEqual({ phase: 'connected', email: 'test@example.test', plan: 'plus' });
    expect(state[CODEX_SESSION_KEY]).toMatchObject({ refreshToken: 'refresh-2', accountId: 'account' });
  });

  it('does not install a token returned after cancellation', async () => {
    await begin();
    network.mockResolvedValueOnce(approvalReply());
    let reply!: (value: Response) => void;
    let started!: () => void;
    const inExchange = new Promise<void>(resolve => { started = resolve; });
    network.mockImplementationOnce(() => new Promise(resolve => { reply = resolve; started(); }));
    const polling = handleCodex({ action: 'poll' });
    await inExchange;
    await handleCodex({ action: 'cancel' });
    reply(tokenReply());
    await polling;
    expect(state[CODEX_STATUS_KEY]).toEqual({ phase: 'signed-out' });
    expect(state[CODEX_SESSION_KEY]).toBeUndefined();
    expect(state[CODEX_PENDING_KEY]).toBeUndefined();
  });

  it('expires a pending grant without a late poll', async () => {
    await begin();
    vi.setSystemTime(Date.now() + 15 * 60_000);
    await handleCodex({ action: 'poll' });
    expect(network).toHaveBeenCalledTimes(1);
    expect(state[CODEX_STATUS_KEY]).toEqual({ phase: 'error', error: 'Authorization code expired. Start again.' });
    expect(state[CODEX_PENDING_KEY]).toBeUndefined();
  });

  it('does not retry a possibly spent authorization code after a worker restart', async () => {
    await begin();
    state[CODEX_PENDING_KEY] = { ...state[CODEX_PENDING_KEY] as object, exchanging: true };
    await handleCodex({ action: 'poll' });
    expect(network).toHaveBeenCalledTimes(1);
    expect(state[CODEX_STATUS_KEY]).toEqual({ phase: 'error', error: 'Could not finish OpenAI authorization. Start again.' });
    expect(state[CODEX_PENDING_KEY]).toBeUndefined();
  });

  it('rotates tokens only once for concurrent 401s and discards a permanently refused session', async () => {
    state[CODEX_SESSION_KEY] = {
      accessToken: 'access-1', refreshToken: 'refresh-1', loginId: 'login', revision: 'old', accountId: 'account', expiresAt: Date.now() + 600_000,
    } satisfies CodexCredentials;
    const old = { loginId: 'login', revision: 'old' };
    network.mockResolvedValueOnce(tokenReply());
    const [one, two] = await Promise.all([handleCodex({ action: 'access', stale: old }), handleCodex({ action: 'access', stale: old })]);
    expect(one).toEqual(two);
    expect(one).toMatchObject({ accessToken: 'access-2' });
    expect(one).not.toHaveProperty('refreshToken');
    expect(network).toHaveBeenCalledTimes(1);
    await handleCodex({ action: 'reject', stale: old });
    expect(state[CODEX_SESSION_KEY]).toBeDefined();
    vi.setSystemTime(Date.now() + 3600_000);
    network.mockResolvedValueOnce(Response.json({ error: 'temporarily_unavailable' }, { status: 503 }));
    await expect(handleCodex({ action: 'access' })).rejects.toMatchObject({ code: 'network' });
    expect(state[CODEX_SESSION_KEY]).toBeDefined();
    network.mockResolvedValueOnce(Response.json({ error: 'invalid_grant' }, { status: 400 }));
    await expect(handleCodex({ action: 'access' })).rejects.toMatchObject({ code: 'codexSession' });
    expect(state[CODEX_SESSION_KEY]).toBeUndefined();
  });
});
