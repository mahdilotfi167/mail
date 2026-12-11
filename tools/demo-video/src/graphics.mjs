/*
 * Branded motion graphics for PLAN-demo-media.
 *
 * Renders deterministic 1920x1080 / 30 fps H.264 (yuv420p, no audio) cards:
 *   intro.mp4             3.0 s
 *   title-ask.mp4         1.5 s
 *   title-compose.mp4     1.5 s
 *   title-appearance.mp4  1.5 s
 *   architecture.mp4     12.0 s  (+ architecture.png)
 *   end.mp4               3.0 s
 *
 * The caller owns the Playwright browser and the app preview origin. This
 * module starts no server, writes no app files and uses only the repository's
 * bundled tokens, fonts and desktop icon. Frames are rendered by seeking a
 * small HTML/CSS/JS scene to each output timestamp, one screenshot per frame.
 */

import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO_ROOT = fileURLToPath(new URL('../../../', import.meta.url));
const UI_ROOT = path.join(REPO_ROOT, 'apps', 'desktop', 'ui');
const TOKENS_PATH = path.join(UI_ROOT, 'src', 'styles', 'tokens.css');
const FONT_DIR = path.join(UI_ROOT, 'src', 'styles', 'fonts');
const ICON_PATH = path.join(REPO_ROOT, 'apps', 'desktop', 'src-tauri', 'icons', '512x512.png');

const WIDTH = 1920;
const HEIGHT = 1080;
const FPS = 30;
// JPEG frames keep the screenshot pass fast enough for the <100 s budget.
// The final H.264 encode is 4:2:0 anyway; q=95 avoids visible text ringing.
const FRAME_EXT = 'jpg';
const FRAME_QUALITY = 95;
const RENDER_CONCURRENCY = 3;

const SCENES = [
  { id: 'intro', file: 'intro.mp4', frames: 90 },
  { id: 'title-ask', file: 'title-ask.mp4', frames: 45 },
  { id: 'title-compose', file: 'title-compose.mp4', frames: 45 },
  { id: 'title-appearance', file: 'title-appearance.mp4', frames: 45 },
  { id: 'architecture', file: 'architecture.mp4', frames: 360, stillFrame: 198 },
  { id: 'end', file: 'end.mp4', frames: 90 },
];

const ICONS = {
  spark: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 3.5 13.7 9l5.5 1.7-5.5 1.7L12 18l-1.7-5.6L4.8 10.7 10.3 9 12 3.5Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M18.6 16.2 19.3 18l1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7.7-1.8Z" fill="currentColor"/></svg>`,
  pencil: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m4.5 19.5 3.6-.8L19 7.8a2 2 0 0 0 0-2.8l-.1-.1a2 2 0 0 0-2.8 0L4.8 15.9l-.3 3.6Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="m13.9 7.2 3 3M4.8 15.9l3.3 3.3" stroke="currentColor" stroke-width="1.7"/></svg>`,
  globe: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7"/><path d="M3.8 12h16.4M12 3.5c2.2 2.3 3.3 5.1 3.3 8.5s-1.1 6.2-3.3 8.5c-2.2-2.3-3.3-5.1-3.3-8.5S9.8 5.8 12 3.5Z" stroke="currentColor" stroke-width="1.5"/></svg>`,
  mail: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="3" y="5.5" width="18" height="13" rx="2.4" stroke="currentColor" stroke-width="1.7"/><path d="m4.5 7.3 6.3 5.2a2 2 0 0 0 2.4 0l6.3-5.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>`,
  chip: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="6.2" y="6.2" width="11.6" height="11.6" rx="2.3" stroke="currentColor" stroke-width="1.7"/><rect x="9.4" y="9.4" width="5.2" height="5.2" rx="1" stroke="currentColor" stroke-width="1.5"/><path d="M9 3.4v2.8M15 3.4v2.8M9 17.8v2.8M15 17.8v2.8M3.4 9h2.8M3.4 15h2.8M17.8 9h2.8M17.8 15h2.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>`,
  exchange: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M4 8.5 12 4l8 4.5v7L12 20l-8-4.5v-7Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="m4.4 8.7 7.6 4.4 7.6-4.4M12 13.1V20" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>`,
  key: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="8.2" cy="11.8" r="4.2" stroke="currentColor" stroke-width="1.7"/><path d="m11.2 14.8 7.6-7.6M16.2 9.8l2 2M18.5 7.5l2 2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>`,
  shield: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 3.2 19 6v5.1c0 4.4-2.9 7.7-7 9.7-4.1-2-7-5.3-7-9.7V6l7-2.8Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="m8.8 11.9 2.2 2.2 4.4-4.4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  cpu: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="7" y="7" width="10" height="10" rx="2" stroke="currentColor" stroke-width="1.7"/><path d="M10 3.5v3M14 3.5v3M10 17.5v3M14 17.5v3M3.5 10h3M3.5 14h3M17.5 10h3M17.5 14h3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>`,
  window: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="2.2" stroke="currentColor" stroke-width="1.7"/><path d="M3.8 8.3h16.4M6.5 6.4h.1M9 6.4h.1" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>`,
  model: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 3.6 20 8v8l-8 4.4L4 16V8l8-4.4Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M12 8.1v7.8M8.6 10v4M15.4 10v4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>`,
  github: `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 2.7a9.3 9.3 0 0 0-2.9 18.1c.5.1.6-.2.6-.5v-1.9c-2.6.6-3.1-1.1-3.1-1.1-.4-1-1-1.3-1-1.3-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.5 2.3 1.1 2.9.8.1-.7.4-1.1.7-1.4-2.1-.2-4.3-1-4.3-4.6 0-1 .4-1.9 1-2.5-.1-.2-.4-1.2.1-2.5 0 0 .8-.3 2.6 1a9 9 0 0 1 4.8 0c1.8-1.2 2.6-1 2.6-1 .5 1.3.2 2.3.1 2.5.6.7 1 1.5 1 2.5 0 3.6-2.2 4.4-4.3 4.6.4.4.8 1.1.8 2.2v3.2c0 .3.1.6.6.5A9.3 9.3 0 0 0 12 2.7Z" fill="currentColor"/></svg>`,
};

function icon(name) {
  return ICONS[name] || '';
}

