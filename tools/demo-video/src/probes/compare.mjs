import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {scenes} from '../../scenes/index.mjs';
import {buildTimeline} from '../timeline.mjs';

const [a, b, id = 'hero-summarize'] = process.argv.slice(2);
assert.ok(a && b && scenes[id], 'Supply two run directories and optionally a scene ID');
const logs = await Promise.all([a, b].map(async (root) => JSON.parse(await readFile(join(root, 'scenes', id, 'events.json'), 'utf8'))));
const [first, second] = logs.map((log) => log.events.filter((e) => e.kind !== 'move'));
const simplify = (events) => events.map(({t, tEnd, box, x, y, ...e}) => e);
assert.deepEqual(simplify(first), simplify(second));
assert.equal(logs[0].seed, logs[1].seed);
assert.deepEqual(logs[0].viewport, logs[1].viewport);
assert.deepEqual(logs[0].source, logs[1].source);
let maxBoxDelta = 0;
for (const [i, event] of first.entries()) {
  if (!event.box) continue;
  for (const [key, value] of Object.entries(event.box)) maxBoxDelta = Math.max(maxBoxDelta, Math.abs(value - second[i].box[key]));
}
assert.ok(maxBoxDelta <= 1, `Logical target drift: ${maxBoxDelta}px`);
const [x, y] = logs.map((log) => buildTimeline(log, scenes[id]));
const rawDeltaMs = logs[1].durationMs - logs[0].durationMs;
const finalDeltaMs = (y.frames - x.frames) / 30 * 1000;
console.log(JSON.stringify({id, rawDeltaMs, finalDeltaMs, maxBoxDelta, cues: Object.fromEntries(Object.entries(x.cueFrames)
  .map(([cue, frame]) => [cue, {from: frame, to: y.cueFrames[cue], deltaMs: (y.cueFrames[cue] - frame) * 1000 / 30}]))}, null, 2));
assert.ok(Math.abs(finalDeltaMs) <= 100, 'Final duration drift exceeded 100 ms');
