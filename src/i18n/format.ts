import type {
  CalendarPreference,
  DigitPreference,
} from '@/demo/types';

export type Language = 'en' | 'fa';

export function buildLocaleTag(
  language: Language,
  calendar: CalendarPreference = 'auto',
  digits: DigitPreference = 'auto',
): string {
  const base = language === 'fa' ? 'fa-IR' : 'en-US';
  const parts: string[] = [];

  if (calendar === 'jalali') parts.push('ca-jalali');
  else if (calendar === 'gregorian') parts.push('ca-gregory');

  if (digits === 'persian') parts.push('nu-arabext');
  else if (digits === 'latin') parts.push('nu-latn');

  return parts.length > 0 ? `${base}-u-${parts.join('-')}` : base;
}

export function formatNumber(
  value: number,
  localeTag: string,
  options?: Intl.NumberFormatOptions,
): string {
  return new Intl.NumberFormat(localeTag, options).format(value);
}

export function formatDate(
  value: Date | number | string,
  localeTag: string,
  options: Intl.DateTimeFormatOptions = { month: 'short', day: 'numeric' },
  timeZone?: string,
): string {
  return new Intl.DateTimeFormat(localeTag, {
    ...options,
    ...(timeZone ? { timeZone } : {}),
  }).format(value instanceof Date ? value : new Date(value));
}

export function formatTime(
  value: Date | number | string,
  localeTag: string,
  timeZone?: string,
): string {
  return new Intl.DateTimeFormat(localeTag, {
    hour: 'numeric',
    minute: '2-digit',
    ...(timeZone ? { timeZone } : {}),
  }).format(value instanceof Date ? value : new Date(value));
}

export function formatWeekday(
  value: Date | number | string,
  localeTag: string,
  timeZone?: string,
): string {
  return new Intl.DateTimeFormat(localeTag, {
    weekday: 'long',
    ...(timeZone ? { timeZone } : {}),
  }).format(value instanceof Date ? value : new Date(value));
}

export function formatRelativeTime(
  value: Date | number,
  localeTag: string,
): string {
  const date = value instanceof Date ? value : new Date(value);
  const diffSeconds = Math.round((date.getTime() - Date.now()) / 1000);
  const formatter = new Intl.RelativeTimeFormat(localeTag, {
    numeric: 'auto',
    style: 'short',
  });

  const units: Array<[Intl.RelativeTimeFormatUnit, number]> = [
    ['year', 60 * 60 * 24 * 365],
    ['month', 60 * 60 * 24 * 30],
    ['week', 60 * 60 * 24 * 7],
    ['day', 60 * 60 * 24],
    ['hour', 60 * 60],
    ['minute', 60],
  ];

  for (const [unit, seconds] of units) {
    if (Math.abs(diffSeconds) >= seconds) {
      return formatter.format(Math.round(diffSeconds / seconds), unit);
    }
  }

  return formatter.format(diffSeconds, 'second');
}

export function formatList(
  values: string[],
  localeTag: string,
  type: Intl.ListFormatType = 'conjunction',
): string {
  return new Intl.ListFormat(localeTag, {
    style: 'long',
    type,
  }).format(values);
}

export function formatFileSize(
  bytes: number,
  localeTag: string,
): string {
  if (bytes < 1024) {
    return new Intl.NumberFormat(localeTag, {
      style: 'unit',
      unit: 'byte',
      unitDisplay: 'short',
    }).format(bytes);
  }
  if (bytes < 1024 * 1024) {
    return new Intl.NumberFormat(localeTag, {
      style: 'unit',
      unit: 'kilobyte',
      unitDisplay: 'short',
      maximumFractionDigits: 1,
    }).format(bytes / 1024);
  }
  return new Intl.NumberFormat(localeTag, {
    style: 'unit',
    unit: 'megabyte',
    unitDisplay: 'short',
    maximumFractionDigits: 1,
  }).format(bytes / (1024 * 1024));
}

export function formatCompactNumber(
  value: number,
  localeTag: string,
): string {
  return new Intl.NumberFormat(localeTag, {
    notation: 'compact',
    maximumFractionDigits: 1,
  }).format(value);
}
