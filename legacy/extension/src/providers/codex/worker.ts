import { assertProviderAccess, errorKey, ProviderError, type ProviderErrorCode } from '../network';
import {
  approvedGrantSchema, authPost, CODEX_ALARM, CODEX_CLIENT_ID, CODEX_PENDING_KEY,
  CODEX_SESSION_KEY, CODEX_STATUS_KEY, deviceGrantSchema, oauthErrorCode, parseTokens,
  type CodexCommand, type CodexCredentials, type CodexRevision, type CodexStatus,
} from './protocol';
import { CODEX_AUTH } from '../config';

interface PendingGrant {
  loginId: string;
  deviceId: string;
  userCode: string;
  expiresAt: number;
  nextPollAt: number;
  intervalMs: number;
  exchanging?: boolean;
}

const storage = () => chrome.storage.local;
const locked = <T>(fn: () => Promise<T>) => navigator.locks.request('owaagent:codex-state', fn);
const get = async <T>(key: string) => (await storage().get(key))[key] as T | undefined;
const setStatus = (status: CodexStatus) => storage().set({ [CODEX_STATUS_KEY]: status });
let deviceRequest: AbortController | undefined;
let pollingLogin: string | undefined;
let pollFlight: Promise<void> | undefined;

async function finishPending(status: CodexStatus) {
  await storage().remove(CODEX_PENDING_KEY);
  await setStatus(status);
  await chrome.alarms.clear(CODEX_ALARM);
}

const connectedStatus = (session: CodexCredentials): CodexStatus => ({ phase: 'connected', email: session.email, plan: session.plan });

async function start() {
  if (deviceRequest) return;
  const controller = new AbortController();
  deviceRequest = controller;
  try {
    await assertProviderAccess('codex');
    await storage().setAccessLevel({ accessLevel: 'TRUSTED_CONTEXTS' });
    if (await get<PendingGrant>(CODEX_PENDING_KEY) || await get<CodexCredentials>(CODEX_SESSION_KEY)) return;
    const response = await authPost('/api/accounts/deviceauth/usercode', { client_id: CODEX_CLIENT_ID }, controller.signal);
    if (!response.ok) {
      void response.body?.cancel().catch(() => undefined);
      throw new ProviderError('codexDevice');
    }
    const grant = deviceGrantSchema.parse(await response.json());
    const userCode = grant.user_code ?? grant.usercode;
    if (!userCode) throw new ProviderError('codexDevice');
    const intervalMs = Math.max(1000, (grant.interval ?? 5) * 1000);
    const expiresAt = Date.now() + Math.min(grant.expires_in ?? 900, 900) * 1000;
    await locked(async () => {
      if (controller.signal.aborted) return;
      await chrome.alarms.create(CODEX_ALARM, { periodInMinutes: 0.5 });
      await storage().set({
        [CODEX_PENDING_KEY]: { loginId: crypto.randomUUID(), deviceId: grant.device_auth_id, userCode, intervalMs, expiresAt, nextPollAt: Date.now() + intervalMs } satisfies PendingGrant,
        [CODEX_STATUS_KEY]: { phase: 'pending', userCode, expiresAt, intervalMs } satisfies CodexStatus,
      });
    });
  } catch (error) {
    await locked(async () => {
      if (!controller.signal.aborted) await finishPending({ phase: 'error', error: errorKey(error, 'codexDevice') });
    });
  } finally {
    if (deviceRequest === controller) deviceRequest = undefined;
  }
}

async function cancel(disconnect: boolean) {
  const cancelledLogin = pollingLogin;
  deviceRequest?.abort();
  await locked(async () => {
    let session = await get<CodexCredentials>(CODEX_SESSION_KEY);
    if (disconnect || (cancelledLogin && session?.loginId === cancelledLogin)) {
      await storage().remove(CODEX_SESSION_KEY);
      session = undefined;
    }
    await finishPending(session ? connectedStatus(session) : { phase: 'signed-out' });
  });
}

