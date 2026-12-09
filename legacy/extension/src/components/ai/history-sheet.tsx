import { MessageSquare, Plus, Search, Settings2, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { ChatThread } from '@/storage/threads';
import { useI18n } from '@/i18n/i18n';
import { fuzzyIncludes } from '@/lib/normalize';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { openOptionsAt } from '@/lib/navigation';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogTitle,
  SheetContent,
} from '@/components/ui/dialog';

function groupFor(timestamp: number): 'today' | 'yesterday' | 'week' | 'older' {
  const now = new Date();
  const startOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();
  if (timestamp >= startOfToday) return 'today';
  if (timestamp >= startOfToday - 86_400_000) return 'yesterday';
  if (timestamp >= startOfToday - 7 * 86_400_000) return 'week';
  return 'older';
}

function threadPreview(thread: ChatThread): string {
  const last = [...thread.messages]
    .reverse()
    .find((message) => message.role === 'user');
  const text = last?.parts.find((part) => part.type === 'text');
  return text && text.type === 'text' ? text.text : '';
}

export function HistorySheet({
  open,
  onOpenChange,
  threads,
  activeThreadId,
  onSelect,
  onNewChat,
  onDelete,
  disabled,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  threads: ChatThread[];
  activeThreadId: string | null;
  onSelect: (id: string) => void;
  onNewChat: () => void;
  onDelete: (id: string) => void;
  disabled?: boolean;
}) {
  const { t, relative, date } = useI18n();
  const [query, setQuery] = useState('');
  const sorted = [...threads].sort((a, b) => b.updatedAt - a.updatedAt);
  const filtered = query.trim()
    ? sorted.filter((thread) =>
        fuzzyIncludes(
          `${thread.title} ${threadPreview(thread)}`,
          query,
        ),
      )
    : sorted;

  useEffect(() => {
    if (!open) setQuery('');
  }, [open]);
  const groups = [
    { id: 'today', label: t('Today') },
    { id: 'yesterday', label: t('Yesterday') },
    { id: 'week', label: t('Previous 7 days') },
    { id: 'older', label: t('Older') },
  ] as const;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <SheetContent aria-describedby={undefined}>
        <div className="flex items-center gap-2 border-b border-border-default-secondary px-5 py-4 pe-14">
          <MessageSquare className="size-4 text-content-brand-primary" aria-hidden="true" />
          <DialogTitle className="text-base">{t('Chat history')}</DialogTitle>
          <span className="ms-auto rounded-full bg-surface-default-secondary px-2 py-0.5 text-[10px] text-content-default-secondary">
            {relative(sorted[0]?.updatedAt ?? Date.now())}
          </span>
        </div>

        <div className="border-b border-border-default-secondary p-3">
          <Button
            type="button"
            variant="primary"
            disabled={disabled}
            className="w-full justify-start"
            onClick={() => {
              onNewChat();
              onOpenChange(false);
            }}
          >
            <Plus aria-hidden="true" />
            {t('New chat')}
          </Button>
          <div className="relative mt-2">
            <Search
              className="pointer-events-none absolute start-2.5 top-1/2 size-3.5 -translate-y-1/2 text-content-default-secondary"
              aria-hidden="true"
            />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder={t('Search conversations…')}
              aria-label={t('Search conversations…')}
              dir="auto"
              className="h-9 w-full rounded-lg border border-border-default-secondary bg-surface-default-secondary ps-8 pe-2.5 text-[11.5px] placeholder:text-content-default-tertiary "
            />
          </div>
        </div>

        <div className="thin-scrollbar flex-1 overflow-y-auto border-t border-border-default-secondary px-2 py-3">
          {filtered.length === 0 ? (
            <div className="px-4 py-10 text-center">
              <MessageSquare
                className="mx-auto size-6 text-content-default-secondary"
                aria-hidden="true"
              />
              <p className="mt-2 text-[12.5px] font-medium text-content-default-primary">
                {query.trim()
                  ? t('No matching conversations.')
                  : t('No conversations yet')}
              </p>
              <p className="mt-1 text-[11px] text-content-default-secondary">
                {query.trim()
                  ? t('Try a different word or clear the search.')
                  : t('Start a new chat to see it here.')}
              </p>
            </div>
          ) : (
            groups.map((group) => {
              const items = filtered.filter(
                (thread) => groupFor(thread.updatedAt) === group.id,
              );
              if (items.length === 0) return null;
              return (
                <div key={group.id} className="mb-4">
                  <p className="px-2 pb-1.5 text-[10px] font-bold uppercase tracking-[0.08em] text-content-default-secondary">
                    {group.label}
                  </p>
                  <div className="space-y-0.5">
                    {items.map((thread) => {
                      const active = thread.id === activeThreadId;
                      return (
                        <div key={thread.id} className="group/thread relative">
                          <button
                            type="button"
                            disabled={disabled}
                            onClick={() => {
                              onSelect(thread.id);
                              onOpenChange(false);
                            }}
                            aria-current={active ? 'true' : undefined}
                            className={cn(
                              'w-full rounded-lg px-2 py-2 pe-8 text-start transition-colors',
                              active
                                ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                                : 'hover:bg-surface-default-secondary',
                            )}
                          >
                            <span className="flex items-baseline justify-between gap-2">
                              <span
                                className={cn(
                                  'truncate font-content text-[12.5px] font-medium',
                                  active
                                    ? 'text-content-brand-on-secondary'
                                    : 'text-content-default-primary',
                                )}
                                dir={detectDirection(thread.title)}
                              >
                                {thread.title}
                              </span>
                              <span className="shrink-0 text-[9.5px] text-content-default-secondary">
                                {date(thread.updatedAt, {
                                  month: 'short',
                                  day: 'numeric',
                                })}
                              </span>
                            </span>
                            <span
                              className="mt-0.5 block truncate font-content text-[10.5px] leading-snug text-content-default-secondary"
                              dir={detectDirection(threadPreview(thread))}
                            >
                              {threadPreview(thread)}
                            </span>
                          </button>
                          <button
                            type="button"
                            aria-label={t('Delete chat')}
                            disabled={disabled}
                            title={t('Delete chat')}
                            onClick={(event) => {
                              event.stopPropagation();
                              onDelete(thread.id);
                            }}
                            className="absolute end-1.5 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-md text-content-default-secondary opacity-0 transition-opacity hover:bg-surface-default-primary hover:text-content-negative-primary focus-visible:opacity-100 group-hover/thread:opacity-100"
                          >
                            <Trash2 className="size-3.5" aria-hidden="true" />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })
          )}
        </div>

        <div className="border-t border-border-default-secondary p-3">
          <Button
            type="button"
            variant="ghost"
            className="w-full justify-start text-content-default-secondary"
            onClick={() => {
              onOpenChange(false);
              openOptionsAt();
            }}
          >
            <Settings2 aria-hidden="true" />
            {t('Settings')}
          </Button>
        </div>
      </SheetContent>
    </Dialog>
  );
}
