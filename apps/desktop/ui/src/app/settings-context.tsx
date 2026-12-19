import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { mailCommand } from '@/api/client';
import type { Settings } from '@/api/types';

const SETTINGS_KEY = 'mailagent:settings:v1';
const LEGACY_THEME_KEY = 'mailagent:theme:v1';
const LEGACY_LANG_KEY = 'mailagent:language:v1';
const LEGACY_DENSITY_KEY = 'mailagent:density:v1';

export const defaultSettings: Settings = {
  theme: 'system',
  language: 'en',
  calendar: 'auto',
  digits: 'auto',
  density: 'comfortable',
  readingPane: 'right',
  conversationView: true,
  richMailInDark: false,
  markRead: 'after',
  undoSeconds: 5,
  warnExternal: true,
  notifications: false,
  notificationPreview: false,
  agentInstructions: '',
  triage: true,
  hideSecrets: true,
  providers: [],
  defaultModel: undefined,
  shortcutScheme: 'standard',
  singleKeyShortcuts: true,
  triageSummaryLanguage: 'ui',
  triageApplyCategories: 'suggest',
  triageWaitingDays: 3,
  triageMaxAgeDays: 3,
  triageDailyCap: 300,
  triageRowSummary: false,
  triagePaused: false,
  triageShowAllLabels: false,
  agentAutoContext: 'open-and-selected',
  triageModel: null,
};

function readInitialSettings(): Settings {
  const systemDark = typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: dark)').matches;
  const base: Settings = {
    ...defaultSettings,
    theme: typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'system' : 'system',
  };
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (raw) return { ...base, ...(JSON.parse(raw) as Partial<Settings>) };
    const theme = localStorage.getItem(LEGACY_THEME_KEY);
    const language = localStorage.getItem(LEGACY_LANG_KEY);
    const density = localStorage.getItem(LEGACY_DENSITY_KEY);
    return {
      ...base,
      theme: theme === 'light' || theme === 'dark' ? theme : 'system',
      language: language === 'fa' ? 'fa' : 'en',
      density: density === 'compact' ? 'compact' : 'comfortable',
    };
  } catch {
    return base;
  }
}

interface SettingsContextValue {
  settings: Settings;
  setSettings: (patch: Partial<Settings>, options?: { persist?: boolean }) => void;
  replaceSettings: (settings: Settings) => void;
  savedAt: number | null;
  dark: boolean;
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

function applyTheme(theme: Settings['theme']): boolean {
  if (typeof window === 'undefined') return false;
  const dark =
    theme === 'dark' ||
    (theme === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.classList.toggle('dark', dark);
  return dark;
}

function cacheLocal(settings: Settings) {
  try {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
    localStorage.setItem(LEGACY_THEME_KEY, settings.theme);
    localStorage.setItem(LEGACY_LANG_KEY, settings.language);
    localStorage.setItem(LEGACY_DENSITY_KEY, settings.density);
  } catch {
    /* ignore */
  }
}

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [settings, setSettingsState] = useState<Settings>(readInitialSettings);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const [dark, setDark] = useState(() => applyTheme(readInitialSettings().theme));

  useEffect(() => {
    setDark(applyTheme(settings.theme));
    document.documentElement.lang = settings.language;
    document.documentElement.dir = settings.language === 'fa' ? 'rtl' : 'ltr';
    document.documentElement.dataset.density = settings.density;
    cacheLocal(settings);
  }, [settings]);

  useEffect(() => {
    const media = window.matchMedia?.('(prefers-color-scheme: dark)');
    if (!media) return;
    const listener = () => {
      if (settings.theme === 'system') setDark(applyTheme('system'));
    };
    media.addEventListener('change', listener);
    return () => media.removeEventListener('change', listener);
  }, [settings.theme]);

  const setSettings = useCallback((patch: Partial<Settings>, options?: { persist?: boolean }) => {
    setSettingsState((current) => {
      const next = { ...current, ...patch };
      cacheLocal(next);
      if (options?.persist !== false) {
        void mailCommand('update_settings', { patch }).then(
          () => setSavedAt(Date.now()),
          () => setSavedAt(Date.now()),
        );
      }
      return next;
    });
  }, []);

  const replaceSettings = useCallback((next: Settings) => {
    setSettingsState(next);
  }, []);

  const value = useMemo(
    () => ({ settings, setSettings, replaceSettings, savedAt, dark }),
    [settings, setSettings, replaceSettings, savedAt, dark],
  );

  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

export function useSettings(): SettingsContextValue {
  const context = useContext(SettingsContext);
  if (!context) throw new Error('useSettings must be used inside SettingsProvider');
  return context;
}
