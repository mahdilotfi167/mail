import { useApp } from '@/app/app-context';
import { useAction } from '@/app/actions';
import { navigate, useRoute } from '@/router';

/** Global actions shared by the keyboard controller, the palette and the menus. */
export function GlobalActions() {
  const {
    activeAccountId,
    openComposer,
    commandOpen,
    setCommandOpen,
    shortcutsOpen,
    setShortcutsOpen,
    agentOpen,
    setAgentOpen,
    approvalOpen,
    setApprovalOpen,
    toasts,
    dismissToast,
  } = useApp();
  const route = useRoute();

  useAction(
    'command-palette',
    () => {
      setCommandOpen(!commandOpen);
    },
    { when: ['global'] },
  );

  useAction(
    'search',
    () => {
      if (route.name !== 'mail') {
        navigate('/mail/f-inbox');
        window.setTimeout(() => window.dispatchEvent(new Event('mailagent:focus-search')), 0);
        return;
      }
      window.dispatchEvent(new Event('mailagent:focus-search'));
    },
    { when: ['global'] },
  );

  useAction(
    'new-message',
    () => {
      openComposer({
        draft: {
          accountId: activeAccountId,
          to: [],
          cc: [],
          bcc: [],
          subject: '',
          body: '',
          attachments: [],
          kind: 'new',
        },
      });
    },
    { when: ['global', 'list', 'reader'] },
  );

  useAction(
    'toggle-agent',
    () => {
      setAgentOpen(!agentOpen);
    },
    { when: ['global'] },
  );

  useAction(
    'agent-add-context',
    () => {
      document.dispatchEvent(new Event('mailagent:add-context-shortcut'));
    },
    { when: ['agent'] },
  );

  useAction(
    'ask-ai',
    () => {
      setAgentOpen(true);
    },
    { when: ['global', 'list', 'reader'] },
  );

  useAction(
    'settings',
    () => {
      navigate('/settings/appearance');
    },
    { when: ['global'] },
  );

  useAction(
    'shortcut-help',
    () => {
      setShortcutsOpen(true);
    },
    { when: ['global', 'list', 'reader'] },
  );

  useAction(
    'undo',
    () => {
      const candidate = [...toasts].reverse().find((toast) => toast.action);
      if (!candidate) return false;
      candidate.action?.();
      dismissToast(candidate.id);
      return true;
    },
    { when: ['global'] },
  );

  useAction(
    'dismiss',
    () => {
      if (commandOpen) {
        setCommandOpen(false);
        return true;
      }
      if (shortcutsOpen) {
        setShortcutsOpen(false);
        return true;
      }
      if (approvalOpen) {
        setApprovalOpen(false);
        return true;
      }
      return false;
    },
    { when: ['dialog'] },
  );

  useAction('go-inbox', () => navigate('/mail/f-inbox'), { when: ['global', 'list', 'reader'] });
  useAction('go-needs-reply', () => navigate('/mail/smart/needs-reply'), { when: ['global', 'list', 'reader'] });
  useAction('go-waiting-reply', () => navigate('/mail/smart/waiting-reply'), { when: ['global', 'list', 'reader'] });
  useAction('go-drafts', () => navigate('/mail/f-drafts'), { when: ['global', 'list', 'reader'] });
  useAction('go-sent', () => navigate('/mail/f-sent'), { when: ['global', 'list', 'reader'] });
  useAction('go-calendar', () => navigate('/calendar/week'), { when: ['global', 'list', 'reader'] });
  useAction('go-people', () => navigate('/people'), { when: ['global', 'list', 'reader'] });
  useAction('go-mail', () => navigate('/mail/f-inbox'), { when: ['global'] });

  return null;
}
