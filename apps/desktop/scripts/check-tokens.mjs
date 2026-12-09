#!/usr/bin/env node
// DESIGN.md §16.2: components use role tokens and logical properties only.
// Raw hex values are allowed in tokens.css (and only there). Arbitrary type
// sizes and physical margins/paddings are rejected in components.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const root = new URL('../ui/src/', import.meta.url).pathname;
const failures = [];

function walk(dir) {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    const stat = statSync(path);
    if (stat.isDirectory()) walk(path);
    else if (/\.(tsx?|css)$/.test(entry)) check(path);
  }
}

function lineOf(source, index) {
  return source.slice(0, index).split('\n').length;
}

function check(path) {
  const rel = relative(root, path);
  if (rel === 'styles/tokens.css' || rel.endsWith('tokens.css')) return;
  // The CSS allowlist has to name physical properties because sender mail uses
  // them; those strings are policy data, not component styling.
  const policyFile = rel.endsWith('mail/content/sanitize.ts');
  const source = readFileSync(path, 'utf8');

  for (const [label, pattern] of [
    ['raw hex colour', /#[0-9a-fA-F]{3,8}\b/g],
    ['arbitrary type size', /text-\[\d/g],
    ['physical margin', /\b(?:ml|mr)-[a-z0-9[]/g],
    ['physical padding', /\b(?:pl|pr)-[a-z0-9[]/g],
    ['physical inset', /\b(?:left|right)-[a-z0-9[]/g],
    ['physical text align', /text-(?:left|right)\b/g],
  ]) {
    let match;
    while ((match = pattern.exec(source))) {
      // Allow hex inside CSS variables in the mail frame fallbacks only.
      if (rel.includes('mail-body-frame') && label === 'raw hex colour') continue;
      if (policyFile && label.startsWith('physical')) continue;
      failures.push(`${rel}:${lineOf(source, match.index)} ${label}: ${match[0]}`);
    }
  }
}

walk(root);
if (failures.length > 0) {
  console.error('Token/logical-property check failed:\n' + failures.map((item) => `  ${item}`).join('\n'));
  process.exit(1);
}
console.log('Token/logical-property check passed.');
