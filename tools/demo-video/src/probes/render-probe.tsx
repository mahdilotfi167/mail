import React from 'react';
import {Video} from '@remotion/media';
import {fade} from '@remotion/transitions/fade';
import {linearTiming, TransitionSeries} from '@remotion/transitions';
import {AbsoluteFill, Composition, OffthreadVideo, registerRoot, Sequence, staticFile} from 'remotion';
import '../../../../apps/desktop/ui/src/styles/tokens.css';
import '../../../../apps/desktop/ui/src/styles/fonts.css';

const fill = {width: '100%', height: '100%', objectFit: 'contain'} as const;
type ProbeProps = {decoder: 'media' | 'offthread'};

function Clip({decoder, file, trim = 0, rate = 1}: ProbeProps & {file: string; trim?: number; rate?: number}) {
  const props = {src: staticFile(file), trimBefore: trim, playbackRate: rate, muted: true};
  return decoder === 'media' ? <Video {...props} objectFit="contain" /> : <OffthreadVideo {...props} style={fill} />;
}

async function validateStyles() {
  const fonts = await document.fonts.load('600 32px Inter');
  const persian = await document.fonts.load('400 24px "Vazirmatn Variable"', 'فارسی');
  const tokens = getComputedStyle(document.documentElement);
  const radius = tokens.getPropertyValue('--radius-sheet').trim();
  const surfaceToken = tokens.getPropertyValue('--surface-brand-primary').trim();
  if (!fonts.some((font) => font.status === 'loaded') || !persian.some((font) => font.status === 'loaded') || !radius || !surfaceToken) {
    throw new Error('Expected bundled fonts and computed production tokens');
  }
  console.log('probe-style', JSON.stringify({radius, surfaceToken, inter: fonts[0].status, persian: persian[0].status}));
  return {durationInFrames: 300};
}

function Probe({decoder}: ProbeProps) {
  return <TransitionSeries>
    <TransitionSeries.Sequence durationInFrames={135}>
      <AbsoluteFill style={{background: 'var(--surface-default-primary)'}}>
        <Sequence durationInFrames={75}><Clip decoder={decoder} file="numbered.mp4" /></Sequence>
        <Sequence from={75} durationInFrames={60}><Clip decoder={decoder} file="numbered.mp4" trim={75} rate={2} /></Sequence>
      </AbsoluteFill>
    </TransitionSeries.Sequence>
    <TransitionSeries.Transition presentation={fade()} timing={linearTiming({durationInFrames: 15})} />
    <TransitionSeries.Sequence durationInFrames={180}>
      <AbsoluteFill style={{background: 'var(--surface-default-primary)'}}>
        <Clip decoder={decoder} file="capture.mp4" />
      </AbsoluteFill>
      <div style={{position: 'absolute', bottom: 40, left: 40, background: 'var(--surface-brand-primary)', color: 'var(--content-brand-on-primary)',
        borderRadius: 'var(--radius-sheet)', font: '600 32px Inter', padding: '16px 24px'}}>Local capture probe</div>
    </TransitionSeries.Sequence>
  </TransitionSeries>;
}

registerRoot(() => <Composition id="Probe" component={Probe} defaultProps={{decoder: 'media'}}
  durationInFrames={300} width={1920} height={1080} fps={30} calculateMetadata={validateStyles} />);
