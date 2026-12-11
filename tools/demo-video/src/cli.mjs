import assert from 'node:assert/strict';
import {readFile, mkdir, copyFile, cp, rename, writeFile} from 'node:fs/promises';
import {join, relative, resolve} from 'node:path';
import {parseArgs} from 'node:util';
import {bundle} from '@remotion/bundler';
import {openBrowser, selectComposition, renderMedia} from '@remotion/renderer';
import {scenes} from '../scenes/index.mjs';
import {captureBatch} from './capture/session.mjs';
import {buildTimeline} from './timeline.mjs';
import {encodeGif, encodeMp4, inspect, contactSheet, cueCloseup, heroLoopSheet, pngFrame, walkthroughBudget} from './export.mjs';
import {hostChrome, reportFailure, saveJson, toolRoot, repo, ui} from './probes/runtime.mjs';

const {values, positionals: [mode, ...rest]} = parseArgs({allowPositionals: true, options: {
  'no-build': {type: 'boolean'}, 'keep-work': {type: 'boolean'}, seed: {type: 'string', default: '917'},
  'from-capture': {type: 'string'},
}});
const local = join(toolRoot, '.work', 'local');
const generated = join(toolRoot, 'public');
const seed = Number(values.seed);
assert.ok(Number.isInteger(seed) && seed >= 0 && seed <= 0xffffffff, 'Seed must be an unsigned 32-bit integer');

async function syncAssets(dir) {
  const brand = join(dir, 'brand');
  await mkdir(brand, {recursive: true});
  await copyFile(join(repo, 'apps/desktop/src-tauri/icons/512x512.png'), join(brand, 'icon.png'));
  await cp(join(ui, 'src/styles/fonts'), join(dir, 'fonts'), {recursive: true});
}

