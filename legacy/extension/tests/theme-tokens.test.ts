import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const css = readFileSync(resolve(process.cwd(), 'src/styles/tokens.css'), 'utf8');

function parseBlock(source: string): Record<string, string> {
  const entries: Record<string, string> = {};
  for (const match of source.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    const name = match[1];
    const value = match[2]?.trim();
    if (name && value) entries[name] = value;
  }
  return entries;
}

const rootStart = css.indexOf(':root {');
const darkStart = css.indexOf('.dark {');
const root = parseBlock(css.slice(rootStart, darkStart));
const dark = parseBlock(css.slice(darkStart));

function luminance(hex: string): number {
  const value = hex.replace('#', '');
  const full =
    value.length === 3
      ? value
          .split('')
          .map((character) => character + character)
          .join('')
      : value;
  const channels = [0, 2, 4].map((index) => {
    const channel = Number.parseInt(full.slice(index, index + 2), 16) / 255;
    return channel <= 0.03928
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return (
    0.2126 * (channels[0] ?? 0) +
    0.7152 * (channels[1] ?? 0) +
    0.0722 * (channels[2] ?? 0)
  );
}

function contrast(foreground: string, background: string): number {
  const lighter = Math.max(luminance(foreground), luminance(background));
  const darker = Math.min(luminance(foreground), luminance(background));
  return (lighter + 0.05) / (darker + 0.05);
}

const TEXT_PAIRS = [
  ['content-default-primary', 'surface-default-primary'],
  ['content-default-secondary', 'surface-default-primary'],
  ['content-default-secondary', 'surface-default-secondary'],
  ['content-brand-primary', 'surface-default-primary'],
  ['content-brand-on-primary', 'surface-brand-primary'],
  ['content-brand-on-secondary', 'surface-brand-secondary'],
  ['content-positive-on-secondary', 'surface-positive-secondary'],
  ['content-negative-on-secondary', 'surface-negative-secondary'],
  ['content-warning-on-secondary', 'surface-warning-secondary'],
  ['content-special-primary', 'surface-special-secondary'],
] as const;

const NON_TEXT_PAIRS = [
  ['border-default-primary', 'surface-default-primary'],
  ['border-brand-primary', 'surface-default-primary'],
  ['content-brand-primary', 'surface-default-primary'],
] as const;

describe.each([
  ['light', root],
  ['dark', dark],
])('%s theme palette', (_theme, tokens) => {
  it.each(TEXT_PAIRS)(
    '%s on %s meets 4.5:1',
    (foreground, background) => {
      const fg = tokens[foreground];
      const bg = tokens[background];
      expect(fg, `${foreground} missing`).toBeTruthy();
      expect(bg, `${background} missing`).toBeTruthy();
      expect(contrast(fg!, bg!)).toBeGreaterThanOrEqual(4.5);
    },
  );

  it.each(NON_TEXT_PAIRS)(
    '%s on %s meets 3:1',
    (foreground, background) => {
      const fg = tokens[foreground];
      const bg = tokens[background];
      expect(fg, `${foreground} missing`).toBeTruthy();
      expect(bg, `${background} missing`).toBeTruthy();
      expect(contrast(fg!, bg!)).toBeGreaterThanOrEqual(3);
    },
  );
});
