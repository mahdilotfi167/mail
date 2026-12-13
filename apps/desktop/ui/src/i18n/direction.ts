import { useRef } from 'react';

export type Direction = 'ltr' | 'rtl';

/**
 * Direction only needs a representative prefix. Bounding it keeps regexes and
 * per-character checks away from arbitrarily large mail bodies or model text.
 */
const MAX_DIRECTION_CHARS = 8_192;

const RTL_SCRIPT =
  /[\u0590-\u05FF\u0600-\u06FF\u0750-\u077F\u0870-\u089F\u08A0-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]|[\u{1EE00}-\u{1EEFF}]/u;
const LETTER = /\p{L}/u;
const CODE_FENCE = /(```|~~~)[\s\S]*?\1/g;
const INLINE_CODE = /`[^`]*`/g;
const URL = /\b(?:https?:\/\/|www\.)\S+/giu;
// Quantifiers are bounded so a long dotted word cannot backtrack quadratically.
const EMAIL = /\b[^\s@]{1,64}@[^\s@]{1,255}\b/g;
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
    .slice(0, MAX_DIRECTION_CHARS)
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

/** Majority wins; a tie falls to the first strong letter; no letters means LTR. */
export function detectDirection(input: string): Direction {
  return directionEvidence(input).direction;
}

export function isolate(value: string): string {
  return `\u2068${value}\u2069`;
}

export function withDirection<T extends { dir?: Direction }>(input: string): T {
  return { dir: detectDirection(input) } as T;
}

/**
 * While a block is streaming, its direction follows the first strong letter
 * until enough letters have arrived, then it locks so it cannot flip back and
 * forth as the text grows.
 */
export function useLockedDirection(
  input: string,
  streaming = false,
  lockThreshold = 12,
): Direction {
  const locked = useRef<Direction | null>(null);
  const evidence = directionEvidence(input);

  if (!streaming) return evidence.direction;
  if (!locked.current && evidence.letterCount >= lockThreshold) {
    locked.current = evidence.direction;
  }
  return locked.current ?? evidence.firstStrong ?? 'ltr';
}

/** The direction of the app itself, as set on the document by the language. */
export function interfaceDirection(): Direction {
  return typeof document !== 'undefined' && document.documentElement.dir === 'rtl' ? 'rtl' : 'ltr';
}

/**
 * The direction of text being typed.
 *
 * An empty field follows the interface, so its placeholder and caret sit on the
 * correct side. The first strong letter decides next, so the field flips the
 * moment the user starts in Persian or English. After enough letters it locks
 * to the majority and stays put, so a Latin word inside a Persian sentence
 * cannot flip the line or make the caret jump. Clearing the field starts over.
 */
export function useInputDirection(value: string, lockThreshold = 12): Direction {
  const locked = useRef<Direction | null>(null);
  const evidence = directionEvidence(value);

  if (evidence.letterCount === 0) {
    locked.current = null;
    return interfaceDirection();
  }
  if (!locked.current && evidence.letterCount >= lockThreshold) {
    locked.current = evidence.direction;
  }
  return locked.current ?? evidence.firstStrong ?? interfaceDirection();
}
