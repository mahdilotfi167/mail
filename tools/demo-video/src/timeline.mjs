import {Easing} from 'remotion';
import {frameMs} from './timebase.mjs';
import {validateEvents} from './capture/events.mjs';

const clamp = (n, low, high) => Math.min(high, Math.max(low, n));
const ease = Easing.bezier(.2, 0, 0, 1);
const lerp = (a, b, t) => a + (b - a) * t;

export function speedSegments(sourceFrames, events) {
  const segments = [];
  let src = 0;
  let out = 0;
  const append = (end, count) => {
    if (end <= src) return;
    segments.push({srcStart: src, srcEnd: end, outStart: out, outEnd: out + count, rate: (end - src) / count});
    src = end; out += count;
  };
  for (const e of events.filter((item) => item.kind === 'idle')) {
    const start = clamp(Math.ceil(e.t / frameMs), src, sourceFrames);
    const end = clamp(Math.floor(e.tEnd / frameMs) - 1, start, sourceFrames);
    if (end - start <= 24) continue;
    if (events.some((a) => a !== e && a.t >= e.t && a.t < e.tEnd && a.kind !== 'move')) continue;
    append(start, start - src);
    append(end, Math.max(24, Math.ceil((end - start) / 4)));
  }
  append(sourceFrames, sourceFrames - src);
  return segments;
}

export function mapTime(ms, segments) {
  const f = ms / frameMs;
  const segment = segments.find((s) => f < s.srcEnd);
  if (!segment) return segments.at(-1).outEnd - 1;
  return clamp(Math.ceil(segment.outStart + (f - segment.srcStart) / segment.rate - 1e-8), segment.outStart, segments.at(-1).outEnd - 1);
}

export function layout(bleed, viewport, source) {
  const width = bleed ? 1280 : 1536;
  const height = width * viewport.height / viewport.width;
  const fit = width / viewport.width;
  const cap = Math.min(1.8, source.width / width, source.height / height);
  if (cap < 1) throw new Error('Insufficient decoded resolution');
  return {width, height, fit, cap, viewport};
}

export function keyframes(events, cfg, frames) {
  const {viewport: {width, height}, cap} = cfg;
  const keys = [{frame: 0, x: width / 2, y: height / 2, zoom: 1}];
  for (const event of events.filter((e) => e.kind === 'camera')) {
    const {box, frame} = event;
    const previous = keys.at(-1);
    const target = Math.min(frames - 1, frame + 13);
    if (target - previous.frame < 6) continue;
    const start = Math.max(previous.frame, frame - 1);
    if (start - previous.frame >= 6 && target - start >= 6) keys.push({...previous, frame: start});
    keys.push({frame: target, x: box.x + box.width / 2, y: box.y + box.height / 2,
      zoom: clamp(Math.min(event.zoom, width / (box.width + 26), height / (box.height + 26)), 1, cap)});
  }
  return keys;
}

export function fixedTailEnd({events, startEpoch, endEpoch, seconds, minTailMs}) {
  const sourceCount = Math.ceil((endEpoch - startEpoch) / frameMs);
  const compressed = sourceCount - speedSegments(sourceCount, events).at(-1).outEnd;
  const target = Math.round(seconds * 1000 / frameMs) + compressed;
  const end = startEpoch + (target - .5) * frameMs;
  const finalCue = events.findLast(({kind}) => kind === 'cue');
  if (!finalCue || end - startEpoch - finalCue.t < minTailMs) throw new Error('Recapture needed to retain a readable ending');
  return end;
}

export function cameraAt(frame, keys, cfg) {
  const end = keys.findIndex((k) => frame < k.frame);
  const from = keys[end < 0 ? keys.length - 1 : Math.max(0, end - 1)];
  const to = keys[end < 0 ? keys.length - 1 : end];
  const t = ease(to.frame === from.frame ? 0 : clamp((frame - from.frame) / (to.frame - from.frame), 0, 1));
  const scale = cfg.fit * lerp(from.zoom, to.zoom, t);
  const x = clamp(cfg.width / 2 - scale * lerp(from.x, to.x, t), cfg.width - cfg.viewport.width * scale, 0);
  const y = clamp(cfg.height / 2 - scale * lerp(from.y, to.y, t), cfg.height - cfg.viewport.height * scale, 0);
  return {x, y, scale};
}

function conflicts(box, camera, label) {
  if (!box) return false;
  const bx = box.x * camera.scale + camera.x;
  const by = box.y * camera.scale + camera.y;
  return bx < label.x + label.width && bx + box.width * camera.scale > label.x &&
    by < label.y + label.height && by + box.height * camera.scale > label.y;
}

export function buildTimeline(log, scene) {
  validateEvents(log, [scene.poster, ...scene.captions.map((c) => c.at)]);
  const segments = speedSegments(log.sourceFrames, log.events);
  const frames = segments.at(-1).outEnd;
  const e = log.events.map((event) => ({...event, frame: mapTime(event.t, segments)}));
  const cues = Object.fromEntries(e.filter((item) => item.kind === 'cue').map(({name, ...event}) => [name, event]));
  const makeLayout = (bleed) => {
    const cfg = layout(bleed, log.viewport, log.source);
    const keys = keyframes(e, cfg, frames);
    const captions = scene.captions.map(({at, side = 'bottom', text, ms}) => {
      const start = Math.max(7, cues[at].frame);
      const end = Math.min(frames - 8, start + Math.round(ms / frameMs));
      const options = [[0, 0], [1, 0], [0, 1], [1, 1]].map(([right, bottom]) => {
        const width = Math.max(155, text.length * 18 + 50);
        const label = {x: right ? cfg.width - width - 32 : 32, y: bottom ? cfg.height - 98 : 100, width, height: 66};
        let hits = 0;
        for (let frame = start; frame < end; frame++) {
          const camera = cameraAt(frame, keys, cfg);
          const targets = [cues[at].box, ...e.filter((item) => ['click', 'type', 'cue'].includes(item.kind) && Math.abs(item.frame - frame) < 14).map((item) => item.box)];
          hits += targets.filter((b) => conflicts(b, camera, label)).length;
        }
        return {start, end, text, label, score: hits * 10 + Number(bottom !== (side === 'bottom')) + right / 2};
      });
      return options.sort((a, b) => a.score - b.score)[0];
    });
    return {cfg, keys, captions};
  };
  return {id: log.id, segments, frames, sourceFrames: log.sourceFrames, posterFrame: Math.min(frames - 1, cues[scene.poster].frame + 19),
    disclosure: scene.disclosure, cueFrames: Object.fromEntries(Object.entries(cues).map(([name, {frame}]) => [name, frame])),
    moves: e.filter((event) => event.kind === 'move'), clicks: e.filter((event) => event.kind === 'click'),
    keys: e.filter((event) => event.kind === 'key' && event.show), framed: makeLayout(false), bleed: makeLayout(true)};
}

export function walkthroughFrames(lengths, fade = 15) {
  if (!lengths.length || lengths.some((frames) => !Number.isInteger(frames) || frames < fade * 2)) throw new Error('Invalid shot duration');
  return lengths.reduce((sum, frames) => sum + frames, 0) - (lengths.length - 1) * fade;
}
