export interface Shortcut {
  id: string;
  labelKey: string;
  keys: string[];
  group: 'Actions' | 'Go to' | 'View';
}

/**
 * One registry used by the keyboard handlers, the help overlay and the command
 * palette. Single-key shortcuts use physical `event.code`, never `event.key`.
 */
export const shortcuts: Shortcut[] = [
  { id: 'command-palette', labelKey: 'Command palette', keys: ['Mod+K'], group: 'Actions' },
  { id: 'search', labelKey: 'Search', keys: ['/'], group: 'Actions' },
  { id: 'new-message', labelKey: 'New message', keys: ['Mod+N', 'KeyC'], group: 'Actions' },
  { id: 'reply', labelKey: 'Reply', keys: ['KeyR'], group: 'Actions' },
  { id: 'reply-all', labelKey: 'Reply all', keys: ['KeyA'], group: 'Actions' },
  { id: 'forward', labelKey: 'Forward', keys: ['KeyF'], group: 'Actions' },
  { id: 'archive', labelKey: 'Archive', keys: ['KeyE'], group: 'Actions' },
  { id: 'delete', labelKey: 'Delete', keys: ['Shift+Digit3', 'Delete'], group: 'Actions' },
  { id: 'next', labelKey: 'Next', keys: ['KeyJ'], group: 'Actions' },
  { id: 'previous', labelKey: 'Back', keys: ['KeyK'], group: 'Actions' },
  { id: 'select', labelKey: 'Select all', keys: ['KeyX'], group: 'Actions' },
  { id: 'mark-read', labelKey: 'Mark read', keys: ['Shift+KeyI'], group: 'Actions' },
  { id: 'mark-unread', labelKey: 'Mark unread', keys: ['Shift+KeyU'], group: 'Actions' },
  { id: 'flag', labelKey: 'Flag', keys: ['KeyS'], group: 'Actions' },
  { id: 'move', labelKey: 'Move to…', keys: ['KeyV'], group: 'Actions' },
  { id: 'categorize', labelKey: 'Categorize', keys: ['KeyL'], group: 'Actions' },
  { id: 'toggle-agent', labelKey: 'Agent', keys: ['Mod+KeyJ'], group: 'Actions' },
  { id: 'ask-ai', labelKey: 'Ask AI about this message', keys: ['Mod+Shift+KeyJ'], group: 'Actions' },
  { id: 'send', labelKey: 'Send', keys: ['Mod+Enter'], group: 'Actions' },
  { id: 'settings', labelKey: 'Settings', keys: ['Mod+Comma'], group: 'Actions' },
  { id: 'shortcut-help', labelKey: 'Shortcut help', keys: ['Shift+Slash'], group: 'Actions' },
  { id: 'go-inbox', labelKey: 'Inbox', keys: ['KeyG KeyI'], group: 'Go to' },
  { id: 'go-drafts', labelKey: 'Drafts', keys: ['KeyG KeyD'], group: 'Go to' },
  { id: 'go-sent', labelKey: 'Sent', keys: ['KeyG KeyT'], group: 'Go to' },
  { id: 'go-calendar', labelKey: 'Calendar', keys: ['KeyG KeyC', 'Mod+Digit2'], group: 'Go to' },
  { id: 'go-people', labelKey: 'People', keys: ['KeyG KeyP', 'Mod+Digit3'], group: 'Go to' },
  { id: 'go-mail', labelKey: 'Mail', keys: ['Mod+Digit1'], group: 'View' },
  { id: 'go-tasks', labelKey: 'Tasks', keys: ['Mod+Digit4'], group: 'View' },
  { id: 'go-agent', labelKey: 'Agent', keys: ['Mod+Digit5'], group: 'View' },
];

export function shortcutFor(id: string): Shortcut | undefined {
  return shortcuts.find((shortcut) => shortcut.id === id);
}

/** Human display: Mod becomes ⌘ on macOS, Ctrl elsewhere. */
export function formatShortcut(keys: string, isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)): string {
  const symbols: Record<string, string> = {
    Mod: isMac ? '⌘' : 'Ctrl',
    Shift: isMac ? '⇧' : 'Shift',
    Alt: isMac ? '⌥' : 'Alt',
    Enter: '⏎',
    Escape: 'Esc',
    Slash: '/',
    Comma: ',',
    Digit1: '1',
    Digit2: '2',
    Digit3: '3',
    Digit4: '4',
    Digit5: '5',
    KeyI: 'I',
    KeyU: 'U',
    KeyJ: 'J',
    KeyK: 'K',
    KeyR: 'R',
    KeyA: 'A',
    KeyF: 'F',
    KeyE: 'E',
    KeyX: 'X',
    KeyS: 'S',
    KeyV: 'V',
    KeyL: 'L',
    KeyC: 'C',
    KeyG: 'G',
    KeyD: 'D',
    KeyT: 'T',
    KeyP: 'P',
    Delete: 'Del',
  };
  return keys
    .split(' ')
    .map((part) =>
      part
        .split('+')
        .map((token) => symbols[token] ?? token)
        .join(isMac ? '' : '+'),
    )
    .join(' ');
}

/** Returns true when the event target is a field that should own the key. */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName.toLowerCase();
  return tag === 'input' || tag === 'textarea' || tag === 'select' || target.isContentEditable;
}

export function matchesShortcut(event: KeyboardEvent, keys: string): boolean {
  const parts = keys.split('+');
  const code = parts.at(-1)!;
  const needMod = parts.includes('Mod');
  const needShift = parts.includes('Shift');
  const needAlt = parts.includes('Alt');
  const mod = event.metaKey || event.ctrlKey;
  if (needMod !== mod) return false;
  if (needShift !== event.shiftKey) return false;
  if (needAlt !== event.altKey) return false;
  return event.code === code || event.key === code;
}
