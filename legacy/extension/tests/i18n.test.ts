import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fa } from '../src/i18n/dictionary';
import { PROVIDERS } from '../src/providers/config';
import { SUGGESTIONS } from '../src/components/ai/empty-state';
import { ERRORS } from '../src/providers/network';
import { failures } from '../src/owa/protocol';
import { toolLabels } from '../src/agent/mailbox-tools';
import { detailLabels } from '../src/agent/messages';
import { titleLabels } from '../src/agent/tool-titles';

function sourceFiles(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...sourceFiles(path));
    } else if (/\.(tsx?|jsx?)$/.test(entry.name)) {
      files.push(path);
    }
  }
  return files;
}

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{(\w+)\}/g)]
    .map((match) => match[1] ?? '')
    .sort();
}

describe('Persian dictionary', () => {
  it('keeps the same placeholders as the English key', () => {
    for (const [english, persian] of Object.entries(fa)) {
      expect(placeholders(persian), english).toEqual(placeholders(english));
    }
  });

  it('contains every static t() key used in the app', () => {
    const used = new Set<string>();
    const pattern = /\bt\(\s*(['"])((?:\\.|(?!\1)[\s\S])*?)\1/g;
    for (const file of sourceFiles(resolve(process.cwd(), 'src'))) {
      const source = readFileSync(file, 'utf8');
      for (const match of source.matchAll(pattern)) {
        const key = match[2];
        if (key && !key.includes('\n')) used.add(key);
      }
    }

    for (const key of used) {
      expect(fa, `Missing Persian translation for: ${key}`).toHaveProperty(key);
    }
  });

  it('covers keys passed through variables at runtime', () => {
    const dynamicKeys = new Set<string>([
      ...Object.values(PROVIDERS).flatMap((provider) => [
        provider.name,
        provider.description,
        provider.detail,
      ]),
      ...SUGGESTIONS.map((suggestion) => suggestion.label),
      ...Object.values(ERRORS),
      ...Object.values(failures),
      ...Object.values(toolLabels),
      ...Object.values(detailLabels),
      ...titleLabels,
      'Results',
      'Message preview',
      'Site access required',
      'Awaiting approval',
      'Authorized',
      'Configured',
      'Error',
      'Not connected',
      'Bulk action',
      'Cannot be undone',
      'To',
      'Subject',
      'Messages',
      'From',
      'Draft',
      'Attachments',
    ]);

    for (const key of dynamicKeys) {
      expect(fa, `Missing Persian translation for: ${key}`).toHaveProperty(key);
    }
  });
});
