import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import {
  DEFAULT_INSTRUCTIONS,
  DEFAULT_MODELS,
} from './mock-data';
import type {
  AgentSettings,
  CodexSession,
  DemoState,
  OwaStatus,
  ProviderId,
  ProviderProfile,
} from './types';

const SELECTED_KEY = 'owaagent:ai-providers:v1';
const AGENT_KEY = 'owaagent:agent-settings:v1';
const OWA_KEY = 'owaagent:owa-status:v1';
const providerKey = (id: ProviderId) => `owaagent:ai-provider:${id}:v1`;

const EMPTY_CODEX: CodexSession = { phase: 'signed-out' };

function defaultProfile(id: ProviderId): ProviderProfile {
  if (id === 'codex') {
    return {
      model: DEFAULT_MODELS.codex,
      apiKey: '',
      baseURL: '',
      saved: true,
      savedAt: Date.now() - 1000 * 60 * 60 * 24,
      hostAccess: true,
      catalogLoaded: true,
      codex: {
        phase: 'connected',
        email: 'mehdi@bluteam.ir',
        plan: 'ChatGPT Plus',
        startedAt: Date.now() - 1000 * 60 * 60 * 24,
      },
    };
  }
  if (id === 'openrouter') {
    return {
      model: DEFAULT_MODELS.openrouter,
      apiKey: 'sk-or-v1-demo-4f9a2c7e5b1d86a0',
      baseURL: '',
      saved: true,
      savedAt: Date.now() - 1000 * 60 * 60 * 5,
      hostAccess: false,
      catalogLoaded: false,
      codex: EMPTY_CODEX,
    };
  }
  return {
    model: '',
    apiKey: '',
    baseURL: 'http://127.0.0.1:11434/v1',
    saved: false,
    hostAccess: false,
    catalogLoaded: false,
    codex: EMPTY_CODEX,
  };
}

const DEFAULT_AGENT: AgentSettings = {
  instructions: DEFAULT_INSTRUCTIONS,
  timeZone: 'Asia/Tehran',
  autoApproveMoves: false,
  maxSteps: 12,
  calendar: 'auto',
  digits: 'auto',
};

const DEFAULT_OWA: OwaStatus = {
  connected: true,
  tabOpen: true,
  canary: true,
  serverVersion: '15.2.2562.57',
  requestVersion: 'V2017_08_18',
  lastCheckedAt: Date.now() - 1000 * 60 * 4,
};

function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return { ...fallback, ...(JSON.parse(raw) as T) };
  } catch {
    return fallback;
  }
}

function readProfile(id: ProviderId): ProviderProfile {
  const fallback = defaultProfile(id);
  try {
    const raw = localStorage.getItem(providerKey(id));
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<ProviderProfile>;
    return {
      ...fallback,
      ...parsed,
      codex: { ...fallback.codex, ...parsed.codex },
    };
  } catch {
    return fallback;
  }
}

function readState(): DemoState {
  let selectedProvider: ProviderId = 'codex';
  try {
    const raw = localStorage.getItem(SELECTED_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as { selectedProvider?: ProviderId };
      if (
        parsed.selectedProvider === 'codex' ||
        parsed.selectedProvider === 'openrouter' ||
        parsed.selectedProvider === 'custom'
      ) {
        selectedProvider = parsed.selectedProvider;
      }
    }
  } catch {
    /* ignore */
  }

  return {
    selectedProvider,
    profiles: {
      codex: readProfile('codex'),
      openrouter: readProfile('openrouter'),
      custom: readProfile('custom'),
    },
    agent: readJson<AgentSettings>(AGENT_KEY, DEFAULT_AGENT),
    owa: readJson<OwaStatus>(OWA_KEY, DEFAULT_OWA),
  };
}

function writeJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

export type ProviderTone = 'neutral' | 'positive' | 'warning' | 'negative';

export interface ProviderReadiness {
  tone: ProviderTone;
  labelKey: string;
  ready: boolean;
}