async function pollDevice() {
  if (deviceRequest) return;
  const controller = new AbortController();
  deviceRequest = controller;
  const pending = await locked(async () => {
    const saved = await get<PendingGrant>(CODEX_PENDING_KEY);
    if (controller.signal.aborted || !saved) return;
    if (saved.exchanging) {
      // The worker restarted mid-exchange. The code may have been used already.
      const session = await get<CodexCredentials>(CODEX_SESSION_KEY);
      await finishPending(session?.loginId === saved.loginId ? connectedStatus(session) : {
        phase: 'error', error: new ProviderError('codexExchange').message,
      });
      return;
    }
    if (Date.now() >= saved.expiresAt) {
      await finishPending({ phase: 'error', error: new ProviderError('codexExpired').message });
      return;
    }
    if (saved.nextPollAt > Date.now()) return;
    pollingLogin = saved.loginId;
    await storage().set({ [CODEX_PENDING_KEY]: { ...saved, nextPollAt: Date.now() + saved.intervalMs } });
    return saved;
  }).catch((error: unknown) => {
    deviceRequest = undefined;
    pollingLogin = undefined;
    throw error;
  });
  if (!pending || controller.signal.aborted) { deviceRequest = undefined; pollingLogin = undefined; return; }
  let exchanging = false;

  const commit = (fn: () => Promise<void>) => locked(async () => {
    const saved = await get<PendingGrant>(CODEX_PENDING_KEY);
    if (controller.signal.aborted || saved?.loginId !== pending.loginId) return;
    if (Date.now() >= pending.expiresAt) {
      await finishPending({ phase: 'error', error: new ProviderError('codexExpired').message });
      return;
    }
    await fn();
    return true;
  });
  const fail = async (code: ProviderErrorCode) => {
    await commit(() => finishPending({ phase: 'error', error: new ProviderError(code).message }));
  };

  try {
    await assertProviderAccess('codex');
    const response = await authPost('/api/accounts/deviceauth/token', {
      device_auth_id: pending.deviceId, user_code: pending.userCode,
    }, controller.signal);
    if (!response.ok) {
      const code = await oauthErrorCode(response);
      if (code === 'access_denied') return await fail('codexDenied');
      if (code === 'expired_token') return await fail('codexExpired');
      if (code === 'slow_down' || response.status === 429) {
        const intervalMs = pending.intervalMs + 5000;
        await commit(async () => storage().set({
          [CODEX_PENDING_KEY]: { ...pending, intervalMs, nextPollAt: Date.now() + intervalMs },
          [CODEX_STATUS_KEY]: { phase: 'pending', userCode: pending.userCode, expiresAt: pending.expiresAt, intervalMs } satisfies CodexStatus,
        }));
        return;
      }
      if (code === 'authorization_pending' || response.status === 403 || response.status === 404) return;
      if (response.status >= 500) throw new ProviderError('network');
      return await fail('codexExchange');
    }
    exchanging = true;
    const grant = approvedGrantSchema.parse(await response.json());
    const shouldExchange = await commit(async () => storage().set({ [CODEX_PENDING_KEY]: { ...pending, exchanging: true } satisfies PendingGrant }));
    if (!shouldExchange || controller.signal.aborted) return;
    // The authorization code is single-use. Do not retry an uncertain exchange.
    const tokens = await authPost('/oauth/token', {
      grant_type: 'authorization_code', client_id: CODEX_CLIENT_ID,
      redirect_uri: `${CODEX_AUTH}/deviceauth/callback`,
      code: grant.authorization_code, code_verifier: grant.code_verifier,
    }, controller.signal);
    if (!tokens.ok) {
      void tokens.body?.cancel().catch(() => undefined);
      return await fail('codexExchange');
    }
    const session = { ...parseTokens(await tokens.json()), loginId: pending.loginId };
    await commit(async () => {
      await storage().set({ [CODEX_SESSION_KEY]: session, [CODEX_STATUS_KEY]: connectedStatus(session) });
      await storage().remove(CODEX_PENDING_KEY);
      await chrome.alarms.clear(CODEX_ALARM);
    });
  } catch (error) {
    if (controller.signal.aborted) return;
    if (exchanging) await fail('codexExchange');
    else if (error instanceof ProviderError && error.code === 'permission') await fail('permission');
    else throw error;
  } finally {
    if (deviceRequest === controller) { deviceRequest = undefined; pollingLogin = undefined; }
  }
}

export function pollCodex() {
  return pollFlight ??= pollDevice().finally(() => { pollFlight = undefined; });
}

export async function restoreCodexAlarm() {
  await locked(async () => {
    if (await get<PendingGrant>(CODEX_PENDING_KEY) && !await chrome.alarms.get(CODEX_ALARM)) {
      await chrome.alarms.create(CODEX_ALARM, { periodInMinutes: 0.5 });
    }
  });
}

async function expireSession() {
  await storage().remove(CODEX_SESSION_KEY);
  await setStatus({ phase: 'error', error: new ProviderError('codexSession').message });
}

function rejectAccess(stale: CodexRevision) {
  return locked(async () => {
    const session = await get<CodexCredentials>(CODEX_SESSION_KEY);
    if (session?.loginId === stale.loginId && session?.revision === stale.revision) await expireSession();
  });
}

function access(stale?: CodexRevision) {
  return locked(async () => {
    await assertProviderAccess('codex');
    let session = await get<CodexCredentials>(CODEX_SESSION_KEY);
    if (!session || (stale && session.loginId !== stale.loginId)) throw new ProviderError('codexSession');
    if (stale ? stale.revision === session.revision : session.expiresAt <= Date.now() + 5 * 60_000) {
      const response = await authPost('/oauth/token', {
        grant_type: 'refresh_token', client_id: CODEX_CLIENT_ID, refresh_token: session.refreshToken,
      });
      if (!response.ok) {
        const code = await oauthErrorCode(response);
        if (response.status === 401 || response.status === 403 ||
            ['invalid_grant', 'refresh_token_expired', 'refresh_token_reused', 'refresh_token_invalidated', 'invalid_token'].includes(code ?? '')) {
          await expireSession();
          throw new ProviderError('codexSession');
        }
        throw new ProviderError(response.status === 429 ? 'quota' : 'network');
      }
      try { session = parseTokens(await response.json(), session); }
      catch {
        // A successful HTTP exchange may already have rotated the previous token.
        await expireSession();
        throw new ProviderError('codexSession');
      }
      await storage().set({
        [CODEX_SESSION_KEY]: session,
        [CODEX_STATUS_KEY]: connectedStatus(session),
      });
    }
    const { accessToken, accountId, loginId, revision } = session;
    return { accessToken, accountId, loginId, revision };
  });
}

export async function handleCodex(command: CodexCommand) {
  switch (command.action) {
    case 'start': return start();
    case 'poll': return pollCodex();
    case 'cancel': return cancel(false);
    case 'disconnect': return cancel(true);
    case 'status': return await get<CodexStatus>(CODEX_STATUS_KEY) ?? { phase: 'signed-out' };
    case 'access': return access(command.stale);
    case 'reject': return rejectAccess(command.stale);
  }
}
