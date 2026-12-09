import { useMemo, useState } from 'react';
import { Building2, CalendarPlus, Mail, Search, Sparkles, Users } from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { navigate, useRoute } from '@/router';
import { usePeople, useSearch } from '@/data/hooks';
import { detectDirection } from '@/i18n/direction';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/states/empty-state';
import { MailRefChip } from '@/components/ai/mail-ref-chip';
import { cn } from '@/lib/utils';

export function PeopleView() {
  const { t, bdi, number } = useI18n();
  const route = useRoute();
  const { activeAccountId, openComposer, setAgentOpen } = useApp();
  const [query, setQuery] = useState('');
  const people = usePeople(query);
  const selectedEmail = route.name === 'people' ? route.id : undefined;
  const all = people.data?.people ?? [];
  const selected = all.find((person) => person.email === selectedEmail || person.id === selectedEmail) ?? all[0];
  const recent = useSearch(activeAccountId, selected?.email ?? '');

  const local = useMemo(() => all.filter((person) => !person.directory), [all]);
  const directory = useMemo(() => all.filter((person) => person.directory), [all]);

  const startMessage = () => {
    if (!selected) return;
    openComposer({
      draft: { accountId: activeAccountId, to: [selected], cc: [], bcc: [], subject: '', body: '', attachments: [], kind: 'new' },
    });
  };

  return (
    <div className="flex min-h-0 flex-1">
      <section className="flex w-[320px] shrink-0 flex-col border-e border-border-default-secondary" aria-label={t('People')}>
        <header className="border-b border-border-default-secondary p-3">
          <div className="relative">
            <Search className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-content-default-secondary" />
            <Input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t('Search people')} className="ps-8" />
          </div>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto p-2">
          <Section title={t('People')} count={local.length} />
          {local.map((person) => <PersonRow key={person.email} person={person} active={selected?.email === person.email} onClick={() => navigate(`/people/${encodeURIComponent(person.email)}`)} />)}
          {directory.length > 0 ? (
            <>
              <Section title={t('Directory')} count={directory.length} icon={<Building2 className="size-3" />} />
              {directory.map((person) => <PersonRow key={person.email} person={person} active={selected?.email === person.email} onClick={() => navigate(`/people/${encodeURIComponent(person.email)}`)} />)}
            </>
          ) : null}
          {all.length === 0 ? <EmptyState icon={<Users />} title={t('No results')} /> : null}
        </div>
      </section>

      <section className="min-h-0 min-w-0 flex-1 overflow-y-auto bg-surface-default-primary">
        {!selected ? (
          <EmptyState icon={<Users />} title={t('No person selected')} className="mt-24" />
        ) : (
          <div className="mx-auto max-w-[720px] px-8 py-6">
            <div className="flex items-start gap-4">
              <Avatar name={selected.name} email={selected.email} size={64} />
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <h1 className="text-xl font-medium" dir={detectDirection(selected.name)}>{bdi(selected.name)}</h1>
                  {selected.external ? <Badge tone="warning">{t('External')}</Badge> : null}
                  {selected.directory ? <Badge tone="neutral">{t('Directory')}</Badge> : null}
                </div>
                <p className="text-sm text-content-default-secondary">{selected.title ?? t('Email')} {selected.company ? `· ${selected.company}` : ''}</p>
                <p className="mt-1 font-mono text-xs text-content-default-secondary" dir="ltr">{bdi(selected.email)}</p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <Button variant="primary" size="sm" onClick={startMessage}><Mail className="size-4" /> {t('New message')}</Button>
                <Button variant="secondary" size="sm" onClick={() => navigate('/calendar/week')}><CalendarPlus className="size-4" /> {t('Schedule meeting')}</Button>
                <Button variant="ghost" size="sm" onClick={() => { try { sessionStorage.setItem('mailagent:agent-prompt', `What's my history with ${selected.name}?`); } catch { /* ignore */ } setAgentOpen(true); navigate('/agent'); }}><Sparkles className="size-4" /> {t('Ask AI')}</Button>
              </div>
            </div>

            <div className="mt-6 grid grid-cols-2 gap-6">
              <div>
                <h2 className="mb-2 text-sm font-medium">{t('Emails')}</h2>
                <div className="space-y-1 text-sm">
                  <div className="font-mono text-xs" dir="ltr">{bdi(selected.email)}</div>
                  <div className="font-mono text-xs text-content-default-secondary" dir="ltr">{bdi(`work · ${selected.email.split('@')[0]}.backup@bluteam.ir`)}</div>
                </div>
                <h2 className="mb-2 mt-4 text-sm font-medium">{t('Phones')}</h2>
                <div className="text-sm text-content-default-secondary" dir="ltr">+98 21 8877 1200</div>
                <h2 className="mb-2 mt-4 text-sm font-medium">{t('Address')}</h2>
                <div className="text-sm text-content-default-secondary">{selected.company ?? 'Bluteam'} · Tehran</div>
                <h2 className="mb-2 mt-4 text-sm font-medium">{t('Notes')}</h2>
                <p className="text-sm text-content-default-secondary">{t('Recent mail with {name}', { name: selected.name })}</p>
              </div>
              <div>
                <h2 className="mb-2 text-sm font-medium">{t('Recent mail with {name}', { name: selected.name })}</h2>
                <div className="flex flex-wrap gap-1.5">
                  {(recent.data?.items ?? []).slice(0, 5).map((mail) => <MailRefChip key={mail.id} mail={{ ...mail, participants: [selected] }} />)}
                  {(recent.data?.items ?? []).length === 0 ? <span className="text-sm text-content-default-secondary">{t('No results')}</span> : null}
                </div>
                <h2 className="mb-2 mt-5 text-sm font-medium">{t('Upcoming meetings')}</h2>
                <div className="rounded-xl border border-border-default-secondary p-3 text-sm">
                  <div className="font-medium">{t('Atlas launch review')}</div>
                  <div className="mt-0.5 text-xs text-content-default-secondary">{t('Thursday')} · 12:00</div>
                </div>
              </div>
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

function Section({ title, count, icon }: { title: string; count: number; icon?: React.ReactNode }) {
  const { number } = useI18n();
  return <div className="flex items-center gap-1 px-2 pb-1 pt-2 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{icon}{title}<span className="ms-auto">{number(count)}</span></div>;
}

function PersonRow({ person, active, onClick }: { person: { name: string; email: string; title?: string; company?: string; external?: boolean }; active: boolean; onClick: () => void }) {
  const { bdi } = useI18n();
  return (
    <button type="button" onClick={onClick} className={cn('flex h-12 w-full items-center gap-2 rounded-lg px-2 text-start hover:bg-surface-hover', active && 'bg-surface-selected')}>
      <Avatar name={person.name} email={person.email} size={32} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium" dir={detectDirection(person.name)}>{bdi(person.name)}</span>
        <span className="block truncate text-2xs text-content-default-secondary">{person.title ?? person.email}</span>
      </span>
      {person.external ? <span className="size-1.5 rounded-full bg-content-warning-primary" aria-label="External" /> : null}
    </button>
  );
}
