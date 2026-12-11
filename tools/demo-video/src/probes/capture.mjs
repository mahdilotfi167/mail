import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import {chromium} from 'playwright';
import {buildHash, clockStart, ensureWork, epochNow, ffmpeg, ffprobe, hostChrome, launch, reportFailure, saveJson, toolRoot, viewport, wait, withMock, withPreview, work} from './runtime.mjs';
import {collectFrames, encodeFrames, sampleFrames} from './frames.mjs';
import {frameMs} from '../timebase.mjs';

const require = createRequire(import.meta.url);
const playwright = require('playwright/package.json').version;
const wanted = new Set(process.argv.slice(2).filter((value) => !value.startsWith('--')));
const only = (id) => !wanted.size || wanted.has(id);
const build = !process.argv.includes('--no-build');
const zoom = process.argv.includes('--zoom');
const assistant = (page) => page.getByRole('complementary', {name: 'Assistant'});
const visible = (locator) => locator.waitFor({state: 'visible'});
const motionStats = (frames, start, end) => {
  const active = frames.filter((frame) => frame.timestamp >= start && frame.timestamp < end);
  const unique = new Set(active.map(({data}) => createHash('sha1').update(data).digest('hex'))).size;
  const gaps = active.slice(1).map((frame, i) => frame.timestamp - active[i].timestamp).sort((a, b) => a - b);
  const percentile = (p) => Math.round((gaps[Math.ceil(gaps.length * p) - 1] ?? 0) * 10) / 10;
  return {activeMs: end - start, observed: active.length, unique, distinctPerSecond: unique * 1000 / (end - start),
    medianGapMs: percentile(.5), p95GapMs: percentile(.95)};
};

