// The webview must not hold opener, shell, fs or http permissions. Links,
// attachments and dialogs go through Rust commands, which validate the input;
// granting the plugin commands here would let any script in a window bypass
// those checks. See docs/spec/security-serious-issues-plan.md.
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const capabilities = process.argv[2]
  ? resolve(process.argv[2])
  : resolve(root, 'src-tauri/capabilities');
const forbidden = ['opener:', 'shell:', 'fs:', 'http:'];
const failures = [];

for (const file of readdirSync(capabilities).filter((name) => name.endsWith('.json'))) {
  const { identifier, windows, permissions } = JSON.parse(
    readFileSync(resolve(capabilities, file), 'utf8'),
  );
  const scope = (windows ?? []).join(', ') || 'no windows';
  for (const permission of permissions ?? []) {
    const value = typeof permission === 'string' ? permission : (permission?.identifier ?? '');
    const prefix = forbidden.find((name) => value.startsWith(name));
    if (prefix) {
      failures.push(
        `${file} (${identifier || 'unnamed'}) grants "${value}" to ${scope}; ` +
          `remove the ${prefix} permission`,
      );
    }
  }
}

if (failures.length) {
  console.error(failures.map((message) => `✗ ${message}`).join('\n'));
  process.exit(1);
}
console.log('✓ no window holds an opener, shell, fs or http permission');
