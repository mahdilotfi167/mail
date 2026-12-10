import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/react';
import { compile } from '@tailwindcss/node';
import { Input, Textarea } from '@/components/ui/input';

async function css(): Promise<string> {
  const base = resolve(__dirname, '../src/styles');
  const compiler = await compile(readFileSync(resolve(base, 'index.css'), 'utf8'), { base, onDependency() {} });
  return compiler.build([]);
}

/** The declaration block of the first rule whose selector contains `needle`. */
function rule(sheet: string, needle: string): string {
  const flat = sheet.replace(/\s+/g, ' ');
  const at = flat.indexOf(needle);
  expect(at, `selector containing ${needle} must exist`).toBeGreaterThan(-1);
  const open = flat.indexOf('{', at);
  return flat.slice(open + 1, flat.indexOf('}', open));
}

describe('text field focus', () => {
  it('replaces the hard outline with a border change and a soft halo', async () => {
    const sheet = await css();
    const block = rule(sheet, ':not([data-bare]):focus');
    expect(block).toContain('outline: none');
    expect(block).toContain('border-color: var(--border-brand-primary)');
    expect(block).toContain('box-shadow: 0 0 0 3px var(--focus-halo)');
  });

  it('animates border, shadow and background instead of snapping', async () => {
    const block = rule(await css(), "[type='hidden'], [data-bare]),");
    expect(block).toContain('border-color 150ms');
    expect(block).toContain('box-shadow 150ms');
    expect(block).toContain('background-color 150ms');
  });

  it('darkens the border on hover but not while focused or disabled', async () => {
    const sheet = (await css()).replace(/\s+/g, ' ');
    expect(sheet).toContain(':hover:not(:disabled, :focus)');
    const block = rule(sheet, ':hover:not(:disabled, :focus)');
    expect(block).toContain('border-color: color-mix');
  });

  it('supports an invalid state with the negative colour', async () => {
    const sheet = await css();
    expect(rule(sheet, "input[aria-invalid='true']:not([data-bare]),")).toContain('--content-negative-primary');
    expect(sheet.replace(/\s+/g, ' ')).toContain("[aria-invalid='true']:not([data-bare]):focus");
  });

  it('keeps checkboxes, radios, files and ranges out of the field rules', async () => {
    const sheet = (await css()).replace(/\s+/g, ' ');
    for (const type of ['checkbox', 'radio', 'file', 'range']) expect(sheet).toContain(`[type='${type}'`);
  });

  it('never draws its own ring on a bare field, because the container does', async () => {
    const sheet = await css();
    const block = rule(sheet, 'input[data-bare],');
    expect(block).toContain('outline: none');
    expect(block).toContain('animation: none');
  });
});

describe('field containers', () => {
  it('show the same border and halo when a bare field inside is focused', async () => {
    const sheet = await css();
    const shell = rule(sheet, '.field-shell:focus-within');
    expect(shell).toContain('border-color: var(--border-brand-primary)');
    expect(shell).toContain('box-shadow: 0 0 0 3px var(--focus-halo)');
    const row = rule(sheet, '.field-row:focus-within');
    expect(row).toContain('border-bottom-color: var(--border-brand-primary)');
  });
});

describe('keyboard focus on buttons and other controls', () => {
  it('uses a soft translucent ring that fades in, for keyboard focus only', async () => {
    const flat = (await css()).replace(/\s+/g, ' ');
    const at = flat.indexOf(':focus-visible {');
    expect(at).toBeGreaterThan(-1);
    // Tailwind adds a plain-colour fallback before the colour-mix line, so
    // read the declarations through to the animation.
    const block = flat.slice(flat.indexOf('{', at) + 1, flat.indexOf('animation: focus-ring-in', at) + 40);
    expect(block).toContain('color-mix(in oklab, var(--focus-ring) 60%, transparent)');
    expect(block).toContain('animation: focus-ring-in 140ms');
    expect(flat).toContain('@keyframes focus-ring-in');
    expect(flat).not.toContain(':focus-visible { outline: 2px solid var(--focus-ring); outline-offset');
  });
});

describe('Input and Textarea', () => {
  it('no longer set their own focus border, so there is no double border', () => {
    const { container } = render(<><Input /><Textarea /></>);
    for (const element of container.querySelectorAll('input, textarea')) {
      expect(element.className).not.toContain('focus-visible:border');
    }
  });

  it('mark bare fields so the container shows the state', () => {
    const { container } = render(<><Input bare /><Textarea bare /><Input /></>);
    const [a, b] = container.querySelectorAll('[data-bare="true"]');
    expect(a?.tagName).toBe('INPUT');
    expect(b?.tagName).toBe('TEXTAREA');
    expect(container.querySelectorAll('[data-bare]').length).toBe(2);
  });
});

describe('borderless fields are wrapped in a container that shows focus', () => {
  const root = resolve(__dirname, '../src/components');
  const read = (file: string) => readFileSync(resolve(root, file), 'utf8');

  it.each([
    ['composer/composer.tsx', 'field-row', 'bare'],
    ['composer/recipient-field.tsx', 'field-row', 'data-bare="true"'],
    ['shell/command-palette.tsx', 'field-row', 'bare'],
    ['ai/agent-panel.tsx', 'field-shell', 'bare'],
  ])('%s', (file, container, marker) => {
    const source = read(file);
    expect(source).toContain(container);
    expect(source).toContain(marker);
    expect(source).not.toContain('focus-visible:outline-none');
  });
});
