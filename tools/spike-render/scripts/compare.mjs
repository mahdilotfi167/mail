#!/usr/bin/env node
/*
 * Captures the shared screenshot matrix with Playwright.
 *
 * On this host the browser binaries fail to start because system GTK/Pango
 * libraries are absent. The supported route here is the disposable container:
 *   npm run evidence
 * Chromium can also be driven with the container's system binary:
 *   CHROMIUM_EXECUTABLE=/usr/bin/chromium npm run compare
 *
 * Usage:
 *   node scripts/compare.mjs [--engines=chromium,webkit] [--limit=5]
 */

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, webkit } from 'playwright';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const jobsPath = join(root, 'artifacts', 'jobs.json');
const jobsFile = JSON.parse(readFileSync(jobsPath, 'utf8'));

const argEngines = process.argv.find((arg) => arg.startsWith('--engines='));
const engines = (argEngines ? argEngines.split('=')[1] : 'chromium,webkit')
  .split(',')
  .map((value) => value.trim())
  .filter(Boolean);
const argLimit = process.argv.find((arg) => arg.startsWith('--limit='));
const limit = argLimit ? Number(argLimit.split('=')[1]) : Infinity;

const jobs = Number.isFinite(limit) ? jobsFile.jobs.slice(0, limit) : jobsFile.jobs;

const launchers = { chromium, webkit };

async function capture(engine) {
  const outDir = join(root, 'artifacts', engine);
  mkdirSync(outDir, { recursive: true });
  const record = {
    engine,
    startedAt: new Date().toISOString(),
    jobCount: jobs.length,
    status: 'running',
    errors: [],
    jobs: [],
  };

  let browser;
  try {
    const options = { headless: true };
    if (engine === 'chromium' && process.env.CHROMIUM_EXECUTABLE) {
      options.executablePath = process.env.CHROMIUM_EXECUTABLE;
    }
    browser = await launchers[engine].launch(options);
  } catch (error) {
    record.status = 'unavailable';
    record.errors.push(String(error));
    writeFileSync(join(outDir, 'capture.json'), `${JSON.stringify(record, null, 2)}\n`, 'utf8');
    console.error(`${engine}: unavailable — ${String(error).split('\n')[0]}`);
    return false;
  }

  for (const job of jobs) {
    const out = join(root, job.out.replace('{engine}', engine));
    mkdirSync(dirname(out), { recursive: true });
    const context = await browser.newContext({
      viewport: { width: job.width, height: job.height },
      deviceScaleFactor: 1,
      colorScheme: job.theme,
      reducedMotion: 'reduce',
      locale: job.lang === 'fa' ? 'fa-IR' : 'en-US',
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (error) => errors.push(String(error)));
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text());
    });
    try {
      await page.goto(job.url, { waitUntil: 'load', timeout: 30000 });
      await page.waitForFunction(() => window.__spikeReady === true, null, { timeout: 15000 });
      await page.waitForTimeout(250);
      const checks = await page.evaluate(() => {
        const subject = document.querySelector('.subject');
        const rows = document.querySelectorAll('.message-row');
        const agent = document.querySelector('.agent');
        const iframe = document.querySelector('#mail-body, #frame');
        const style = subject ? getComputedStyle(subject) : null;
        return {
          dir: document.documentElement.dir,
          lang: document.documentElement.lang,
          theme: document.documentElement.classList.contains('dark') ? 'dark' : 'light',
          rows: rows.length,
          selected: rows.length ? document.querySelectorAll('.message-row[aria-selected="true"]').length : 0,
          agentVisible: agent ? getComputedStyle(agent).display !== 'none' : false,
          subject: subject ? subject.textContent.trim().slice(0, 80) : null,
          subjectFontSize: style ? style.fontSize : null,
          subjectLineHeight: style ? style.lineHeight : null,
          iframeBox: iframe ? {
            width: Math.round(iframe.getBoundingClientRect().width),
            height: Math.round(iframe.getBoundingClientRect().height),
          } : null,
          fonts: {
            inter: document.fonts.check('14px Inter'),
            vazirmatn: document.fonts.check('14px "Vazirmatn Variable"'),
          },
        };
      });
      await page.screenshot({ path: out, fullPage: false });
      record.jobs.push({ name: job.name, out, ok: true, checks, errors });
    } catch (error) {
      record.jobs.push({ name: job.name, out, ok: false, error: String(error), errors });
    }
    await context.close();
  }

  await browser.close();
  record.status = 'done';
  record.finishedAt = new Date().toISOString();
  record.failures = record.jobs.filter((job) => !job.ok).length;
  writeFileSync(join(outDir, 'capture.json'), `${JSON.stringify(record, null, 2)}\n`, 'utf8');
  console.log(`${engine}: ${record.jobs.length - record.failures}/${record.jobs.length} captured`);
  return record.failures === 0;
}

let ok = true;
for (const engine of engines) {
  if (!launchers[engine]) {
    console.error(`unknown engine: ${engine}`);
    ok = false;
    continue;
  }
  const result = await capture(engine);
  ok = ok && result;
}
process.exitCode = ok ? 0 : 1;
