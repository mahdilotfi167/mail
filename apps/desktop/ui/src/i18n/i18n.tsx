import {
  createContext,
  useContext,
  useMemo,
  type ReactNode,
} from 'react';
import type { CalendarPreference, DigitPreference, Language } from '@/api/types';
import { translate } from './dictionary';
import {
  buildLocaleTag,
  formatCompactNumber,
  formatDate,
  formatDuration,
  formatFileSize,
  formatList,
  formatListTime,
  formatNumber,
  formatRelativeTime,
  formatTime,
  formatWeekday,
} from './format';
import { detectDirection, isolate, type Direction } from './direction';
import { useSettings } from '@/app/settings-context';

export interface I18nContextValue {
  language: Language;
  dir: Direction;
  localeTag: string;
  calendar: CalendarPreference;
  digits: DigitPreference;
  setLanguage: (language: Language) => void;
  t: (key: string, values?: Record<string, string | number>) => string;
  number: (value: number, options?: Intl.NumberFormatOptions) => string;
  compactNumber: (value: number) => string;
  percent: (value: number) => string;
  date: (value: Date | number | string, options?: Intl.DateTimeFormatOptions) => string;
  time: (value: Date | number | string) => string;
  listTime: (value: Date | number | string) => string;
  weekday: (value: Date | number | string, options?: Intl.DateTimeFormatOptions) => string;
  relative: (value: Date | number) => string;
  duration: (seconds: number) => string;
  list: (values: string[], type?: Intl.ListFormatType) => string;
  fileSize: (bytes: number) => string;
  direction: (text: string) => Direction;
  bdi: (value: string) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const { settings, setSettings } = useSettings();
  const language = settings.language;
  const dir: Direction = language === 'fa' ? 'rtl' : 'ltr';
  const localeTag = useMemo(
    () => buildLocaleTag(language, settings.calendar, settings.digits),
    [language, settings.calendar, settings.digits],
  );

  const value = useMemo<I18nContextValue>(
    () => ({
      language,
      dir,
      localeTag,
      calendar: settings.calendar,
      digits: settings.digits,
      setLanguage: (next) => setSettings({ language: next }),
      t: (key, values) => translate(key, language, values),
      number: (input, options) => formatNumber(input, localeTag, options),
      compactNumber: (input) => formatCompactNumber(input, localeTag),
      percent: (input) => new Intl.NumberFormat(localeTag, { style: 'percent', maximumFractionDigits: 0 }).format(input),
      date: (input, options) => formatDate(input, localeTag, options),
      time: (input) => formatTime(input, localeTag),
      listTime: (input) => formatListTime(input, localeTag),
      weekday: (input, options) => formatWeekday(input, localeTag, options),
      relative: (input) => formatRelativeTime(input, localeTag),
      duration: (seconds) => formatDuration(seconds, localeTag),
      list: (input, type) => formatList(input, localeTag, type),
      fileSize: (bytes) => formatFileSize(bytes, localeTag),
      direction: detectDirection,
      bdi: isolate,
    }),
    [language, dir, localeTag, settings.calendar, settings.digits, setSettings],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const context = useContext(I18nContext);
  if (!context) throw new Error('useI18n must be used inside I18nProvider');
  return context;
}
