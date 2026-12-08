#!/usr/bin/env node
/*
 * Compares captured screenshots engine-to-engine and writes:
 *   artifacts/report.json   machine-readable metrics
 *   artifacts/report.md     human summary, with the synthetic-data caveat
 *   artifacts/review.html   contact sheet for manual inspection
 *   artifacts/diffs/*.png   pixel diffs for pairs above the noise floor
 */

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PNG } from 'pngjs';
import pixelmatch from 'pixelmatch';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const artifacts = join(root, 'artifacts');
const jobsFile = JSON.parse(readFileSync(join(artifacts, 'jobs.json'), 'utf8'));
const manifest = JSON.parse(readFileSync(join(root, 'src', 'manifest.json'), 'utf8'));
const engines = ['chromium', 'webkitgtk', 'webkit'].filter((engine) =>
  existsSync(join(artifacts, engine, 'capture.json')),
);

if (!engines.includes('chromium')) {
  console.error('No Chromium capture found. Run the capture container first.');
  process.exit(1);
}

const reference = 'chromium';
const comparisons = engines.filter((engine) => engine !== reference);

function readCapture(engine) {
  try {
    return JSON.parse(readFileSync(join(artifacts, engine, 'capture.json'), 'utf8'));
  } catch {
    return null;
  }
}

function loadPng(path) {
  return PNG.sync.read(readFileSync(path));
}

mkdirSync(join(artifacts, 'diffs'), { recursive: true });

const pairs = [];
for (const job of jobsFile.jobs) {
  const base = join(root, job.out.replace('{engine}', reference));
  if (!existsSync(base)) continue;
  for (const engine of comparisons) {
    const other = join(root, job.out.replace('{engine}', engine));
    if (!existsSync(other)) continue;
    const entry = {
      name: job.name,
      kind: job.kind,
      fixture: job.fixture,
      reference: base,
      other,
      engine,
      ratio: null,
      diffPixels: null,
      width: null,
      height: null,
      note: null,
    };
    try {
      const a = loadPng(base);
      const b = loadPng(other);
      if (a.width !== b.width || a.height !== b.height) {
        entry.note = `size mismatch: ${a.width}x${a.height} vs ${b.width}x${b.height}`;
        entry.width = a.width;
        entry.height = a.height;
        pairs.push(entry);
        continue;
      }
      const diff = new PNG({ width: a.width, height: a.height });
      const changed = pixelmatch(a.data, b.data, diff.data, a.width, a.height, {
        threshold: 0.15,
        includeAA: false,
      });
      entry.width = a.width;
      entry.height = a.height;
      entry.diffPixels = changed;
      entry.ratio = changed / (a.width * a.height);
      if (entry.ratio > 0.001) {
        const diffName = `${job.name.replaceAll('/', '__')}--${reference}-vs-${engine}.png`;
        const diffPath = join(artifacts, 'diffs', diffName);
        writeFileSync(diffPath, PNG.sync.write(diff));
        entry.diff = `diffs/${diffName}`;
      }
    } catch (error) {
      entry.note = String(error);
    }
    pairs.push(entry);
  }
}

function summarize(engine) {
  const list = pairs.filter((pair) => pair.engine === engine && pair.ratio != null);
  if (!list.length) return null;
  const ratios = list.map((pair) => pair.ratio).sort((a, b) => a - b);
  const percentile = (p) => ratios[Math.min(ratios.length - 1, Math.floor(ratios.length * p))];
  return {
    compared: list.length,
    mean: ratios.reduce((sum, value) => sum + value, 0) / ratios.length,
    median: percentile(0.5),
    p90: percentile(0.9),
    max: ratios[ratios.length - 1],
    over1pct: ratios.filter((value) => value > 0.01).length,
    over3pct: ratios.filter((value) => value > 0.03).length,
    over5pct: ratios.filter((value) => value > 0.05).length,
  };
}

function byKind(engine, kind) {
  const list = pairs.filter((pair) => pair.engine === engine && pair.kind === kind && pair.ratio != null);
  if (!list.length) return null;
  return {
    compared: list.length,
    mean: list.reduce((sum, pair) => sum + pair.ratio, 0) / list.length,
    max: Math.max(...list.map((pair) => pair.ratio)),
    over3pct: list.filter((pair) => pair.ratio > 0.03).length,
  };
}

const captureInfo = Object.fromEntries(
  engines.map((engine) => [engine, readCapture(engine)]),
);

