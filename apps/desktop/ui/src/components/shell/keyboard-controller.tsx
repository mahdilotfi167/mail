import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useActions, type ActionContext } from '@/app/actions';
import { useSettings } from '@/app/settings-context';
import { useRoute } from '@/router';
import { useI18n } from '@/i18n/i18n';
import {
  hasOpenOverlay,
  isMacPlatform,
  isSequenceShortcut,
  isSingleKeyShortcut,
  isTypingTarget,
  matchesShortcut,
  matchesShortcutId,
  parseShortcut,
  selectionTextInside,
  shortcutDisplayCode,
  type KeyChord,
} from '@/lib/keymap';
import { shortcuts, shortcutKeysForScheme, type Shortcut } from '@/lib/shortcuts';
import { Kbd } from '@/components/ui/kbd';

interface KeyEntry {
  shortcut: Shortcut;
  keys: string;
  chords: KeyChord[];
  single: boolean;
  sequence: boolean;
}

const DESTRUCTIVE = new Set(['archive', 'delete', 'move']);
const GLOBAL_SINGLE_KEYS = new Set(['search', 'shortcut-help']);
const SEQUENCE_TIMEOUT = 900;

function eventElement(event: KeyboardEvent): HTMLElement | null {
  const path = event.composedPath?.();
  if (path) {
    for (const node of path) {
      if (node instanceof HTMLElement) return node;
    }
  }
  return event.target instanceof HTMLElement ? event.target : null;
}

const CONTROL_SELECTOR =
  'button, a[href], summary, [role="button"], [role="menuitem"], [role="checkbox"], [role="switch"], [role="tab"], [role="radio"]';

function isControlTarget(target: HTMLElement | null): boolean {
  return Boolean(target?.closest(CONTROL_SELECTOR));
}

function eventContext(event: KeyboardEvent, route: ReturnType<typeof useRoute>): ActionContext {
  if (hasOpenOverlay()) return 'dialog';
  if (typeof document !== 'undefined' && document.querySelector('[data-composer]')) return 'composer';
  const path = event.composedPath?.() ?? [];
  for (const node of path) {
    if (!(node instanceof HTMLElement)) continue;
    if (node.closest('[data-approval]')) return 'dialog';
    if (node.closest('[data-composer]')) return 'composer';
    if (node.closest('[data-agent-panel]')) return 'agent';
    if (node.closest('[data-mail-list]')) return 'list';
    if (node.closest('[data-mail-reader]')) return 'reader';
  }
  if (route.name === 'mail') return route.conversationId ? 'reader' : 'list';
  return 'global';
}

