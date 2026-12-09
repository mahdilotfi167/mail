/**
 * Deterministic adaptation of a sender's palette to the app theme.
 *
 * No dependencies: sRGB ↔ OKLCH is about 80 lines, and the result is stable
 * for a given (message, theme) pair.
 */

export type MailDesign = 'plain' | 'accented' | 'light' | 'dark' | 'fragile';

export interface MailTokens {
  surface: string;
  surfaceSecondary: string;
  text: string;
  textSecondary: string;
  brand: string;
}

interface Rgb {
  r: number;
  g: number;
  b: number;
}

interface Oklch {
  l: number;
  c: number;
  h: number;
}

const NAMED: Record<string, string> = {
  black: 'rgb(0, 0, 0)',
  white: 'rgb(255, 255, 255)',
  red: 'rgb(255, 0, 0)',
  green: 'rgb(0, 128, 0)',
  blue: 'rgb(0, 0, 255)',
  yellow: 'rgb(255, 255, 0)',
  gray: 'rgb(128, 128, 128)',
  grey: 'rgb(128, 128, 128)',
  silver: 'rgb(192, 192, 192)',
  maroon: 'rgb(128, 0, 0)',
  olive: 'rgb(128, 128, 0)',
  lime: 'rgb(0, 255, 0)',
  aqua: 'rgb(0, 255, 255)',
  teal: 'rgb(0, 128, 128)',
  navy: 'rgb(0, 0, 128)',
  fuchsia: 'rgb(255, 0, 255)',
  purple: 'rgb(128, 0, 128)',
  orange: 'rgb(255, 165, 0)',
  transparent: 'transparent',
};

export function resolveTokens(theme: 'light' | 'dark'): MailTokens {
  if (typeof document === 'undefined') {
    return theme === 'dark'
      ? { surface: 'rgb(27, 32, 40)', surfaceSecondary: 'rgb(43, 51, 64)', text: 'rgb(228, 234, 236)', textSecondary: 'rgb(162, 181, 190)', brand: 'rgb(117, 170, 235)' }
      : { surface: 'rgb(255, 255, 255)', surfaceSecondary: 'rgb(242, 245, 246)', text: 'rgb(37, 48, 53)', textSecondary: 'rgb(88, 115, 129)', brand: 'rgb(37, 105, 200)' };
  }
  const computed = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => computed.getPropertyValue(name).trim() || fallback;
  return theme === 'dark'
    ? {
        surface: token('--surface-default-primary', 'rgb(27, 32, 40)'),
        surfaceSecondary: token('--surface-default-secondary', 'rgb(43, 51, 64)'),
        text: token('--content-default-primary', 'rgb(228, 234, 236)'),
        textSecondary: token('--content-default-secondary', 'rgb(162, 181, 190)'),
        brand: token('--content-brand-primary', 'rgb(117, 170, 235)'),
      }
    : {
        surface: token('--surface-default-primary', 'rgb(255, 255, 255)'),
        surfaceSecondary: token('--surface-default-secondary', 'rgb(242, 245, 246)'),
        text: token('--content-default-primary', 'rgb(37, 48, 53)'),
        textSecondary: token('--content-default-secondary', 'rgb(88, 115, 129)'),
        brand: token('--content-brand-primary', 'rgb(37, 105, 200)'),
      };
}

export function parseColor(value: string): Rgb | null {
  let input = value.trim().toLowerCase();
  if (!input || input === 'transparent' || input === 'inherit' || input === 'currentcolor') return null;
  const named = NAMED[input];
  if (named) input = named;
  if (input.startsWith('#')) {
    const hex = input.slice(1);
    if (![3, 4, 6, 8].includes(hex.length)) return null;
    const expanded = hex.length <= 4
      ? hex.split('').map((char) => char + char).join('')
      : hex;
    const r = Number.parseInt(expanded.slice(0, 2), 16);
    const g = Number.parseInt(expanded.slice(2, 4), 16);
    const b = Number.parseInt(expanded.slice(4, 6), 16);
    if ([r, g, b].some((part) => Number.isNaN(part))) return null;
    return { r, g, b };
  }
  const rgb = /^rgba?\(([^)]+)\)$/.exec(input);
  if (rgb) {
    const parts = (rgb[1] ?? '').split(',').map((part) => part.trim());
    if (parts.length < 3) return null;
    const [r = Number.NaN, g = Number.NaN, b = Number.NaN] = parts
      .slice(0, 3)
      .map((part) => Number.parseFloat(part));
    if ([r, g, b].some((part) => !Number.isFinite(part))) return null;
    return { r: clamp255(r), g: clamp255(g), b: clamp255(b) };
  }
  const hsl = /^hsla?\(([^)]+)\)$/.exec(input);
  if (hsl) {
    const parts = (hsl[1] ?? '').split(',').map((part) => Number.parseFloat(part.trim()));
    if (parts.length < 3) return null;
    return hslToRgb(parts[0] ?? 0, (parts[1] ?? 0) / 100, (parts[2] ?? 0) / 100);
  }
  return null;
}