const report = {
  generatedAt: new Date().toISOString(),
  status: 'preliminary',
  caveat:
    'SYNTHETIC FIXTURES ONLY. PLAN-platform R2 requires 50 real, sanitized HTML emails from dump/ and a side-by-side Chrome check. This run cannot pass R2.',
  fixtureCount: jobsFile.fixtureCount,
  engines,
  captureInfo,
  comparisons: Object.fromEntries(
    comparisons.map((engine) => [engine, {
      overall: summarize(engine),
      matrix: byKind(engine, 'matrix'),
      state: byKind(engine, 'state'),
      body: byKind(engine, 'body'),
      bodyDark: byKind(engine, 'body-dark'),
    }]),
  ),
  worst: pairs
    .filter((pair) => pair.ratio != null)
    .sort((a, b) => b.ratio - a.ratio)
    .slice(0, 15)
    .map((pair) => ({
      name: pair.name,
      engine: pair.engine,
      kind: pair.kind,
      ratio: pair.ratio,
      diff: pair.diff ?? null,
    })),
  pairs,
};

writeFileSync(join(artifacts, 'report.json'), `${JSON.stringify(report, null, 2)}\n`, 'utf8');

const pct = (value) => `${(value * 100).toFixed(2)}%`;
const lines = [];
lines.push('# R2 rendering spike — preliminary report');
lines.push('');
lines.push(`Generated: ${report.generatedAt}`);
lines.push('');
lines.push('> **Status: PRELIMINARY. R2 is not passed.**');
lines.push('>');
lines.push('> These captures use 50 **synthetic** sanitized bilingual fixtures. R2');
lines.push('> requires 50 **real** HTML emails from `dump/` and a comparison with');
lines.push('> Chrome. No `dump/` sample exists in this checkout, so this report only');
lines.push('> proves that the harness runs and gives an early signal.');
lines.push('');
lines.push('## Engines');
lines.push('');
for (const engine of engines) {
  const info = captureInfo[engine];
  const webkitVersion = info?.webkit
    ? `${info.webkit.major}.${info.webkit.minor}.${info.webkit.micro}`
    : null;
  lines.push(`- **${engine}**: ${info?.status ?? 'unknown'}` +
    (webkitVersion ? `, WebKitGTK ${webkitVersion}` : '') +
    (info?.jobCount ? `, ${info.jobCount} jobs` : ''));
}
lines.push('');
lines.push('## Fixtures');
lines.push('');
lines.push(`- ${report.fixtureCount} synthetic emails: 20 Persian, 20 English, 10 mixed.`);
lines.push(`- ${manifest.emails.filter((email) => email.mode === 'paper').length} paper (newsletter, report, technical/code), ${manifest.emails.filter((email) => email.mode === 'adaptive').length} adaptive (letter, quoted thread).`);
lines.push('- 4 fixtures contain a blocked remote image; 28 have attachments.');
lines.push('- Shapes: letter, quoted thread, newsletter, report table, technical/code.');
lines.push('');
const chromiumJobs = captureInfo.chromium?.jobs ?? [];
const matrixChecks = chromiumJobs.filter((job) => job.checks && job.name.startsWith('matrix/'));
if (matrixChecks.length) {
  lines.push('## Layout checks (Chromium)');
  lines.push('');
  lines.push('| job | dir | lang | theme | rows | selected | agent | Inter | Vazirmatn |');
  lines.push('|---|---|---|---|---:|---:|---|---|---|');
  for (const job of matrixChecks) {
    const check = job.checks;
    lines.push(`| ${job.name} | ${check.dir} | ${check.lang} | ${check.theme} | ${check.rows} | ${check.selected} | ${check.agentVisible ? 'on' : 'off'} | ${check.fonts.inter ? 'yes' : 'no'} | ${check.fonts.vazirmatn ? 'yes' : 'no'} |`);
  }
  lines.push('');
  lines.push('A matrix row with `dir=rtl`, 50 rows, one selected row and the agent');
  lines.push('visible is the shell half of the check. Fonts are bundled; Vazirmatn');
  lines.push('may read `no` in an all-English document because its `unicode-range`');
  lines.push('faces load lazily.');
  lines.push('');
}
lines.push('## Pixel comparison (Chromium reference)');
lines.push('');for (const engine of comparisons) {
  const summary = report.comparisons[engine].overall;
  if (!summary) {
    lines.push(`- ${engine}: no comparable pair.`);
    continue;
  }
  lines.push(`### ${engine}`);
  lines.push('');
  lines.push(`- ${summary.compared} pairs; mean ${pct(summary.mean)}, median ${pct(summary.median)}, p90 ${pct(summary.p90)}, max ${pct(summary.max)}.`);
  lines.push(`- Pairs above 1%: ${summary.over1pct}; above 3%: ${summary.over3pct}; above 5%: ${summary.over5pct}.`);
  const matrix = report.comparisons[engine].matrix;
  const state = report.comparisons[engine].state;
  const body = report.comparisons[engine].body;
  if (matrix) lines.push(`- Full shell (${matrix.compared}): mean ${pct(matrix.mean)}, max ${pct(matrix.max)}.`);
  if (state) lines.push(`- Targeted states (${state.compared}): mean ${pct(state.mean)}, max ${pct(state.max)}.`);
  if (body) lines.push(`- Mail body (${body.compared}): mean ${pct(body.mean)}, max ${pct(body.max)}, over 3%: ${body.over3pct}.`);
  lines.push('');
}
lines.push('Pixel ratios include expected rasterizer, font-hinting and anti-aliasing');
lines.push('differences. Treat them as a triage signal, not a pass/fail gate; open');
lines.push('`review.html` and the diff images to judge layout, clipping, bidi and font');
lines.push('fallback problems.');
lines.push('');
lines.push('## Worst pairs');
lines.push('');
lines.push('| job | engine | ratio | diff |');
lines.push('|---|---|---:|---|');
for (const pair of report.worst) {
  lines.push(`| ${pair.name} | ${pair.engine} | ${pct(pair.ratio)} | ${pair.diff ? `[png](${pair.diff})` : '—'} |`);
}
lines.push('');
lines.push('## What this still needs for R2');
lines.push('');
lines.push('1. 50 real HTML emails from `dump/`, sanitized with the production allowlist');
lines.push('   (Rust `ammonia` config), not the JS approximation in this spike.');
lines.push('2. Re-run the same jobs against the real sample.');
lines.push('3. A human side-by-side review of Persian/English mixed threads in Chrome');
lines.push('   and WebKitGTK, especially fonts, bidi ordering and quoted history.');
lines.push('4. The same check at Windows WebView2 and macOS WKWebView before shipping.');
lines.push('');
writeFileSync(join(artifacts, 'report.md'), `${lines.join('\n')}\n`, 'utf8');

