import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import type {
  CalendarPreference,
  DigitPreference,
} from '@/demo/types';
import { translate } from './dictionary';
import {
  buildLocaleTag,
  formatCompactNumber,
  formatDate,
  formatFileSize,
  formatList,
  formatNumber,
  formatRelativeTime,
  formatTime,
  type Language,
} from './format';
import type { Direction } from './direction';

const LOCALE_KEY = 'owaagent:locale:v1';

export interface I18nContextValue {
  language: Language;
  dir: Direction;
  localeTag: string;
  setLanguage: (language: Language) => void;
  t: (
    key: string,
    values?: Record<string, string | number>,
  ) => string;
  number: (value: number, options?: Intl.NumberFormatOptions) => string;
  percent: (value: number) => string;
  compactNumber: (value: number) => string;
  date: (value: Date | number | string, options?: Intl.DateTimeFormatOptions) => string;
  time: (value: Date | number | string) => string;
  relative: (value: Date | number) => string;
  list: (values: string[], type?: Intl.ListFormatType) => string;
  fileSize: (bytes: number) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

function detectDefaultLanguage(): Language {
  try {
    const stored = localStorage.getItem(LOCALE_KEY);
    if (stored === 'en' || stored === 'fa') return stored;
  } catch {
    /* ignore */
  }
  const browserLanguage =
    typeof navigator === 'undefined' ? 'en' : navigator.language;
  return browserLanguage.toLowerCase().startsWith('fa') ? 'fa' : 'en';
}

interface I18nProviderProps {
  children: ReactNode;
  calendar: CalendarPreference;
  digits: DigitPreference;
  timeZone?: string;
}

export function I18nProvider({
  children,
  calendar,
  digits,
  timeZone,
}: I18nProviderProps) {
  const [language, setLanguageState] = useState<Language>(detectDefaultLanguage);
  const dir: Direction = language === 'fa' ? 'rtl' : 'ltr';
  const localeTag = useMemo(
    () => buildLocaleTag(language, calendar, digits),
    [language, calendar, digits],
  );

  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = dir;
  }, [language, dir]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (
        event.key === LOCALE_KEY &&
        (event.newValue === 'en' || event.newValue === 'fa')
      ) {
        setLanguageState(event.newValue);
      }
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  const setLanguage = useCallback((next: Language) => {
    setLanguageState(next);
    try {
      localStorage.setItem(LOCALE_KEY, next);
    } catch {
      /* ignore */
    }
  }, []);

  const value = useMemo<I18nContextValue>(() => {
    const t = (
      key: string,
      values?: Record<string, string | number>,
    ) => translate(key, language, values);

    return {
      language,
      dir,
      localeTag,
      setLanguage,
      t,
      number: (input, options) =>
        formatNumber(input, localeTag, options),
      percent: (input) =>
        new Intl.NumberFormat(localeTag, {
          style: 'percent',
          maximumFractionDigits: 0,
        }).format(input / 100),
      compactNumber: (input) => formatCompactNumber(input, localeTag),
      date: (input, options) => formatDate(input, localeTag, options, timeZone),
      time: (input) => formatTime(input, localeTag, timeZone),
      relative: (input) => formatRelativeTime(input, localeTag),
      list: (values, type = 'conjunction') =>
        formatList(values, localeTag, type),
      fileSize: (bytes) => formatFileSize(bytes, localeTag),
    };
  }, [language, dir, localeTag, setLanguage, timeZone]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const context = useContext(I18nContext);
  if (!context) {
    throw new Error('useI18n must be used inside I18nProvider.');
  }
  return context;
}
