import { useRef } from 'react';

export type Direction = 'ltr' | 'rtl';

const RTL_SCRIPT =
  /[\u0590-\u05FF\u0600-\u06FF\u0750-\u077F\u0870-\u089F\u08A0-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]|[\u{1EE00}-\u{1EEFF}]/u;
const LETTER = /\p{L}/u;

const CODE_FENCE = /(```|~~~)[\s\S]*?\1/g;
const INLINE_CODE = /`[^`]*`/g;
const URL = /\b(?:https?:\/\/|www\.)\S+/giu;
const EMAIL = /\b[^\s@]+@[^\s@]+\.[^\s@]+\b/g;
const MARKDOWN_LINK = /\[([^\]]*)\]\([^)]*\)/g;

export interface DirectionEvidence {
  direction: Direction;
  rtlLetters: number;
  ltrLetters: number;
  letterCount: number;
  firstStrong: Direction | null;
}

/** Remove code, links and addresses so they cannot steer a paragraph. */
export function directionEvidence(input: string): DirectionEvidence {
  const text = input
    .replace(CODE_FENCE, ' ')
    .replace(INLINE_CODE, ' ')
    .replace(MARKDOWN_LINK, '$1')
    .replace(URL, ' ')
    .replace(EMAIL, ' ');

  let rtlLetters = 0;
  let ltrLetters = 0;
  let firstStrong: Direction | null = null;
  let letterCount = 0;

  for (const character of text) {
    if (!LETTER.test(character)) continue;
    const direction: Direction = RTL_SCRIPT.test(character) ? 'rtl' : 'ltr';
    if (!firstStrong) firstStrong = direction;
    if (direction === 'rtl') rtlLetters += 1;
    else ltrLetters += 1;
    letterCount += 1;
  }

  const direction =
    rtlLetters > ltrLetters
      ? 'rtl'
      : ltrLetters > rtlLetters
        ? 'ltr'
        : (firstStrong ?? 'ltr');

  return { direction, rtlLetters, ltrLetters, letterCount, firstStrong };
}

/**
 * Majority wins; a tie falls to the first strong letter; no letters means LTR.
 */
export function detectDirection(input: string): Direction {
  return directionEvidence(input).direction;
}

/**
 * While a block is streaming, its direction is first-strong until roughly
 * twelve letters have arrived, then it locks so it cannot flip back and forth.
 */
export function useLockedDirection(
  input: string,
  streaming = false,
  lockThreshold = 12,
): Direction {
  const locked = useRef<Direction | null>(null);
  const evidence = directionEvidence(input);

  if (!streaming) {
    return evidence.direction;
  }

  if (!locked.current && evidence.letterCount >= lockThreshold) {
    locked.current = evidence.direction;
  }

  return locked.current ?? (evidence.firstStrong ?? 'ltr');
}

export function isolate(value: string): string {
  return `\u2068${value}\u2069`;
}
