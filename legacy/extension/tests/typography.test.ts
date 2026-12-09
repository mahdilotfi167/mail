import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const read = (path: string) => readFileSync(resolve(process.cwd(), path), 'utf8');
const tokens = read('src/styles/tokens.css');
const fonts = read('src/styles/fonts.css');
const base = read('src/index.css');

describe('extension typography', () => {
  it('keeps the design-system font on body in Chrome extension pages', () => {
    const body = base.match(/\n  body \{([\s\S]*?)\n  \}/)?.[1] ?? '';

    // Chrome injects a legacy default stylesheet into extension pages that
    // sets the body font, so the override has to win the cascade.
    expect(body).toContain('font-family: var(--font-ui) !important;');
    expect(body).toContain('font-size: 16px !important;');
  });

  it('switches the interface font to the Persian stack for Persian', () => {
    expect(tokens).toContain(':root:lang(fa)');
    expect(tokens).toMatch(/:root:lang\(fa\)\s*\{\s*--font-ui:\s*var\(--font-persian\);/);
  });

  it('bundles Vazirmatn for Arabic script and as the Persian fallback', () => {
    expect(tokens).toMatch(/--font-persian:\s*"Vazirmatn Variable"/);
    expect(tokens).toMatch(/--font-content:\s*"Inter",\s*var\(--font-persian\)/);
    expect(fonts).toContain('font-family: "Vazirmatn Variable";');
    expect(fonts).toMatch(/unicode-range:\s*U\+0600-06FF/);
  });
});
