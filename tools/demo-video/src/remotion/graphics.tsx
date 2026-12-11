import React from 'react';
import {AbsoluteFill, Easing, Img, interpolate, staticFile, useCurrentFrame} from 'remotion';

const brand = 'var(--surface-brand-primary)';
const secondary = 'var(--content-default-secondary)';
const paper = 'var(--surface-default-primary)';
const border = '1px solid var(--border-default-secondary)';
export const background = 'radial-gradient(ellipse at 75% 20%, var(--surface-brand-secondary), var(--surface-default-secondary) 70%)';
const ease = Easing.bezier(.2, 0, 0, 1);
const progress = (frame: number, start: number, duration: number) => interpolate(frame, [start, start + duration], [0, 1], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp', easing: ease});

export const titles = ['Ask your mail', 'Compose and review', 'Language and appearance'];
export function Card({kind, index = 0}: {kind: 'intro' | 'end' | 'title'; index?: number}) {
  const frame = useCurrentFrame();
  const p = progress(frame, kind === 'title' ? 0 : 2, kind === 'title' ? 11 : 17);
  return <AbsoluteFill style={{background, justifyContent: 'center', padding: '100px 150px', gap: 30, color: 'var(--content-default-primary)', fontFamily: 'var(--font-ui)'}}>
    <div style={{opacity: .68 + p * .32, transform: `translateY(${(1 - p) * 26}px)`}}>
      {kind !== 'title' && <Img src={staticFile('brand/icon.png')} style={{width: 160, height: 160, marginBottom: 34}} />}
      <div style={{fontWeight: 700, fontSize: 28, color: brand, letterSpacing: 4, textTransform: 'uppercase'}}>{kind === 'title' ? `Feature 0${index + 1}` : 'Preview'}</div>
      <div style={{fontSize: kind === 'title' ? 103 : 132, fontWeight: 720, letterSpacing: -6, margin: '19px 0'}}>{kind === 'title' ? titles[index] : kind === 'end' ? 'Mail Agent — preview' : 'Mail Agent'}</div>
      {kind === 'intro' && <div style={{fontSize: 48, color: secondary}}>A desktop assistant for Exchange mail.</div>}
      {kind === 'end' && <div style={{fontSize: 48, color: brand}}>github.com/mahdilotfi167/mail</div>}
      {kind !== 'title' && <div style={{fontSize: 30, marginTop: 32, color: secondary}}>{kind === 'intro' ? 'Synthetic mailbox · Scripted assistant' : 'Demo uses a synthetic mailbox and a scripted assistant.'}</div>}
    </div>
  </AbsoluteFill>;
}

const lane = ['Desktop UI (webview)', 'Rust core', 'Exchange (EWS)', 'Local model'];
const x = [260, 727, 1193, 1660];
const links = [
  {y: 403, from: 0, to: 1, start: 8, label: '1 · Mailbox command'},
  {y: 559, from: 1, to: 2, start: 65, label: '2 · Read over EWS'},
  {y: 637, from: 1, to: 3, start: 131, label: '3 · Optional model request, loopback only'},
  {y: 884, from: 1, to: 2, start: 252, label: '4 · Approved write over EWS'},
];

export function Architecture() {
  const frame = useCurrentFrame();
  return <AbsoluteFill style={{background, color: 'var(--content-default-primary)', fontFamily: 'var(--font-ui)'}}>
    <div style={{position: 'absolute', top: 62, left: 102, fontSize: 29, fontWeight: 720, color: brand, letterSpacing: 2}}>NATIVE DESKTOP ARCHITECTURE · EXCHANGE PREVIEW</div>
    <div style={{position: 'absolute', top: 113, left: 98, fontSize: 72, fontWeight: 720, letterSpacing: -3}}>From desktop to Exchange</div>
    <div style={{position: 'absolute', left: 93, right: 93, top: 225, bottom: 86, border, borderRadius: 'var(--radius-sheet)', background: paper}} />
    {lane.map((label, i) => <React.Fragment key={label}>
      <div style={{position: 'absolute', top: 270, left: x[i] - 160, textAlign: 'center', width: 320, fontSize: 32, fontWeight: 680}}>{label}</div>
      {i === 3 && <div style={{position: 'absolute', top: 311, left: x[i] - 160, textAlign: 'center', width: 320, color: secondary, fontSize: 22}}>Optional · OpenAI-compatible</div>}
      <div style={{position: 'absolute', left: x[i], top: 334, height: 570, borderLeft: '2px dashed var(--border-default-secondary)'}} />
    </React.Fragment>)}
    {links.map(({y, from, to, start, label}) => {
      const p = progress(frame, start, 21);
      const length = x[to] - x[from] - 19;
      return <React.Fragment key={label}>
        <div style={{position: 'absolute', left: x[from] + 8, top: y, width: length * p, height: 4, background: brand, opacity: p}} />
        <div style={{position: 'absolute', left: x[from] + length * p - 4, top: y - 6, color: brand, fontSize: 19, lineHeight: '16px', opacity: p}}>▶</div>
        <div style={{position: 'absolute', left: x[from] + 30, top: y - 43, color: secondary, fontSize: 26, fontWeight: 620, background: paper, opacity: p}}>{label}</div>
      </React.Fragment>;
    })}
    {[{y: 456, left: 423, enter: 40, text: 'OS keychain → Rust core · password stays native'},
      {y: 719, left: 567, enter: 191, text: 'Proposed write → Dedicated native approval window'},
      {y: 780, left: 567, enter: 228, text: 'User approves → Rust core'}].map(({y, left, enter, text}) =>
      <div key={y} style={{position: 'absolute', left, top: y, fontSize: 26, fontWeight: 640,
        border, background: 'var(--surface-brand-secondary)', borderRadius: 'var(--radius-card)', padding: '8px 18px', opacity: progress(frame, enter, 17)}}>{text}</div>)}
    <div style={{position: 'absolute', bottom: 32, left: 103, color: secondary, fontSize: 25}}>The native approval boundary is separate from the in-page review shown in the browser mock.</div>
  </AbsoluteFill>;
}