function escapeHtml(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

const BASE_CSS = String.raw`
  * { box-sizing: border-box; }
  html, body {
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    margin: 0;
    overflow: hidden;
    background: var(--surface-default-secondary);
  }
  body {
    font-family: var(--font-content);
    color: var(--content-default-primary);
    -webkit-font-smoothing: antialiased;
    text-rendering: geometricPrecision;
  }
  .stage {
    position: relative;
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    overflow: hidden;
    isolation: isolate;
  }
  .bg {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(900px 720px at 6% -4%, color-mix(in srgb, var(--surface-brand-primary) 15%, transparent), transparent 67%),
      radial-gradient(820px 700px at 96% 102%, color-mix(in srgb, var(--content-ai-primary) 12%, transparent), transparent 68%),
      radial-gradient(1200px 700px at 50% 52%, color-mix(in srgb, var(--surface-default-primary) 72%, transparent), transparent 76%),
      var(--surface-default-secondary);
  }
  .grid {
    position: absolute;
    inset: -1px;
    background-image:
      linear-gradient(to right, color-mix(in srgb, var(--content-default-primary) 5%, transparent) 1px, transparent 1px),
      linear-gradient(to bottom, color-mix(in srgb, var(--content-default-primary) 5%, transparent) 1px, transparent 1px);
    background-size: 64px 64px;
    opacity: .5;
    -webkit-mask-image: radial-gradient(ellipse 76% 66% at 50% 46%, #000 8%, transparent 78%);
    mask-image: radial-gradient(ellipse 76% 66% at 50% 46%, #000 8%, transparent 78%);
  }
  .vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(ellipse 80% 70% at 50% 46%, transparent 48%, color-mix(in srgb, var(--content-default-primary) 8%, transparent) 100%);
  }
  .orb {
    position: absolute;
    border-radius: 50%;
    filter: blur(2px);
    pointer-events: none;
  }
  .mono {
    font-family: var(--font-mono);
    font-variant-ligatures: none;
  }
  .brandmark {
    display: inline-flex;
    align-items: center;
    gap: 11px;
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: .17em;
    color: var(--content-default-secondary);
  }
  .brandmark::before {
    content: "";
    width: 9px;
    height: 9px;
    border-radius: 3px;
    background: var(--surface-brand-primary);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--surface-brand-primary) 12%, transparent);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 15px;
    border: 1px solid color-mix(in srgb, var(--border-brand-primary) 30%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface-brand-secondary) 82%, transparent);
    color: var(--content-brand-on-secondary);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: .11em;
    text-transform: uppercase;
  }
  .pill::before {
    content: "";
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--surface-brand-primary);
  }
  .topbar {
    position: absolute;
    top: 60px;
    left: 92px;
    right: 92px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .footer-disclosure {
    position: absolute;
    left: 92px;
    right: 92px;
    bottom: 52px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 500;
    letter-spacing: .13em;
    text-transform: uppercase;
  }
  .footer-disclosure .right {
    color: var(--content-default-tertiary);
  }
  .rule {
    width: 46px;
    height: 1px;
    background: color-mix(in srgb, var(--content-default-primary) 24%, transparent);
  }
  .title-lockup {
    position: absolute;
    left: 140px;
    top: 238px;
    width: 1500px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  .title-badge {
    position: relative;
    width: 118px;
    height: 118px;
    display: grid;
    place-items: center;
    border-radius: 30px;
    background: var(--accent-soft);
    color: var(--accent);
    border: 1px solid color-mix(in srgb, var(--accent) 24%, transparent);
    box-shadow: 0 22px 60px color-mix(in srgb, var(--accent) 16%, transparent);
  }
  .title-badge svg { width: 52px; height: 52px; }
  .title-eyebrow {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 46px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: .18em;
    text-transform: uppercase;
  }
  .title-eyebrow strong {
    color: var(--accent);
    font-weight: 700;
  }
  .title-heading {
    max-width: 1500px;
    margin: 18px 0 0;
    font-size: 108px;
    line-height: .96;
    font-weight: 660;
    letter-spacing: -.055em;
    text-wrap: balance;
  }
  .title-accent {
    width: 126px;
    height: 7px;
    margin-top: 31px;
    border-radius: 999px;
    background: var(--accent);
    transform-origin: left center;
  }
  .title-sub {
    max-width: 810px;
    margin: 24px 0 0;
    color: var(--content-default-secondary);
    font-size: 26px;
    line-height: 1.36;
    font-weight: 450;
    letter-spacing: -.012em;
  }
  .ghost-number {
    position: absolute;
    right: -20px;
    bottom: -176px;
    font-size: 650px;
    line-height: .8;
    font-weight: 720;
    letter-spacing: -.095em;
    color: color-mix(in srgb, var(--accent) 7%, transparent);
    user-select: none;
  }
  .card {
    background: var(--surface-default-primary);
    border: 1px solid var(--border-default-secondary);
    border-radius: var(--radius-sheet);
    box-shadow: var(--shadow-popover);
  }
  .arch-stage .bg {
    background:
      radial-gradient(1000px 660px at 12% 0%, color-mix(in srgb, var(--surface-brand-primary) 9%, transparent), transparent 68%),
      radial-gradient(760px 620px at 96% 100%, color-mix(in srgb, var(--surface-positive-primary) 7%, transparent), transparent 70%),
      var(--surface-default-secondary);
  }
  .arch-header {
    position: absolute;
    left: 90px;
    top: 68px;
    right: 90px;
  }
  .arch-eyebrow {
    display: flex;
    align-items: center;
    gap: 14px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: .19em;
    text-transform: uppercase;
  }
  .arch-eyebrow .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--surface-positive-primary);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--surface-positive-primary) 13%, transparent);
  }
  .arch-title {
    margin: 10px 0 0;
    font-size: 54px;
    line-height: 1;
    letter-spacing: -.045em;
    font-weight: 660;
  }
  .arch-sub {
    margin: 15px 0 0;
    color: var(--content-default-secondary);
    font-size: 17px;
    line-height: 1.4;
    letter-spacing: -.005em;
  }
  .arch-preview {
    position: absolute;
    top: 82px;
    right: 90px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .arch-preview .pill { height: 36px; }
  .arch-preview .exchange {
    height: 36px;
    padding: 0 15px;
    display: inline-flex;
    align-items: center;
    border: 1px solid color-mix(in srgb, var(--border-default-secondary) 90%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface-default-primary) 78%, transparent);
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: .1em;
    text-transform: uppercase;
  }
  .wires {
    position: absolute;
    inset: 0;
    width: 1920px;
    height: 1080px;
    overflow: visible;
  }
  .wire {
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
  }
  .wire-blue { stroke: var(--surface-brand-primary); }
  .wire-purple { stroke: var(--content-ai-primary); stroke-dasharray: 8 10; }
  .wire-teal { stroke: var(--surface-positive-primary); stroke-dasharray: 3 9; }
  .wire-amber { stroke: var(--surface-warning-primary); }
  .wire-port { fill: var(--surface-default-primary); stroke: var(--border-default-primary); stroke-width: 1.5; }
  .wire-label {
    fill: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: .12em;
    text-transform: uppercase;
  }
  .packet { opacity: 0; }
  .packet .halo { opacity: .17; }
  .packet .core { fill: var(--surface-default-primary); stroke-width: 2.4; }
  .packet-blue { color: var(--surface-brand-primary); }
  .packet-purple { color: var(--content-ai-primary); }
  .packet-teal { color: var(--surface-positive-primary); }
  .packet-amber { color: var(--surface-warning-primary); }
  .packet .halo, .packet .core { fill: currentColor; }
  .packet .core { fill: var(--surface-default-primary); stroke: currentColor; }
  .arch-card {
    position: absolute;
    padding: 25px 27px;
    overflow: hidden;
  }
  .arch-card .card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .arch-card .num {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: .16em;
    color: var(--content-default-tertiary);
  }
  .arch-card .tag {
    height: 24px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    background: var(--surface-default-secondary);
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: .1em;
    text-transform: uppercase;
  }
  .arch-card h2 {
    margin: 19px 0 0;
    font-size: 24px;
    line-height: 1.08;
    letter-spacing: -.035em;
    font-weight: 640;
  }
  .arch-card h2 span {
    color: var(--content-default-secondary);
    font-weight: 480;
    letter-spacing: -.02em;
  }
  .arch-card p {
    margin: 11px 0 0;
    color: var(--content-default-secondary);
    font-size: 14px;
    line-height: 1.42;
    letter-spacing: -.005em;
  }
  .arch-card .icon-tile {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 13px;
    background: var(--surface-default-secondary);
    color: var(--content-default-secondary);
  }
  .arch-card .icon-tile svg { width: 24px; height: 24px; }
  .arch-card.is-active {
    border-color: color-mix(in srgb, var(--surface-brand-primary) 62%, var(--border-default-secondary));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--surface-brand-primary) 20%, transparent), var(--shadow-popover);
  }
  .arch-card.is-positive {
    border-color: color-mix(in srgb, var(--surface-positive-primary) 60%, var(--border-default-secondary));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--surface-positive-primary) 20%, transparent), var(--shadow-popover);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
    margin-top: 17px;
  }
  .chips span {
    height: 26px;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
    background: var(--surface-default-secondary);
    color: var(--content-default-secondary);
    font-size: 11px;
    font-weight: 520;
  }
  .mini-window {
    margin-top: 16px;
    display: grid;
    grid-template-columns: 64px 1fr;
    border: 1px solid var(--border-default-secondary);
    border-radius: 12px;
    overflow: hidden;
    background: var(--surface-hover);
  }
  .mini-window .rail {
    padding: 10px 8px;
    background: var(--surface-sidebar);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .mini-window .rail i {
    display: block;
    height: 5px;
    border-radius: 99px;
    background: color-mix(in srgb, var(--content-default-primary) 12%, transparent);
  }
  .mini-window .rail i:first-child { width: 70%; background: var(--surface-brand-primary); }
  .mini-window .pane { padding: 10px 11px; display: flex; flex-direction: column; gap: 6px; }
  .mini-window .pane i {
    display: block;
    height: 6px;
    border-radius: 99px;
    background: color-mix(in srgb, var(--content-default-primary) 8%, transparent);
  }
  .mini-window .pane i:nth-child(2) { width: 68%; }
  .mini-window .pane i:nth-child(3) { width: 84%; }
  .approval-gate {
    position: absolute;
    left: 1118px;
    top: 305px;
    width: 190px;
    height: 150px;
    padding: 15px 14px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    background: var(--surface-default-primary);
    border: 1px dashed color-mix(in srgb, var(--content-ai-primary) 52%, var(--border-default-secondary));
    border-radius: 18px;
    box-shadow: var(--shadow-popover);
  }
  .approval-gate .shield {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--surface-ai-secondary);
    color: var(--content-ai-primary);
  }
  .approval-gate .shield svg { width: 21px; height: 21px; }
  .approval-gate h3 {
    margin: 10px 0 0;
    font-size: 14px;
    line-height: 1.12;
    letter-spacing: -.018em;
    font-weight: 650;
  }
  .approval-gate .gate-tag {
    margin-top: 7px;
    color: var(--content-ai-primary);
    font-family: var(--font-mono);
    font-size: 8.5px;
    font-weight: 650;
    letter-spacing: .13em;
    text-transform: uppercase;
  }
  .approval-gate.is-locked {
    border-style: solid;
    border-color: color-mix(in srgb, var(--content-ai-primary) 72%, transparent);
    box-shadow: 0 0 0 7px color-mix(in srgb, var(--content-ai-primary) 11%, transparent), var(--shadow-popover);
  }
  .approval-gate.is-approved {
    border-style: solid;
    border-color: color-mix(in srgb, var(--surface-positive-primary) 68%, transparent);
    box-shadow: 0 0 0 7px color-mix(in srgb, var(--surface-positive-primary) 12%, transparent), var(--shadow-popover);
  }
  .approval-gate.is-approved .shield {
    background: var(--surface-positive-secondary);
    color: var(--content-positive-primary);
  }
  .approval-gate.is-approved .gate-tag { color: var(--content-positive-primary); }
  .legend-card {
    position: absolute;
    left: 90px;
    top: 650px;
    width: 430px;
    height: 250px;
    padding: 25px 27px;
  }
  .legend-card h2 { margin: 0; font-size: 14px; letter-spacing: .12em; font-family: var(--font-mono); text-transform: uppercase; color: var(--content-default-secondary); font-weight: 600; }
  .legend-row { display: flex; align-items: center; gap: 12px; margin-top: 17px; color: var(--content-default-secondary); font-size: 12.5px; }
  .legend-line { width: 30px; height: 0; border-top: 2px solid; flex: none; }
  .legend-line.blue { border-color: var(--surface-brand-primary); }
  .legend-line.purple { border-color: var(--content-ai-primary); border-top-style: dashed; }
  .legend-line.teal { border-color: var(--surface-positive-primary); border-top-style: dotted; }
  .keychain-card, .model-card {
    position: absolute;
    top: 650px;
    height: 250px;
    padding: 25px 27px;
  }
  .keychain-card { left: 594px; width: 710px; }
  .model-card { left: 1382px; width: 450px; }
  .bottom-card-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  .bottom-card-head .icon-tile { width: 48px; height: 48px; }
  .keychain-card h2, .model-card h2 {
    margin: 17px 0 0;
    font-size: 25px;
    line-height: 1.08;
    letter-spacing: -.03em;
    font-weight: 640;
  }
  .keychain-card h2 span, .model-card h2 span {
    color: var(--content-default-secondary);
    font-weight: 470;
  }
  .keychain-card p, .model-card p {
    margin: 10px 0 0;
    max-width: 600px;
    color: var(--content-default-secondary);
    font-size: 14px;
    line-height: 1.42;
  }
  .keychain-note {
    margin-top: 18px;
    display: inline-flex;
    align-items: center;
    gap: 9px;
    height: 30px;
    padding: 0 12px;
    border-radius: 9px;
    background: var(--surface-default-secondary);
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: .09em;
    text-transform: uppercase;
  }
  .keychain-note svg { width: 13px; height: 13px; flex: none; }
  .stepbar {
    position: absolute;
    left: 90px;
    right: 90px;
    top: 934px;
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .step-count {
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: .08em;
    flex: none;
  }
  .step-count strong { color: var(--content-brand-primary); font-size: 16px; letter-spacing: 0; }
  .step-text {
    min-height: 26px;
    color: var(--content-default-primary);
    font-size: 20px;
    line-height: 1.3;
    font-weight: 510;
    letter-spacing: -.018em;
  }
  .step-dots { margin-left: auto; display: flex; align-items: center; gap: 6px; flex: none; }
  .step-dots i {
    width: 17px;
    height: 4px;
    border-radius: 99px;
    background: color-mix(in srgb, var(--content-default-primary) 13%, transparent);
  }
  .step-dots i.on { background: var(--content-brand-primary); }
  .arch-footer {
    position: absolute;
    left: 90px;
    right: 90px;
    top: 1010px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 500;
    letter-spacing: .08em;
    text-transform: uppercase;
  }
  .arch-footer .dim { color: var(--content-default-tertiary); }
`;

const COMMON_JS = String.raw`
  const clamp01 = (v) => Math.max(0, Math.min(1, v));
  const between = (t, a, b) => clamp01((t - a) / (b - a));
  const easeOut = (p) => 1 - Math.pow(1 - clamp01(p), 3);
  const easeInOut = (p) => {
    p = clamp01(p);
    return p < .5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2;
  };
  const lerp = (a, b, p) => a + (b - a) * p;
  const $ = (id) => document.getElementById(id);
  const style = (el, opacity, translateY, scale) => {
    if (!el) return;
    el.style.opacity = String(opacity);
    const ty = translateY == null ? 0 : translateY;
    const sc = scale == null ? 1 : scale;
    el.style.transform = 'translate3d(0,' + ty + 'px,0) scale(' + sc + ')';
  };
  const reveal = (el, t, start, duration, distance) => {
    if (!el) return;
    const p = easeOut(between(t, start, start + duration));
    style(el, p, (1 - p) * (distance == null ? 18 : distance), 1);
  };
`;

const INTRO_HTML = String.raw`
  <div class="stage intro-stage">
    <div class="bg"></div>
    <div class="grid"></div>
    <div class="vignette"></div>
    <div class="orb" id="orbA" style="width:520px;height:520px;left:-140px;top:-160px;background:radial-gradient(circle at 40% 40%, color-mix(in srgb, var(--surface-brand-primary) 22%, transparent), transparent 68%);"></div>
    <div class="orb" id="orbB" style="width:620px;height:620px;right:-220px;bottom:-260px;background:radial-gradient(circle at 50% 50%, color-mix(in srgb, var(--content-ai-primary) 16%, transparent), transparent 68%);"></div>

    <div class="topbar" id="topbar">
      <div class="brandmark">MAIL AGENT</div>
      <div class="pill">Preview</div>
    </div>

    <main class="intro-lockup">
      <div class="icon-col">
        <div class="ring" id="ringA"></div>
        <div class="ring" id="ringB"></div>
        <div class="icon-wrap" id="iconWrap">
          <img id="appIcon" alt="">
        </div>
      </div>
      <div class="intro-copy">
        <div class="intro-eyebrow" id="introEyebrow"><span class="rule"></span> Desktop app · Preview</div>
        <h1 id="introTitle">Mail Agent</h1>
        <p id="introLine">A desktop assistant for Exchange mail.</p>
      </div>
    </main>

    <div class="footer-disclosure" id="introFoot">
      <div>Synthetic mailbox <span style="color:var(--content-default-tertiary)">·</span> Scripted assistant</div>
      <div class="right">Exchange integration · Preview</div>
    </div>
  </div>
`;

const INTRO_CSS = String.raw`
  .intro-lockup {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -51%);
    display: flex;
    align-items: center;
    gap: 76px;
    white-space: nowrap;
  }
  .icon-col { position: relative; width: 182px; height: 182px; flex: none; }
  .icon-wrap {
    position: absolute;
    inset: 0;
    border-radius: 42px;
    overflow: hidden;
    box-shadow: 0 32px 90px color-mix(in srgb, var(--content-default-primary) 26%, transparent), 0 3px 10px color-mix(in srgb, var(--content-default-primary) 12%, transparent);
    transform-origin: 50% 55%;
  }
  .icon-wrap img { display: block; width: 100%; height: 100%; }
  .ring {
    position: absolute;
    left: 50%;
    top: 50%;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--surface-brand-primary) 18%, transparent);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }
  #ringA { width: 300px; height: 300px; }
  #ringB { width: 410px; height: 410px; border-color: color-mix(in srgb, var(--content-ai-primary) 11%, transparent); }
  .intro-copy { display: flex; flex-direction: column; align-items: flex-start; }
  .intro-eyebrow {
    display: flex;
    align-items: center;
    gap: 15px;
    color: var(--content-default-secondary);
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: .18em;
    text-transform: uppercase;
  }
  .intro-copy h1 {
    margin: 16px 0 0;
    font-size: 104px;
    line-height: .94;
    font-weight: 670;
    letter-spacing: -.062em;
  }
  .intro-copy p {
    margin: 22px 0 0;
    color: var(--content-default-secondary);
    font-size: 31px;
    line-height: 1.28;
    font-weight: 450;
    letter-spacing: -.02em;
  }
`;

const INTRO_JS = String.raw`
  const iconWrap = $('iconWrap');
  const ringA = $('ringA');
  const ringB = $('ringB');
  const title = $('introTitle');
  const line = $('introLine');
  const eyebrow = $('introEyebrow');
  const topbar = $('topbar');
  const foot = $('introFoot');
  const orbA = $('orbA');
  const orbB = $('orbB');

  window.__renderAt = (t) => {
    const settle = easeInOut(between(t, 0, 3));
    reveal(topbar, t, 0.04, .5, -8);
    reveal(eyebrow, t, .16, .55, 14);
    reveal(title, t, .26, .68, 30);
    reveal(line, t, .42, .72, 22);
    reveal(foot, t, .68, .6, 10);

    const iconP = easeOut(between(t, .08, .82));
    style(iconWrap, iconP, 0, lerp(.86, 1, iconP));
    iconWrap.style.filter = 'blur(' + (1 - iconP) * 9 + 'px)';

    const ringP = easeOut(between(t, .2, 1.35));
    ringA.style.opacity = String(ringP * .92);
    ringB.style.opacity = String(ringP * .72);
    ringA.style.transform = 'translate(-50%,-50%) scale(' + lerp(.78, 1.04, ringP) + ')';
    ringB.style.transform = 'translate(-50%,-50%) scale(' + lerp(.7, 1.08, ringP) + ')';

    orbA.style.transform = 'translate3d(' + lerp(-10, 16, settle) + 'px,' + lerp(-8, 20, settle) + 'px,0)';
    orbB.style.transform = 'translate3d(' + lerp(8, -14, settle) + 'px,' + lerp(6, -18, settle) + 'px,0)';
  };
`;

function titleHtml({ num, title, sub, iconName, accent, accentSoft }) {
  return String.raw`
    <div class="stage title-stage" style="--accent:${accent};--accent-soft:${accentSoft};">
      <div class="bg"></div>
      <div class="grid"></div>
      <div class="vignette"></div>
      <div class="ghost-number" id="ghost">${escapeHtml(num)}</div>

      <div class="topbar" id="topbar">
        <div class="brandmark">MAIL AGENT</div>
        <div class="pill">Preview</div>
      </div>

      <main class="title-lockup">
        <div class="title-badge" id="badge">${icon(iconName)}</div>
        <div class="title-eyebrow" id="eyebrow"><strong>Chapter ${escapeHtml(num)}</strong><span class="rule"></span> Desktop app · Preview</div>
        <h1 class="title-heading" id="heading">${escapeHtml(title)}</h1>
        <div class="title-accent" id="accent"></div>
        <p class="title-sub" id="sub">${escapeHtml(sub)}</p>
      </main>

      <div class="footer-disclosure" id="foot">
        <div>Synthetic mailbox <span style="color:var(--content-default-tertiary)">·</span> Scripted assistant</div>
        <div class="right">Exchange integration · Preview</div>
      </div>
    </div>
  `;
}

const TITLE_JS = String.raw`
  const badge = $('badge');
  const eyebrow = $('eyebrow');
  const heading = $('heading');
  const accent = $('accent');
  const sub = $('sub');
  const ghost = $('ghost');
  const topbar = $('topbar');
  const foot = $('foot');

  window.__renderAt = (t) => {
    reveal(topbar, t, .02, .36, -8);
    const b = easeOut(between(t, .05, .48));
    style(badge, b, (1 - b) * 16, lerp(.86, 1, b));
    reveal(eyebrow, t, .1, .38, 14);
    reveal(heading, t, .13, .48, 32);
    const a = easeOut(between(t, .28, .66));
    accent.style.opacity = String(a);
    accent.style.transform = 'scaleX(' + a + ')';
    reveal(sub, t, .3, .5, 18);
    reveal(foot, t, .46, .4, 8);
    const g = easeOut(between(t, .04, .78));
    ghost.style.opacity = String(g);
    ghost.style.transform = 'translate3d(' + lerp(28, 0, g) + 'px,' + lerp(18, 0, g) + 'px,0)';
  };
`;

const END_HTML = String.raw`
  <div class="stage end-stage">
    <div class="end-bg"></div>
    <div class="end-grid"></div>
    <div class="end-orb end-orb-a" id="endOrbA"></div>
    <div class="end-orb end-orb-b" id="endOrbB"></div>
    <div class="end-ring end-ring-a" id="endRingA"></div>
    <div class="end-ring end-ring-b" id="endRingB"></div>

    <div class="end-top" id="endTop">
      <div class="end-brand">MAIL AGENT</div>
      <div class="end-pill">Preview</div>
    </div>

    <main class="end-lockup">
      <div class="end-icon" id="endIcon"><img id="endIconImg" alt=""></div>
      <h1 id="endTitle">Mail Agent <span>— preview</span></h1>
      <p class="end-line" id="endLine">A desktop assistant for Exchange mail.</p>
      <div class="repo-chip" id="repoChip">${icon('github')}<span>github.com/mahdilotfi167/mail</span></div>
      <p class="end-note" id="endNote">Demo uses a synthetic mailbox and a scripted assistant.</p>
    </main>

    <div class="end-foot" id="endFoot">
      <div>Native desktop <span class="sep">·</span> Preview</div>
      <div>No cloud provider is configured or shown</div>
    </div>
  </div>
`;

const END_CSS = String.raw`
  .end-stage {
    background: var(--content-default-primary);
    color: var(--surface-default-primary);
  }
  .end-bg {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(1000px 720px at 12% 8%, color-mix(in srgb, var(--surface-brand-primary) 27%, transparent), transparent 64%),
      radial-gradient(900px 720px at 92% 96%, color-mix(in srgb, var(--content-ai-primary) 23%, transparent), transparent 68%),
      linear-gradient(138deg, color-mix(in srgb, var(--content-default-primary) 92%, var(--surface-brand-primary)) 0%, var(--content-default-primary) 40%, color-mix(in srgb, var(--content-default-primary) 86%, var(--content-ai-primary)) 100%);
  }
  .end-grid {
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(to right, color-mix(in srgb, var(--surface-default-primary) 5%, transparent) 1px, transparent 1px),
      linear-gradient(to bottom, color-mix(in srgb, var(--surface-default-primary) 5%, transparent) 1px, transparent 1px);
    background-size: 64px 64px;
    -webkit-mask-image: radial-gradient(ellipse 78% 72% at 48% 50%, #000 4%, transparent 82%);
    mask-image: radial-gradient(ellipse 78% 72% at 48% 50%, #000 4%, transparent 82%);
  }
  .end-orb {
    position: absolute;
    border-radius: 50%;
    filter: blur(4px);
    pointer-events: none;
  }
  .end-orb-a { width: 620px; height: 620px; left: -180px; top: -220px; background: radial-gradient(circle, color-mix(in srgb, var(--surface-brand-primary) 38%, transparent), transparent 66%); }
  .end-orb-b { width: 700px; height: 700px; right: -220px; bottom: -300px; background: radial-gradient(circle, color-mix(in srgb, var(--content-ai-primary) 34%, transparent), transparent 68%); }
  .end-ring {
    position: absolute;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--surface-default-primary) 10%, transparent);
    pointer-events: none;
  }
  .end-ring-a { width: 700px; height: 700px; right: 80px; top: 120px; }
  .end-ring-b { width: 980px; height: 980px; right: -60px; bottom: -160px; border-color: color-mix(in srgb, var(--surface-default-primary) 6%, transparent); }
  .end-top {
    position: absolute;
    top: 60px;
    left: 92px;
    right: 92px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .end-brand {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: .17em;
    color: color-mix(in srgb, var(--surface-default-primary) 70%, transparent);
  }
  .end-pill {
    height: 34px;
    padding: 0 15px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--surface-default-primary) 18%, transparent);
    background: color-mix(in srgb, var(--surface-default-primary) 8%, transparent);
    color: color-mix(in srgb, var(--surface-default-primary) 88%, transparent);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: .11em;
    text-transform: uppercase;
  }
  .end-pill::before {
    content: "";
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--surface-brand-primary);
  }
  .end-lockup {
    position: absolute;
    left: 140px;
    top: 258px;
    width: 1480px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  .end-icon {
    width: 104px;
    height: 104px;
    border-radius: 26px;
    overflow: hidden;
    box-shadow: 0 26px 70px color-mix(in srgb, var(--content-default-primary) 42%, transparent);
  }
  .end-icon img { display: block; width: 100%; height: 100%; }
  .end-lockup h1 {
    margin: 42px 0 0;
    font-size: 86px;
    line-height: .98;
    font-weight: 670;
    letter-spacing: -.055em;
  }
  .end-lockup h1 span { color: var(--surface-brand-primary); }
  .end-line {
    margin: 21px 0 0;
    color: color-mix(in srgb, var(--surface-default-primary) 68%, transparent);
    font-size: 27px;
    line-height: 1.3;
    font-weight: 440;
    letter-spacing: -.015em;
  }
  .repo-chip {
    margin-top: 32px;
    height: 58px;
    padding: 0 22px;
    display: inline-flex;
    align-items: center;
    gap: 13px;
    border: 1px solid color-mix(in srgb, var(--surface-default-primary) 16%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface-default-primary) 7%, transparent);
    color: color-mix(in srgb, var(--surface-default-primary) 92%, transparent);
    font-family: var(--font-mono);
    font-size: 21px;
    font-weight: 500;
    letter-spacing: -.02em;
  }
  .repo-chip svg { width: 22px; height: 22px; flex: none; }
  .end-note {
    margin: 28px 0 0;
    color: color-mix(in srgb, var(--surface-default-primary) 58%, transparent);
    font-size: 18px;
    line-height: 1.4;
    font-weight: 430;
  }
  .end-foot {
    position: absolute;
    left: 92px;
    right: 92px;
    bottom: 54px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: color-mix(in srgb, var(--surface-default-primary) 48%, transparent);
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 500;
    letter-spacing: .11em;
    text-transform: uppercase;
  }
  .end-foot .sep { color: color-mix(in srgb, var(--surface-default-primary) 28%, transparent); }
`;

const END_JS = String.raw`
  const endTop = $('endTop');
  const iconEl = $('endIcon');
  const title = $('endTitle');
  const line = $('endLine');
  const repo = $('repoChip');
  const note = $('endNote');
  const foot = $('endFoot');
  const orbA = $('endOrbA');
  const orbB = $('endOrbB');
  const ringA = $('endRingA');
  const ringB = $('endRingB');

  window.__renderAt = (t) => {
    const drift = easeInOut(between(t, 0, 3));
    reveal(endTop, t, .02, .5, -8);
    const i = easeOut(between(t, .08, .64));
    style(iconEl, i, (1 - i) * 18, lerp(.86, 1, i));
    iconEl.style.filter = 'blur(' + (1 - i) * 7 + 'px)';
    reveal(title, t, .16, .6, 30);
    reveal(line, t, .32, .58, 20);
    reveal(repo, t, .46, .55, 18);
    reveal(note, t, .6, .52, 12);
    reveal(foot, t, .72, .42, 8);

    orbA.style.transform = 'translate3d(' + lerp(-16, 22, drift) + 'px,' + lerp(-10, 18, drift) + 'px,0)';
    orbB.style.transform = 'translate3d(' + lerp(16, -20, drift) + 'px,' + lerp(8, -16, drift) + 'px,0)';
    ringA.style.transform = 'scale(' + lerp(.92, 1.04, drift) + ')';
    ringB.style.transform = 'scale(' + lerp(1.04, .97, drift) + ')';
  };
`;

const ARCH_HTML = String.raw`
  <div class="stage arch-stage">
    <div class="bg"></div>
    <div class="grid"></div>
    <div class="vignette"></div>

    <header class="arch-header" id="archHeader">
      <div class="arch-eyebrow"><span class="dot"></span> How it works <span style="color:var(--content-default-tertiary)">/</span> Native desktop</div>
      <h1 class="arch-title">Native desktop architecture</h1>
      <p class="arch-sub">Every mailbox, calendar, agent and settings operation is forwarded to the Rust core.</p>
    </header>
    <div class="arch-preview" id="archPreview">
      <div class="exchange">Exchange · preview</div>
      <div class="pill">Preview</div>
    </div>

    <svg class="wires" id="wires" viewBox="0 0 1920 1080" fill="none">
      <path class="wire wire-blue" id="p-ui-core" d="M 520 425 L 594 425"/>
      <path class="wire wire-purple" id="p-core-gate" d="M 1044 380 L 1118 380"/>
      <path class="wire wire-purple" id="p-gate-exch" d="M 1308 380 L 1382 380"/>
      <path class="wire wire-blue" id="p-read" d="M 1044 500 L 1382 500"/>
      <path class="wire wire-amber" id="p-keychain" d="M 819 590 L 819 650"/>
      <path class="wire wire-teal" id="p-model" d="M 1000 590 C 1000 622 1028 620 1080 620 L 1520 620 C 1585 620 1607 626 1607 650"/>

      <circle class="wire-port" cx="520" cy="425" r="4"/>
      <circle class="wire-port" cx="594" cy="425" r="4"/>
      <circle class="wire-port" cx="1044" cy="380" r="4"/>
      <circle class="wire-port" cx="1118" cy="380" r="4"/>
      <circle class="wire-port" cx="1308" cy="380" r="4"/>
      <circle class="wire-port" cx="1382" cy="380" r="4"/>
      <circle class="wire-port" cx="1044" cy="500" r="4"/>
      <circle class="wire-port" cx="1382" cy="500" r="4"/>
      <circle class="wire-port" cx="819" cy="590" r="4"/>
      <circle class="wire-port" cx="819" cy="650" r="4"/>
      <circle class="wire-port" cx="1000" cy="590" r="4"/>
      <circle class="wire-port" cx="1607" cy="650" r="4"/>

      <text class="wire-label" x="557" y="412" text-anchor="middle">commands</text>
      <text class="wire-label" x="1200" y="360" text-anchor="middle" style="fill:var(--content-ai-primary)">write · approval</text>
      <text class="wire-label" x="1200" y="530" text-anchor="middle">read · EWS</text>
      <text class="wire-label" x="834" y="626">secret</text>
      <text class="wire-label" x="1310" y="641" style="fill:var(--content-positive-primary)">loopback · optional</text>

      <g class="packet packet-blue" id="packet-ui-core"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
      <g class="packet packet-amber" id="packet-keychain"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
      <g class="packet packet-blue" id="packet-read"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
      <g class="packet packet-teal" id="packet-model"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
      <g class="packet packet-purple" id="packet-write"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
      <g class="packet packet-purple" id="packet-approved"><circle class="halo" r="17"/><circle class="core" r="6.5"/></g>
    </svg>

    <article class="card arch-card" id="cardUi" style="left:90px;top:260px;width:430px;height:330px;">
      <div class="card-top"><span class="num">01</span><span class="tag">Webview</span></div>
      <h2>Desktop UI <span>(webview)</span></h2>
      <p>Mail, calendar and the assistant panel.</p>
      <div class="mini-window">
        <div class="rail"><i></i><i></i><i></i><i style="width:52%"></i></div>
        <div class="pane"><i></i><i></i><i></i><i style="width:42%"></i></div>
      </div>
    </article>

    <article class="card arch-card" id="cardCore" style="left:594px;top:260px;width:450px;height:330px;">
      <div class="card-top"><span class="num">02</span><span class="tag">Rust runtime</span></div>
      <h2>Rust core</h2>
      <p>No mailbox logic lives in the webview shell.</p>
      <div class="chips"><span>Mailbox</span><span>Calendar</span><span>Agent</span><span>Settings</span></div>
    </article>

    <div class="approval-gate" id="gate">
      <div class="shield">${icon('shield')}</div>
      <h3>Native approval window</h3>
      <div class="gate-tag">Write gate</div>
    </div>

    <article class="card arch-card" id="cardExchange" style="left:1382px;top:260px;width:450px;height:330px;">
      <div class="card-top"><span class="num">03</span><span class="tag">Exchange · preview</span></div>
      <h2>Exchange <span>(EWS)</span></h2>
      <p>Mailbox reads and writes over EWS.</p>
      <div class="chips"><span>Mailbox</span><span>Calendar</span></div>
    </article>

    <article class="card legend-card" id="cardLegend">
      <h2>Legend</h2>
      <div class="legend-row"><span class="legend-line blue"></span>Commands and EWS reads</div>
      <div class="legend-row"><span class="legend-line purple"></span>Assistant writes, after approval</div>
      <div class="legend-row"><span class="legend-line teal"></span>Optional loopback model</div>
    </article>

    <article class="card keychain-card" id="cardKeychain">
      <div class="bottom-card-head">
        <div class="icon-tile" style="color:var(--content-warning-primary);background:var(--surface-warning-secondary);">${icon('key')}</div>
        <span class="num" style="color:var(--content-default-tertiary);font-family:var(--font-mono);font-size:10px;letter-spacing:.16em;">SECRETS</span>
      </div>
      <h2>OS keychain</h2>
      <p>The Rust core reads the Exchange password from the operating system keychain. It never enters the webview.</p>
      <div class="keychain-note">${icon('shield')} Native credential storage</div>
    </article>

    <article class="card model-card" id="cardModel">
      <div class="bottom-card-head">
        <div class="icon-tile" style="color:var(--content-positive-primary);background:var(--surface-positive-secondary);">${icon('model')}</div>
        <span class="num" style="color:var(--content-default-tertiary);font-family:var(--font-mono);font-size:10px;letter-spacing:.16em;">04</span>
      </div>
      <h2>Local model <span>(loopback, optional)</span></h2>
      <p>OpenAI-compatible and local. No cloud provider is configured.</p>
    </article>

    <div class="stepbar" id="stepbar">
      <div class="step-count"><strong id="stepNum">1</strong><span>/ 6</span></div>
      <div class="step-text" id="stepText">UI commands go to the Rust core.</div>
      <div class="step-dots" id="stepDots"><i class="on"></i><i></i><i></i><i></i><i></i><i></i></div>
    </div>

    <div class="arch-footer" id="archFooter">
      <div>Native desktop target <span class="dim">·</span> Captured demos use the browser mock (UI only)</div>
      <div class="dim">Synthetic mailbox <span>·</span> Scripted assistant</div>
    </div>
  </div>
`;

const ARCH_JS = String.raw`
  const cards = ['cardUi','cardCore','cardExchange','cardLegend','cardKeychain','cardModel'].map($);
  const gate = $('gate');
  const wires = $('wires');
  const archHeader = $('archHeader');
  const archPreview = $('archPreview');
  const stepText = $('stepText');
  const stepNum = $('stepNum');
  const stepDots = Array.from($('stepDots').children);
  const archFooter = $('archFooter');

  const paths = {
    uiCore: $('p-ui-core'),
    coreGate: $('p-core-gate'),
    gateExch: $('p-gate-exch'),
    read: $('p-read'),
    keychain: $('p-keychain'),
    model: $('p-model'),
  };
  const packets = {
    uiCore: $('packet-ui-core'),
    keychain: $('packet-keychain'),
    read: $('packet-read'),
    model: $('packet-model'),
    write: $('packet-write'),
    approved: $('packet-approved'),
  };

  const steps = [
    { at: 1.02, text: 'UI commands go to the Rust core.' },
    { at: 2.08, text: 'The core reads the Exchange password from the OS keychain.' },
    { at: 3.24, text: 'Mailbox reads use EWS. Exchange support is a preview.' },
    { at: 4.62, text: 'The assistant may use an optional local model over loopback.' },
    { at: 5.86, text: 'Assistant writes stop at the native approval window.' },
    { at: 8.55, text: 'Only an approved write reaches Exchange.' }
  ];

  const movePacket = (el, pathId, p) => {
    if (!el) return;
    if (p == null || p < 0 || p > 1) {
      el.style.opacity = '0';
      return;
    }
    const pathEl = paths[pathId];
    const length = pathEl.getTotalLength();
    const point = pathEl.getPointAtLength(length * clamp01(p));
    el.setAttribute('transform', 'translate(' + point.x + ' ' + point.y + ')');
    el.style.opacity = '1';
  };

  const activeCard = (el, on) => {
    if (!el) return;
    el.classList.toggle('is-active', !!on);
  };
  const positiveCard = (el, on) => {
    if (!el) return;
    el.classList.toggle('is-positive', !!on);
  };

  window.__renderAt = (t) => {
    reveal(archHeader, t, .02, .5, 16);
    reveal(archPreview, t, .16, .45, -8);
    reveal(gate, t, .5, .45, 12);
    reveal(archFooter, t, .72, .5, 8);
    cards.forEach((el, index) => {
      const p = easeOut(between(t, .22 + index * .055, .72 + index * .055));
      style(el, p, (1 - p) * 18, 1);
    });
    wires.style.opacity = String(easeOut(between(t, .72, 1.08)));
    reveal($('stepbar'), t, .82, .42, 8);

    // 1. UI -> core
    const uiP = between(t, 1.0, 1.56);
    movePacket(packets.uiCore, 'uiCore', uiP > 0 && uiP < 1 ? easeInOut(uiP) : null);
    activeCard($('cardUi'), uiP > .05 && uiP < .95);
    activeCard($('cardCore'), uiP > .28 && uiP < .98);

    // 2. Core -> OS keychain
    const keyP = between(t, 2.02, 2.74);
    let keyMove = null;
    if (keyP > 0 && keyP < 1) keyMove = keyP < .5 ? easeInOut(keyP * 2) : 1 - easeInOut((keyP - .5) * 2);
    movePacket(packets.keychain, 'keychain', keyMove);
    activeCard($('cardKeychain'), keyP > .35 && keyP < 1);

    // 3. Core -> Exchange read
    const readP = between(t, 3.18, 4.12);
    movePacket(packets.read, 'read', readP > 0 && readP < 1 ? easeInOut(readP) : null);
    activeCard($('cardCore'), readP > .1 && readP < .7);
    activeCard($('cardExchange'), readP > .55 && readP < 1.02);

    // 4. Core -> local model loopback
    const modelP = between(t, 4.56, 5.42);
    movePacket(packets.model, 'model', modelP > 0 && modelP < 1 ? easeInOut(modelP) : null);
    activeCard($('cardModel'), modelP > .12 && modelP < 1);

    // 5. Assistant write stops at the gate
    const writeP = between(t, 5.78, 7.08);
    movePacket(packets.write, 'coreGate', writeP > 0 && writeP < 1 ? easeInOut(writeP) : null);
    activeCard($('cardCore'), writeP > .02 && writeP < .8);
    gate.classList.toggle('is-locked', t >= 6.82 && t < 7.8);
    gate.classList.toggle('is-approved', t >= 7.8);

    // 6. Approved write crosses to Exchange
    const passP = between(t, 8.08, 9.28);
    movePacket(packets.approved, 'gateExch', passP > 0 && passP < 1 ? easeInOut(passP) : null);
    positiveCard($('cardExchange'), t >= 8.6);
    activeCard($('cardExchange'), passP > 0 && passP < .35);

    let stepIndex = 0;
    for (let i = 0; i < steps.length; i += 1) if (t >= steps[i].at) stepIndex = i;
    stepText.textContent = steps[stepIndex].text;
    stepNum.textContent = String(stepIndex + 1);
    stepDots.forEach((dot, i) => dot.classList.toggle('on', i <= stepIndex));
  };
`;

const BASE_HTML = String.raw`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="light">
<style>
__TOKENS__
__FONTS__
__BASE_CSS__
</style>
</head>
<body>
__BODY__
<script>
__SCRIPT__
</script>
</body>
</html>
`;

async function loadAssets() {
  const [tokens, inter, mono, vazArabic, vazLatinExt, vazLatin, iconPng] = await Promise.all([
    fs.readFile(TOKENS_PATH, 'utf8'),
    fs.readFile(path.join(FONT_DIR, 'Inter-Variable.woff2')),
    fs.readFile(path.join(FONT_DIR, 'JetBrainsMono-Variable.woff2')),
    fs.readFile(path.join(FONT_DIR, 'vazirmatn-arabic-wght-normal.woff2')),
    fs.readFile(path.join(FONT_DIR, 'vazirmatn-latin-ext-wght-normal.woff2')),
    fs.readFile(path.join(FONT_DIR, 'vazirmatn-latin-wght-normal.woff2')),
    fs.readFile(ICON_PATH),
  ]);

  const b64 = (buffer) => buffer.toString('base64');
  const fonts = String.raw`
    @font-face {
      font-family: "Inter";
      src: url("data:font/woff2;base64,${b64(inter)}") format("woff2");
      font-weight: 100 900;
      font-style: normal;
      font-display: block;
    }
    @font-face {
      font-family: "JetBrains Mono";
      src: url("data:font/woff2;base64,${b64(mono)}") format("woff2");
      font-weight: 100 800;
      font-style: normal;
      font-display: block;
    }
    @font-face {
      font-family: "Vazirmatn Variable";
      src: url("data:font/woff2;base64,${b64(vazArabic)}") format("woff2");
      font-weight: 100 900;
      font-style: normal;
      font-display: block;
      unicode-range: U+0600-06FF, U+0750-077F, U+0870-088E, U+0890-0891,
        U+0898-08E1, U+08E3-08FF, U+200C-200E, U+2010-2011, U+204F, U+2E41,
        U+FB50-FDFF, U+FE70-FEFF, U+1EE00-1EEFF;
    }
    @font-face {
      font-family: "Vazirmatn Variable";
      src: url("data:font/woff2;base64,${b64(vazLatinExt)}") format("woff2");
      font-weight: 100 900;
      font-style: normal;
      font-display: block;
      unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7,
        U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F,
        U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C0, U+2113, U+2C60-2C7F,
        U+A720-A7FF;
    }
    @font-face {
      font-family: "Vazirmatn Variable";
      src: url("data:font/woff2;base64,${b64(vazLatin)}") format("woff2");
      font-weight: 100 900;
      font-style: normal;
      font-display: block;
      unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6,
        U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122,
        U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD;
    }
  `;

  return {
    tokens,
    fonts,
    iconDataUri: `data:image/png;base64,${b64(iconPng)}`,
  };
}

function buildDocument({ body, css, script, assets }) {
  const html = BASE_HTML
    .replace('__TOKENS__', () => assets.tokens)
    .replace('__FONTS__', () => assets.fonts)
    .replace('__BASE_CSS__', () => `${BASE_CSS}\n${css}`)
    .replace('__BODY__', () => body)
    .replace('__SCRIPT__', () => `${COMMON_JS}\n${script}\nwindow.__ready = true;\n`);

  return html
    .replaceAll('id="appIcon"', () => `id="appIcon" src="${assets.iconDataUri}"`)
    .replaceAll('id="endIconImg"', () => `id="endIconImg" src="${assets.iconDataUri}"`);
}

const TITLE_VARIANTS = [
  {
    id: 'title-ask',
    num: '01',
    title: 'Ask your mail',
    sub: 'Ask for an unread summary in the browser mock.',
    iconName: 'spark',
    accent: 'var(--surface-brand-primary)',
    accentSoft: 'var(--surface-brand-secondary)',
  },
  {
    id: 'title-compose',
    num: '02',
    title: 'Compose and review',
    sub: 'Write a message and review a sample draft.',
    iconName: 'pencil',
    accent: 'var(--content-ai-primary)',
    accentSoft: 'var(--surface-ai-secondary)',
  },
  {
    id: 'title-appearance',
    num: '03',
    title: 'Language and appearance',
    sub: 'Light and dark themes. English and Persian, including right-to-left layout.',
    iconName: 'globe',
    accent: 'var(--surface-positive-primary)',
    accentSoft: 'var(--surface-positive-secondary)',
  },
];

function sceneFor(id) {
  if (id === 'intro') return { body: INTRO_HTML, css: INTRO_CSS, script: INTRO_JS };
  if (id === 'architecture') return { body: ARCH_HTML, css: '', script: ARCH_JS };
  if (id === 'end') return { body: END_HTML, css: END_CSS, script: END_JS };
  const variant = TITLE_VARIANTS.find((entry) => entry.id === id);
  if (variant) return { body: titleHtml(variant), css: '', script: TITLE_JS };
  throw new Error(`Unknown graphics scene: ${id}`);
}

async function runFfmpeg(args) {
  const child = spawn(process.env.FFMPEG_PATH || 'ffmpeg', args, {
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  let stderr = '';
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (chunk) => {
    stderr += chunk;
  });
  const [code] = await once(child, 'close');
  if (code !== 0) {
    throw new Error(`ffmpeg failed (${code}): ${stderr.trim().slice(-4000)}`);
  }
}

async function encodeScene({ framesDir, frameCount, outPath }) {
  const args = [
    '-hide_banner',
    '-loglevel', 'error',
    '-y',
    '-framerate', String(FPS),
    '-start_number', '0',
    '-i', path.join(framesDir, `frame-%04d.${FRAME_EXT}`),
    '-frames:v', String(frameCount),
    '-c:v', 'libx264',
    '-preset', 'veryfast',
    '-crf', '17',
    '-pix_fmt', 'yuv420p',
    '-profile:v', 'high',
    '-level', '4.1',
    '-r', String(FPS),
    '-g', String(FPS * 2),
    '-color_primaries', 'bt709',
    '-color_trc', 'bt709',
    '-colorspace', 'bt709',
    '-movflags', '+faststart',
    '-an',
    outPath,
  ];
  await runFfmpeg(args);
}

async function createContext(browser) {
  if (browser && typeof browser.newContext === 'function') {
    const context = await browser.newContext({
      viewport: { width: WIDTH, height: HEIGHT },
      deviceScaleFactor: 1,
      locale: 'en-US',
      timezoneId: 'UTC',
      colorScheme: 'light',
      reducedMotion: 'no-preference',
    });
    return { context, owned: true };
  }
  if (browser && typeof browser.newPage === 'function') {
    return { context: browser, owned: false };
  }
  throw new TypeError('renderGraphics({ browser }): browser must be a Playwright Browser or BrowserContext');
}

async function renderScene({ context, spec, assets, framesDir }) {
  const scene = sceneFor(spec.id);
  const page = await context.newPage();
  const pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  try {
    await page.setViewportSize({ width: WIDTH, height: HEIGHT });
    await page.setContent(buildDocument({ ...scene, assets }), { waitUntil: 'load', timeout: 30000 });
    if (pageErrors.length) throw new Error(`graphics scene ${spec.id} failed: ${pageErrors.join(' | ')}`);
    await page.evaluate(async () => {
      await document.fonts.ready;
      if (typeof window.__renderAt !== 'function') throw new Error('graphics scene did not expose __renderAt');
      window.__renderAt(0);
    });
    if (pageErrors.length) throw new Error(`graphics scene ${spec.id} failed: ${pageErrors.join(' | ')}`);
    const ready = await page.evaluate(() => window.__ready === true);
    if (!ready) throw new Error(`graphics scene ${spec.id} did not report ready`);

    for (let frame = 0; frame < spec.frames; frame += 1) {
      const t = frame / FPS;
      await page.evaluate((time) => window.__renderAt(time), t);
      await page.screenshot({
        path: path.join(framesDir, `frame-${String(frame).padStart(4, '0')}.${FRAME_EXT}`),
        type: 'jpeg',
        quality: FRAME_QUALITY,
        animations: 'disabled',
      });
    }

    if (spec.stillFrame != null) {
      await page.evaluate((time) => window.__renderAt(time), spec.stillFrame / FPS);
      await page.screenshot({
        path: path.join(framesDir, 'architecture-still.png'),
        type: 'png',
        animations: 'disabled',
      });
    }
  } finally {
    await page.close().catch(() => {});
  }
}

async function runPool(items, worker) {
  const queue = items.slice();
  const runners = Array.from({ length: Math.min(RENDER_CONCURRENCY, queue.length) }, async () => {
    while (queue.length) {
      const item = queue.shift();
      if (item) await worker(item);
    }
  });
  await Promise.all(runners);
}

/**
 * Render the branded motion graphics into outDir.
 *
 * @param {object} options
 * @param {import('playwright').Browser | import('playwright').BrowserContext} options.browser
 *   Caller-owned Playwright browser (or context). Not closed by this module.
 * @param {string} [options.origin] App preview origin, accepted for pipeline
 *   compatibility. Graphics read bundled repository assets so output stays
 *   deterministic and no server is contacted.
 * @param {string} options.outDir Directory that receives the MP4s and still.
 * @returns {Promise<{outDir: string, width: number, height: number, fps: number,
 *   files: Array<{name: string, path: string, bytes: number, frames?: number,
 *   durationMs?: number}>}>}
 */
export async function renderGraphics({ browser, origin, outDir } = {}) {
  if (!browser) throw new TypeError('renderGraphics: browser is required');
  if (!outDir) throw new TypeError('renderGraphics: outDir is required');

  const resolvedOutDir = path.resolve(outDir);
  await fs.mkdir(resolvedOutDir, { recursive: true });
  const assets = await loadAssets();
  const { context, owned } = await createContext(browser);
  const workRoot = await fs.mkdtemp(path.join(os.tmpdir(), 'mailagent-graphics-'));
  const byId = new Map();

  try {
    await runPool(SCENES, async (spec) => {
      const framesDir = path.join(workRoot, spec.id);
      await fs.mkdir(framesDir, { recursive: true });
      await renderScene({ context, spec, assets, framesDir });
      const outPath = path.join(resolvedOutDir, spec.file);
      await encodeScene({ framesDir, frameCount: spec.frames, outPath });
      const stat = await fs.stat(outPath);
      byId.set(spec.id, {
        name: spec.file,
        path: outPath,
        bytes: stat.size,
        frames: spec.frames,
        durationMs: Math.round((spec.frames / FPS) * 1000),
      });

      if (spec.stillFrame != null) {
        const stillPath = path.join(resolvedOutDir, 'architecture.png');
        await fs.copyFile(path.join(framesDir, 'architecture-still.png'), stillPath);
        const stillStat = await fs.stat(stillPath);
        byId.set('architecture-still', {
          name: 'architecture.png',
          path: stillPath,
          bytes: stillStat.size,
        });
      }
    });
  } finally {
    if (owned) await context.close().catch(() => {});
    await fs.rm(workRoot, { recursive: true, force: true }).catch(() => {});
  }

  const files = [];
  for (const spec of SCENES) {
    const entry = byId.get(spec.id);
    if (entry) files.push(entry);
    if (spec.stillFrame != null) {
      const still = byId.get('architecture-still');
      if (still) files.push(still);
    }
  }

  return {
    outDir: resolvedOutDir,
    width: WIDTH,
    height: HEIGHT,
    fps: FPS,
    origin: origin || null,
    files,
  };
}
