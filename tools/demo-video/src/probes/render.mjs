import assert from 'node:assert/strict';
import {copyFile, mkdir} from 'node:fs/promises';
import {join} from 'node:path';
import {bundle} from '@remotion/bundler';
import {openBrowser, selectComposition, renderMedia} from '@remotion/renderer';
import {ensureWork, ffmpeg, ffprobe, hostChrome, saveJson, toolRoot, work} from './runtime.mjs';

const root = join(work, 's7');
const assets = join(root, 'assets');
const capture = join(work, process.env.DEMO_PROBE_SOURCE || 's1', 'raw.mp4');
const width = 320;
const height = 180;
const count = 195;
const source = join(assets, 'numbered.mp4');

// Store the source frame number in eight spatially separated, near-lossless
// binary blocks. The verifier reads the actual decoded pixels of the result.
function numberedFixture() {
  const pixels = Buffer.alloc(count * width * height, 48);
  for (let frame = 0; frame < count; frame++) {
    for (let bit = 0; bit < 8; bit++) {
      for (let y = 0; y < 16; y++) {
        const start = (frame * height + y) * width + bit * 16;
        pixels.fill((frame >> bit) & 1 ? 250 : 5, start, start + 16);
      }
    }
  }
  ffmpeg(['-y', '-f', 'rawvideo', '-pix_fmt', 'gray', '-s', `${width}x${height}`, '-r', '30', '-i', 'pipe:0',
    '-c:v', 'libx264', '-threads', '4', '-crf', '12', '-pix_fmt', 'yuv420p', '-g', '30', source], {input: pixels});
}

function verify(file) {
  const probe = ffprobe(file);
  const stream = probe.streams[0];
  assert.equal(stream.nb_frames, '300');
  assert.equal(stream.width, 1920);
  assert.equal(stream.height, 1080);
  assert.equal(stream.avg_frame_rate, '30/1');
  const raw = ffmpeg(['-filter_threads', '2', '-i', file, '-vf', 'crop=768:4:0:40,scale=8:1:flags=area,format=gray',
    '-threads', '1', '-f', 'rawvideo', 'pipe:1']);
  const decoded = (i) => [...raw.subarray(i * 8, i * 8 + 8)].reduce((code, value, bit) => code | (+ (value > 128) << bit), 0);
  const mismatches = [];
  // Frame 120 begins the fade at opacity zero; after that the binary code
  // mixes with the scroll fixture, so only check full numbered frames here.
  for (let i = 0; i <= 120; i++) {
    const expected = i < 75 ? i : 75 + (i - 75) * 2;
    if (decoded(i) !== expected) mismatches.push({output: i, expected, actual: decoded(i)});
  }
  const blur = [120, 124, 129, 134, 135].map((frame) => [frame, [...raw.subarray(frame * 8, frame * 8 + 8)]]);
  return {frames: +stream.nb_frames, duration: +stream.duration, numberedChecks: 121, mismatches, overlap: 15,
    sampleDuringFade: blur, boundary: [73, 74, 75, 76, 77].map((i) => [i, decoded(i)])};
}

await ensureWork();
await mkdir(assets, {recursive: true});
numberedFixture();
// The capture is ~5 s. Preserve its decoded frames and extend its last frame
// to fill the second six-second section of the probe.
const normalized = join(assets, 'capture.mp4');
ffmpeg(['-y', '-filter_threads', '2', '-i', capture, '-vf', 'tpad=stop_mode=clone:stop_duration=2', '-t', '6',
  '-c:v', 'libx264', '-threads', '4', '-preset', 'veryfast', '-crf', '14', '-pix_fmt', 'yuv420p', '-g', '30', normalized]);
const serveUrl = await bundle({entryPoint: join(toolRoot, 'src/probes/render-probe.tsx'), publicDir: assets, onProgress: () => {}});
const browser = await openBrowser('chrome', {browserExecutable: hostChrome, chromeMode: 'chrome-for-testing'});
const results = {browser: hostChrome, source: capture, remotion: '4.0.549', attempts: []};
try {
  for (const decoder of process.argv.includes('--offthread') ? ['offthread'] : ['media', 'offthread']) {
    const inputProps = {decoder};
    const logs = [];
    const attempt = {decoder};
    results.attempts.push(attempt);
    const start = performance.now();
    const onBrowserLog = ({text}) => { if (text.includes('probe-style')) logs.push(text); };
    try {
      const options = {serveUrl, inputProps, puppeteerInstance: browser, onBrowserLog};
      const composition = await selectComposition({...options, id: 'Probe', timeoutInMilliseconds: 30000});
      const file = join(root, `${decoder}.mp4`);
      await renderMedia({...options, composition, codec: 'h264', outputLocation: file, muted: true, concurrency: 2,
        timeoutInMilliseconds: 30000, x264Preset: 'veryfast', crf: 18});
      Object.assign(attempt, verify(file));
      ffmpeg(['-y', '-filter_threads', '2', '-i', file, '-vf', "select='eq(n,70)+eq(n,75)+eq(n,120)+eq(n,127)+eq(n,134)+eq(n,240)',scale=640:360,tile=3x2", '-frames:v', '1', '-update', '1', join(root, `${decoder}-contact.png`)]);
      if (attempt.mismatches.length === 0 && performance.now() - start <= 300000) {
        await copyFile(file, join(root, 'probe.mp4'));
        results.selected = decoder;
        break;
      }
    } catch (error) { attempt.error = error.message; console.error(error); }
    finally {
      attempt.elapsedSeconds = (performance.now() - start) / 1000;
      attempt.styles = logs;
    }
  }
} finally {
  await browser.close({silent: true});
  await saveJson(join(root, 'results.json'), results);
  console.dir(results, {depth: 3});
}
if (!results.selected) process.exitCode = 1;