async function main() {
  if (mode === 'sync') return syncAssets(generated);
  if (mode === 'check') {
    const name = rest[0] ?? (await readFile(join(local, 'latest'), 'utf8')).trim();
    assert.match(name, /^\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d\.\d{3}Z$/);
    const job = join(local, name);
    const manifest = JSON.parse(await readFile(join(job, 'review', 'manifest.json'), 'utf8'));
    let bytes = 0;
    for (const asset of manifest.assets) {
      const observed = await inspect(join(job, 'review', asset.file), asset);
      assert.equal(observed.bytes, asset.bytes, `Manifest byte count differs: ${asset.file}`);
      if (asset.type !== 'mp4') bytes += observed.bytes;
    }
    assert.ok(bytes === manifest.readmeBytes && bytes <= 15_000_000);
    console.log(`Checked ${manifest.assets.length} assets in ${join(job, 'review')}`);
    return;
  }
  assert.ok(['capture', 'all', 'one'].includes(mode), 'Run demo:all, demo, demo:capture or demo:check');
  if (mode !== 'all') assert.ok(Object.hasOwn(scenes, rest[0]), `Choose one of ${Object.keys(scenes).join(', ')}`);
  const entries = mode === 'all' ? Object.entries(scenes) : [[rest[0], scenes[rest[0]]]];
  const name = new Date().toISOString().replaceAll(':', '-');
  const job = join(local, name);
  const publicDir = join(job, 'public');
  await syncAssets(publicDir);
  let captured;
  if (values['from-capture']) {
    const origin = resolve(values['from-capture']);
    captured = {};
    for (const [id] of entries) {
      const read = async (basename) => JSON.parse(await readFile(join(origin, 'scenes', id, basename), 'utf8'));
      captured[id] = {log: await read('events.json'), capture: await read('capture.json')};
      assert.equal(captured[id].log.id, id);
      assert.equal(captured[id].capture.id, id);
      await mkdir(join(publicDir, 'clips', id), {recursive: true});
      await copyFile(join(origin, 'public', 'clips', id, 'raw.mp4'), join(publicDir, 'clips', id, 'raw.mp4'));
      const path = join(job, 'scenes', id);
      await mkdir(path, {recursive: true});
      await saveJson(join(path, 'events.json'), captured[id].log);
      await saveJson(join(path, 'capture.json'), captured[id].capture);
    }
  } else {
    captured = await captureBatch(entries, {job, publicDir, build: !values['no-build'], seed, keepWork: values['keep-work']});
  }
  console.log(`Capture: ${job}`);
  if (mode !== 'capture') {
    const staging = join(job, 'staging');
    const docs = join(staging, 'readme');
    const mp4 = join(staging, 'mp4');
    const masters = join(job, 'masters');
    const contacts = join(job, 'contacts');
    await Promise.all([docs, mp4, masters, contacts].map((dir) => mkdir(dir, {recursive: true})));
    const timelines = [];
    for (const [id, scene] of entries) {
      const timeline = buildTimeline(captured[id].log, scene);
      timelines.push(timeline);
      const path = join(job, 'scenes', id);
      await mkdir(path, {recursive: true});
      await saveJson(join(path, 'timeline.json'), timeline);
      assert.ok(Math.abs(timeline.frames / 30 - scene.seconds) <= scene.seconds * .1, `${id}: ${timeline.frames / 30}s outside ${scene.seconds}s target`);
    }
    const serveUrl = await bundle({entryPoint: join(toolRoot, 'src/remotion/index.tsx'), publicDir, onProgress: () => {}});
    const browser = await openBrowser('chrome', {browserExecutable: hostChrome, chromeMode: 'chrome-for-testing'});
    const assets = [];
    const media = async (compositionId, name, inputProps = {}) => {
      console.log(`Render ${name}`);
      const options = {serveUrl, inputProps, puppeteerInstance: browser, timeoutInMilliseconds: 30000};
      const composition = await selectComposition({...options, id: compositionId});
      const outputLocation = join(masters, `${name}.mp4`);
      await renderMedia({...options, composition, codec: 'h264', outputLocation, muted: true, crf: 16,
        concurrency: 2, x264Preset: 'veryfast', pixelFormat: 'yuv420p'});
      return outputLocation;
    };
    async function add(path, item) { assets.push(await inspect(path, {...item, file: relative(staging, path)})); }
    async function video(id, master, seconds) {
      const file = join(mp4, `${id}.mp4`);
      const settings = await encodeMp4(master, file, id === 'walkthrough' ? walkthroughBudget : undefined, join(job, 'x264'));
      await add(file, {type: 'mp4', id, seconds, settings});
      return file;
    }
    try {
      for (const [i, [id, scene]] of entries.entries()) {
        const timeline = timelines[i];
        const framed = await media('Demo-framed', `${id}-framed`, {timeline});
        await video(id, framed, scene.seconds);
        const bleed = await media('Demo-bleed', `${id}-bleed`, {timeline, bleed: true});
        const gif = join(docs, `${id}.gif`);
        const settings = await encodeGif(bleed, gif, join(job, 'palette.png'), id);
        await add(gif, {type: 'gif', id, seconds: scene.seconds, settings});
        if (id === 'hero-summarize') heroLoopSheet(gif, join(contacts, 'hero-loop.png'), assets.at(-1).secondsActual);
        const poster = join(docs, `${id}.png`);
        pngFrame(bleed, poster, timeline.posterFrame);
        await add(poster, {type: 'png', id, frame: timeline.posterFrame});
        contactSheet(gif, join(contacts, `${id}.png`), timeline.frames / 30);
        const cues = join(contacts, id);
        await mkdir(cues, {recursive: true});
        for (const [name, frame] of Object.entries(timeline.cueFrames)) cueCloseup(gif, Math.min(timeline.frames - 4, frame + 8) / 30, cues, name);
      }
      if (mode === 'all') {
        const png = join(docs, 'architecture.png');
        const master = await media('Architecture', 'architecture');
        await video('architecture', master, 12);
        pngFrame(master, png, 333);
        await add(png, {type: 'png', id: 'architecture', frame: 333});
        await video('intro', await media('Intro', 'intro'), 3);
        for (const [index, title] of ['title-ask', 'title-compose', 'title-appearance'].entries()) await video(title, await media('FeatureTitle', title, {kind: 'title', index}), 1.5);
        await video('end', await media('EndCard', 'end'), 3);
        const final = await video('walkthrough', await media('Walkthrough', 'walkthrough', {timelines}));
        contactSheet(final, join(contacts, 'walkthrough.png'), assets.at(-1).secondsActual);
      }
    } finally { await browser.close({silent: true}); }
    const readmeBytes = assets.filter(({type}) => type !== 'mp4').reduce((sum, {bytes}) => sum + bytes, 0);
    assert.ok(readmeBytes <= 15_000_000, `README budget exceeded: ${readmeBytes}`);
    await saveJson(join(staging, 'manifest.json'), {status: 'local prototype; D8 not cleared; no publication', remotion: '4.0.549',
      capture: Object.fromEntries(Object.entries(captured).map(([id, {capture}]) => [id, capture])), readmeBytes, assets});
    await rename(staging, join(job, 'review'));
    await writeFile(join(local, 'latest'), name + '\n');
    console.log(`Local-only checked assets: ${join(job, 'review')}`);
  }
}

await main().catch(reportFailure);
