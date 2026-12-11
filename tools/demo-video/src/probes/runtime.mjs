import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {chromium} from 'playwright';
import {preview} from 'vite';

export const toolRoot = fileURLToPath(new URL('../..', import.meta.url));
export const repo = fileURLToPath(new URL('../../../..', import.meta.url));
export const ui = join(repo, 'apps/desktop/ui');
export const work = join(toolRoot, '.work/m0');
export const hostChrome = process.env.DEMO_CHROME || '/usr/bin/google-chrome';
export const viewport = {width: 1440, height: 900};
export const clockStart = '2026-12-09T10:45:00Z';
export const epochNow = () => performance.timeOrigin + performance.now();
export const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
export const ffmpeg = (args, opts = {}) => execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-nostdin', ...args], opts);
export const ffprobe = (path) => JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-show_streams', '-show_format', '-of', 'json', path], {encoding: 'utf8'}));

export async function saveJson(path, data) {
  await writeFile(path, JSON.stringify(data, null, 2) + '\n');
}

export async function buildHash() {
  const hash = createHash('sha256');
  const dist = join(ui, 'dist');
  for (const name of (await readdir(dist, {recursive: true})).sort()) {
    const data = await readFile(join(dist, name)).catch((error) => {
      if (error.code !== 'EISDIR') throw error;
      return null;
    });
    if (data) hash.update(name).update('\0').update(data);
  }
  return hash.digest('hex');
}

// Binding port 0 lets the kernel allocate an exclusive port without a probe/bind race.
export async function withPreview(run, {build = true} = {}) {
  let server;
  let child;
  let closed;
  const stop = () => {
    child?.kill();
    if (server) closed ??= server.close();
    return closed;
  };
  let interrupted;
  const onSignal = (signal) => {
    interrupted = signal;
    void Promise.resolve(stop()).catch(console.error);
  };
  process.on('SIGINT', onSignal);
  process.on('SIGTERM', onSignal);
  let origin;
  try {
    if (build) {
      child = spawn('npm', ['run', 'build:ui', '--workspace', 'apps/desktop/ui'], {cwd: repo, stdio: 'inherit'});
      const [code, signal] = await once(child, 'close');
      child = undefined;
      if (code !== 0) throw new Error(`UI build failed: ${code ?? signal}`);
    }
    server = await preview({root: ui, preview: {host: '127.0.0.1', port: 0, strictPort: true, open: false, proxy: {}}});
    if (interrupted) throw new Error(interrupted);
    const address = server.httpServer.address();
    if (!address || typeof address === 'string' || address.address !== '127.0.0.1') throw new Error('Unowned preview address');
    origin = `http://127.0.0.1:${address.port}`;
    const response = await fetch(origin, {signal: AbortSignal.timeout(3000)});
    if (!response.ok || !(await response.text()).includes('id="root"')) throw new Error('Production UI preview not ready');
    const result = await run(origin);
    if (interrupted) throw new Error(interrupted);
    return result;
  } finally {
    try {
      await stop();
      if (origin && (server.httpServer.listening || await fetch(origin, {signal: AbortSignal.timeout(1500)}).then(() => true, () => false))) {
        throw new Error(`Owned preview still listening: ${origin}`);
      }
    } finally {
      process.off('SIGINT', onSignal);
      process.off('SIGTERM', onSignal);
      if (interrupted) process.exitCode = interrupted === 'SIGINT' ? 130 : 143;
    }
  }
}

export function reportFailure(error) {
  console.error(error);
  process.exitCode ||= 1;
}

export function launch(browser = 'chrome') {
  return chromium.launch({headless: true, timeout: 10000,
    ...(browser === 'chrome' ? (process.env.DEMO_CHROME ? {executablePath: hostChrome} : {channel: 'chrome'}) : {}),
  });
}

export async function withMock(browser, origin, run, options = {}) {
  const captureViewport = options.domZoom ? {width: viewport.width * 2, height: viewport.height * 2} : viewport;
  const context = await browser.newContext({viewport: captureViewport, deviceScaleFactor: options.domZoom ? 1 : 2, locale: 'en-US', timezoneId: 'UTC',
    colorScheme: 'light', reducedMotion: 'no-preference', serviceWorkers: 'block'});
  const errors = [];
  try {
    await context.route('**/*', (route) => {
      const url = new URL(route.request().url());
      if (url.origin === origin || url.protocol === 'data:' || url.protocol === 'blob:') return route.continue();
      errors.push(`Unexpected request to ${url.origin}`);
      return route.abort('blockedbyclient');
    });
    await context.routeWebSocket('**/*', (route) => {
      errors.push(`Unexpected websocket to ${new URL(route.url()).origin}`);
      return route.close();
    });
    await context.addInitScript(({origin, approval, storage, domZoom}) => {
      if (location.origin !== origin || window !== window.top) return;
      for (const [key, value] of Object.entries(storage)) localStorage.setItem(key, value);
      if (approval) window.open = () => null;
      if (domZoom) {
        const apply = () => { document.documentElement.style.zoom = '2'; };
        if (document.documentElement) apply();
        else document.addEventListener('DOMContentLoaded', apply, {once: true});
      }
    }, {origin, approval: options.approval ?? false, storage: options.storage ?? {}, domZoom: options.domZoom ?? false});
    const page = await context.newPage();
    page.setDefaultTimeout(10000);
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()); });
    await page.clock.install({time: new Date(clockStart)});
    const response = await page.goto(`${origin}/?mock=1#/mail/f-inbox`);
    if (!response?.ok() || new URL(page.url()).searchParams.get('mock') !== '1') throw new Error('Not on the forced production mock');
    await page.locator('[data-message-id="c-budget"]').waitFor();
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const result = await run(page, context);
    if (errors.length) throw new Error(errors.join('\n'));
    return result;
  } finally {
    await context.close();
  }
}

export async function ensureWork() { await mkdir(work, {recursive: true}); }
