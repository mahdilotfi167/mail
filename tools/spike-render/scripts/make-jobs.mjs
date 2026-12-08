#!/usr/bin/env node
/*
 * Builds artifacts/jobs.json: the shared screenshot matrix for Chromium
 * (Playwright) and native WebKitGTK. One URL list, two engines.
 */

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const manifest = JSON.parse(readFileSync(join(root, 'src', 'manifest.json'), 'utf8'));
const base = process.env.SPIKE_BASE_URL || 'http://127.0.0.1:8765';

const jobs = [];

const langs = ['en', 'fa'];
const themes = ['light', 'dark'];
const densities = ['comfortable', 'compact'];

// Full shell: 8 theme/language/density combinations.
for (const lang of langs) {
  for (const theme of themes) {
    for (const density of densities) {
      const fixture = lang === 'fa' ? 'e07' : 'e08';
      const name = `matrix/${lang}-${theme}-${density}`;
      jobs.push({
        kind: 'matrix',
        name,
        fixture,
        lang,
        theme,
        density,
        width: 1600,
        height: 900,
        url: `${base}/src/index.html?fixture=${fixture}&lang=${lang}&theme=${theme}&density=${density}&body=auto&agent=1&controls=0&static=1`,
        out: `artifacts/{engine}/${name}.png`,
      });
    }
  }
}

// Targeted shell states: blocked remote content and a mixed-direction thread.
const stateJobs = [
  {
    name: 'state/en-blocked-remote',
    fixture: 'e24',
    lang: 'en',
    theme: 'light',
    density: 'comfortable',
    body: 'auto',
  },
  {
    name: 'state/fa-mixed-thread',
    fixture: 'e15',
    lang: 'fa',
    theme: 'dark',
    density: 'comfortable',
    body: 'auto',
  },
];
for (const entry of stateJobs) {
  jobs.push({
    kind: 'state',
    name: entry.name,
    fixture: entry.fixture,
    lang: entry.lang,
    theme: entry.theme,
    density: entry.density,
    width: 1600,
    height: 900,
    url: `${base}/src/index.html?fixture=${entry.fixture}&lang=${entry.lang}&theme=${entry.theme}&density=${entry.density}&body=${entry.body}&agent=1&controls=0&static=1`,
    out: `artifacts/{engine}/${entry.name}.png`,
  });
}

// Mail body only: every synthetic email, default mode, at a tall enough
// viewport to include the footer of a typical newsletter.
for (const email of manifest.emails) {
  const pageLang = email.lang === 'fa' ? 'fa' : 'en';
  const name = `body/${email.id}-${email.lang}-${email.mode}`;
  jobs.push({
    kind: 'body',
    name,
    fixture: email.id,
    lang: pageLang,
    theme: 'light',
    density: 'comfortable',
    width: 800,
    height: 900,
    url: `${base}/src/body.html?fixture=${email.id}&lang=${pageLang}&theme=light&body=${email.mode}`,
    out: `artifacts/{engine}/${name}.png`,
  });
}

// Adaptive dark-mode sample plus one paper newsletter, to prove that rich mail
// stays white in dark mode.
const darkSample = manifest.emails.filter((email) =>
  ['letter', 'thread', 'technical'].includes(email.shape),
).slice(0, 6);
const paperSample = manifest.emails.find((email) => email.shape === 'newsletter');
if (paperSample) darkSample.push(paperSample);
for (const email of darkSample) {
  const pageLang = email.lang === 'fa' ? 'fa' : 'en';
  const paper = email.mode === 'paper';
  const name = `body-dark/${email.id}-${email.lang}${paper ? '-paper' : ''}`;
  jobs.push({
    kind: 'body-dark',
    name,
    fixture: email.id,
    lang: pageLang,
    theme: 'dark',
    density: 'comfortable',
    width: 800,
    height: 900,
    url: `${base}/src/body.html?fixture=${email.id}&lang=${pageLang}&theme=dark&body=${paper ? 'paper' : 'adaptive'}`,
    out: `artifacts/{engine}/${name}.png`,
  });
}

mkdirSync(join(root, 'artifacts'), { recursive: true });
const path = join(root, 'artifacts', 'jobs.json');
writeFileSync(path, `${JSON.stringify({
  generatedAt: new Date().toISOString(),
  base,
  fixtureCount: manifest.emails.length,
  jobs,
}, null, 2)}\n`, 'utf8');

const counts = jobs.reduce((acc, job) => {
  acc[job.kind] = (acc[job.kind] ?? 0) + 1;
  return acc;
}, {});
console.log(`Wrote ${path}`);
console.log(JSON.stringify({ total: jobs.length, byKind: counts }, null, 2));