function clamp255(value: number): number {
  return Math.max(0, Math.min(255, value));
}

function hslToRgb(h: number, s: number, l: number): Rgb {
  const hue = ((h % 360) + 360) % 360;
  const chroma = (1 - Math.abs(2 * l - 1)) * s;
  const x = chroma * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = l - chroma / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (hue < 60) [r, g, b] = [chroma, x, 0];
  else if (hue < 120) [r, g, b] = [x, chroma, 0];
  else if (hue < 180) [r, g, b] = [0, chroma, x];
  else if (hue < 240) [r, g, b] = [0, x, chroma];
  else if (hue < 300) [r, g, b] = [x, 0, chroma];
  else [r, g, b] = [chroma, 0, x];
  return {
    r: clamp255((r + m) * 255),
    g: clamp255((g + m) * 255),
    b: clamp255((b + m) * 255),
  };
}

function linearize(value: number): number {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function delinearize(value: number): number {
  const c = value <= 0.0031308 ? value * 12.92 : 1.055 * value ** (1 / 2.4) - 0.055;
  return clamp255(c * 255);
}

export function rgbToOklch(rgb: Rgb): Oklch {
  const r = linearize(rgb.r);
  const g = linearize(rgb.g);
  const b = linearize(rgb.b);

  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);

  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;

  return {
    l: lightness,
    c: Math.hypot(a, bb),
    h: (Math.atan2(bb, a) * 180) / Math.PI,
  };
}