// Contact sheet for manual review.
const matrixJobs = jobsFile.jobs.filter((job) => job.kind === 'matrix' || job.kind === 'state');
const worstNames = report.worst.filter((pair) => pair.kind !== 'matrix').slice(0, 12);
const cards = [];
for (const job of matrixJobs) {
  cards.push({
    title: job.name,
    reference: `${reference}/${job.name}.png`,
    other: comparisons[0] ? `${comparisons[0]}/${job.name}.png` : null,
  });
}
for (const pair of worstNames) {
  cards.push({
    title: `${pair.name} (${pct(pair.ratio)})`,
    reference: `${reference}/${pair.name}.png`,
    other: `${pair.engine}/${pair.name}.png`,
    diff: pair.diff ?? null,
  });
}
const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>R2 spike review</title>
<style>
  body { margin: 0; padding: 24px; background: #ffffff; color: #253035; font: 14px/20px system-ui, sans-serif; }
  h1 { font-size: 22px; }
  .warn { padding: 12px 16px; background: #fff8db; border: 1px solid #ffd100; border-radius: 8px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin-block: 20px 32px; }
  figure { margin: 0; }
  figure img { display: block; width: 100%; height: auto; border: 1px solid #e4eaec; border-radius: 8px; }
  figcaption { margin-block-start: 6px; color: #587381; font-size: 12px; }
  section { margin-block-start: 32px; }
  code { font-family: ui-monospace, monospace; }
</style></head>
<body>
<h1>R2 rendering spike — manual review</h1>
<p class="warn"><b>Preliminary only.</b> These are synthetic fixtures, not the 50 real
emails from <code>dump/</code> that R2 requires. Left: Chromium. Right: ${comparisons[0] ?? 'WebKit'}.</p>
${cards.map((card) => `<section><h2>${card.title}</h2><div class="grid">
  <figure><img src="${card.reference}" alt="Chromium"><figcaption>Chromium</figcaption></figure>
  ${card.other ? `<figure><img src="${card.other}" alt="${comparisons[0]}"><figcaption>${comparisons[0]}</figcaption></figure>` : ''}
  ${card.diff ? `<figure><img src="${card.diff}" alt="pixel diff"><figcaption>Pixel diff</figcaption></figure>` : ''}
</div></section>`).join('\n')}
</body></html>`;
writeFileSync(join(artifacts, 'review.html'), `${html}\n`, 'utf8');

console.log(`Wrote ${join(artifacts, 'report.md')}`);
console.log(`Wrote ${join(artifacts, 'report.json')}`);
console.log(`Wrote ${join(artifacts, 'review.html')}`);
for (const engine of comparisons) {
  const summary = report.comparisons[engine].overall;
  if (!summary) continue;
  console.log(`${engine}: ${summary.compared} pairs, median ${pct(summary.median)}, max ${pct(summary.max)}`);
}
