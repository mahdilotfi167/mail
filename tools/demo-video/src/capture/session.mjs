import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {buildHash, clockStart, epochNow, ffprobe, hostChrome, launch, repo, saveJson, viewport, withMock, withPreview} from '../probes/runtime.mjs';
import {collectFrames, encodeFrames, sampleFrames} from '../probes/frames.mjs';
import {director} from './director.mjs';
import {validateEvents} from './events.mjs';
import {fixedTailEnd} from '../timeline.mjs';
import {fps, frameMs} from '../timebase.mjs';

export async function captureBatch(entries, {job, publicDir, build, seed, keepWork}) {
  const results = {};
  await withPreview(async (origin) => {
    const buildId = await buildHash();
    const browser = await launch();
    try {
      for (const [id, scene] of entries) {
        console.log(`Capture ${id}`);
        const path = join(job, 'scenes', id);
        const clips = join(publicDir, 'clips', id);
        await mkdir(path, {recursive: true});
        await mkdir(clips, {recursive: true});
        const pass = await withMock(browser, origin, async (page) => {
          assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).zoom), '2');
          await page.getByRole('complementary', {name: 'Assistant'}).waitFor();
          return await collectFrames(page, async (frames) => {
            const d = director(page, frames[0].timestamp, seed, id);
            try { await scene.run(d); }
            catch (error) { throw new Error(`${id}: ${error.message}`, {cause: error}); }
            let end = epochNow();
            if (scene.fixedDuration) {
              let deadline;
              try {
                deadline = fixedTailEnd({events: d.events, startEpoch: frames[0].timestamp, endEpoch: end, seconds: scene.seconds, minTailMs: 850});
              } catch (error) { throw new Error(`${id}: ${error.message}`, {cause: error}); }
              if (end < deadline) await d.wait(deadline - end);
              end = deadline;
            }
            return {events: d.events, end};
          });
        }, {domZoom: true, approval: scene.approval, storage: scene.delayMs ? {'mailagent:mock-agent-delay-ms': String(scene.delayMs)} : {}});
        const output = join(clips, 'raw.mp4');
        const sampled = sampleFrames(pass.frames, pass.result.end);
        await encodeFrames(sampled, output);
        const [stream] = ffprobe(output).streams;
        assert.deepEqual([stream.width, stream.height, stream.avg_frame_rate, +stream.nb_frames], [2880, 1800, '30/1', sampled.length]);
        const events = pass.result.events.sort((a, b) => a.t - b.t);
        assert.ok(events.some(({kind}) => kind === 'move'));
        const log = validateEvents({version: 1, id, seed, viewport, source: {width: stream.width, height: stream.height},
          durationMs: sampled.length * frameMs, sourceFrames: sampled.length, events}, [scene.poster, ...scene.captions.map(({at}) => at)]);
        const capture = {id, browser: {executable: hostChrome, version: browser.version()}, buildId, clockStart, seed,
          port: +new URL(origin).port, dpr: 1, cssZoom: 2, actualViewport: {width: 2880, height: 1800},
          playwright: '1.65.2', ffmpeg: execFileSync('ffmpeg', ['-version'], {encoding: 'utf8'}).split('\n')[0],
          revision: execFileSync('git', ['rev-parse', 'HEAD'], {cwd: repo, encoding: 'utf8'}).trim(),
          dirty: !!execFileSync('git', ['status', '--porcelain'], {cwd: repo, encoding: 'utf8'}).trim(),
          usedFrames: sampled.length, receivedFrames: pass.frames.length, realMs: pass.result.end - pass.frames[0].timestamp,
          timing: {format: 'JPEG callback timestamp', quality: 95, fps, h264Crf: 14, gop: 30}};
        await saveJson(join(path, 'events.json'), log);
        await saveJson(join(path, 'capture.json'), capture);
        if (keepWork) {
          const diagnostics = join(path, 'frames');
          await mkdir(diagnostics, {recursive: true});
          for (const [i, frame] of pass.frames.entries()) await writeFile(join(diagnostics, `${i}.jpg`), frame.data);
          await saveJson(join(diagnostics, 'times.json'), pass.frames.map(({timestamp, arrival}) => ({timestamp, arrival})));
        }
        results[id] = {log, capture};
      }
    } finally { await browser.close(); }
  }, {build});
  return results;
}