export function providerReadiness(
  state: DemoState,
  id: ProviderId,
): ProviderReadiness {
  const profile = state.profiles[id];
  if (id === 'codex') {
    if (profile.codex.phase === 'pending') {
      return { tone: 'warning', labelKey: 'Awaiting approval', ready: false };
    }
    if (profile.codex.phase === 'error') {
      return { tone: 'negative', labelKey: 'Error', ready: false };
    }
    if (profile.codex.phase === 'connected') {
      return { tone: 'positive', labelKey: 'Authorized', ready: true };
    }
    return { tone: 'neutral', labelKey: 'Not connected', ready: false };
  }

  if (id === 'openrouter') {
    const ready = profile.saved && profile.apiKey.trim().length > 0;
    return ready
      ? { tone: 'positive', labelKey: 'Configured', ready: true }
      : { tone: 'neutral', labelKey: 'Not connected', ready: false };
  }

  const ready =
    profile.saved && profile.baseURL.trim().length > 0 && profile.model.length > 0;
  return ready
    ? { tone: 'positive', labelKey: 'Configured', ready: true }
    : { tone: 'neutral', labelKey: 'Not connected', ready: false };
}

interface DemoStoreValue {
  state: DemoState;
  selectedProfile: ProviderProfile;
  selectProvider: (id: ProviderId) => void;
  updateProfile: (
    id: ProviderId,
    updater: Partial<ProviderProfile> | ((profile: ProviderProfile) => ProviderProfile),
  ) => void;
  saveProvider: (id: ProviderId, patch?: Partial<ProviderProfile>) => void;
  disconnectProvider: (id: ProviderId) => void;
  startCodexAuth: () => void;
  cancelCodexAuth: () => void;
  completeCodexAuth: () => void;
  failCodexAuth: (message: string) => void;
  setProviderAccess: (id: ProviderId, access: boolean) => void;
  markCatalogLoaded: (id: ProviderId) => void;
  saveAgentSettings: (settings: AgentSettings) => void;
  updateOwa: (patch: Partial<OwaStatus>) => void;
  runOwaCheck: () => Promise<void>;
}

const DemoStoreContext = createContext<DemoStoreValue | null>(null);

function makeUserCode() {
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
  const pick = (count: number) =>
    Array.from({ length: count }, () =>
      alphabet.charAt(Math.floor(Math.random() * alphabet.length)),
    ).join('');
  return `${pick(4)}-${pick(4)}`;
}

