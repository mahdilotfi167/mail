import { z } from 'zod';
import { normalizeBaseURL, PROVIDER_IDS, providerOrigins, type ModelInfo, type ProviderId } from '@/providers/config';
import { assertProviderAccess, ProviderError } from '@/providers/network';
import { CODEX_CLIENT_VERSION, CODEX_STATUS_KEY, type CodexStatus } from '@/providers/codex/protocol';
import { codexCommand } from '@/providers/codex/client';
import { EXCHANGE_KEY, exchangePermission, normalizeExchangeURL, parseExchangeServer, savedExchangeServer, type ExchangeServer } from '@/owa/server-config';

export const SELECTED_KEY = 'owaagent:ai-providers:v1';
export const AGENT_KEY = 'owaagent:agent-settings:v1';
export const providerKey = (id: ProviderId) => `owaagent:ai-provider:${id}:v1`;
export const catalogKey = (id: ProviderId) => `owaagent:ai-catalog:${id}:v1`;
export const PROVIDER_LOCK = 'owaagent:provider-in-use';

export const providerIdSchema = z.enum(PROVIDER_IDS);
const profileSchema = z.object({
  model: z.string().max(512), baseURL: z.string().max(2048), apiKey: z.string().max(8192), savedAt: z.number(),
});
export type SavedProfile = z.infer<typeof profileSchema>;
export type ProviderForm = Pick<SavedProfile, 'model' | 'baseURL' | 'apiKey'> & { clearKey?: boolean };

export const agentSchema = z.object({
  instructions: z.string().max(16_000),
  timeZone: z.string().refine(value => {
    try { new Intl.DateTimeFormat('en', { timeZone: value }); return true; } catch { return false; }
  }),
  calendar: z.enum(['auto', 'jalali', 'gregorian']), digits: z.enum(['auto', 'persian', 'latin']),
  maxSteps: z.number().int().min(1).max(30),
});
export type AgentSettings = z.infer<typeof agentSchema>;
export const DEFAULT_AGENT: AgentSettings = {
  instructions: '', timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
  maxSteps: 12, calendar: 'auto', digits: 'auto',
};

interface CatalogCache { baseURL: string; models: ModelInfo[]; clientVersion?: string }
export interface ProviderProfile {
  model: string;
  baseURL: string;
  savedAt?: number;
  saved: boolean;
  hasKey: boolean;
  hostAccess: boolean;
  catalog?: ModelInfo[];
}

export interface Settings {
  exchange?: ExchangeServer & { hostAccess: boolean };
  selectedProvider: ProviderId;
  agent: AgentSettings;
  codex: CodexStatus;
  profiles: Record<ProviderId, ProviderProfile>;
}

export const defaultBase = (id: ProviderId) => id === 'custom' ? 'http://127.0.0.1:11434/v1' : '';
export const emptyProfile = (id: ProviderId): ProviderProfile => ({
  model: '', baseURL: defaultBase(id), saved: false, hasKey: false, hostAccess: false,
});
export const DEFAULT_SETTINGS: Settings = {
  selectedProvider: 'codex', agent: DEFAULT_AGENT, codex: { phase: 'signed-out' },
  profiles: { codex: emptyProfile('codex'), openrouter: emptyProfile('openrouter'), custom: emptyProfile('custom') },
};

export async function savedProfile(id: ProviderId): Promise<SavedProfile | undefined> {
  const key = providerKey(id);
  return profileSchema.safeParse((await chrome.storage.local.get(key))[key]).data;
}

export async function containsProviderAccess(id: ProviderId, baseURL?: string) {
  try { return await chrome.permissions.contains({ origins: providerOrigins(id, baseURL) }); }
  catch { return false; }
}

