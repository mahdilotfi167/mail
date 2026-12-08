#!/usr/bin/env node
/*
 * Structural checks on the generated synthetic fixtures. These are harness
 * sanity checks, not a substitute for the Rust sanitizer or for real mail.
 */

import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const manifest = JSON.parse(readFileSync(join(root, 'src', 'manifest.json'), 'utf8'));
const emails = JSON.parse(
  readFileSync(join(root, 'src', 'fixtures.js'), 'utf8')
    .replace(/^[\s\S]*?window\.__SPIKE_EMAILS__ = /, '')
    .replace(/;\s*$/, ''),
);

const failures = [];
const ids = new Set();

if (emails.length !== 50) failures.push(`expected 50 fixtures, got ${emails.length}`);
if (manifest.emails.length !== emails.length) failures.push('manifest count differs');

for (const email of emails) {
  if (ids.has(email.id)) failures.push(`duplicate id ${email.id}`);
  ids.add(email.id);
  if (!email.subject) failures.push(`${email.id}: missing subject`);
  if (!email.fromName || !email.fromAddress) failures.push(`${email.id}: missing sender`);
  if (!email.bodyHtml || email.bodyHtml.length < 20) failures.push(`${email.id}: empty body`);
  if (!email.preview) failures.push(`${email.id}: empty preview`);
  if (!['paper', 'adaptive'].includes(email.mode)) failures.push(`${email.id}: bad mode`);
  if (!['fa', 'en', 'mixed'].includes(email.lang)) failures.push(`${email.id}: bad lang`);
  const html = email.bodyHtml;
  for (const forbidden of ['<script', '<iframe', '<object', '<embed', '<form', 'javascript:', 'onerror=', 'onclick=','onload=']) {
    if (html.toLowerCase().includes(forbidden)) failures.push(`${email.id}: contains ${forbidden}`);
  }
  if (/\ssrc\s*=\s*["']https?:/i.test(html)) failures.push(`${email.id}: remote image src survived`);
  if (/style\s*=\s*["'][^"']*url\s*\(/i.test(html)) failures.push(`${email.id}: style url() survived`);
  if (email.blockedRemote > 0 && !html.includes('Remote image blocked')) {
    failures.push(`${email.id}: blockedRemote set but placeholder missing`);
  }
}

const stats = {
  total: emails.length,
  byLang: emails.reduce((acc, email) => {
    acc[email.lang] = (acc[email.lang] ?? 0) + 1;
    return acc;
  }, {}),
  paper: emails.filter((email) => email.mode === 'paper').length,
  blockedRemote: emails.filter((email) => email.blockedRemote > 0).length,
  attachments: emails.filter((email) => email.attachments.length > 0).length,
  failures: failures.length,
};

console.log(JSON.stringify(stats, null, 2));
if (failures.length) {
  console.error('\nFixture check failed:');
  for (const failure of failures) console.error(`- ${failure}`);
  process.exit(1);
}
console.log('Fixture checks passed (synthetic harness data only).');
