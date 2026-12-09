/**
 * Locate an already-built Tauri desktop binary.
 *
 * This module deliberately never builds anything. The desktop app is built by
 * the owner of apps/desktop (or by CI once, in the Tauri job), because a second
 * local build is expensive and easy to get wrong on a constrained disk.
 */
import { accessSync, constants, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const isWindows = process.platform === 'win32';
const targetDirs = [
  'apps/desktop/src-tauri/target/debug',
  'apps/desktop/src-tauri/target/release',
  'target/debug',
  'target/release',
];

const ignoredExtensions = new Set([
  '.a', '.d', '.dll', '.dylib', '.o', '.pdb', '.rlib', '.so', '.rmeta',
]);

// Other workspace binaries can sit in the same target directory. They are not
// the desktop app, so never let an unconfigured target directory pick one.
const ignoredNames = new Set([
  'mock-exchange',
  'mock-exchange.exe',
  'tauri-driver',
  'tauri-driver.exe',
  'mail-agent-cli',
  'mail-agent-cli.exe',
]);

export class AppDiscoveryError extends Error {
  constructor(message) {
    super(message);
    this.name = 'AppDiscoveryError';
  }
}

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, 'utf8'));
  } catch {
    return null;
  }
}

function readCargoPackageName(path) {
  try {
    const text = readFileSync(path, 'utf8');
    return text.match(/^\s*name\s*=\s*"([^"]+)"/m)?.[1] ?? null;
  } catch {
    return null;
  }
}

function configuredNames(root) {
  const names = new Set();
  const config = readJson(join(root, 'apps/desktop/src-tauri/tauri.conf.json'));
  if (config) {
    for (const value of [
      config.productName,
      config.mainBinaryName,
      config.package?.productName,
      config.package?.name,
    ]) {
      if (typeof value === 'string' && value.trim()) names.add(value.trim());
    }
  }
  const cargoName = readCargoPackageName(join(root, 'apps/desktop/src-tauri/Cargo.toml'));
  if (cargoName) names.add(cargoName);
  return [...names];
}

function normalizeName(value) {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

function nameVariants(names) {
  const variants = new Set();
  for (const name of names) {
    variants.add(name);
    variants.add(name.replace(/\s+/g, '-'));
    variants.add(name.replace(/\s+/g, '_'));
    variants.add(name.replace(/[-_]+/g, '-'));
    variants.add(name.replace(/[-_]+/g, '_'));
    variants.add(normalizeName(name));
  }
  return [...variants].filter(Boolean);
}

function isExecutableFile(path) {
  try {
    if (!statSync(path).isFile()) return false;
    if (isWindows) return path.toLowerCase().endsWith('.exe');
    accessSync(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

function scoreCandidate(fileName, variants) {
  const lower = fileName.toLowerCase();
  if (variants.some((variant) => lower === variant.toLowerCase())) return 100;
  if (variants.some((variant) => lower === `${variant.toLowerCase()}.exe`)) return 100;
  if (variants.some((variant) => normalizeName(lower) === normalizeName(variant))) return 90;
  if (variants.some((variant) => lower.includes(variant.toLowerCase()))) return 60;
  return 10;
}

/**
 * @param {{ root?: string, explicit?: string, env?: NodeJS.ProcessEnv }} options
 * @returns {{ path: string, source: string, candidates: string[], names: string[] } | null}
 */
export function discoverAppBinary({ root = process.cwd(), explicit, env = process.env } = {}) {
  const requested = explicit || env.DESKTOP_SMOKE_APP;
  if (requested) {
    const path = resolve(root, requested);
    if (!isExecutableFile(path)) {
      throw new AppDiscoveryError(
        `DESKTOP_SMOKE_APP/--app is not an executable file: ${path}`,
      );
    }
    return { path, source: explicit ? '--app' : 'DESKTOP_SMOKE_APP', candidates: [path], names: [] };
  }

  const names = configuredNames(root);
  const variants = nameVariants(names);
  const found = [];

  for (const [dirIndex, relativeDir] of targetDirs.entries()) {
    const dir = join(root, relativeDir);
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const entry of entries) {
      if (!entry.isFile()) continue;
      if (entry.name.startsWith('.')) continue;
      if (ignoredNames.has(entry.name.toLowerCase())) continue;
      if (ignoredExtensions.has(entry.name.slice(entry.name.lastIndexOf('.')).toLowerCase())) continue;
      const path = join(dir, entry.name);
      if (!isExecutableFile(path)) continue;
      found.push({
        path,
        name: entry.name,
        score: scoreCandidate(entry.name, variants),
        dirIndex,
      });
    }
  }

  if (found.length === 0) return null;

  // If the Tauri configuration gives us names, only accept a plausible name
  // match. Falling back to an arbitrary binary in target/debug could select a
  // test tool instead of the app.
  const candidates = variants.length
    ? found.filter((candidate) => candidate.score >= 60)
    : found;
  if (candidates.length === 0) return null;

  // Prefer a name match, then the earlier target directory (debug before
  // release), so having both builds on disk is not ambiguous.
  candidates.sort(
    (a, b) => b.score - a.score || a.dirIndex - b.dirIndex || a.name.localeCompare(b.name),
  );
  const best = candidates[0];
  const ties = candidates.filter(
    (candidate) => candidate.score === best.score && candidate.dirIndex === best.dirIndex,
  );
  if (ties.length > 1) {
    const candidates = ties.map((candidate) => candidate.path);
    throw new AppDiscoveryError(
      `ambiguous desktop binary; pass --app. Candidates:\n  ${candidates.join('\n  ')}`,
    );
  }

  return {
    path: best.path,
    source: best.score >= 90 ? 'tauri configuration' : 'target directory',
    candidates: found.slice(0, 5).map((candidate) => candidate.path),
    names,
  };
}
