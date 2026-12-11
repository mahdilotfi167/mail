import { describe, expect, it } from 'vitest';
import {
  isSingleKeyShortcut,
  isSequenceShortcut,
  matchesChord,
  matchesShortcut,
  matchesShortcutId,
  normalizeShortcut,
  parseShortcut,
  type KeyChord,
} from '@/lib/keymap';
import { shortcutKeysForScheme, shortcuts, type ShortcutScheme } from '@/lib/shortcuts';

const schemes: ShortcutScheme[] = ['standard', 'outlook'];

function eventFrom(chord: KeyChord, overrides: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', {
    code: chord.code,
    key: chord.code,
    metaKey: false,
    ctrlKey: chord.mod,
    shiftKey: chord.shift,
    altKey: chord.alt,
    ...overrides,
  });
}

function nearMiss(chord: KeyChord): KeyChord {
  return chord.shift ? { ...chord, alt: !chord.alt } : { ...chord, shift: true };
}

describe('keymap normalization', () => {
  it('normalizes human tokens to physical codes', () => {
    expect(normalizeShortcut('Mod+K')).toBe('Mod+KeyK');
    expect(normalizeShortcut('Mod+N')).toBe('Mod+KeyN');
    expect(normalizeShortcut('Shift+3')).toBe('Shift+Digit3');
    expect(normalizeShortcut('Shift+Slash')).toBe('Shift+Slash');
  });

  it('round-trips every registry key in both schemes', () => {
    for (const scheme of schemes) {
      for (const shortcut of shortcuts) {
        for (const keys of shortcutKeysForScheme(shortcut, scheme)) {
          const chords = parseShortcut(keys);
          expect(chords.length, `${shortcut.id} (${keys})`).toBeGreaterThan(0);
          for (const chord of chords) {
            expect(matchesChord(eventFrom(chord), chord, false), `${shortcut.id} (${keys})`).toBe(true);
            if (chords.length === 1) {
              expect(matchesShortcut(eventFrom(chord), keys, false), `${shortcut.id} (${keys})`).toBe(true);
            } else {
              expect(
                matchesShortcutId(eventFrom(chord), chord, shortcut.id, { isMac: false, dir: 'ltr' }),
                `${shortcut.id} (${keys})`,
              ).toBe(true);
            }
          }
        }
      }
    }
  });

  it('rejects a near miss with an extra modifier for every entry', () => {
    for (const scheme of schemes) {
      for (const shortcut of shortcuts) {
        for (const keys of shortcutKeysForScheme(shortcut, scheme)) {
          const chord = parseShortcut(keys)[0];
          if (!chord) continue;
          expect(matchesChord(eventFrom(nearMiss(chord)), chord, false), `${shortcut.id} (${keys})`).toBe(false);
        }
      }
    }
  });

  it('uses Mod as Command on macOS and Control elsewhere, never both', () => {
    const chord = parseShortcut('Mod+K')[0]!;
    expect(matchesChord(eventFrom(chord, { metaKey: true, ctrlKey: false }), chord, true)).toBe(true);
    expect(matchesChord(eventFrom(chord, { metaKey: true, ctrlKey: false }), chord, false)).toBe(false);
    expect(matchesChord(eventFrom(chord, { metaKey: false, ctrlKey: true }), chord, false)).toBe(true);
    expect(matchesChord(eventFrom(chord, { metaKey: false, ctrlKey: true }), chord, true)).toBe(false);
  });

  it('matches physical keys on a Persian layout', () => {
    const event = new KeyboardEvent('keydown', { code: 'KeyJ', key: 'ر' });
    expect(matchesShortcut(event, 'KeyJ')).toBe(true);
    const archive = new KeyboardEvent('keydown', { code: 'KeyE', key: 'ث' });
    expect(matchesShortcut(archive, 'KeyE')).toBe(true);
  });

  it('swaps only the mirrored open/back arrows in RTL', () => {
    const left = new KeyboardEvent('keydown', { code: 'ArrowLeft', key: 'ArrowLeft' });
    const right = new KeyboardEvent('keydown', { code: 'ArrowRight', key: 'ArrowRight' });
    const openChord = parseShortcut('ArrowRight')[0]!;
    const backChord = parseShortcut('ArrowLeft')[0]!;
    expect(matchesShortcutId(left, openChord, 'open', { dir: 'rtl' })).toBe(true);
    expect(matchesShortcutId(right, openChord, 'open', { dir: 'rtl' })).toBe(false);
    expect(matchesShortcutId(right, backChord, 'back', { dir: 'rtl' })).toBe(true);
    expect(matchesShortcutId(left, backChord, 'back', { dir: 'rtl' })).toBe(false);
    expect(matchesShortcutId(right, openChord, 'open', { dir: 'ltr' })).toBe(true);
    expect(matchesShortcutId(left, backChord, 'back', { dir: 'ltr' })).toBe(true);
  });

  it('classifies single-key and sequence shortcuts', () => {
    expect(isSingleKeyShortcut('KeyE')).toBe(true);
    expect(isSingleKeyShortcut('Shift+KeyI')).toBe(true);
    expect(isSingleKeyShortcut('Slash')).toBe(true);
    expect(isSingleKeyShortcut('Mod+KeyK')).toBe(false);
    expect(isSingleKeyShortcut('Delete')).toBe(false);
    expect(isSequenceShortcut('KeyG KeyI')).toBe(true);
    expect(isSequenceShortcut('KeyE')).toBe(false);
  });

  it('never binds the same key twice in one scheme', () => {
    for (const scheme of schemes) {
      const seen = new Map<string, string[]>();
      for (const shortcut of shortcuts) {
        for (const keys of shortcutKeysForScheme(shortcut, scheme)) {
          const normalized = normalizeShortcut(keys);
          const contexts = seen.get(normalized) ?? [];
          const overlap = contexts.filter((id) => {
            const other = shortcuts.find((candidate) => candidate.id === id)!;
            return shortcut.context.some((context) => other.context.includes(context));
          });
          expect(overlap, `${scheme}: ${normalized} is bound by ${shortcut.id} and ${overlap.join(', ')}`).toHaveLength(0);
          seen.set(normalized, [...contexts, shortcut.id]);
        }
      }
    }
  });
});
