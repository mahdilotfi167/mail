import {epochNow, wait, viewport} from '../probes/runtime.mjs';
import {pointerPath, random, typingDelays} from './motion.mjs';

const limit = (x, max) => Math.min(max - .05, Math.max(0, x));
const cssZoom = 2;

export function director(page, start, seed, id) {
  const events = [];
  const rng = random(seed);
  const now = () => Math.max(0, epochNow() - start);
  let point = {x: 30, y: 450};
  async function step(name, work) {
    try { return await work(); }
    catch (error) { throw new Error(`${id} / ${name}: ${error.message}`, {cause: error}); }
  }
  async function box(locator) {
    await locator.waitFor({state: 'visible'});
    const b = await locator.boundingBox();
    if (!b) throw new Error(`Target has no bounds: ${locator}`);
    return Object.fromEntries(Object.entries(b).map(([k, v]) => [k, v / cssZoom]));
  }
  async function move(target) {
    for (const sample of pointerPath(point, target, rng, Math.ceil(8 + Math.hypot(target.x - point.x, target.y - point.y) / 80)).slice(1)) {
      const x = limit(sample.x, viewport.width);
      const y = limit(sample.y, viewport.height);
      const t = now();
      await page.mouse.move(x * cssZoom, y * cssZoom);
      const cursor = await page.evaluate(([x, y]) => {
        const element = document.elementFromPoint(x, y);
        return element && getComputedStyle(element).cursor;
      }, [x * cssZoom, y * cssZoom]);
      events.push({t, kind: 'move', x, y, cursor: ['pointer', 'text'].includes(cursor) ? cursor : 'default'});
      point = {x, y};
      await wait(11);
    }
  }
  async function jump(locator) {
    await locator.scrollIntoViewIfNeeded();
    const b = await box(locator);
    const x = limit(b.x + b.width / 2, viewport.width);
    const y = limit(b.y + b.height / 2, viewport.height);
    await move({x, y});
    if (!await locator.evaluate((el, [x, y]) => el.contains(document.elementFromPoint(x, y)), [x * cssZoom, y * cssZoom])) {
      throw new Error(`Point did not hit intended target: ${locator}`);
    }
    return {x, y, b};
  }
  async function click(locator) {
    const {x, y, b} = await jump(locator);
    events.push({t: now(), kind: 'click', x, y, box: b});
    await page.mouse.click(x * cssZoom, y * cssZoom);
    return b;
  }
  return {page, events, now,
    click: (locator) => step(`click ${locator}`, () => click(locator)),
    hover: (locator) => step(`hover ${locator}`, () => jump(locator)),
    press: (key, combo) => step(`press ${key}`, async () => {
      events.push({t: now(), kind: 'key', combo: combo ?? key, show: !!combo});
      await page.keyboard.press(key);
    }),
    type: (locator, text, {focus = true, pace = 1} = {}) => step(`type in ${locator}`, async () => {
      const b = focus ? await click(locator) : await box(locator);
      if (!await locator.evaluate((el) => el === document.activeElement)) throw new Error('Input is not focused');
      const t = now();
      const delays = typingDelays(text, rng);
      for (const [i, char] of [...text].entries()) {
        await page.keyboard.insertText(char);
        if (i < delays.length - 1) await wait(delays[i] * pace);
      }
      events.push({t, kind: 'type', box: b, text, tEnd: now()});
    }),
    cue: (name, locator) => step(`cue ${name}`, async () => {
      const b = locator ? await box(locator) : undefined;
      events.push({t: now(), kind: 'cue', name, ...(b ? {box: b} : {})});
    }),
    camera: (locatorOrBox, zoom = 1.8) => step('camera', async () => {
      const b = 'boundingBox' in locatorOrBox ? await box(locatorOrBox) : locatorOrBox;
      events.push({t: now(), kind: 'camera', box: b, zoom});
    }),
    waitIdle: (reason, locator) => step(reason, async () => {
      await locator.waitFor({state: 'visible'});
      const t = now();
      // Check the mounted control directly rather than allowing a backed-off
      // locator poll to accidentally include the beginning of the answer.
      const handle = await locator.elementHandle();
      try {
        const label = await handle.evaluate((node) => node.textContent);
        const done = await page.waitForFunction(({node, label}) => !node.isConnected || node.textContent !== label || !node.getClientRects().length,
          {node: handle, label}, {timeout: 10000});
        await done.dispose();
      }
      finally { await handle.dispose(); }
      events.push({t, kind: 'idle', reason, tEnd: now()});
    }),
    wait: (ms) => step(`hold ${ms} ms`, () => {
      if (!(ms >= 0 && ms <= 10000)) throw new Error('Invalid hold duration');
      return wait(ms);
    }),
  };
}
