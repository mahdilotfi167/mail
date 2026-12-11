export interface KeyChord {
  code: string;
  mod: boolean;
  shift: boolean;
  alt: boolean;
  ctrl: boolean;
  meta: boolean;
}

export interface MatchOptions {
  isMac?: boolean;
  dir?: 'ltr' | 'rtl';
}

const MODIFIER_ALIASES: Record<string, 'Mod' | 'Shift' | 'Alt' | 'Ctrl' | 'Meta'> = {
  mod: 'Mod',
  cmd: 'Mod',
  command: 'Mod',
  ctrl: 'Ctrl',
  control: 'Ctrl',
  meta: 'Meta',
  alt: 'Alt',
  option: 'Alt',
  shift: 'Shift',
};

const MODIFIER_ORDER = ['Mod', 'Ctrl', 'Meta', 'Alt', 'Shift'] as const;

const CODE_ALIASES: Record<string, string> = {
  DEL: 'Delete',
  DELETE: 'Delete',
  BACKSPACE: 'Backspace',
  ESC: 'Escape',
  ESCAPE: 'Escape',
  RETURN: 'Enter',
  ENTER: 'Enter',
  SPACE: 'Space',
  SPACEBAR: 'Space',
  COMMA: 'Comma',
  SLASH: 'Slash',
  PERIOD: 'Period',
  DOT: 'Period',
  SEMICOLON: 'Semicolon',
  QUOTE: 'Quote',
  BRACKETLEFT: 'BracketLeft',
  BRACKETRIGHT: 'BracketRight',
  BACKSLASH: 'Backslash',
  MINUS: 'Minus',
  EQUAL: 'Equal',
  PLUS: 'Equal',
  INSERT: 'Insert',
  HOME: 'Home',
  END: 'End',
  PAGEUP: 'PageUp',
  PAGEDOWN: 'PageDown',
  ARROWUP: 'ArrowUp',
  ARROWDOWN: 'ArrowDown',
  ARROWLEFT: 'ArrowLeft',
  ARROWRIGHT: 'ArrowRight',
  TAB: 'Tab',
  F1: 'F1',
  F2: 'F2',
  F3: 'F3',
  F4: 'F4',
  F5: 'F5',
  F6: 'F6',
  F7: 'F7',
  F8: 'F8',
  F9: 'F9',
  F10: 'F10',
  F11: 'F11',
  F12: 'F12',
};

const TEXT_INPUT_ROLES = new Set(['textbox', 'searchbox', 'combobox', 'spinbutton']);

/**
 * Registry tokens are written for humans (`K`, `K`), while `KeyboardEvent.code`
 * is physical (`KeyK`). Normalize once here so every matcher sees the same shape.
 */
export function normalizeCode(token: string): string {
  const trimmed = token.trim();
  if (!trimmed) return '';
  if (/^[a-zA-Z]$/.test(trimmed)) return `Key${trimmed.toUpperCase()}`;
  if (/^[0-9]$/.test(trimmed)) return `Digit${trimmed}`;
  if (/^key[a-z]$/i.test(trimmed)) return `Key${trimmed.slice(-1).toUpperCase()}`;
  if (/^digit[0-9]$/i.test(trimmed)) return `Digit${trimmed.slice(-1)}`;
  return CODE_ALIASES[trimmed.toUpperCase()] ?? trimmed;
}

export function normalizeChord(chord: string): string {
  const tokens = chord.split('+').map((token) => token.trim()).filter(Boolean);
  const modifiers = new Set<string>();
  let code = '';
  for (const token of tokens) {
    const modifier = MODIFIER_ALIASES[token.toLowerCase()];
    if (modifier) modifiers.add(modifier);
    else code = normalizeCode(token);
  }
  return [...MODIFIER_ORDER.filter((modifier) => modifiers.has(modifier)), code].filter(Boolean).join('+');
}

export function normalizeShortcut(keys: string): string {
  return keys.split(/\s+/).map(normalizeChord).filter(Boolean).join(' ');
}

export function parseChord(chord: string): KeyChord {
  const normalized = normalizeChord(chord);
  const parts = normalized.split('+');
  const code = parts.at(-1) ?? '';
  return {
    code,
    mod: parts.includes('Mod'),
    shift: parts.includes('Shift'),
    alt: parts.includes('Alt'),
    ctrl: parts.includes('Ctrl'),
    meta: parts.includes('Meta'),
  };
}

export function parseShortcut(keys: string): KeyChord[] {
  return normalizeShortcut(keys)
    .split(' ')
    .filter(Boolean)
    .map(parseChord)
    .filter((chord) => chord.code.length > 0);
}

