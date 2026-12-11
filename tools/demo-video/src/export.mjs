import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {readFile, stat} from 'node:fs/promises';
import {join} from 'node:path';
import {ffmpeg, ffprobe} from './probes/runtime.mjs';

const ff = (...args) => ffmpeg(['-y', '-filter_threads', '2', '-filter_complex_threads', '2', ...args]);
const budgetFor = (id) => id === 'hero-summarize' ? 4_000_000 : 3_000_000;
export const walkthroughBudget = 10_000_000;

export async function encodeGif(master, output, palette, id) {
  for (const [fps, width, colors, dither] of [[15, 960, 256, 'sierra2_4a'], [12, 960, 256, 'sierra2_4a'], [12, 900, 256, 'sierra2_4a'],
    [12, 900, 192, 'bayer:bayer_scale=4'], [12, 900, 160, 'none'], [12, 864, 128, 'none']]) {
    const filter = `fps=${fps},scale=${width}:-2:flags=lanczos`;
    ff('-i', master, '-vf', `${filter},palettegen=max_colors=${colors}:stats_mode=diff`, '-frames:v', '1', '-update', '1', palette);
    ff('-i', master, '-i', palette, '-lavfi', `[0:v]${filter}[v];[v][1:v]paletteuse=dither=${dither}:diff_mode=rectangle`, '-loop', '0', output);
    if ((await stat(output)).size <= budgetFor(id)) return {fps, width, colors, dither};
  }
  throw new Error(`Could not meet GIF budget for ${id}; review the composition before reducing legibility`);
}

export function pngFrame(master, file, frame) {
  ff('-i', master, '-vf', `select=eq(n\\,${frame})`, '-frames:v', '1', '-threads', '1', '-update', '1', file);
}

export async function encodeMp4(master, output, maxBytes, passlog) {
  const {streams, format} = ffprobe(master);
  const limited = streams[0].pix_fmt === 'yuv420p' && streams[0].color_range !== 'pc';
  const normalize = limited ? [] : ['-vf', 'scale=in_range=auto:out_range=tv,format=yuv420p', '-color_range', 'tv'];
  const first = limited ? ['-c:v', 'copy'] : [...normalize, '-c:v', 'libx264', '-threads', '4', '-crf', '17', '-preset', 'fast'];
  ff('-i', master, '-an', ...first, '-movflags', '+faststart', output);
  if (!maxBytes || (await stat(output)).size <= maxBytes) return {encode: limited ? 'master remux, faststart' : 'libx264 CRF 17, limited range, faststart'};
  const duration = +format.duration;
  const kbps = Math.floor(maxBytes * 8 * .94 / duration / 1000);
  const shared = ['-i', master, '-an', ...normalize, '-c:v', 'libx264', '-threads', '4', '-preset', 'slow', '-pix_fmt', 'yuv420p', '-b:v', `${kbps}k`, '-passlogfile', passlog];
  ff(...shared, '-pass', '1', '-f', 'mp4', '/dev/null');
  ff(...shared, '-pass', '2', '-movflags', '+faststart', output);
  return {encode: 'libx264 two pass, faststart', kbps};
}

function timelineGrid(file, fps) {
  const {frames} = JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_frames',
    '-show_entries', 'frame=best_effort_timestamp_time,pkt_duration_time', '-of', 'json', file], {encoding: 'utf8'}));
  const minimum = fps ? 1 / fps - .011 : .0333;
  const maximum = fps ? 1 / fps + .011 : .0334;
  for (const [i, frame] of frames.entries()) {
    const delta = i ? +frame.best_effort_timestamp_time - +frames[i - 1].best_effort_timestamp_time : +frame.pkt_duration_time;
    assert.ok(delta >= minimum && delta <= maximum, `${file}: invalid frame interval ${delta}`);
  }
  return frames.length;
}

