import { useEffect } from 'react';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { navigate } from '@/router';
import { isTypingTarget, matchesShortcut } from '@/lib/shortcuts';

/** Global registry-driven shortcuts. Field-focused keys win; single keys use code. */
export function GlobalShortcuts() {
  const {
    setCommandOpen,
    commandOpen,
    setShortcutsOpen,
    shortcutsOpen,
    agentOpen,
    setAgentOpen,
    setApprovalOpen,
    activeAccountId,
    toast,
    closeComposer,
    composer,
  } = useApp();
  const { settings } = useSettings();

  useEffect(() => {
    let sequence: string | null = null;
    let sequenceTimer = 0;

    const handler = (event: KeyboardEvent) => {
      const typing = isTypingTarget(event.target);

      if (matchesShortcut(event, 'Mod+K')) {
        event.preventDefault();
        setCommandOpen(!commandOpen);
        return;
      }
      if (event.key === 'Escape') {
        if (commandOpen) setCommandOpen(false);
        else if (shortcutsOpen) setShortcutsOpen(false);
        return;
      }
      if (typing) return;

      if (event.code === 'Slash' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        event.preventDefault();
        window.dispatchEvent(new Event('mailagent:focus-search'));
        return;
      }
      if (event.key === '?') {
        event.preventDefault();
        setShortcutsOpen(true);
        return;
      }
      if (matchesShortcut(event, 'Mod+KeyJ')) {
        event.preventDefault();
        setAgentOpen(!agentOpen);
        return;
      }
      if (matchesShortcut(event, 'Mod+Shift+KeyJ')) {
        event.preventDefault();
        setAgentOpen(true);
        return;
      }
      if (matchesShortcut(event, 'Mod+Comma')) {
        event.preventDefault();
        navigate('/settings/appearance');
        return;
      }
      if (matchesShortcut(event, 'Mod+N') || (event.code === 'KeyC' && !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey)) {
        event.preventDefault();
        if (document.querySelector('[data-composer-open]')) return;
        document.dispatchEvent(new CustomEvent('mailagent:compose-new'));
        return;
      }
      if (matchesShortcut(event, 'Mod+Digit1')) { event.preventDefault(); navigate('/mail/f-inbox'); return; }
      if (matchesShortcut(event, 'Mod+Digit2')) { event.preventDefault(); navigate('/calendar/week'); return; }
      if (matchesShortcut(event, 'Mod+Digit3')) { event.preventDefault(); navigate('/people'); return; }
      if (matchesShortcut(event, 'Mod+Digit4')) { event.preventDefault(); navigate('/tasks'); return; }
      if (matchesShortcut(event, 'Mod+Digit5')) { event.preventDefault(); navigate('/agent'); return; }

      // g then i/d/t/c/p
      if (event.code === 'KeyG' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        sequence = 'g';
        window.clearTimeout(sequenceTimer);
        sequenceTimer = window.setTimeout(() => { sequence = null; }, 900);
        return;
      }
      if (sequence === 'g') {
        if (event.code === 'KeyI') { event.preventDefault(); sequence = null; navigate('/mail/f-inbox'); return; }
        if (event.code === 'KeyD') { event.preventDefault(); sequence = null; navigate('/mail/f-drafts'); return; }
        if (event.code === 'KeyT') { event.preventDefault(); sequence = null; navigate('/mail/f-sent'); return; }
        if (event.code === 'KeyC') { event.preventDefault(); sequence = null; navigate('/calendar/week'); return; }
        if (event.code === 'KeyP') { event.preventDefault(); sequence = null; navigate('/people'); return; }
      }

      if (event.code === 'KeyR' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        document.dispatchEvent(new CustomEvent('mailagent:reply-shortcut'));
      }
      if (event.code === 'KeyE' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        document.dispatchEvent(new CustomEvent('mailagent:archive-current'));
      }
      if (event.code === 'KeyJ' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        document.dispatchEvent(new CustomEvent('mailagent:next-message'));
      }
      if (event.code === 'KeyK' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        document.dispatchEvent(new CustomEvent('mailagent:prev-message'));
      }
    };

    const compose = () => {
      document.dispatchEvent(new CustomEvent('mailagent:open-composer'));
    };

    window.addEventListener('keydown', handler);
    document.addEventListener('mailagent:compose-new', compose);
    return () => {
      window.removeEventListener('keydown', handler);
      document.removeEventListener('mailagent:compose-new', compose);
      window.clearTimeout(sequenceTimer);
    };
  }, [setCommandOpen, commandOpen, setShortcutsOpen, shortcutsOpen, agentOpen, setAgentOpen, toast]);

  return null;
}
