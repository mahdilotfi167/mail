import React from 'react';
import {Video} from '@remotion/media';
import {fade} from '@remotion/transitions/fade';
import {linearTiming, TransitionSeries} from '@remotion/transitions';
import {AbsoluteFill, Composition, Easing, Freeze, interpolate, registerRoot, Sequence, staticFile, useCurrentFrame} from 'remotion';
import {cameraAt, walkthroughFrames} from '../timeline.mjs';
import {Architecture, Card, background} from './graphics';
import '../../../../apps/desktop/ui/src/styles/tokens.css';
import '../../../../apps/desktop/ui/src/styles/fonts.css';

const motion = Easing.bezier(.2, 0, 0, 1);
const dim = {color: 'var(--content-default-primary)', fontFamily: 'var(--font-ui)'};
const pill = {color: 'var(--content-default-primary)', background: 'var(--surface-default-primary)', border: '1px solid var(--border-default-secondary)', borderRadius: 'var(--radius-card)', boxShadow: '0 4px 16px color-mix(in srgb, var(--content-default-primary) 16%, transparent)'};

function Cursor({kind}: {kind: string}) {
  const path = kind === 'text' ? 'M 0 0 H 13 M 6.5 0 V 23 M 0 23 H 13' : kind === 'pointer'
    ? 'M 0 0 C 0 -4 5 -4 5 0 V 8 L 8 6 L 15 9 V 17 L 11 25 H 1 L -6 15 Q -8 10 -3 11 L 0 13 Z'
    : 'M 0 0 V 26 L 6 19 L 12 30 L 17 27 L 11 16 H 21 Z';
  return <svg width="36" height="42" viewBox="-8 -7 36 42" style={{overflow: 'visible', display: 'block', marginLeft: -8, marginTop: -7}}>
    <path d={path} fill={kind === 'text' ? 'none' : 'var(--content-default-primary)'} stroke="var(--surface-default-primary)" strokeWidth={4} strokeLinejoin="round" />
    <path d={path} fill={kind === 'text' ? 'none' : 'var(--content-default-primary)'} stroke="var(--content-default-primary)" strokeWidth={kind === 'text' ? 2 : 1} strokeLinejoin="round" />
  </svg>;
}

function Stage({timeline, bleed}: {timeline: any; bleed: boolean}) {
  const frame = useCurrentFrame();
  const {cfg, keys, captions} = bleed ? timeline.bleed : timeline.framed;
  const camera = cameraAt(frame, keys, cfg);
  const index = timeline.moves.findIndex((point: any) => point.frame > frame);
  const a = index < 0 ? timeline.moves.at(-1) : timeline.moves[index - 1];
  const b = index < 0 ? a : timeline.moves[index];
  const mix = a && b && a.frame !== b.frame && b.frame - a.frame <= 3 ? (frame - a.frame) / (b.frame - a.frame) : 0;
  const pos = (p: any) => ({left: p.x * camera.scale + camera.x, top: p.y * camera.scale + camera.y});
  const click = timeline.clicks.findLast((event: any) => event.frame <= frame && frame < event.frame + 13);
  const badge = timeline.keys.findLast((event: any) => event.frame <= frame && frame < event.frame + 36);
  const disclosureAtBottom = timeline.id === 'compose-send' && frame < timeline.cueFrames.sent - 12;
  const inReview = timeline.id === 'approval' && frame >= timeline.cueFrames.sheet - 10 && frame < timeline.cueFrames.approved;
  const css = {position: 'absolute' as const, overflow: 'hidden', width: cfg.width, height: cfg.height,
    left: bleed ? 0 : (1920 - cfg.width) / 2, top: bleed ? 0 : (1080 - cfg.height) / 2, background: 'var(--surface-default-primary)',
    ...(bleed ? {} : {borderRadius: 'var(--radius-sheet)', outline: '1px solid var(--border-default-secondary)', boxShadow: '0 22px 72px color-mix(in srgb, var(--content-default-primary) 16%, transparent)'})};
  return <AbsoluteFill style={{...dim, background}}>
    <div style={css}>
      <div style={{position: 'absolute', width: cfg.viewport.width, height: cfg.viewport.height, transformOrigin: '0 0',
        transform: `translate(${camera.x}px, ${camera.y}px) scale(${camera.scale})`}}>
        {timeline.segments.map((seg: any) => <Sequence key={seg.outStart} from={seg.outStart} durationInFrames={seg.outEnd - seg.outStart}>
          <Video src={staticFile(`clips/${timeline.id}/raw.mp4`)} trimBefore={seg.srcStart} playbackRate={seg.rate} muted objectFit="fill" />
        </Sequence>)}
      </div>
      {click && <div style={{position: 'absolute', ...pos(click), width: 18 + (frame - click.frame) * 3, aspectRatio: 1,
        transform: 'translate(-50%, -50%)', border: '3px solid var(--surface-brand-primary)', borderRadius: '50%', opacity: 1 - (frame - click.frame) / 13}} />}
      {a && <div style={{position: 'absolute', ...pos({x: a.x + (b.x - a.x) * mix, y: a.y + (b.y - a.y) * mix}),
        transform: click && frame - click.frame < 4 ? 'scale(.84)' : undefined, transformOrigin: '0 0'}}><Cursor kind={a.cursor} /></div>}
      {captions.filter((c: any) => frame >= c.start && frame < c.end).map(({start, end, text, label}: any) => {
        const opacity = interpolate(Math.min(frame - start + 1, end - frame), [0, 6], [0, 1], {extrapolateRight: 'clamp', easing: motion});
        return <div key={start} style={{position: 'absolute', left: inReview ? 29 : label.x, top: inReview ? 114 : label.y, ...pill,
          opacity, fontSize: inReview ? 27 : 32, fontWeight: 650, padding: '12px 19px',
          ...(inReview ? {boxSizing: 'border-box', width: 215} : {whiteSpace: 'nowrap'})}}>{text}</div>;
      })}
      {badge && <div style={{position: 'absolute', display: 'flex', gap: 7, top: 25, right: 28}}>{badge.combo.split('+').map((key: string) =>
        <b key={key} style={{...pill, fontSize: 23, padding: '7px 12px'}}>{key}</b>)}</div>}
      {bleed && <div style={{position: 'absolute', left: 29, ...(disclosureAtBottom ? {bottom: 26} : {top: 26}), ...pill,
        fontSize: 20, fontWeight: 650, padding: '7px 12px', ...(inReview ? {boxSizing: 'border-box', width: 215} : {})}}>{timeline.disclosure}</div>}
    </div>
    {!bleed && <div style={{position: 'absolute', left: 192, bottom: 21, fontSize: 20, fontWeight: 680, color: 'var(--content-default-secondary)'}}>{timeline.disclosure}</div>}
  </AbsoluteFill>;
}

