import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import manifest from '../public/manifest.json';
import pkg from '../package.json';

describe('extension manifest', () => {
  it('has no default mailbox permission or static mailbox script', () => {
    expect(manifest).not.toHaveProperty('host_permissions');
    expect(manifest).not.toHaveProperty('content_scripts');
    expect(manifest.permissions).toContain('scripting');
    expect(manifest.optional_host_permissions).toEqual(expect.arrayContaining(['http://*/*', 'https://*/*']));
  });
  it('uses the package version and references existing pages and icons', () => {
    expect(manifest.version).toBe(pkg.version);
    for (const page of [manifest.side_panel.default_path, manifest.options_page]) {
      expect(existsSync(new URL(`../${page}`, import.meta.url)), page).toBe(true);
    }
    for (const icon of [...Object.values(manifest.icons), ...Object.values(manifest.action.default_icon)]) {
      expect(existsSync(new URL(`../public/${icon}`, import.meta.url)), icon).toBe(true);
    }
  });

  it.each(['en', 'fa'])('defines the manifest messages in %s', (locale) => {
    const url = new URL(`../public/_locales/${locale}/messages.json`, import.meta.url);
    const messages = JSON.parse(readFileSync(url, 'utf8')) as Record<string, { message: string }>;
    for (const [, key] of JSON.stringify(manifest).matchAll(/__MSG_(\w+)__/g)) {
      expect(messages[key ?? '']?.message, key).toBeTruthy();
    }
  });
});
