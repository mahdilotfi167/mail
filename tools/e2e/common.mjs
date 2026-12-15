import { lstat, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export class CliError extends Error {}

export async function cli(command, run) {
  try {
    console.log(JSON.stringify({ ok: true, ...(await run()) }));
  } catch (error) {
    // Automation errors can contain selectors, form input, URLs or page text.
    console.log(JSON.stringify({ ok: false, error: error instanceof CliError
      ? error.message : `${command ?? 'Command'} failed (${error.name ?? 'Error'})` }));
    process.exitCode = 1;
  }
}

export function requireArgs(args, min, max = min) {
  if (args.length < min || args.length > max || args.slice(0, min).some((arg) => !arg)) {
    throw new CliError('Invalid arguments; see help');
  }
}

export function parseJson(text) {
  try { return JSON.parse(text); } catch { throw new CliError('Invalid JSON argument or file'); }
}

export function timeoutMs(raw = '10000') {
  const ms = Number(raw);
  if (!Number.isInteger(ms) || ms < 1 || ms > 90_000) throw new CliError('Timeout must be 1–90000 ms');
  return ms;
}

export async function waitFor(probe, ms) {
  const deadline = Date.now() + ms;
  do {
    const result = await probe(Math.max(1, deadline - Date.now()));
    if (result) return result;
    if (Date.now() < deadline) await delay(Math.min(200, deadline - Date.now()));
  } while (Date.now() < deadline);
  throw new CliError('Timed out waiting for the requested state');
}

export async function privateRun(path) {
  const dir = resolve(path);
  const stat = await lstat(dir);
  if (!stat.isDirectory() || stat.uid !== process.getuid() || (stat.mode & 0o077) !== 0) {
    throw new CliError('Use an existing, owner-only run directory (mode 0700)');
  }
  return dir;
}

export async function writePrivate(path, contents) {
  if (!contents?.length) throw new CliError('No artifact was returned');
  await writeFile(path, contents, { flag: 'wx', mode: 0o600 });
}

// Standalone functions: serialized and executed in both browser engines.
export function authFormVisible() {
  return Array.from(document.querySelectorAll('input[type="password"], input[autocomplete~="current-password"], input[autocomplete~="one-time-code"]'))
    .some((el) => el.getClientRects().length && getComputedStyle(el).visibility === 'visible');
}

export function snapshot(selector) {
  const root = document.querySelector(selector || 'body');
  if (!root || !root.getClientRects().length || getComputedStyle(root).visibility !== 'visible') return null;
  const implicit = { a: 'link', button: 'button', input: 'input', select: 'combobox',
    textarea: 'textbox', h1: 'heading', h2: 'heading', h3: 'heading', header: 'banner',
    footer: 'contentinfo', main: 'main', nav: 'navigation', aside: 'complementary',
    ul: 'list', ol: 'list', li: 'listitem', img: 'img', iframe: 'iframe' };
  const nodes = [];
  const walk = (el, depth) => {
    if (nodes.length >= 350 || el.hidden || el.getAttribute('aria-hidden') === 'true' || getComputedStyle(el).display === 'none') return;
    const visible = el.getClientRects().length && getComputedStyle(el).visibility === 'visible';
    const role = el.getAttribute('role') || implicit[el.localName];
    if (role && visible) {
      const label = el.getAttribute('aria-labelledby')?.split(/\s+/)
        .map((id) => document.getElementById(id)?.textContent || '').join(' ').trim();
      const name = el.getAttribute('aria-label') || label || el.getAttribute('title') ||
        el.getAttribute('alt') || el.labels?.[0]?.innerText ||
        (/^(button|link|heading|option|menuitem|tab)$/.test(role) ? el.innerText : '');
      const states = {};
      for (const attr of ['aria-pressed', 'aria-expanded', 'aria-selected', 'aria-checked', 'aria-disabled', 'aria-current']) {
        if (el.hasAttribute(attr)) states[attr] = el.getAttribute(attr);
      }
      nodes.push({ depth: depth++, role, name: (name || '').trim().slice(0, 300), ...states });
    }
    for (const child of el.children) walk(child, depth);
  };
  walk(root, 0);
  return { text: (root.innerText || '').trim().slice(0, 50_000), nodes };
}
