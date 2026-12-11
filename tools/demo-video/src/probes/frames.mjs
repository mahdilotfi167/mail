import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {Readable} from 'node:stream';
import {pipeline} from 'node:stream/promises';
import {epochNow} from './runtime.mjs';
import {fps} from '../timebase.mjs';

// Select the latest presentation at or before each grid point. Equal timestamps
// use the last-arrived frame. Never stretch a static input or accumulate deltas.
export function sampleFrames(input, end, rate = fps) {
  const sorted = [...input].sort((a, b) => a.timestamp - b.timestamp);
  if (!sorted.length || !(end > sorted[0].timestamp)) throw new Error('Empty frame interval');
  const start = sorted[0].timestamp;
  let j = 0;
  return Array.from({length: Math.ceil((end - start) * rate / 1000 - 1e-8)}, (_, i) => {
    while (j + 1 < sorted.length && (sorted[j + 1].timestamp - start) * rate <= i * 1000) j++;
    return sorted[j];
  });
}

export async function collectFrames(page, run, options = {}) {
  const frames = [];
  const onFrame = (frame) => frames.push({...frame, arrival: epochNow()});
  await page.screencast.start({onFrame, size: {width: 2880, height: 1800}, quality: 95, ...options});
  const result = await (async () => {
    try {
      await page.waitForFunction(() => document.visibilityState === 'visible');
      const deadline = performance.now() + 5000;
      while (!frames.length) {
        if (performance.now() > deadline) throw new Error('No screencast frames');
        await new Promise((resolve) => setTimeout(resolve, 20));
      }
      if (Math.abs(frames[0].timestamp - epochNow()) > 60_000) throw new Error('Screencast did not provide an epoch timestamp');
      return await run(frames);
    } finally {
      await page.screencast.stop();
    }
  })();
  return {frames, result};
}

export async function encodeFrames(frames, output) {
  const child = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-nostdin', '-y', '-f', 'image2pipe',
    '-framerate', String(fps), '-c:v', 'mjpeg', '-i', 'pipe:0', '-filter_threads', '2', '-an', '-c:v', 'libx264',
    '-threads', '4', '-crf', '14', '-preset', 'veryfast', '-pix_fmt', 'yuv420p', '-g', '30', output],
    {stdio: ['pipe', 'ignore', 'inherit']});
  const checks = await Promise.allSettled([once(child, 'close'), pipeline(Readable.from(frames.map(({data}) => data)), child.stdin)]);
  if (checks[0].status === 'rejected') throw checks[0].reason;
  if (checks[0].value[0] !== 0) throw new Error(`ffmpeg failed for ${output}: ${checks[0].value.join(', ')}`);
  if (checks[1].status === 'rejected') throw checks[1].reason;
}
