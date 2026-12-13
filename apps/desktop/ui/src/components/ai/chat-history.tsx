import { useMemo, useState } from 'react';
import { ArrowLeft, Plus, Search } from 'lucide-react';
import type { AgentThread } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Input } from '@/components/ui/input';
import { cn } from '@/lib/utils';

type Group = 'today' | 'yesterday' | 'week' | 'earlier';

const GROUP_LABEL: Record<Group, string> = {
  today: 'Today',
  yesterday: 'Yesterday',
  week: 'Previous 7 days',
  earlier: 'Earlier',
};

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

function groupOf(updatedAt: string, now: Date): Group {
  const days = Math.round((startOfDay(now) - startOfDay(new Date(updatedAt))) / 86_400_000);
  if (days <= 0) return 'today';
  if (days === 1) return 'yesterday';
  if (days < 7) return 'week';
  return 'earlier';
}

function preview(thread: AgentThread): string {
  for (let index = thread.messages.length - 1; index >= 0; index -= 1) {
    const message = thread.messages[index]!;
    if (message.role !== 'assistant') continue;
    const text = message.parts.find((part) => part.type === 'text');
    if (text?.type === 'text') return text.text.replace(/[#>*_`|-]+/g, ' ').replace(/\s+/g, ' ').trim();
  }
  return '';
}

/** The chat list. It replaces the conversation in the same space; it never sits beside it. */
export function ChatHistory({
  threads,
  currentId,
  onBack,
  onPick,
  onNew,
}: {
  threads: AgentThread[];
  currentId?: string;
  onBack: () => void;
  onPick: (id: string) => void;
  onNew: () => void;
}) {
  const { t, number, listTime } = useI18n();
  const [query, setQuery] = useState('');

  const groups = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const now = new Date();
    const shown = threads
      .filter((thread) => thread.messages.length > 0 || thread.id === currentId)
      .filter((thread) => !needle || `${thread.title} ${preview(thread)}`.toLowerCase().includes(needle))
      .sort((left, right) => Date.parse(right.updatedAt) - Date.parse(left.updatedAt));
    const out: Record<Group, AgentThread[]> = { today: [], yesterday: [], week: [], earlier: [] };
    for (const thread of shown) out[groupOf(thread.updatedAt, now)].push(thread);
    return (Object.keys(out) as Group[]).filter((key) => out[key].length > 0).map((key) => ({ key, items: out[key] }));
  }, [threads, query, currentId]);

  return (
    <section aria-label={t('History')} className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-1 px-2 pb-1 pt-2">
        <IconButton label={t('Back to chat')} size="sm" onClick={onBack}>
          <ArrowLeft className="rtl:-scale-x-100" />
        </IconButton>
        <h2 className="text-sm font-medium">{t('History')}</h2>
        <Button variant="soft" size="sm" className="ms-auto" onClick={onNew}>
          <Plus className="size-3.5" /> {t('New chat')}
        </Button>
      </div>
      <div className="relative shrink-0 px-2 pb-2">
        <Search className="pointer-events-none absolute start-4 top-1/2 size-3.5 -translate-y-[60%] text-content-default-tertiary" aria-hidden="true" />
        <Input
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder={t('Search chats')}
          aria-label={t('Search chats')}
          className="h-8 ps-8 text-sm"
          autoComplete="off"
        />
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
        {groups.length === 0 ? (
          <p className="px-2 py-8 text-center text-sm text-content-default-secondary">
            {t(query.trim() ? 'No chats match.' : 'No chats yet.')}
          </p>
        ) : (
          groups.map((group) => (
            <div key={group.key} className="mb-2">
              <h3 className="px-2 pb-1 pt-2 text-2xs font-medium text-content-default-secondary">{t(GROUP_LABEL[group.key])}</h3>
              <ul>
                {group.items.map((thread) => {
                  const snippet = preview(thread);
                  const current = thread.id === currentId;
                  return (
                    <li key={thread.id}>
                      <button
                        type="button"
                        aria-current={current ? 'true' : undefined}
                        onClick={() => onPick(thread.id)}
                        className={cn(
                          'flex w-full flex-col gap-0.5 rounded-lg px-2.5 py-2 text-start transition-colors hover:bg-surface-hover',
                          current && 'bg-surface-selected',
                        )}
                      >
                        <span className="flex w-full items-baseline gap-2">
                          <span className="min-w-0 flex-1 truncate text-sm font-medium" dir={detectDirection(thread.title)}>
                            {thread.title}
                          </span>
                          <span className="shrink-0 text-2xs text-content-default-tertiary">{listTime(thread.updatedAt)}</span>
                        </span>
                        {snippet ? (
                          <span className="line-clamp-1 text-xs text-content-default-secondary" dir={detectDirection(snippet)}>
                            {snippet}
                          </span>
                        ) : null}
                        <span className="text-2xs text-content-default-tertiary">
                          {t('{count} messages', { count: number(thread.messages.length) })}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          ))
        )}
      </div>
    </section>
  );
}