export function isMacPlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  return /Mac|iPhone|iPad|iPod/.test(navigator.platform);
}

/** `Mod` is Command on macOS and Control elsewhere, never the other one. */
export function matchesChord(event: KeyboardEvent, chord: KeyChord, isMac = isMacPlatform()): boolean {
  if (chord.mod) {
    if (isMac) {
      if (!event.metaKey || event.ctrlKey) return false;
    } else if (!event.ctrlKey || event.metaKey) {
      return false;
    }
  } else {
    if (event.metaKey !== chord.meta) return false;
    if (event.ctrlKey !== chord.ctrl) return false;
  }
  if (chord.shift !== event.shiftKey) return false;
  if (chord.alt !== event.altKey) return false;
  return event.code === chord.code;
}

export function matchesShortcut(event: KeyboardEvent, keys: string, isMac = isMacPlatform()): boolean {
  const chords = parseShortcut(keys);
  return chords.length === 1 && matchesChord(event, chords[0]!, isMac);
}

/**
 * Arrow keys follow writing direction for the two mirrored actions only:
 * opening the reader and going back to the list.
 */
export function matchesShortcutId(
  event: KeyboardEvent,
  chord: KeyChord,
  id: string,
  options: MatchOptions = {},
): boolean {
  const isMac = options.isMac ?? isMacPlatform();
  if ((options.dir ?? 'ltr') === 'rtl' && (id === 'open' || id === 'back')) {
    const isOpenForward = id === 'open' && chord.code === 'ArrowRight';
    const isBackForward = id === 'back' && chord.code === 'ArrowLeft';
    if (isOpenForward) {
      return event.code === 'ArrowLeft' && matchesChord(event, { ...chord, code: 'ArrowLeft' }, isMac);
    }
    if (isBackForward) {
      return event.code === 'ArrowRight' && matchesChord(event, { ...chord, code: 'ArrowRight' }, isMac);
    }
    // The mirrored key does not also keep its original meaning.
    if (event.code === 'ArrowLeft' || event.code === 'ArrowRight') return false;
  }
  return matchesChord(event, chord, isMac);
}

/** True for a letter, digit or punctuation shortcut with no command modifier. */
export function isSingleKeyShortcut(keys: string): boolean {
  const chords = parseShortcut(keys);
  if (chords.length !== 1) return false;
  const chord = chords[0]!;
  if (chord.mod || chord.ctrl || chord.meta || chord.alt) return false;
  if (/^Key[A-Z]$/.test(chord.code)) return true;
  if (/^Digit[0-9]$/.test(chord.code)) return true;
  return chord.code === 'Slash' || chord.code === 'Comma' || chord.code === 'Period';
}

export function isSequenceShortcut(keys: string): boolean {
  return parseShortcut(keys).length > 1;
}

/** Text-entry targets, including those inside a mail shadow root. */
export function isTypingTarget(target: EventTarget | null, event?: KeyboardEvent): boolean {
  const path = event?.composedPath?.();
  const nodes = path && path.length > 0 ? path : [target];
  for (const node of nodes) {
    if (!(node instanceof HTMLElement)) continue;
    const tag = node.tagName.toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') return true;
    if (node.isContentEditable) return true;
    const role = node.getAttribute('role');
    if (role && TEXT_INPUT_ROLES.has(role)) return true;
  }
  return hasOpenOverlay();
}

const OVERLAY_SELECTOR = '[role="dialog"], [role="alertdialog"], [role="menu"]';

export function hasOpenOverlay(): boolean {
  if (typeof document === 'undefined') return false;
  return document.querySelector(OVERLAY_SELECTOR) !== null;
}

export function selectionTextInside(selector: string): string {
  if (typeof window === 'undefined') return '';
  const selection = window.getSelection();
  const text = selection?.toString().trim() ?? '';
  if (!text || !selection?.anchorNode) return '';
  const node = selection.anchorNode;
  const element = node instanceof Element ? node : node.parentElement;
  if (element?.closest(selector)) return text;
  const root = node.getRootNode();
  if (root instanceof ShadowRoot) {
    return root.host.closest(selector) ? text : '';
  }
  return '';
}

export function isTextFieldCode(code: string): boolean {
  return code === 'KeyA' || code === 'KeyZ';
}

export function shortcutDisplayCode(code: string): string {
  if (code.startsWith('Key')) return code.slice(3);
  if (code.startsWith('Digit')) return code.slice(5);
  return code;
}