/** The single window-level keyboard listener. Components register actions instead. */
export function KeyboardController() {
  const { runAction } = useActions();
  const { settings } = useSettings();
  const { dir } = useI18n();
  const route = useRoute();
  const [pending, setPending] = useState<{ code: string; next: string[] } | null>(null);
  const pendingRef = useRef<{ code: string; timer: number } | null>(null);
  const isMac = isMacPlatform();
  const scheme = settings.shortcutScheme ?? 'standard';
  const singleKeyEnabled = scheme !== 'outlook' && settings.singleKeyShortcuts !== false;

  const entries = useMemo<KeyEntry[]>(
    () =>
      shortcuts.flatMap((shortcut) =>
        shortcutKeysForScheme(shortcut, scheme).map((keys) => {
          const chords = parseShortcut(keys);
          return {
            shortcut,
            keys,
            chords,
            single: isSingleKeyShortcut(keys),
            sequence: isSequenceShortcut(keys),
          };
        }),
      ),
    [scheme],
  );

  const sequenceEntries = useMemo(() => entries.filter((entry) => entry.sequence), [entries]);

  const resetSequence = useCallback(() => {
    if (pendingRef.current) window.clearTimeout(pendingRef.current.timer);
    pendingRef.current = null;
    setPending(null);
  }, []);

  useEffect(() => {
    const canRun = (entry: KeyEntry, context: ActionContext) => {
      if (entry.shortcut.id === 'send' && context !== 'composer' && context !== 'dialog') return false;
      if (entry.shortcut.id === 'deny' && context !== 'dialog') return false;
      if (entry.shortcut.id === 'dismiss' && context !== 'composer' && context !== 'dialog') return false;
      if (entry.single) {
        if (!singleKeyEnabled && entry.shortcut.id !== 'shortcut-help') return false;
        if (!GLOBAL_SINGLE_KEYS.has(entry.shortcut.id) && context !== 'list' && context !== 'reader') {
          return false;
        }
      }
      return true;
    };

    const startSequence = (entry: KeyEntry, context: ActionContext) => {
      if (!canRun(entry, context)) return false;
      const code = entry.chords[0]?.code;
      if (!code) return false;
      const next = sequenceEntries
        .filter((candidate) => candidate.chords[0]?.code === code)
        .map((candidate) => shortcutDisplayCode(candidate.chords[1]?.code ?? ''))
        .filter(Boolean);
      pendingRef.current = {
        code,
        timer: window.setTimeout(() => {
          pendingRef.current = null;
          setPending(null);
        }, SEQUENCE_TIMEOUT),
      };
      setPending({ code, next: [...new Set(next)] });
      return true;
    };

    const handler = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if (event.key === 'Escape' && event.defaultPrevented) return;

      const context = eventContext(event, route);
      const target = eventElement(event);
      const typing = isTypingTarget(target, event);
      const selection = selectionTextInside('[data-mail-reader]');
      const hasModifier = event.metaKey || event.ctrlKey || event.altKey;

      // A dialog owns most keys. Only Escape, the palette and approval are global there.
      if (context === 'dialog') {
        if (event.key === 'Escape') {
          const denied = runAction('deny', 'dialog', event);
          const dismissed = denied || runAction('dismiss', 'dialog', event);
          if (dismissed) event.preventDefault();
          return;
        }
        if (matchesShortcut(event, 'Mod+KeyK', isMac)) {
          if (runAction('command-palette', 'global', event)) event.preventDefault();
          return;
        }
        if (matchesShortcut(event, 'Mod+Enter', isMac)) {
          if (runAction('send', 'dialog', event)) event.preventDefault();
          return;
        }
        return;
      }

      // Typing fields keep their keys. Command shortcuts still work, except the
      // two that the field itself owns (select all and undo).
      if (typing) {
        if (event.key === 'Escape') {
          if (context === 'composer' && runAction('dismiss', 'composer', event)) event.preventDefault();
          return;
        }
        if (!(event.metaKey || event.ctrlKey)) return;
        if (matchesShortcut(event, 'Mod+KeyA', isMac) || matchesShortcut(event, 'Mod+KeyZ', isMac)) return;
      }

      // Enter and Space belong to a focused button, link, tab or menu item.
      if (isControlTarget(target) && (event.code === 'Enter' || event.code === 'Space')) return;

      // Selecting text in the reader must win over single letters and mirrored
      // back/open arrows, so C copies instead of composing.
      if (!hasModifier && selection && (event.code.startsWith('Key') || event.code.startsWith('Digit') || event.code === 'Slash' || event.code === 'Comma' || event.code === 'ArrowLeft' || event.code === 'ArrowRight')) {
        return;
      }

      // Finish a `g` sequence first: any other key cancels it.
      if (pendingRef.current) {
        const prefix = pendingRef.current.code;
        const match = sequenceEntries.find(
          (entry) =>
            entry.chords[0]?.code === prefix &&
            entry.chords[1] &&
            matchesShortcutId(event, entry.chords[1], entry.shortcut.id, { isMac, dir }),
        );
        if (match && canRun(match, context)) {
          resetSequence();
          event.preventDefault();
          runAction(match.shortcut.id, context, event);
          return;
        }
        resetSequence();
      }

      for (const entry of entries) {
        if (entry.sequence || entry.chords.length !== 1) continue;
        const chord = entry.chords[0]!;
        if (!matchesShortcutId(event, chord, entry.shortcut.id, { isMac, dir })) continue;
        if (!canRun(entry, context)) continue;
        if (event.repeat && DESTRUCTIVE.has(entry.shortcut.id)) {
          event.preventDefault();
          return;
        }
        if (runAction(entry.shortcut.id, context, event)) {
          event.preventDefault();
          return;
        }
      }

      // Start a sequence only when it is not already being handled by an action.
      for (const entry of sequenceEntries) {
        if (!entry.chords[0] || !matchesShortcutId(event, entry.chords[0], entry.shortcut.id, { isMac, dir })) continue;
        if (startSequence(entry, context)) {
          event.preventDefault();
          return;
        }
      }
    };

    window.addEventListener('keydown', handler);
    return () => {
      window.removeEventListener('keydown', handler);
      resetSequence();
    };
  }, [dir, entries, isMac, resetSequence, route, runAction, sequenceEntries, singleKeyEnabled]);

  if (!pending) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed bottom-5 start-0 end-0 z-[80] mx-auto flex w-fit items-center gap-1.5 rounded-lg border border-border-default-secondary bg-surface-default-primary px-2.5 py-1.5 text-xs text-content-default-secondary shadow-popover"
    >
      <Kbd>{shortcutDisplayCode(pending.code)}</Kbd>
      <span aria-hidden="true">…</span>
      <span className="font-mono text-2xs tracking-wide">{pending.next.join(' ')}</span>
    </div>
  );
}
