export type ShortcutContext = 'list' | 'reader' | 'composer' | 'agent' | 'dialog' | 'global';
export type ShortcutScheme = 'standard' | 'outlook';
export type ShortcutGroup = 'Navigation' | 'Actions' | 'Go to' | 'View';

export interface Shortcut {
  id: string;
  labelKey: string;
  keys: string[];
  outlookKeys?: string[];
  group: ShortcutGroup;
  context: ShortcutContext[];
}

/**
 * One registry used by the keyboard controller, the help overlay, the command
 * palette and the settings page. Single-key shortcuts use physical
 * `event.code`, never `event.key`.
 */
export const shortcuts: Shortcut[] = [
  { id: 'next', labelKey: 'Next conversation', keys: ['ArrowDown', 'KeyJ', 'Shift+ArrowDown'], group: 'Navigation', context: ['list'] },
  { id: 'previous', labelKey: 'Previous conversation', keys: ['ArrowUp', 'KeyK', 'Shift+ArrowUp'], group: 'Navigation', context: ['list'] },
  { id: 'reader-next', labelKey: 'Next message in thread', keys: ['KeyN'], group: 'Navigation', context: ['reader'] },
  { id: 'reader-previous', labelKey: 'Previous message in thread', keys: ['KeyP'], group: 'Navigation', context: ['reader'] },
  { id: 'open', labelKey: 'Open conversation', keys: ['Enter', 'ArrowRight'], group: 'Navigation', context: ['list', 'reader'] },
  { id: 'back', labelKey: 'Back to the list', keys: ['Escape', 'ArrowLeft'], group: 'Navigation', context: ['list', 'reader'] },
  { id: 'first', labelKey: 'First conversation', keys: ['Home'], group: 'Navigation', context: ['list'] },
  { id: 'last', labelKey: 'Last conversation', keys: ['End'], group: 'Navigation', context: ['list'] },
  { id: 'page-up', labelKey: 'Page up', keys: ['PageUp'], group: 'Navigation', context: ['list'] },
  { id: 'page-down', labelKey: 'Page down', keys: ['PageDown'], group: 'Navigation', context: ['list'] },
  { id: 'select', labelKey: 'Select this conversation', keys: ['KeyX', 'Space'], group: 'Navigation', context: ['list'] },
  { id: 'select-all', labelKey: 'Select all', keys: ['Mod+KeyA'], group: 'Navigation', context: ['list'] },

  { id: 'reply', labelKey: 'Reply', keys: ['KeyR'], outlookKeys: ['Mod+KeyR'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'reply-all', labelKey: 'Reply all', keys: ['KeyA'], outlookKeys: ['Mod+Shift+KeyR'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'forward', labelKey: 'Forward', keys: ['KeyF'], outlookKeys: ['Mod+KeyF'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'archive', labelKey: 'Archive', keys: ['KeyE'], outlookKeys: ['Backspace'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'delete', labelKey: 'Delete', keys: ['Shift+Digit3', 'Delete'], outlookKeys: ['Delete'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'mark-read', labelKey: 'Mark read', keys: ['Shift+KeyI'], outlookKeys: ['Mod+KeyQ'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'mark-unread', labelKey: 'Mark unread', keys: ['Shift+KeyU'], outlookKeys: ['Mod+KeyU'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'flag', labelKey: 'Flag', keys: ['KeyS'], outlookKeys: ['Insert'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'move', labelKey: 'Move to…', keys: ['KeyV'], outlookKeys: ['Mod+Shift+KeyV'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'categorize', labelKey: 'Categorize', keys: ['KeyL'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'mark-done', labelKey: 'Mark as done', keys: ['KeyD'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'change-label', labelKey: 'Change label', keys: ['Shift+KeyL'], group: 'Actions', context: ['list', 'reader'] },
  { id: 'agent-add-context', labelKey: 'Add context', keys: ['Mod+Shift+KeyK'], group: 'Actions', context: ['agent'] },
  { id: 'new-message', labelKey: 'New message', keys: ['Mod+KeyN', 'KeyC'], outlookKeys: ['Mod+KeyN'], group: 'Actions', context: ['list', 'reader', 'global'] },

  { id: 'command-palette', labelKey: 'Command palette', keys: ['Mod+KeyK'], group: 'Actions', context: ['global'] },
  { id: 'search', labelKey: 'Search mail', keys: ['Slash', 'Mod+KeyF'], outlookKeys: ['Mod+KeyE', 'F3'], group: 'Actions', context: ['global'] },
  { id: 'toggle-agent', labelKey: 'Agent', keys: ['Mod+KeyJ'], group: 'Actions', context: ['global'] },
  { id: 'ask-ai', labelKey: 'Ask AI about this message', keys: ['Mod+Shift+KeyJ'], group: 'Actions', context: ['list', 'reader', 'global'] },
  { id: 'settings', labelKey: 'Settings', keys: ['Mod+Comma'], group: 'Actions', context: ['global'] },
  { id: 'shortcut-help', labelKey: 'Shortcut help', keys: ['Shift+Slash'], group: 'Actions', context: ['global', 'list', 'reader'] },
  { id: 'undo', labelKey: 'Undo', keys: ['Mod+KeyZ'], group: 'Actions', context: ['global'] },
  { id: 'send', labelKey: 'Send or approve', keys: ['Mod+Enter'], group: 'Actions', context: ['composer', 'dialog'] },
  { id: 'dismiss', labelKey: 'Keep draft', keys: ['Escape'], group: 'Actions', context: ['composer'] },
  { id: 'deny', labelKey: 'Deny', keys: ['Escape'], group: 'Actions', context: ['dialog'] },

  { id: 'zoom-in', labelKey: 'Zoom in', keys: ['Mod+Equal'], group: 'View', context: ['reader'] },
  { id: 'zoom-out', labelKey: 'Zoom out', keys: ['Mod+Minus'], group: 'View', context: ['reader'] },
  { id: 'zoom-reset', labelKey: 'Zoom reset', keys: ['Mod+Digit0'], group: 'View', context: ['reader'] },

  { id: 'go-inbox', labelKey: 'Inbox', keys: ['KeyG KeyI'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-needs-reply', labelKey: 'Needs reply', keys: ['KeyG KeyN'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-waiting-reply', labelKey: 'Waiting reply', keys: ['KeyG KeyW'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-drafts', labelKey: 'Drafts', keys: ['KeyG KeyD'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-sent', labelKey: 'Sent', keys: ['KeyG KeyT'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-calendar', labelKey: 'Calendar', keys: ['KeyG KeyC', 'Mod+Digit2'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-people', labelKey: 'People', keys: ['KeyG KeyP', 'Mod+Digit3'], group: 'Go to', context: ['global', 'list', 'reader'] },
  { id: 'go-mail', labelKey: 'Mail', keys: ['Mod+Digit1'], group: 'View', context: ['global'] },
];

export function shortcutFor(id: string): Shortcut | undefined {
  return shortcuts.find((shortcut) => shortcut.id === id);
}

export function shortcutKeysForScheme(shortcut: Shortcut, scheme: ShortcutScheme): string[] {
  const outlook = shortcut.outlookKeys;
  return scheme === 'outlook' && outlook && outlook.length > 0 ? outlook : shortcut.keys;
}

/** Human display: Mod becomes ⌘ on macOS, Ctrl elsewhere. */
export function formatShortcut(
  keys: string,
  isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform),
): string {
  const symbols: Record<string, string> = {
    Mod: isMac ? '⌘' : 'Ctrl',
    Shift: isMac ? '⇧' : 'Shift',
    Alt: isMac ? '⌥' : 'Alt',
    Ctrl: 'Ctrl',
    Meta: 'Meta',
    Enter: '⏎',
    Escape: 'Esc',
    Slash: '/',
    Comma: ',',
    Period: '.',
    Equal: '+',
    Minus: '−',
    Space: 'Space',
    Backspace: isMac ? '⌫' : 'Backspace',
    Delete: 'Del',
    Insert: 'Ins',
    Home: 'Home',
    End: 'End',
    PageUp: 'PgUp',
    PageDown: 'PgDn',
    ArrowUp: '↑',
    ArrowDown: '↓',
    ArrowLeft: '←',
    ArrowRight: '→',
    Digit0: '0',
    Digit1: '1',
    Digit2: '2',
    Digit3: '3',
    Digit4: '4',
    Digit5: '5',
    Digit6: '6',
    Digit7: '7',
    Digit8: '8',
    Digit9: '9',
    KeyA: 'A',
    KeyB: 'B',
    KeyC: 'C',
    KeyD: 'D',
    KeyE: 'E',
    KeyF: 'F',
    KeyG: 'G',
    KeyH: 'H',
    KeyI: 'I',
    KeyJ: 'J',
    KeyK: 'K',
    KeyL: 'L',
    KeyM: 'M',
    KeyN: 'N',
    KeyO: 'O',
    KeyP: 'P',
    KeyQ: 'Q',
    KeyR: 'R',
    KeyS: 'S',
    KeyT: 'T',
    KeyU: 'U',
    KeyV: 'V',
    KeyW: 'W',
    KeyX: 'X',
    KeyY: 'Y',
    KeyZ: 'Z',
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
