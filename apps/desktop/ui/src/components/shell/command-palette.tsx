import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Archive,
  CalendarDays,
  Check,
  Command,
  ListChecks,
  Mail,
  Plus,
  Settings,
  Sparkles,
  Users,
  Workflow,
} from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useRunAction } from '@/app/actions';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { navigate, useRoute } from '@/router';
import { usePeople, useSearch } from '@/data/hooks';
import { mailCommand } from '@/api/client';
import { formatShortcut, shortcuts } from '@/lib/shortcuts';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { cn } from '@/lib/utils';
import { detectDirection } from '@/i18n/direction';

type Item = { id: string; label: string; group: string; hint?: string; icon?: React.ReactNode; run: () => void };

export function CommandPalette() {
  const { t, bdi } = useI18n();
  const { commandOpen, setCommandOpen, activeAccountId, setAgentOpen, selectOnly, simulateError, setShowOnboarding, toast } = useApp();
  const { settings, setSettings } = useSettings();
  const runAction = useRunAction();
  const route = useRoute();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const peopleQuery = query.trim() ? query : 'sara';
  const people = usePeople(peopleQuery);
  const search = useSearch(activeAccountId, query.trim());
  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

  useEffect(() => {
    if (commandOpen) {
      setQuery('');
      setActive(0);
      window.setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [commandOpen]);

  const items = useMemo<Item[]>(() => {
    const list: Item[] = [
      { id: 'new', label: t('New message'), group: t('Actions'), hint: formatShortcut('Mod+N', isMac), icon: <Plus />, run: () => { setCommandOpen(false); runAction('new-message', 'global'); } },
      { id: 'agent-toggle', label: t('Agent'), group: t('Actions'), hint: formatShortcut('Mod+KeyJ', isMac), icon: <Sparkles />, run: () => { setCommandOpen(false); runAction('toggle-agent', 'global'); } },
      { id: 'archive', label: t('Archive'), group: t('Actions'), hint: formatShortcut('KeyE', isMac), icon: <Archive />, run: () => { setCommandOpen(false); runAction('archive', route.name === 'mail' ? (route.conversationId ? 'reader' : 'list') : 'global'); } },
      { id: 'settings', label: t('Settings'), group: t('Actions'), hint: formatShortcut('Mod+Comma', isMac), icon: <Settings />, run: () => { setCommandOpen(false); runAction('settings', 'global'); } },
      { id: 'theme-light', label: `${t('Theme')}: ${t('Light')}`, group: t('Actions'), icon: settings.theme === 'light' ? <Check /> : undefined, run: () => { setSettings({ theme: 'light' }); setCommandOpen(false); } },
      { id: 'theme-dark', label: `${t('Theme')}: ${t('Dark')}`, group: t('Actions'), icon: settings.theme === 'dark' ? <Check /> : undefined, run: () => { setSettings({ theme: 'dark' }); setCommandOpen(false); } },
      { id: 'theme-system', label: `${t('Theme')}: ${t('System')}`, group: t('Actions'), icon: settings.theme === 'system' ? <Check /> : undefined, run: () => { setSettings({ theme: 'system' }); setCommandOpen(false); } },
      { id: 'onboarding', label: t('Run onboarding'), group: t('Actions'), run: () => { setCommandOpen(false); setShowOnboarding(true); } },
      { id: 'gallery', label: t('Component gallery'), group: t('Actions'), run: () => { setCommandOpen(false); navigate('/gallery'); } },
      { id: 'offline', label: t('Simulate offline'), group: t('Actions'), run: () => { setCommandOpen(false); void simulateError('offline'); toast(t('Offline')); } },
      { id: 'signin', label: t('Show sign-in error'), group: t('Actions'), run: () => { setCommandOpen(false); void simulateError('sign-in'); } },
      { id: 'connection', label: t('Show connection error'), group: t('Actions'), run: () => { setCommandOpen(false); void simulateError('connection'); } },
      { id: 'certificate', label: t('Show certificate error'), group: t('Actions'), run: () => { setCommandOpen(false); void simulateError('certificate'); } },
      { id: 'inbox', label: t('Inbox'), group: t('Go to'), icon: <Mail />, run: () => { setCommandOpen(false); runAction('go-inbox', 'global'); } },
      { id: 'needs-reply', label: t('Needs reply'), group: t('Go to'), icon: <Sparkles />, run: () => { setCommandOpen(false); navigate('/mail/smart/needs-reply'); } },
      { id: 'waiting-reply', label: t('Waiting reply'), group: t('Go to'), icon: <Sparkles />, run: () => { setCommandOpen(false); navigate('/mail/smart/waiting-reply'); } },
      { id: 'needs-action', label: t('Needs action'), group: t('Go to'), icon: <Sparkles />, run: () => { setCommandOpen(false); navigate('/mail/smart/needs-action'); } },
      { id: 'fyi', label: t('FYI'), group: t('Go to'), icon: <Sparkles />, run: () => { setCommandOpen(false); navigate('/mail/smart/fyi'); } },
      { id: 'manage-categories', label: t('Manage categories'), group: t('Go to'), icon: <Settings />, run: () => { setCommandOpen(false); navigate('/settings/categories'); } },
      { id: 'new-category', label: t('New category'), group: t('Actions'), icon: <Plus />, run: () => { setCommandOpen(false); navigate('/settings/categories'); } },
      {
        id: 'pause-triage',
        label: settings.triagePaused ? t('Resume triage') : t('Pause triage'),
        group: t('Actions'),
        run: () => {
          setCommandOpen(false);
          const triagePaused = !settings.triagePaused;
          setSettings({ triagePaused });
          void mailCommand('update_settings', { patch: { triagePaused } });
          toast(t(triagePaused ? 'Triage paused' : 'Triage resumed'));
        },
      },
      ...(route.name === 'mail' && route.conversationId
        ? [{
            id: 'rerun-triage',
            label: t('Re-run triage on this conversation'),
            group: t('Actions'),
            icon: <Sparkles />,
            run: () => {
              setCommandOpen(false);
              void mailCommand('triage_run', { accountId: activeAccountId, conversationId: route.conversationId!, forceSummary: false }).catch(() => undefined);
            },
          }]
        : []),
      { id: 'drafts', label: t('Drafts'), group: t('Go to'), icon: <Mail />, run: () => { setCommandOpen(false); runAction('go-drafts', 'global'); } },
      { id: 'sent', label: t('Sent'), group: t('Go to'), icon: <Mail />, run: () => { setCommandOpen(false); runAction('go-sent', 'global'); } },
      { id: 'calendar', label: t('Calendar'), group: t('Go to'), icon: <CalendarDays />, run: () => { setCommandOpen(false); runAction('go-calendar', 'global'); } },
      { id: 'people', label: t('People'), group: t('Go to'), icon: <Users />, run: () => { setCommandOpen(false); runAction('go-people', 'global'); } },
      { id: 'tasks', label: t('Tasks'), group: t('Go to'), icon: <ListChecks />, run: () => { setCommandOpen(false); navigate('/tasks'); } },
      { id: 'automations', label: t('Automations'), group: t('Go to'), icon: <Workflow />, run: () => { setCommandOpen(false); navigate('/automations'); } },
    ];
    for (const person of people.data?.people.slice(0, 4) ?? []) {
      list.push({
        id: `person-${person.email}`,
        label: person.name,
        group: t('People'),
        hint: person.email,
        run: () => { setCommandOpen(false); navigate(`/people/${encodeURIComponent(person.email)}`); },
      });
    }
    for (const conversation of search.data?.items.slice(0, 5) ?? []) {
      list.push({
        id: `message-${conversation.id}`,
        label: conversation.subject,
        group: t('Messages'),
        hint: conversation.participants[0]?.name,
        run: () => { setCommandOpen(false); navigate(`/mail/${encodeURIComponent(conversation.folderId)}/${encodeURIComponent(conversation.id)}`); },
      });
    }
    const groups = ['Actions', 'Go to', 'People', 'Messages'];
    const normalized = query.trim().toLowerCase();
    const filtered = normalized
      ? list.filter((item) => `${item.label} ${item.hint ?? ''}`.toLowerCase().includes(normalized))
      : list;
    if (query.trim()) {
      filtered.push({
        id: 'ask-ai',
        label: t('Ask AI: {query}', { query: query.trim() }),
        group: t('Actions'),
        icon: <Sparkles />,
        run: () => {
          try { sessionStorage.setItem('mailagent:agent-prompt', query.trim()); } catch { /* ignore */ }
          setCommandOpen(false);
          setAgentOpen(true);
          navigate('/agent');
        },
      });
    }
    return filtered.sort((a, b) => groups.indexOf(a.group) - groups.indexOf(b.group));
  }, [t, isMac, settings.theme, setSettings, setCommandOpen, setAgentOpen, setShowOnboarding, simulateError, toast, people.data, search.data, query, runAction, route]);

  const grouped = useMemo(() => {
    const map = new Map<string, Item[]>();
    for (const item of items) {
      const list = map.get(item.group) ?? [];
      list.push(item);
      map.set(item.group, list);
    }
    return [...map.entries()];
  }, [items]);

  const flat = grouped.flatMap(([, list]) => list);
  const activeItem = flat[active];

  return (
    <Dialog open={commandOpen} onOpenChange={setCommandOpen}>
      <DialogContent width={640} className="p-0" style={{ top: '20%', transform: 'translate(-50%, 0)' }} aria-label={t('Command palette')}>
        <div className="field-row flex items-center gap-2 border-b border-border-default-secondary px-3">
          <Command className="size-4 text-content-default-secondary" />
          <Input
            bare
            ref={inputRef}
            value={query}
            onChange={(event) => { setQuery(event.target.value); setActive(0); }}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') { event.preventDefault(); setActive((current) => Math.min(flat.length - 1, current + 1)); }
              else if (event.key === 'ArrowUp') { event.preventDefault(); setActive((current) => Math.max(0, current - 1)); }
              else if (event.key === 'Enter') { event.preventDefault(); activeItem?.run(); }
            }}
            placeholder={t('Search commands, folders, people and mail')}
            className="h-12 border-0 bg-transparent px-0 text-base"
          />
          <Kbd>Esc</Kbd>
        </div>
        <div className="max-h-[420px] overflow-y-auto p-1">
          {grouped.map(([group, list]) => (
            <div key={group}>
              <div className="px-2 pb-1 pt-2 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{group}</div>
              {list.map((item) => {
                const index = flat.indexOf(item);
                return (
                  <button
                    key={item.id}
                    type="button"
                    onMouseEnter={() => setActive(index)}
                    onClick={item.run}
                    className={cn('flex h-9 w-full items-center gap-2 rounded-md px-2 text-start text-sm', index === active ? 'bg-surface-selected text-content-brand-on-secondary' : 'hover:bg-surface-hover')}
                  >
                    <span className="flex size-4 items-center justify-center text-content-default-secondary [&_svg]:size-4">{item.icon}</span>
                    <span className="min-w-0 flex-1 truncate" dir={detectDirection(item.label)}>{item.label}</span>
                    {item.hint ? <span className="shrink-0 text-2xs text-content-default-secondary">{bdi(item.hint)}</span> : null}
                  </button>
                );
              })}
            </div>
          ))}
          {flat.length === 0 ? <div className="px-3 py-6 text-center text-sm text-content-default-secondary">{t('No results.')}</div> : null}
        </div>
      </DialogContent>
    </Dialog>
  );
}

export { shortcuts };
