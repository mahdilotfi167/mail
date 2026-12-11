import {z} from 'zod';

const ms = z.number().nonnegative();
const dims = z.strictObject({width: z.int().positive(), height: z.int().positive()});
const box = dims.extend({width: z.number().positive(), height: z.number().positive(), x: z.number(), y: z.number()});
const at = z.strictObject({t: ms});
const point = {x: z.number().nonnegative(), y: z.number().nonnegative()};
export const envelope = z.strictObject({
  version: z.literal(1), id: z.string().regex(/^[a-z0-9-]+$/), seed: z.int(), viewport: dims, source: dims,
  durationMs: z.number().positive(), sourceFrames: z.int().positive(),
  events: z.array(z.discriminatedUnion('kind', [
    at.extend({kind: z.literal('move'), ...point, cursor: z.enum(['default', 'pointer', 'text'])}),
    at.extend({kind: z.literal('click'), ...point, box}),
    at.extend({kind: z.literal('type'), box, text: z.string().min(1), tEnd: ms}),
    at.extend({kind: z.literal('key'), combo: z.string().min(1), show: z.boolean()}),
    at.extend({kind: z.literal('cue'), name: z.string().min(1), box: box.optional()}),
    at.extend({kind: z.literal('camera'), box, zoom: z.number().min(1).max(1.8)}),
    at.extend({kind: z.literal('idle'), reason: z.string().min(1), tEnd: ms}),
  ])),
});

export function validateEvents(input, expected = []) {
  const log = envelope.parse(input);
  if (Math.abs(log.durationMs - log.sourceFrames * 1000 / 30) > .001) throw new Error('Duration does not match the source frame grid');
  const cues = new Set();
  let last = 0;
  for (const e of log.events) {
    if (e.t < last || e.t >= log.durationMs || ('tEnd' in e && (e.tEnd < e.t || e.tEnd >= log.durationMs))) throw new Error('Unordered or out-of-range event');
    if ('x' in e && (e.x >= log.viewport.width || e.y >= log.viewport.height)) throw new Error('Pointer outside viewport');
    if (e.kind === 'cue') {
      if (cues.has(e.name)) throw new Error(`Duplicate cue: ${e.name}`);
      cues.add(e.name);
    }
    last = e.t;
  }
  for (const name of expected) if (!cues.has(name)) throw new Error(`Missing cue: ${name}`);
  return log;
}