async function s4(browser, origin) {
  return await withMock(browser, origin, async (page) => {
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    await visible(assistant(page));
    const {frames} = await collectFrames(page, async () => {});
    const image = join(work, 's4-first.jpg');
    await writeFile(image, frames[0].data);
    const {width, height} = ffprobe(image).streams[0];
    const composer = page.getByPlaceholder('Write your message…');
    await page.keyboard.press('KeyC');
    await visible(composer);
    await page.keyboard.press('Escape');
    await composer.waitFor({state: 'hidden'});
    await page.keyboard.press('Control+Comma');
    await page.waitForURL(/#\/settings\/appearance$/);
    await visible(page.getByRole('button', {name: 'Dark', exact: true}));
    await page.keyboard.press('Control+Digit1');
    await page.waitForURL(/#\/mail\/f-inbox$/);
    await visible(page.locator('[data-message-id="c-budget"]'));
    const panel = await assistant(page).boundingBox();
    assert.ok(panel && panel.x > viewport.width / 2 && panel.height > 700);
    const to = page.getByPlaceholder('Type a name or address');
    await page.keyboard.press('KeyC');
    await visible(to);
    await to.fill('sara@bluteam.ir');
    await to.press('Enter');
    await page.getByLabel('Subject').fill('Budget follow-up');
    await composer.fill('Hi Sara, I’ll send the sheet Thursday.');
    await page.getByRole('button', {name: 'Send', exact: true}).click();
    await composer.waitFor({state: 'hidden'});
    await visible(page.getByText(/Sending… Undo/));
    return {decoded: {width, height}, panel, verified: ['KeyC', 'Control+Comma', 'Control+Digit1', 'compose and mock send toast']};
  }, {domZoom: zoom});
}

async function s1(browser, origin, mode = 's1') {
  const alternate = mode === 's1-path';
  const domZoom = mode === 's1-zoom';
  return await withMock(browser, origin, async (page) => {
    const dir = join(work, mode);
    await mkdir(dir, {recursive: true});
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const list = page.getByRole('listbox', {name: 'Inbox'});
    assert.ok(await list.evaluate((el) => el.scrollHeight > el.clientHeight));
    const box = await list.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    // Visible transitions in this disposable fixture are measured via the marker
    // in the actual CFR output, not by using callback arrival times.
    await page.evaluate(() => {
      const el = document.createElement('div');
      el.id = 'm0-sync-marker';
      el.style.cssText = 'position:fixed;left:0;top:0;width:24px;height:24px;background:black;z-index:2147483647;pointer-events:none';
      document.body.append(el);
    });
    async function marker(state) {
      const before = epochNow();
      await page.evaluate((on) => { document.getElementById('m0-sync-marker').style.background = on ? 'white' : 'black'; }, state);
      return {kind: 'marker', on: state, timestamp: before, actionAck: epochNow()};
    }
    const {frames, result} = await collectFrames(page, async () => {
      await wait(400);
      const events = [await marker(true)];
      await wait(200);
      const start = epochNow();
      // Smooth scrolling is run by the real Chromium rendering loop, without
      // relying on Node round trips to create the requested display cadence.
      await list.evaluate((el) => new Promise((resolve) => {
        const begin = performance.now();
        const tick = (now) => {
          const elapsed = Math.max(0, now - begin);
          el.scrollTop = Math.round(elapsed * .34);
          if (elapsed < 2500) requestAnimationFrame(tick);
          else resolve();
        };
        requestAnimationFrame(tick);
      }));
      const scrollEnd = epochNow();
      assert.ok(await list.evaluate((el) => el.scrollTop > 800));
      events.push({kind: 'scroll', timestamp: start, tEndEpoch: scrollEnd});
      await wait(400);
      events.push(await marker(false));
      await wait(1400);
      return {events, start, scrollEnd, end: epochNow()};
    }, alternate ? {path: join(dir, 'playwright.webm'), fps: 60} : {});
    const raw = join(dir, 'raw.mp4');
    const first = frames[0].timestamp;
    const sampled = sampleFrames(frames, result.end);
    await encodeFrames(sampled, raw);
    const {width, height, nb_frames, avg_frame_rate, duration} = ffprobe(raw).streams[0];
    assert.equal(+nb_frames, sampled.length);
    assert.equal(avg_frame_rate, '30/1');
    assert.ok(sampled.at(-1).timestamp < result.end - 500, 'Expected a static tail');
    await writeFile(join(dir, 'source.jpg'), frames[0].data);
    const source = ffprobe(join(dir, 'source.jpg')).streams[0];
    assert.equal(source.width, width);
    assert.equal(source.height, height);
    const cropW = Math.floor(width / 1.8 / 2) * 2;
    const cropH = Math.floor(height / 1.8 / 2) * 2;
    ffmpeg(['-y', '-filter_threads', '2', '-ss', '0.2', '-i', raw, '-vf', `crop=${cropW}:${cropH}:0:0,scale=900:562:flags=lanczos`, '-frames:v', '1', '-update', '1', join(dir, 'crop-1.8x-900.png')]);
    const pixels = ffmpeg(['-filter_threads', '2', '-i', raw, '-vf', 'crop=8:8:2:2,scale=1:1,format=gray', '-threads', '1', '-f', 'rawvideo', 'pipe:1']);
    assert.equal(pixels.length, sampled.length);
    const events = result.events.map(({timestamp, actionAck, tEndEpoch, ...event}) => ({...event, t: timestamp - first,
      ...(actionAck ? {ackMs: actionAck - first} : {}), ...(tEndEpoch ? {tEnd: tEndEpoch - first} : {})}));
    for (const event of events.filter((event) => event.kind === 'marker')) {
      const f = pixels.findIndex((value, i) => i > 0 && (value > 128) === event.on && (pixels[i - 1] > 128) !== event.on
        && Math.abs(i * frameMs - event.t) < 500);
      event.visibleAtFrame = f >= 0 ? f : null;
      event.errorFrames = f >= 0 ? f - Math.ceil(event.t / frameMs) : null;
    }
    const markerErrors = events.filter((event) => event.kind === 'marker').map((event) => event.errorFrames);
    const panel = await assistant(page).boundingBox();
    const cut = (box) => Object.fromEntries(Object.entries(box).map(([name, value]) => [name, value / (domZoom ? 2 : 1)]));
    const stats = {viewport, actualViewport: page.viewportSize(), dpr: await page.evaluate(() => devicePixelRatio), decoded: {width, height}, captureMode: mode,
      panel: cut(panel), list: cut(box),
      sourceScale: Math.min(width / viewport.width, height / viewport.height),
      ...motionStats(frames, result.start, result.scrollEnd), rawFrames: +nb_frames, duration: +duration, clipStartEpoch: first,
      maxMarkerErrorFrames: markerErrors.includes(null) ? null : Math.max(...markerErrors.map(Math.abs)),
      arrivalsMs: frames.slice(0, 3).map((frame) => frame.arrival - frame.timestamp)};
    if (alternate) stats.pathStream = ffprobe(join(dir, 'playwright.webm')).streams[0];
    await saveJson(join(dir, 'events.json'), {events, viewport, duration: +duration});
    await saveJson(join(dir, 'metrics.json'), stats);
    if (domZoom) {
      assert.equal(stats.sourceScale, 2);
      assert.ok(stats.distinctPerSecond >= 30 && stats.maxMarkerErrorFrames !== null && stats.maxMarkerErrorFrames <= 1,
        `Capture gate failed: ${stats.distinctPerSecond.toFixed(1)} fps, marker error ${stats.maxMarkerErrorFrames}`);
    }
    return stats;
  }, {domZoom});
}

async function s3(browser, origin) {
  return await withMock(browser, origin, async (page) => {
    const date1 = await page.evaluate(() => ({now: Date.now(), tz: Intl.DateTimeFormat().resolvedOptions().timeZone}));
    assert.equal(date1.tz, 'UTC');
    assert.ok(date1.now >= Date.parse(clockStart) && date1.now < Date.parse(clockStart) + 10_000);
    const list = page.getByRole('listbox', {name: 'Inbox'});
    const headings = ['Today', 'Yesterday'];
    for (const name of headings) await visible(list.getByText(name, {exact: true}));
    const rows = await Promise.all([['c-budget', '7:42 AM'], ['c-atlas', '8:42 AM'], ['c-meeting', '5:42 AM']].map(async ([id, time]) => {
      await visible(page.locator(`[data-message-id="${id}"]`).getByText(time, {exact: true}));
      return [id, time];
    }));
    await assistant(page).getByRole('button', {name: 'Review', exact: true}).click();
    const approve = page.getByRole('button', {name: /Approve and save draft/});
    const countdown = page.getByText(/^Expires in \u2068?\d+:\d+\u2069?$/);
    await visible(page.getByRole('dialog', {name: 'Approval required'}));
    assert.equal(await approve.isEnabled(), false);
    const ticks = [];
    for (let i = 0; i < 3; i++) {
      if (i) await page.waitForFunction((previous) => ![...document.querySelectorAll('span')].some((el) => el.textContent === previous), ticks.at(-1), {timeout: 3000});
      ticks.push(await countdown.innerText());
    }
    const seconds = ticks.map((label) => label.match(/(\d+):(\d+)/).slice(1).map(Number)).map(([m, s]) => m * 60 + s);
    const deltas = [seconds[0] - seconds[1], seconds[1] - seconds[2]];
    assert.deepEqual(deltas, [1, 1]);
    assert.ok(await approve.isEnabled());
    await approve.click();
    await approve.waitFor({state: 'hidden'});
    await visible(assistant(page).getByText('Approved by you', {exact: true}));
    await visible(page.getByText('Approved by you', {exact: true}).filter({visible: true}).last());
    const approvedCopies = await page.getByText('Approved by you', {exact: true}).filter({visible: true}).count();
    assert.equal(approvedCopies, 2, 'Expected the card and the toast');
    const elapsed = await page.evaluate(() => Date.now()) - date1.now;
    assert.ok(elapsed >= 1300 && elapsed < 10000);
    return {date1, elapsed, headings, rows, ticks, deltas, approvedCopies};
  }, {approval: true, domZoom: zoom});
}

async function s5(browser, origin) {
  return await withMock(browser, origin, async (page) => {
    const box = async () => await page.getByRole('button', {name: /Switch account|تغییر حساب/}).boundingBox();
    const before = await box();
    await page.evaluate(() => { window.m0NoReload = true; });
    await page.keyboard.press('Control+Comma');
    const dark = page.getByRole('button', {name: 'Dark', exact: true});
    await dark.click();
    assert.equal(await dark.getAttribute('aria-pressed'), 'true');
    assert.equal(await page.locator('html').evaluate((el) => el.classList.contains('dark')), true);
    await page.getByRole('button', {name: 'Persian', exact: true}).click();
    await page.waitForFunction(() => document.documentElement.lang === 'fa' && document.documentElement.dir === 'rtl');
    await visible(page.getByRole('button', {name: 'فارسی', exact: true, pressed: true}));
    await page.keyboard.press('Control+Digit1');
    await page.waitForURL(/#\/mail\/f-inbox$/);
    await visible(page.getByRole('heading', {name: 'صندوق ورودی', exact: true}));
    const after = await box();
    assert.ok(before.x < 100 && after.x > (zoom ? 2600 : 1300));
    const atlas = page.locator('[data-message-id="c-atlas"]');
    await atlas.click();
    const reader = page.getByRole('article');
    await visible(reader.getByText(/به‌روزرسانی اطلس/).first());
    const font = await page.evaluate(async () => {
      await document.fonts.ready;
      const fonts = await document.fonts.load('400 14px "Vazirmatn Variable"', 'فارسی');
      return {loaded: fonts.map((font) => font.status), direction: document.documentElement.dir, lang: document.documentElement.lang,
        family: getComputedStyle(document.body).fontFamily, noReload: window.m0NoReload === true};
    });
    assert.ok(font.noReload && font.loaded.includes('loaded') && font.family.includes('Vazirmatn Variable'));
    await page.screenshot({path: join(work, 's5-rtl.png')});
    return {beforeX: before.x, afterX: after.x, font};
  }, {domZoom: zoom});
}

async function signalCleanup() {
  const command = `import {withPreview, reportFailure, wait} from './src/probes/runtime.mjs';
    await withPreview(async (origin) => {
      console.log(origin);
      while (await fetch(origin).then(() => true, () => false)) await wait(25);
    }, {build: false}).catch(reportFailure);`;
  const child = spawn(process.execPath, ['--input-type=module', '-e', command], {cwd: toolRoot, stdio: ['ignore', 'pipe', 'ignore']});
  const exit = once(child, 'close');
  try {
    const [chunk] = await once(child.stdout, 'data', {signal: AbortSignal.timeout(10000)});
    const origin = chunk.toString().trim();
    assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/);
    assert.ok(child.kill('SIGTERM'));
    const [code] = await exit;
    assert.equal(code, 143);
    await assert.rejects(fetch(origin, {signal: AbortSignal.timeout(1500)}), (error) => error.cause?.code === 'ECONNREFUSED');
    return true;
  } finally { if (child.exitCode === null) child.kill(); }
}

async function main() {
  await ensureWork();
  const results = {playwright, node: process.version, clockStart, ffmpeg: execFileSync('ffmpeg', ['-version'], {encoding: 'utf8'}).split('\n')[0]};
  let blocked = false;
  async function check(id, fn) {
    try {
      results[id] = await fn();
      console.log(id, results[id]);
    } catch (error) {
      results[id] = {failed: error.message};
      console.error(id, error);
      blocked = true;
    }
  }
  try {
    await withPreview(async (origin) => {
      results.port = new URL(origin).port;
      results.buildHash = await buildHash();
      const browser = await launch();
      try {
        results.chrome = {version: browser.version(), executable: hostChrome};
        if (only('s4')) await check('s4', () => s4(browser, origin));
        if (only('s1')) await check('s1', () => s1(browser, origin));
        if (only('s1-path') && (wanted.size || results.s1?.distinctPerSecond < 30 || results.s1?.maxMarkerErrorFrames > 1 || results.s1?.sourceScale < 1.8)) {
          await check('s1-path', () => s1(browser, origin, 's1-path'));
        }
        if (only('s1-zoom') && (wanted.size || results.s1?.sourceScale < 1.8)) await check('s1-zoom', () => s1(browser, origin, 's1-zoom'));
        if (only('s3')) await check('s3', () => s3(browser, origin));
        if (only('s5')) await check('s5', () => s5(browser, origin));
      } finally { await browser.close(); }
      if (only('s4')) {
        let bundled;
        try {
          bundled = await launch('bundled');
          results.bundled = {version: bundled.version(), executable: chromium.executablePath(), ...await s4(bundled, origin)};
        } catch (error) { results.bundled = {failed: error.message}; }
        finally { await bundled?.close(); }
      }
    }, {build});
    results.normalCleanup = true;
    if (only('s4')) {
      const failure = new Error('Intentional failure probe');
      await assert.rejects(withPreview(() => { throw failure; }, {build: false}), (error) => error === failure);
      results.failureCleanup = true;
      await check('signalCleanup', signalCleanup);
    }
  } finally { await saveJson(join(work, wanted.size || zoom ? `capture${zoom ? '-zoom' : ''}${wanted.size ? `-${[...wanted].join('-')}` : ''}.json` : 'capture.json'), results); }
  if (blocked) process.exitCode = 1;
}

await main().catch(reportFailure);