export async function inspect(file, asset) {
  const {streams, format} = ffprobe(file);
  const [v] = streams;
  assert.equal(streams.length, 1, `${file}: must contain only video`);
  const seconds = +format.duration;
  const bytes = (await stat(file)).size;
  let count;
  if (asset.type === 'mp4') {
    assert.deepEqual([v.codec_name, v.pix_fmt, v.width, v.height, v.avg_frame_rate], ['h264', 'yuv420p', 1920, 1080, '30/1']);
    const header = (await readFile(file)).subarray(0, 256 * 1024);
    assert.ok(header.includes('moov') && (!header.includes('mdat') || header.indexOf('moov') < header.indexOf('mdat')), 'MP4 must be faststart');
    count = timelineGrid(file);
  } else if (asset.type === 'gif') {
    assert.equal(v.codec_name, 'gif');
    assert.ok(v.width <= 1000 && Math.abs(v.width / v.height - 1.6) < .02);
    assert.ok((await readFile(file)).includes(Buffer.from('NETSCAPE2.0\x03\x01\x00\x00', 'binary')), 'GIF must loop indefinitely');
    count = timelineGrid(file, asset.settings.fps);
    assert.ok(bytes <= budgetFor(asset.id));
  } else {
    assert.equal(v.codec_name, 'png');
    assert.deepEqual([v.width, v.height], asset.id === 'architecture' ? [1920, 1080] : [1280, 800]);
  }
  if (asset.id === 'walkthrough') assert.ok(seconds >= 45 && seconds <= 60 && bytes <= walkthroughBudget, `${seconds} s / ${bytes} bytes`);
  else if (asset.seconds) assert.ok(Math.abs(seconds - asset.seconds) <= asset.seconds * .1, `${file}: ${seconds} s vs ${asset.seconds} target`);
  const samples = ffmpeg(['-filter_threads', '2', '-i', file, '-vf', 'select=not(mod(n\\,23)),scale=48:30:flags=area,format=gray',
    '-fps_mode', 'passthrough', '-threads', '1', '-f', 'rawvideo', 'pipe:1']);
  assert.ok(samples.length > 0);
  for (let i = 0; i < samples.length; i += 1440) {
    const values = samples.subarray(i, i + 1440);
    assert.ok(Math.max(...values) - Math.min(...values) > 10, `${file}: uniform sampled frame ${i / 1440 * 23}`);
  }
  return {...asset, width: v.width, height: v.height, bytes, ...(count ? {frames: count, secondsActual: seconds} : {})};
}

export function contactSheet(source, output, duration, times) {
  const requested = times?.length ? times : Array.from({length: 9}, (_, i) => duration * (.04 + i * .112));
  const frames = [...new Set(requested.map((s) => Math.round(s * 30)))].sort((a, b) => a - b);
  const filter = frames.map((f) => `between(t,${(f / 30 - .005).toFixed(4)},${(f / 30 + .083).toFixed(4)})`).join('+');
  // Select an initial frame per requested interval, then tile with no timestamp-driven duplication.
  const selected = `select='(${filter})*if(isnan(prev_selected_t),1,gte(t-prev_selected_t,0.12))',scale=450:-2:flags=lanczos,tile=3x${Math.ceil(frames.length / 3)}:nb_frames=${frames.length}`;
  ff('-i', source, '-vf', selected, '-frames:v', '1', '-threads', '1', '-update', '1', output);
}

export function heroLoopSheet(source, output, duration) {
  const start = Math.max(0, duration - .35).toFixed(4);
  const end = (duration + .5).toFixed(4);
  ff('-stream_loop', '1', '-ignore_loop', '1', '-i', source,
    '-vf', `select='between(t,${start},${end})',scale=360:-2,tile=4x2:nb_frames=8`,
    '-frames:v', '1', '-threads', '1', '-update', '1', output);
}

export function cueCloseup(source, seconds, dir, name) {
  const path = join(dir, `${name}.png`);
  ff('-ss', String(seconds), '-i', source, '-vf', 'scale=900:-2:flags=lanczos', '-frames:v', '1', '-threads', '1', '-update', '1', path);
}