export async function readSettings(): Promise<Settings> {
  const keys = [SELECTED_KEY, AGENT_KEY, EXCHANGE_KEY, ...PROVIDER_IDS.flatMap(id => [providerKey(id), catalogKey(id)])];
  const [values, codex] = await Promise.all([
    chrome.storage.local.get(keys), codexCommand({ action: 'status' }),
  ]);
  const pairs = await Promise.all(PROVIDER_IDS.map(async id => {
    const stored = profileSchema.safeParse(values[providerKey(id)]).data;
    const baseURL = stored?.baseURL ?? defaultBase(id);
    const cache = values[catalogKey(id)] as CatalogCache | undefined;
    const catalog = cache?.baseURL === baseURL &&
      (id !== 'codex' || (cache.clientVersion === CODEX_CLIENT_VERSION && cache.models.length > 0))
      ? cache.models : undefined;
    const profile: ProviderProfile = {
      model: stored?.model ?? '', baseURL, savedAt: stored?.savedAt, saved: Boolean(stored),
      hasKey: Boolean(stored?.apiKey), hostAccess: await containsProviderAccess(id, baseURL),
      catalog,
    };
    return [id, profile] as const;
  }));
  const exchange = parseExchangeServer(values[EXCHANGE_KEY]);
  return {
    exchange: exchange && { ...exchange, hostAccess: await chrome.permissions.contains({ origins: [exchangePermission(exchange.origin)] }) },
    selectedProvider: z.object({ selectedProvider: providerIdSchema }).safeParse(values[SELECTED_KEY]).data?.selectedProvider ?? 'codex',
    profiles: Object.fromEntries(pairs) as Settings['profiles'],
    agent: agentSchema.safeParse(values[AGENT_KEY]).data ?? DEFAULT_AGENT,
    codex,
  };
}

export function isSettingsKey(key: string) {
  return [SELECTED_KEY, AGENT_KEY, CODEX_STATUS_KEY, EXCHANGE_KEY].includes(key) ||
    PROVIDER_IDS.some(id => key === providerKey(id) || key === catalogKey(id));
}

export function saveAgentSettings(settings: AgentSettings) {
  return chrome.storage.local.set({ [AGENT_KEY]: agentSchema.parse(settings) });
}

export async function assertSeparateProvider(baseURL: string) {
  if ((await savedExchangeServer())?.origin === new URL(baseURL).origin) throw new ProviderError('exchangeOrigin');
}

export async function saveExchangeServer(origin: string) {
  origin = normalizeExchangeURL(origin);
  const pattern = exchangePermission(origin);
  if (!await chrome.permissions.contains({ origins: [pattern] })) throw new ProviderError('permission');
  const profile = await savedProfile('custom');
  if ([...providerOrigins('codex'), ...providerOrigins('openrouter')].includes(pattern) ||
      (profile && new URL(profile.baseURL).origin === origin)) throw new ProviderError('exchangeOrigin');
  const previous = await savedExchangeServer();
  await chrome.storage.local.set({ [EXCHANGE_KEY]: { origin, revision: crypto.randomUUID() } });
  return !previous || exchangePermission(previous.origin) === pattern || await releaseExchangePermission(previous.origin);
}

export async function forgetExchangeServer() {
  const previous = await savedExchangeServer();
  await chrome.storage.local.remove(EXCHANGE_KEY);
  return !previous || await releaseExchangePermission(previous.origin);
}

async function releaseExchangePermission(origin: string) {
  try {
    const pattern = exchangePermission(origin);
    for (const id of PROVIDER_IDS) {
      const profile = await savedProfile(id);
      if (profile && providerOrigins(id, profile.baseURL).includes(pattern)) return true;
    }
    await chrome.permissions.remove({ origins: [pattern] });
    return !await chrome.permissions.contains({ origins: [pattern] });
  } catch { return false; }
}

export async function saveProfile(id: ProviderId, form: ProviderForm) {
  await chrome.storage.local.setAccessLevel({ accessLevel: 'TRUSTED_CONTEXTS' });
  const baseURL = id === 'custom' ? normalizeBaseURL(form.baseURL) : '';
  if (id === 'custom') await assertSeparateProvider(baseURL);
  await assertProviderAccess(id, baseURL);
  const previous = await savedProfile(id);
  const key = (id === 'codex' || form.clearKey) ? '' : form.apiKey.trim() ||
    (previous?.baseURL === baseURL ? previous.apiKey : '');
  if (id === 'openrouter' && !key) throw new ProviderError('auth');
  const profile = profileSchema.parse({ model: form.model.trim(), apiKey: key, baseURL, savedAt: Date.now() });
  await chrome.storage.local.set({ [providerKey(id)]: profile });
  if (id === 'custom' && previous && previous.baseURL !== baseURL) {
    try { await releaseOrigins(id, previous.baseURL, providerOrigins(id, baseURL)); } catch { /* the new settings are already saved */ }
  }
}

