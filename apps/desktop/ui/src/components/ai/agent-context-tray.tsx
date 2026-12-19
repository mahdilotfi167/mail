import { useEffect, useMemo, useRef, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  AlertCircle,
  CalendarDays,
  Layers,
  Mail,
  Paperclip,
  Pin,
  Plus,
  Search,
  User as UserIcon,
  X,
} from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { ContextKind, RefInfo } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';
import { IconButton } from '@/components/ui/icon-button';
import { Tooltip } from '@/components/ui/tooltip';

export interface TrayItem {
  id: string;
  kind: ContextKind;
  targetIds: string[];
  label: string;
  sublabel?: string;
  origin: 'auto-open' | 'auto-selection' | 'manual';
  pinned?: boolean;
  state: 'ready' | 'in-chat' | 'unavailable';
  tokens?: number;
  isSelectionGroup?: boolean;
}

export interface PickedContext {
  kind: ContextKind;
  id: string;
  label: string;
  sublabel?: string;
}

export const MAX_CONTEXT_ITEMS = 8;

/** Count attachments toward the 8-item limit; an already-in-chat item costs none. */
export function contextItemCount(items: TrayItem[]): number {
  return items.reduce(
    (sum, item) =>
      sum + (item.state === 'in-chat' ? 0 : item.isSelectionGroup ? item.targetIds.length : 1),
    0,
  );
}

export function canAddContext(items: TrayItem[], limit = MAX_CONTEXT_ITEMS): boolean {
  return contextItemCount(items) < limit;
}

/** Whether this chat already holds the conversation (at the same received timestamp). */
export function conversationInChat(
  refs: Record<string, RefInfo> | undefined,
  conversationId: string,
  receivedAt?: string,
): boolean {
  return Object.values(refs ?? {}).some((info) => {
    if (info.kind !== 'mail' || info.conversationId !== conversationId) return false;
    if (!receivedAt) return true;
    return info.receivedAt === receivedAt;
  });
}

function kindIcon(kind: ContextKind) {
  if (kind === 'person') return UserIcon;
  if (kind === 'event') return CalendarDays;
  if (kind === 'attachment') return Paperclip;
  return Mail;
}

