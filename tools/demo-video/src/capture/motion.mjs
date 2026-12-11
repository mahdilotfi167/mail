export function random(seed) {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

export function pointerPath(from, to, rng, steps) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const bend = (rng() - .5) * .17;
  const controls = [[from.x, from.y], [from.x + dx * .22 - dy * bend, from.y + dy * .22 + dx * bend],
    [to.x + dx * .16, to.y + dy * .16], [to.x, to.y]];
  return Array.from({length: steps + 1}, (_, i) => {
    if (i === 0) return from;
    if (i === steps) return to;
    const t = (1 - Math.cos(Math.PI * i / steps)) / 2;
    const q = 1 - t;
    const weights = [q ** 3, 3 * q ** 2 * t, 3 * q * t ** 2, t ** 3];
    const axis = (k) => controls.reduce((sum, point, j) => sum + point[k] * weights[j], 0);
    return {x: axis(0), y: axis(1)};
  });
}

export function typingDelays(text, rng) {
  return [...text].map((c) => Math.round(55 + rng() * 40 + (/\s|[.,!?]/u.test(c) ? 18 : 0)));
}
