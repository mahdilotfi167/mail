import assert from 'node:assert/strict';
import {test} from 'node:test';
import {pointerPath, random, typingDelays} from '../src/capture/motion.mjs';
import {validateEvents} from '../src/capture/events.mjs';
import {sampleFrames} from '../src/probes/frames.mjs';
import {cameraAt, fixedTailEnd, keyframes, layout, mapTime, speedSegments, walkthroughFrames} from '../src/timeline.mjs';
import {frameMs} from '../src/timebase.mjs';

test('pointer endpoints, seeded bend, and typing bounds', () => {
  const start = {x: 30, y: 120};
  const end = {x: 650, y: 850};
  const points = pointerPath(start, end, random(917), 30);
  assert.deepEqual(points[0], start);
  assert.deepEqual(points.at(-1), end);
  assert.deepEqual(points, pointerPath(start, end, random(917), 30));
  assert.notDeepEqual(points, pointerPath(start, end, random(918), 30));
  const text = 'Write, send and review.';
  const delays = typingDelays(text, random(917));
  assert.deepEqual(delays, typingDelays(text, random(917)));
  assert.equal(delays.length, text.length);
  delays.forEach((value, i) => {
    const add = /\s|[.,!?]/.test(text[i]) ? 18 : 0;
    assert.ok(value >= 55 + add && value <= 95 + add);
  });
});

test('CFR resampling holds, sorts, breaks ties, and does not drift', () => {
  const epoch = 1796813100000;
  const input = [{timestamp: epoch + 100, id: 'old'}, {timestamp: epoch, id: 'opening'}, {timestamp: epoch + 100, id: 'new'}];
  const result = sampleFrames(input, epoch + 60000);
  assert.equal(result.length, 1800);
  assert.deepEqual(result.slice(0, 5).map(({id}) => id), ['opening', 'opening', 'opening', 'new', 'new']);
  assert.equal(result.at(-1).id, 'new');
  assert.throws(() => sampleFrames([], epoch));
});

test('half-open speed segments share their grid with overlays', () => {
  const idle = {kind: 'idle', t: 1000, tEnd: 5000};
  const segments = speedSegments(210, [idle]);
  assert.equal(segments[1].srcStart, 30);
  assert.ok(segments[1].rate <= 4 && segments[1].outEnd - segments[1].outStart >= 24);
  for (let i = 0; i < segments.length; i++) {
    const s = segments[i];
    assert.equal(mapTime(s.srcStart * frameMs, segments), s.outStart);
    if (i) {
      assert.equal(s.srcStart, segments[i - 1].srcEnd);
      assert.equal(s.outStart, segments[i - 1].outEnd);
    }
  }
  assert.equal(mapTime(7000, segments), segments.at(-1).outEnd - 1);
  assert.equal(speedSegments(210, [idle, {kind: 'click', t: 2000}]).length, 1);
});

test('camera never exceeds measured zoom or exposes outside crop', () => {
  const viewport = {width: 1440, height: 900};
  const cfg = layout(false, viewport, {width: 2000, height: 1250});
  const keys = keyframes([{frame: 17, kind: 'camera', box: {x: -50, y: 80, width: 80, height: 80}, zoom: 1.8},
    {frame: 80, kind: 'camera', box: {x: 1410, y: 810, width: 100, height: 90}, zoom: 1.8}], cfg, 120);
  for (let i = 1; i < keys.length; i++) assert.ok(keys[i].frame - keys[i - 1].frame >= 6);
  for (let frame = 0; frame < 120; frame++) {
    const c = cameraAt(frame, keys, cfg);
    assert.ok(c.scale <= cfg.fit * cfg.cap + 1e-8);
    assert.ok(c.x <= 0 && c.x >= cfg.width - cfg.viewport.width * c.scale - 1e-8);
    assert.ok(c.y <= 0 && c.y >= cfg.height - cfg.viewport.height * c.scale - 1e-8);
  }
  assert.equal(walkthroughFrames([90, 45, 270, 45, 270, 360, 45, 270, 360, 90]), 1710);
});

test('hero duration absorbs timing drift only in a readable final hold', () => {
  const startEpoch = 1796813100000;
  for (const shift of [0, 100, 300]) {
    const events = [{kind: 'idle', t: 4000 + shift, tEnd: 5400 + shift}, {kind: 'cue', t: 7550 + shift}];
    const end = fixedTailEnd({events, startEpoch, endEpoch: startEpoch + 9000 + shift, seconds: 9, minTailMs: 850});
    const sourceFrames = sampleFrames([{timestamp: startEpoch}], end).length;
    assert.equal(speedSegments(sourceFrames, events).at(-1).outEnd, 270);
  }
  assert.throws(() => fixedTailEnd({events: [{kind: 'cue', t: 8700}], startEpoch, endEpoch: startEpoch + 9900, seconds: 9, minTailMs: 850}), /readable ending/);
});

test('event log rejects duplicate, missing, unordered or out-of-range events', () => {
  const cue = {kind: 'cue', name: 'ready', t: 5};
  const input = {version: 1, id: 'test', seed: 917, viewport: {width: 1440, height: 900}, source: {width: 2880, height: 1800},
    durationMs: 100, sourceFrames: 3, events: [cue]};
  assert.deepEqual(validateEvents(input, ['ready']), input);
  assert.throws(() => validateEvents(input, ['bad']), /Missing/);
  assert.throws(() => validateEvents({...input, sourceFrames: 4}), /frame grid/);
  assert.throws(() => validateEvents({...input, events: [cue, cue]}), /Duplicate/);
  assert.throws(() => validateEvents({...input, events: [cue, {...cue, name: 'end', t: 101}]}), /out-of-range/);
  assert.throws(() => validateEvents({...input, events: [cue, {...cue, name: 'first', t: 1}]}), /Unordered/);
});