export function AgentContextTray({
  accountId,
  items,
  pickerOpen,
  onPickerOpenChange,
  pickerQuery,
  onPickerQueryChange,
  onRemove,
  onPin,
  onPick,
  onRemoveLast,
  hostLabel,
}: {
  accountId: string;
  items: TrayItem[];
  pickerOpen: boolean;
  onPickerOpenChange: (open: boolean) => void;
  pickerQuery: string;
  onPickerQueryChange: (query: string) => void;
  onRemove: (item: TrayItem) => void;
  onPin: (item: TrayItem) => void;
  onPick: (picked: PickedContext) => void;
  onRemoveLast?: () => void;
  hostLabel?: string;
}) {
  const { t, compactNumber } = useI18n();
  const [expanded, setExpanded] = useState(false);
  const visible = expanded ? items : items.slice(0, 3);
  const extra = items.length - visible.length;

  return (
    <div className="relative mb-1.5" data-agent-context-tray>
      <div className="flex flex-wrap items-center gap-1">
        {visible.map((item) => {
          const Icon = item.isSelectionGroup ? Layers : kindIcon(item.kind);
          const dashed = item.origin !== 'manual' && !item.pinned;
          const label = item.state === 'in-chat' ? t('In chat') : item.label;
          return (
            <span
              key={item.id}
              title={
                item.state === 'in-chat'
                  ? t('Already attached in this chat with no new messages')
                  : `${item.label}${item.sublabel ? ` · ${item.sublabel}` : ''}${item.tokens ? ` · ≈ ${compactNumber(item.tokens)} ${t('tokens')}` : ''}${hostLabel ? ` · ${hostLabel}` : ''}`
              }
              className={cn(
                'inline-flex h-6 max-w-[260px] items-center gap-1 rounded-full border bg-surface-default-primary px-2 text-2xs',
                dashed ? 'border-dashed border-border-default-secondary' : 'border-border-default-primary',
                item.state === 'in-chat' && 'text-content-default-secondary opacity-70',
                item.state === 'unavailable' && 'text-content-default-secondary',
              )}
            >
              {item.state === 'unavailable' ? (
                <AlertCircle className="size-3 shrink-0 text-content-negative-primary" aria-hidden="true" />
              ) : (
                <Icon className="size-3 shrink-0 text-content-default-secondary" aria-hidden="true" />
              )}
              <bdi className={cn('truncate', item.state === 'unavailable' && 'line-through')} dir="auto">{label}</bdi>
              {item.origin === 'auto-open' && !item.pinned && item.state !== 'in-chat' ? (
                <button
                  type="button"
                  aria-label={t('Pin {label}', { label: item.label })}
                  onClick={() => onPin(item)}
                  className="flex size-6 shrink-0 items-center justify-center rounded-full text-content-default-secondary hover:bg-surface-hover"
                >
                  <Pin className="size-3" />
                </button>
              ) : null}
              <button
                type="button"
                aria-label={t('Remove {label}', { label: item.label })}
                onClick={() => onRemove(item)}
                className="flex size-6 shrink-0 items-center justify-center rounded-full text-content-default-secondary hover:bg-surface-hover"
              >
                <X className="size-3" />
              </button>
            </span>
          );
        })}
        {extra > 0 ? (
          <button
            type="button"
            onClick={() => setExpanded(true)}
            className="inline-flex h-6 shrink-0 items-center rounded-full border border-border-default-secondary bg-surface-default-secondary px-2 text-2xs text-content-default-primary hover:bg-surface-hover"
            aria-label={t('Show {count} more context items', { count: extra })}
          >
            +{extra}
          </button>
        ) : null}
        {expanded && items.length > 3 ? (
          <button
            type="button"
            onClick={() => setExpanded(false)}
            className="text-2xs text-content-default-secondary underline"
          >
            {t('Show fewer')}
          </button>
        ) : null}
        <Tooltip content={t('Add mail, people or events')}>
          <IconButton
            label={t('Add context')}
            size="sm"
            className="size-6"
            active={pickerOpen}
            onClick={() => {
              onPickerQueryChange('');
              onPickerOpenChange(!pickerOpen);
            }}
          >
            <Plus className="size-3.5" />
          </IconButton>
        </Tooltip>
      </div>
      {pickerOpen ? (
        <ContextPicker
          accountId={accountId}
          query={pickerQuery}
          onQueryChange={onPickerQueryChange}
          onPick={onPick}
          onClose={() => onPickerOpenChange(false)}
          onBackspaceEmpty={() => {
            if (onRemoveLast) onRemoveLast();
          }}
        />
      ) : null}
    </div>
  );
}