export async function saveModel(id: ProviderId, model: string, { onlyIfMissing = false } = {}) {
  if (!model.trim()) return;
  if (id === 'codex') {
    if ((await codexCommand({ action: 'status' })).phase !== 'connected') throw new ProviderError('codexSession');
    await assertProviderAccess(id);
  }
  const previous = await savedProfile(id);
  if ((!previous && id !== 'codex') || (onlyIfMissing && previous?.model)) return;
  const profile = profileSchema.parse({ baseURL: '', apiKey: '', ...previous, model: model.trim(), savedAt: Date.now() });
  await chrome.storage.local.set({ [providerKey(id)]: profile });
}

export function saveCatalog(id: ProviderId, baseURL: string, models: ModelInfo[]) {
  if (id === 'codex' && models.length === 0) return Promise.resolve();
  const cache: CatalogCache = { baseURL, models, ...(id === 'codex' && { clientVersion: CODEX_CLIENT_VERSION }) };
  return chrome.storage.local.set({ [catalogKey(id)]: cache });
}

async function releaseOrigins(id: ProviderId, baseURL: string, keep: string[] = []) {
  const exchange = await savedExchangeServer();
  if (exchange) keep.push(exchangePermission(exchange.origin));
  const otherIds = PROVIDER_IDS.filter(other => other !== id);
  const profiles = await Promise.all(otherIds.map(savedProfile));
  otherIds.forEach((other, index) => {
    const profile = profiles[index];
    if (profile) keep.push(...providerOrigins(other, profile.baseURL));
  });
  const origins = providerOrigins(id, baseURL).filter(origin => !keep.includes(origin));
  const granted = await Promise.all(origins.map(async origin =>
    await chrome.permissions.contains({ origins: [origin] }) ? origin : null));
  const toRemove = granted.filter(origin => origin !== null);
  if (!toRemove.length) return true;
  await chrome.permissions.remove({ origins: toRemove });
  return !(await Promise.all(toRemove.map(origin => chrome.permissions.contains({ origins: [origin] })))).some(Boolean);
}

export async function disconnectProvider(id: ProviderId) {
  const stored = await savedProfile(id);
  if (id === 'codex') await codexCommand({ action: 'disconnect' });
  await chrome.storage.local.remove([providerKey(id), catalogKey(id)]);
  try { return await releaseOrigins(id, stored?.baseURL ?? defaultBase(id)); }
  catch { return false; }
}

export async function selectProvider(id: ProviderId) {
  return navigator.locks.request(PROVIDER_LOCK, { ifAvailable: true }, async lock => {
    if (!lock || (await codexCommand({ action: 'status' })).phase === 'pending') return false;
    await chrome.storage.local.set({ [SELECTED_KEY]: { selectedProvider: id } });
    return true;
  });
}

export function providerReadiness(state: Settings, id: ProviderId): {
  tone: 'neutral' | 'positive' | 'warning' | 'negative'; labelKey: string; ready: boolean;
} {
  const profile = state.profiles[id];
  const status = state.codex;
  if (id === 'codex') {
    if (status.phase === 'pending') return { tone: 'warning', labelKey: 'Awaiting approval', ready: false };
    if (status.phase === 'error') return { tone: 'negative', labelKey: 'Error', ready: false };
    if (status.phase !== 'connected') return { tone: 'neutral', labelKey: 'Not connected', ready: false };
  } else if (!profile.saved || (id === 'openrouter' && !profile.hasKey)) {
    return { tone: 'neutral', labelKey: 'Not connected', ready: false };
  }
  if (!profile.hostAccess) return { tone: 'warning', labelKey: 'Site access required', ready: false };
  return { tone: 'positive', labelKey: id === 'codex' ? 'Authorized' : 'Configured', ready: Boolean(profile.model) };
}
