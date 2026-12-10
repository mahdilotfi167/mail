// Release builds must not ship the web inspector. Fails when the `devtools`
// Cargo feature is enabled for tauri, or when the window switch is removed.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const failures = [];

const manifest = readFileSync(resolve(root, 'src-tauri/Cargo.toml'), 'utf8');
for (const line of manifest.split('\n')) {
  if (/^\s*tauri\s*=/.test(line) && /devtools/.test(line)) failures.push(`Cargo.toml enables the tauri "devtools" feature: ${line.trim()}`);
}

const windows = readFileSync(resolve(root, 'src-tauri/src/commands/windows.rs'), 'utf8');
if (!/pub const DEVTOOLS: bool = cfg!\(debug_assertions\);/.test(windows)) failures.push('windows.rs no longer ties DEVTOOLS to debug_assertions');
const builders = (windows.match(/WebviewWindowBuilder::new\(/g) ?? []).length;
const guarded = (windows.match(/\.devtools\(DEVTOOLS\)/g) ?? []).length;
if (builders !== guarded) failures.push(`${builders} window builders but ${guarded} .devtools(DEVTOOLS) calls`);

const config = JSON.parse(readFileSync(resolve(root, 'src-tauri/tauri.conf.json'), 'utf8'));
for (const window of config.app.windows ?? []) {
  if (window.create !== false) failures.push(`window "${window.label}" is created by config, so it skips the devtools switch (set "create": false)`);
}

if (failures.length) {
  console.error(failures.map((message) => `✗ ${message}`).join('\n'));
  process.exit(1);
}
console.log('✓ web inspector is limited to debug builds');