export function oklchToRgb(color: Oklch): Rgb {
  const h = (color.h * Math.PI) / 180;
  const a = color.c * Math.cos(h);
  const b = color.c * Math.sin(h);

  const l = (color.l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (color.l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (color.l - 0.0894841775 * a - 1.291485548 * b) ** 3;

  const r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const blue = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;

  return {
    r: delinearize(r),
    g: delinearize(g),
    b: delinearize(blue),
  };
}

export function rgbToCss(rgb: Rgb): string {
  return `rgb(${Math.round(rgb.r)}, ${Math.round(rgb.g)}, ${Math.round(rgb.b)})`;
}

export function relativeLuminance(rgb: Rgb): number {
  const r = linearize(rgb.r);
  const g = linearize(rgb.g);
  const b = linearize(rgb.b);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrastRatio(left: Rgb, right: Rgb): number {
  const a = relativeLuminance(left);
  const b = relativeLuminance(right);
  const lighter = Math.max(a, b);
  const darker = Math.min(a, b);
  return (lighter + 0.05) / (darker + 0.05);
}

/** Classifies the sender's own design. */
export function classifyMail(root: ParentNode): MailDesign {
  let distinctBackgrounds = new Set<string>();
  let backgroundWeight = 0;
  let totalText = 0;
  let dominant: Oklch | null = null;
  let dominantWeight = 0;
  let chromaticText = false;
  let images = 0;

  for (const element of Array.from(root.querySelectorAll('*'))) {
    const text = element.textContent?.trim().length ?? 0;
    totalText += text;
    const style = (element as HTMLElement).style;
    if (!style) continue;
    const background = parseColor(style.backgroundColor);
    if (background) {
      distinctBackgrounds.add(style.backgroundColor.toLowerCase());
      backgroundWeight += text;
      const oklch = rgbToOklch(background);
      if (text + 1 > dominantWeight) {
        dominant = oklch;
        dominantWeight = text + 1;
      }
    }
    const color = parseColor(style.color);
    if (color && rgbToOklch(color).c > 0.04) chromaticText = true;
    if (element.tagName === 'IMG') images += 1;
  }

  if (distinctBackgrounds.size > 12) return 'fragile';
  if (images > 8) return 'fragile';

  const covered = totalText === 0 ? 0 : backgroundWeight / Math.max(1, totalText);
  if (dominant && covered >= 0.35) {
    if (dominant.l > 0.8) return 'light';
    if (dominant.l < 0.35) return 'dark';
  }
  return chromaticText ? 'accented' : 'plain';
}

export interface AdaptOptions {
  theme: 'light' | 'dark';
  design: MailDesign;
  /** "Original colors" on the message. */
  original: boolean;
}

/**
 * Applies the theme transform. Runs last in the pipeline so it sees every
 * declared colour.
 */
export function adaptColors(root: ParentNode, options: AdaptOptions): void {
  if (options.original) return;
  if (options.design === 'plain') {
    for (const element of Array.from(root.querySelectorAll<HTMLElement>('[style]'))) {
      element.style.removeProperty('color');
      element.style.removeProperty('background-color');
      if (!element.getAttribute('style')?.trim()) element.removeAttribute('style');
    }
    return;
  }
  if (options.design === 'dark' || options.design === 'fragile') {
    // Authored dark mail stays authored; fragile layouts get a paper card.
    return;
  }

  const tokens = resolveTokens(options.theme);
  const surface = parseColor(tokens.surface) ?? { r: 255, g: 255, b: 255 };
  const inverted = options.theme === 'dark';

  adaptElement(root as ParentNode, surface, tokens, inverted);
}

function adaptElement(
  node: ParentNode,
  parentBackground: Rgb,
  tokens: MailTokens,
  invert: boolean,
): void {
  for (const element of Array.from(node.children)) {
    if (!(element instanceof HTMLElement)) continue;
    let background = parseColor(element.style.backgroundColor) ?? parentBackground;

    if (element.style.backgroundColor) {
      const color = parseColor(element.style.backgroundColor);
      if (color) {
        const snapped = snapBackground(color, invert, tokens);
        if (snapped) {
          element.style.backgroundColor = snapped.css;
          background = snapped.rgb;
        } else if (invert) {
          const remapped = remap(color, 'background');
          element.style.backgroundColor = rgbToCss(remapped);
          background = remapped;
        } else {
          background = color;
        }
      }
    }

    if (element.style.color) {
      const color = parseColor(element.style.color);
      if (color) {
        const snapped = snapText(color);
        if (snapped) {
          element.style.color = snapped;
        } else if (invert) {
          const remapped = remap(color, 'text');
          element.style.color = rgbToCss(ensureContrast(remapped, background, textSize(element)));
        } else {
          element.style.color = rgbToCss(ensureContrast(color, background, textSize(element)));
        }
      }
    }

    adaptElement(element, background, tokens, invert);
  }
}

function textSize(element: HTMLElement): number {
  const size = Number.parseFloat(element.style.fontSize);
  return Number.isFinite(size) ? size : 15;
}

function remap(rgb: Rgb, kind: 'text' | 'background'): Rgb {
  const oklch = rgbToOklch(rgb);
  const lightness = kind === 'background'
    ? 0.16 + (1 - oklch.l) * 0.2
    : 0.7 + (1 - oklch.l) * 0.25;
  return oklchToRgb({ l: lightness, c: oklch.c * 0.85, h: oklch.h });
}

function snapBackground(
  rgb: Rgb,
  invert: boolean,
  tokens: MailTokens,
): { css: string; rgb: Rgb } | null {
  const { l, c, h } = rgbToOklch(rgb);
  if (c < 0.04) {
    if (l > 0.93 && invert) {
      return { css: 'var(--surface-default-primary)', rgb: parseColor(tokens.surface) ?? rgb };
    }
    if (l > 0.82 && invert) {
      return { css: 'var(--surface-default-secondary)', rgb: parseColor(tokens.surfaceSecondary) ?? rgb };
    }
  }
  const blue = h > 235 && h < 275 && c > 0.05;
  if (blue && l > 0.4 && tokens.brand) {
    return { css: 'var(--surface-brand-secondary)', rgb: parseColor(tokens.surfaceSecondary) ?? rgb };
  }
  return null;
}

function snapText(rgb: Rgb): string | null {
  const { l, c, h } = rgbToOklch(rgb);
  const blue = h > 235 && h < 285 && c > 0.06;
  if (blue) return 'var(--content-brand-primary)';
  if (c < 0.04) {
    if (l < 0.3) return 'var(--content-default-primary)';
    if (l < 0.55) return 'var(--content-default-secondary)';
  }
  return null;
}

function ensureContrast(rgb: Rgb, background: Rgb, size: number): Rgb {
  const target = size >= 18 ? 3 : 4.5;
  if (contrastRatio(rgb, background) >= target) return rgb;

  const oklch = rgbToOklch(rgb);
  const backgroundLight = relativeLuminance(background) > 0.35;
  let low = backgroundLight ? 0 : oklch.l;
  let high = backgroundLight ? oklch.l : 1;
  let best = rgb;

  for (let step = 0; step < 24; step += 1) {
    const middle = (low + high) / 2;
    const candidate = oklchToRgb({ l: middle, c: oklch.c * 0.85, h: oklch.h });
    if (contrastRatio(candidate, background) >= target) {
      best = candidate;
      if (backgroundLight) low = middle;
      else high = middle;
    } else if (backgroundLight) {
      high = middle;
    } else {
      low = middle;
    }
  }
  return best;
}

/** Exposed for the classifier tests. */
export function classifyHtml(html: string): MailDesign {
  const template = document.createElement('template');
  template.innerHTML = html;
  return classifyMail(template.content);
}