export function DemoStoreProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<DemoState>(readState);

  // Persist each slice under a versioned key.
  useEffect(() => {
    writeJson(SELECTED_KEY, { selectedProvider: state.selectedProvider });
  }, [state.selectedProvider]);

  useEffect(() => {
    writeJson(providerKey('codex'), state.profiles.codex);
    writeJson(providerKey('openrouter'), state.profiles.openrouter);
    writeJson(providerKey('custom'), state.profiles.custom);
  }, [state.profiles]);

  useEffect(() => {
    writeJson(AGENT_KEY, state.agent);
  }, [state.agent]);

  useEffect(() => {
    writeJson(OWA_KEY, state.owa);
  }, [state.owa]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (
        event.key === SELECTED_KEY ||
        event.key === AGENT_KEY ||
        event.key === OWA_KEY ||
        event.key?.startsWith('owaagent:ai-provider:')
      ) {
        setState(readState());
      }
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  const selectProvider = useCallback((id: ProviderId) => {
    setState((current) => ({ ...current, selectedProvider: id }));
  }, []);

  const updateProfile = useCallback(
    (
      id: ProviderId,
      updater: Partial<ProviderProfile> | ((profile: ProviderProfile) => ProviderProfile),
    ) => {
      setState((current) => {
        const profile = current.profiles[id];
        const next =
          typeof updater === 'function'
            ? updater(profile)
            : { ...profile, ...updater };
        return {
          ...current,
          profiles: { ...current.profiles, [id]: next },
        };
      });
    },
    [],
  );

  const saveProvider = useCallback(
    (id: ProviderId, patch?: Partial<ProviderProfile>) => {
      updateProfile(id, (profile) => ({
        ...profile,
        ...patch,
        saved: true,
        savedAt: Date.now(),
      }));
    },
    [updateProfile],
  );

  const disconnectProvider = useCallback(
    (id: ProviderId) => {
      const reset = defaultProfile(id);
      updateProfile(id, {
        ...reset,
        saved: false,
        savedAt: undefined,
        apiKey: '',
        baseURL: id === 'custom' ? reset.baseURL : '',
        hostAccess: id === 'codex' ? false : reset.hostAccess,
        catalogLoaded: false,
        codex: { phase: 'signed-out' },
      });
    },
    [updateProfile],
  );

  const startCodexAuth = useCallback(() => {
    updateProfile('codex', (profile) => ({
      ...profile,
      hostAccess: true,
      codex: {
        phase: 'pending',
        userCode: makeUserCode(),
        verificationUrl: 'https://auth.openai.com/codex/device',
        startedAt: Date.now(),
        expiresAt: Date.now() + 15 * 60 * 1000,
      },
    }));
  }, [updateProfile]);

  const cancelCodexAuth = useCallback(() => {
    updateProfile('codex', (profile) => ({
      ...profile,
      codex: {
        phase: 'signed-out',
        error: 'Authorization was cancelled.',
      },
    }));
  }, [updateProfile]);

  const completeCodexAuth = useCallback(() => {
    updateProfile('codex', (profile) => ({
      ...profile,
      saved: true,
      savedAt: Date.now(),
      hostAccess: true,
      catalogLoaded: true,
      codex: {
        phase: 'connected',
        email: 'mehdi@bluteam.ir',
        plan: 'ChatGPT Plus',
        startedAt: Date.now(),
      },
    }));
  }, [updateProfile]);

  const failCodexAuth = useCallback(
    (message: string) => {
      updateProfile('codex', (profile) => ({
        ...profile,
        codex: {
          phase: 'error',
          error: message,
          startedAt: profile.codex.startedAt,
        },
      }));
    },
    [updateProfile],
  );

  const setProviderAccess = useCallback(
    (id: ProviderId, access: boolean) => {
      updateProfile(id, { hostAccess: access });
    },
    [updateProfile],
  );

  const markCatalogLoaded = useCallback(
    (id: ProviderId) => {
      updateProfile(id, { catalogLoaded: true });
    },
    [updateProfile],
  );

  const saveAgentSettings = useCallback((settings: AgentSettings) => {
    setState((current) => ({ ...current, agent: settings }));
  }, []);

  const updateOwa = useCallback((patch: Partial<OwaStatus>) => {
    setState((current) => ({
      ...current,
      owa: { ...current.owa, ...patch },
    }));
  }, []);

  const runOwaCheck = useCallback(async () => {
    updateOwa({ connected: false, lastCheckedAt: Date.now() });
    await new Promise((resolve) => window.setTimeout(resolve, 900));
    updateOwa({
      connected: true,
      tabOpen: true,
      canary: true,
      serverVersion: '15.2.2562.57',
      requestVersion: 'V2017_08_18',
      lastCheckedAt: Date.now(),
    });
  }, [updateOwa]);

  const value = useMemo<DemoStoreValue>(
    () => ({
      state,
      selectedProfile: state.profiles[state.selectedProvider],
      selectProvider,
      updateProfile,
      saveProvider,
      disconnectProvider,
      startCodexAuth,
      cancelCodexAuth,
      completeCodexAuth,
      failCodexAuth,
      setProviderAccess,
      markCatalogLoaded,
      saveAgentSettings,
      updateOwa,
      runOwaCheck,
    }),
    [
      state,
      selectProvider,
      updateProfile,
      saveProvider,
      disconnectProvider,
      startCodexAuth,
      cancelCodexAuth,
      completeCodexAuth,
      failCodexAuth,
      setProviderAccess,
      markCatalogLoaded,
      saveAgentSettings,
      updateOwa,
      runOwaCheck,
    ],
  );

  return (
    <DemoStoreContext.Provider value={value}>
      {children}
    </DemoStoreContext.Provider>
  );
}

export function useDemoStore(): DemoStoreValue {
  const context = useContext(DemoStoreContext);
  if (!context) {
    throw new Error('useDemoStore must be used inside DemoStoreProvider.');
  }
  return context;
}