function Demo({timeline, bleed = false}: {timeline: any; bleed?: boolean}) {
  const frame = useCurrentFrame();
  if (!timeline.id) return <AbsoluteFill style={{...dim, background, justifyContent: 'center', alignItems: 'center', fontSize: 36}}>
    Run the local demo pipeline to supply a captured timeline.
  </AbsoluteFill>;
  const loop = bleed && timeline.id === 'hero-summarize';
  return <><Sequence durationInFrames={timeline.frames}><Stage timeline={timeline} bleed={bleed} /></Sequence>
    {loop && <Sequence from={timeline.frames - 6} durationInFrames={6}>
      <AbsoluteFill style={{opacity: (frame - timeline.frames + 7) / 6}}><Freeze frame={0}><Stage timeline={timeline} bleed /></Freeze></AbsoluteFill>
    </Sequence>}</>;
}

function Walkthrough({timelines}: {timelines: any[]}) {
  const [hero, compose, approval, appearance] = timelines;
  const shots = [[90, <Card kind="intro" />], [45, <Card kind="title" />], [hero.frames, <Demo timeline={hero} />],
    [45, <Card kind="title" index={1} />], [compose.frames, <Demo timeline={compose} />], [approval.frames, <Demo timeline={approval} />],
    [45, <Card kind="title" index={2} />], [appearance.frames, <Demo timeline={appearance} />], [360, <Architecture />], [90, <Card kind="end" />]] as const;
  return <TransitionSeries>{shots.flatMap(([count, component], i) => [
    ...(i ? [<TransitionSeries.Transition key={`fade-${i}`} presentation={fade()} timing={linearTiming({durationInFrames: 15})} />] : []),
    <TransitionSeries.Sequence key={i} durationInFrames={count}><AbsoluteFill style={dim}>{component}</AbsoluteFill></TransitionSeries.Sequence>,
  ])}</TransitionSeries>;
}

async function fonts() {
  const faces = await Promise.all(['600 24px Inter', '700 70px Inter'].map((spec) => document.fonts.load(spec)));
  if (faces.some((face) => !face.some(({status}) => status === 'loaded'))) throw new Error('Missing local Inter font');
}

const specs = {width: 1920, height: 1080, fps: 30};
const example = {frames: 270, sourceFrames: 270};
registerRoot(() => <>
  <Composition id="Demo-framed" component={Demo} {...specs} durationInFrames={270} defaultProps={{timeline: example, bleed: false}}
    calculateMetadata={async ({props}) => { await fonts(); return {durationInFrames: props.timeline.frames}; }} />
  <Composition id="Demo-bleed" component={Demo} {...specs} width={1280} height={800} durationInFrames={270} defaultProps={{timeline: example, bleed: true}}
    calculateMetadata={async ({props}) => { await fonts(); return {durationInFrames: props.timeline.frames}; }} />
  <Composition id="Intro" component={Card} {...specs} durationInFrames={90} defaultProps={{kind: 'intro'}} calculateMetadata={async () => { await fonts(); return {}; }} />
  <Composition id="FeatureTitle" component={Card} {...specs} durationInFrames={45} defaultProps={{kind: 'title', index: 0}} calculateMetadata={async () => { await fonts(); return {}; }} />
  <Composition id="EndCard" component={Card} {...specs} durationInFrames={90} defaultProps={{kind: 'end'}} calculateMetadata={async () => { await fonts(); return {}; }} />
  <Composition id="Architecture" component={Architecture} {...specs} durationInFrames={360} calculateMetadata={async () => { await fonts(); return {}; }} />
  <Composition id="Walkthrough" component={Walkthrough} {...specs} durationInFrames={1710} defaultProps={{timelines: [example, example, example, example]}}
    calculateMetadata={async ({props}) => { await fonts(); const [h, c, a, r] = props.timelines;
      return {durationInFrames: walkthroughFrames([90, 45, h.frames, 45, c.frames, a.frames, 45, r.frames, 360, 90])}; }} />
</>);