function ContextPicker({
  accountId,
  query,
  onQueryChange,
  onPick,
  onClose,
  onBackspaceEmpty,
}: {
  accountId: string;
  query: string;
  onQueryChange: (query: string) => void;
  onPick: (picked: PickedContext) => void;
  onClose: () => void;
  onBackspaceEmpty: () => void;
}) {
  const { t } = useI18n();
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const trimmed = query.trim();

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const mailQuery = useQuery({
    queryKey: ['context-mail', accountId, trimmed],
    queryFn: () => mailCommand('search', { accountId, query: trimmed, limit: 5 }),
    enabled: trimmed.length > 0,
    staleTime: 0,
  });
  const peopleQuery = useQuery({
    queryKey: ['context-people', trimmed],
    queryFn: () => mailCommand('search_people', { query: trimmed }),
    enabled: trimmed.length > 0,
    staleTime: 30_000,
  });
  const now = Date.now();
  const eventsQuery = useQuery({
    queryKey: ['context-events', accountId],
    queryFn: () =>
      mailCommand('list_calendar_events', {
        accountId,
        start: new Date(now - 30 * 86_400_000).toISOString(),
        end: new Date(now + 30 * 86_400_000).toISOString(),
      }),
    staleTime: 60_000,
  });

  const options = useMemo(() => {
    const list: (PickedContext & { group: string; key: string })[] = [];
    for (const summary of (mailQuery.data?.items ?? []).slice(0, 5)) {
      list.push({
        key: `mail:${summary.id}`,
        group: t('Mail'),
        kind: 'conversation',
        id: summary.id,
        label: summary.subject,
        sublabel: summary.participants[0]?.name ?? summary.preview,
      });
    }
    for (const person of (peopleQuery.data?.people ?? []).slice(0, 5)) {
      list.push({
        key: `person:${person.email}`,
        group: t('People'),
        kind: 'person',
        id: person.email,
        label: person.name || person.email,
        sublabel: person.email,
      });
    }
    const events = (eventsQuery.data?.events ?? [])
      .filter((event) => !trimmed || `${event.title} ${event.location ?? ''}`.toLowerCase().includes(trimmed.toLowerCase()))
      .slice(0, 5);
    for (const event of events) {
      list.push({
        key: `event:${event.id}`,
        group: t('Events'),
        kind: 'event',
        id: event.id,
        label: event.title,
        sublabel: new Date(event.start).toLocaleString(),
      });
    }
    return list;
  }, [mailQuery.data, peopleQuery.data, eventsQuery.data, t, trimmed]);

  useEffect(() => {
    setActive(0);
  }, [options.length, query]);

  const groups = useMemo(() => {
    const map = new Map<string, typeof options>();
    for (const option of options) {
      const list = map.get(option.group) ?? [];
      list.push(option);
      map.set(option.group, list);
    }
    return [...map.entries()];
  }, [options]);

  const flat = groups.flatMap(([, list]) => list);
  const pick = (option: (typeof flat)[number] | undefined) => {
    if (!option) return;
    onPick({ kind: option.kind, id: option.id, label: option.label, sublabel: option.sublabel });
  };

  return (
    <div
      role="dialog"
      aria-label={t('Add context')}
      className="absolute bottom-full start-0 z-40 mb-1 w-[320px] max-w-full overflow-hidden rounded-xl border border-border-default-secondary bg-surface-default-primary shadow-popover"
    >
      <div className="flex items-center gap-2 border-b border-border-default-secondary px-2.5 py-1.5">
        <Search className="size-3.5 shrink-0 text-content-default-secondary" aria-hidden="true" />
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'ArrowDown') {
              event.preventDefault();
              setActive((current) => Math.min(Math.max(0, flat.length - 1), current + 1));
            } else if (event.key === 'ArrowUp') {
              event.preventDefault();
              setActive((current) => Math.max(0, current - 1));
            } else if (event.key === 'Enter') {
              event.preventDefault();
              pick(flat[active]);
            } else if (event.key === 'Escape') {
              event.preventDefault();
              onClose();
            } else if (event.key === 'Backspace' && query === '') {
              onBackspaceEmpty();
            }
          }}
          placeholder={t('Search mail, people or events')}
          aria-label={t('Search mail, people or events')}
          className="h-8 min-w-0 flex-1 border-0 bg-transparent text-sm outline-none placeholder:text-content-default-tertiary"
        />
      </div>
      <div className="max-h-[320px] overflow-y-auto p-1">
        {trimmed.length === 0 ? (
          <div className="px-2 py-3 text-xs text-content-default-secondary">{t('Type to search mail, people or events')}</div>
        ) : null}
        {groups.map(([group, list]) => (
          <div key={group}>
            <div className="px-2 pb-0.5 pt-1.5 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{group}</div>
            {list.map((option) => {
              const index = flat.indexOf(option);
              const Icon = option.kind === 'person' ? UserIcon : option.kind === 'event' ? CalendarDays : Mail;
              return (
                <button
                  key={option.key}
                  type="button"
                  onMouseEnter={() => setActive(index)}
                  onClick={() => pick(option)}
                  className={cn(
                    'flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-start text-sm',
                    index === active ? 'bg-surface-selected text-content-brand-on-secondary' : 'hover:bg-surface-hover',
                  )}
                >
                  <Icon className="size-3.5 shrink-0" aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate">{option.label}</span>
                  {option.sublabel ? <span className="max-w-[120px] shrink-0 truncate text-2xs text-content-default-secondary">{option.sublabel}</span> : null}
                </button>
              );
            })}
          </div>
        ))}
        {trimmed.length > 0 && !mailQuery.isLoading && !peopleQuery.isLoading && flat.length === 0 ? (
          <div className="px-3 py-4 text-center text-xs text-content-default-secondary">{t('No results.')}</div>
        ) : null}
      </div>
    </div>
  );
}
