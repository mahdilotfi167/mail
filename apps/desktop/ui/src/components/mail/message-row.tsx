import {
  Archive,
  Flag,
  Mail,
  MailOpen,
  Paperclip,
  Sparkles,
  SquarePen,
  Tag,
  Trash2,
} from 'lucide-react';
import { useMemo } from 'react';
import type { ConversationSummary } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Checkbox } from '@/components/ui/checkbox';
import { IconButton } from '@/components/ui/icon-button';
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuSub, ContextMenuSubContent, ContextMenuSubTrigger, ContextMenuTrigger } from '@/components/ui/context-menu';
import { Tooltip } from '@/components/ui/tooltip';

const triageLabels: Record<NonNullable<ConversationSummary['aiTriage']>, string> = {
  'needs-reply': 'Needs reply',
  fyi: 'FYI',
  newsletter: 'Newsletter',
  notification: 'Notification',
  vip: 'VIP',
};

export function MessageRow({
  item,
  selected,
  cursor,
  compact,
  focused,
  onOpen,
  onSelect,
  onReply,
  onArchive,
  onDelete,
  onToggleRead,
  onFlag,
  onCategorize,
  onMove,
  onAskAi,
  allIds,
}: {
  item: ConversationSummary;
  selected: boolean;
  cursor?: boolean;
  compact: boolean;
  focused?: boolean;
  onOpen: () => void;
  onSelect: (mode: 'single' | 'toggle' | 'range') => void;
  onReply?: (kind: 'reply' | 'reply-all' | 'forward') => void;
  onArchive?: () => void;
  onDelete?: () => void;
  onToggleRead?: () => void;
  onFlag?: () => void;
  onCategorize?: () => void;
  onMove?: () => void;
  onAskAi?: () => void;
  allIds?: string[];
}) {
  const { t, listTime, list, number, bdi } = useI18n();
  const sender = item.participants[0];
  const unread = item.unreadCount > 0;
  const flagLabel = item.messageCount > 1
    ? t(item.flagged ? 'Clear newest flagged message' : 'Flag latest message')
    : t(item.flagged ? 'Clear flag' : 'Flag');
  const senderLabel = sender?.name ?? '';
  const categories = item.categories;
  const visibleCategories = categories.slice(0, 2);
  const extra = categories.length - visibleCategories.length;
  const categoryNames: Record<string, string> = { red: 'Finance', blue: 'Project', teal: 'Travel', purple: 'HR', gray: 'Newsletter', green: 'Personal', orange: 'Travel', yellow: 'FYI', pink: 'Family', brown: 'Work' };

  const time = useMemo(() => listTime(item.receivedAt), [item.receivedAt, listTime]);

  const actions = (compactCell: boolean) => (
    <div
      data-row-actions
      className={cn(
        'flex shrink-0 items-center justify-end gap-0.5 overflow-hidden opacity-0',
        'w-0 group-hover/row:w-auto group-hover/row:opacity-100 group-focus-within/row:w-auto group-focus-within/row:opacity-100',
        // Same inset as the date on the first line: its text ends 12.3px from the right
        // edge (pe-0.5 inside the pe-3 row padding) and sits 8px from the top, so the
        // box gets the same 12.3px on the right and 8px at the bottom.
        !compactCell && '-my-1 me-0.5 translate-y-[4px]',
      )}
    >
      {onArchive ? <Tooltip content={t('Archive')}><IconButton label={t('Archive')} size="xs" onClick={(event) => { event.stopPropagation(); onArchive(); }}><Archive /></IconButton></Tooltip> : null}
      {onDelete ? <Tooltip content={t('Delete')}><IconButton label={t('Delete')} size="xs" onClick={(event) => { event.stopPropagation(); onDelete(); }}><Trash2 /></IconButton></Tooltip> : null}
      {onToggleRead ? <Tooltip content={unread ? t('Mark read') : t('Mark unread')}><IconButton label={unread ? t('Mark read') : t('Mark unread')} size="xs" onClick={(event) => { event.stopPropagation(); onToggleRead(); }}>{unread ? <MailOpen /> : <Mail />}</IconButton></Tooltip> : null}
      {onFlag ? <Tooltip content={flagLabel}><IconButton label={flagLabel} size="xs" onClick={(event) => { event.stopPropagation(); onFlag(); }}><Flag className={cn(item.flagged && 'fill-content-negative-primary text-content-negative-primary')} /></IconButton></Tooltip> : null}
    </div>
  );

  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          id={`message-row-${item.id}`}
          role="option"
          aria-selected={selected}
          aria-current={focused ? 'true' : undefined}
          data-message-id={item.id}
          tabIndex={-1}
          draggable
          onDragStart={(event) => {
            const ids = selected ? (allIds ?? [item.id]) : [item.id];
            event.dataTransfer.setData('application/x-mailagent-message-ids', JSON.stringify(ids));
            event.dataTransfer.setData('text/plain', item.subject);
            event.dataTransfer.effectAllowed = 'copyMove';
          }}
          onClick={(event) => {
            if (event.metaKey || event.ctrlKey) onSelect('toggle');
            else if (event.shiftKey) onSelect('range');
            else {
              onSelect('single');
              onOpen();
            }
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter' || event.key === ' ') {
              event.preventDefault();
              onOpen();
            }
            if (event.code === 'KeyX') {
              event.preventDefault();
              onSelect('toggle');
            }
          }}
          className={cn(
            'group/row relative cursor-default border-b border-border-default-secondary outline-none transition-colors',
            selected ? 'bg-surface-selected row-selected-bar' : 'hover:bg-surface-hover',
            cursor && 'ring-2 ring-inset ring-focus-ring',
          )}
          style={{ height: compact ? '36px' : '76px' }}
        >
          {compact ? (
            <div className="grid h-full grid-cols-[16px_140px_minmax(0,1fr)_auto] items-center gap-2 px-3">
              <SelectCell unread={unread} selected={selected} onSelect={onSelect} />
              <div className="truncate text-sm" dir="auto">
                {item.draft ? <span className="font-medium text-content-negative-primary">{t('Draft')}</span> : (
                  <span className={cn(unread ? 'font-bold' : 'font-medium')}>{bdi(senderLabel)}{item.messageCount > 1 ? ` (${number(item.messageCount)})` : ''}</span>
                )}
              </div>
              <div className="min-w-0 truncate text-sm">
                <span className={cn(unread ? 'font-bold' : 'font-normal')} dir={detectDirection(item.subject)}>{bdi(item.subject)}</span>
                <span className="text-content-default-secondary" dir={detectDirection(item.preview)}> — {bdi(item.preview)}</span>
              </div>
              <div className="flex items-center justify-end">
                <RowIcons item={item} time={time} compact className="group-hover/row:hidden group-focus-within/row:hidden" />
                {actions(true)}
              </div>
            </div>
          ) : (
            <div className="flex h-full items-start gap-2 py-2 ps-3 pe-3">
              <div className="flex h-[60px] w-5 shrink-0 items-center justify-center">
                <SelectCell unread={unread} selected={selected} onSelect={onSelect} />
              </div>
              <Avatar name={senderLabel} email={sender?.email} size={32} stacked={item.messageCount > 1} className="mt-1" />
              <div className="flex min-w-0 flex-1 flex-col justify-center gap-0.5">
                <div className="flex items-center gap-1.5">
                  <span className={cn('min-w-0 truncate text-sm', unread ? 'font-bold' : 'font-medium')} dir={detectDirection(senderLabel)}>
                    {item.draft ? <span className="text-content-negative-primary">{t('Draft')}</span> : bdi(senderLabel)}
                    {!item.draft && item.messageCount > 1 ? <span className="text-content-default-secondary"> ({number(item.messageCount)})</span> : null}
                  </span>
                  <span className="ms-auto flex shrink-0 items-center gap-1.5 pe-0.5">
                    {item.hasAttachments ? <Paperclip className="size-3.5 text-content-default-secondary" aria-label={t('Has attachments')} /> : null}
                    {item.flagged ? <Flag className="size-3.5 fill-content-negative-primary text-content-negative-primary" aria-label={t('Flagged')} /> : null}
                    {item.importance === 'high' ? <span className="text-xs font-bold text-content-negative-primary" aria-label={t('Important')}>!</span> : null}
                    <span className="text-xs text-content-default-secondary tabular">{time}</span>
                  </span>
                </div>
                <div className={cn('truncate text-sm', unread ? 'font-bold' : 'font-normal')} dir={detectDirection(item.subject)}>
                  {bdi(item.subject)}
                </div>
                <div className="flex h-4 min-w-0 items-center gap-1.5">
                  <div className="flex min-w-0 flex-1 items-center gap-1.5">
                    <span className="min-w-0 flex-1 truncate text-xs text-content-default-secondary" dir={detectDirection(item.preview)}>{bdi(item.preview)}</span>
                    {visibleCategories.map((color) => (
                      <span key={color} className="inline-flex h-4 shrink-0 items-center gap-1 rounded-full px-1.5 text-2xs font-medium" style={{ background: `var(--cat-${color}-tint)`, color: `var(--cat-${color}-text)` }}>
                        <span className="size-1 rounded-full" style={{ background: `var(--cat-${color}-solid)` }} aria-hidden="true" />
                        {t(categoryNames[color] ?? 'Category')}
                      </span>
                    ))}
                    {extra > 0 ? <span className="shrink-0 text-2xs text-content-default-secondary">+{extra}</span> : null}
                    {item.aiTriage ? <Badge tone="ai" icon={<Sparkles className="size-2.5" />} className="h-4 px-1 text-2xs">{t(triageLabels[item.aiTriage])}</Badge> : null}
                  </div>
                  {actions(false)}
                </div>
              </div>
            </div>
          )}
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent>
        <ContextMenuItem icon={<Mail />} onSelect={onOpen}>{t('Open')}</ContextMenuItem>
        <ContextMenuItem icon={<SquarePen />} onSelect={() => onReply?.('reply')}>{t('Reply')}</ContextMenuItem>
        <ContextMenuItem onSelect={() => onReply?.('reply-all')}>{t('Reply all')}</ContextMenuItem>
        <ContextMenuItem onSelect={() => onReply?.('forward')}>{t('Forward')}</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuItem icon={unread ? <MailOpen /> : <Mail />} onSelect={onToggleRead}>{unread ? t('Mark as read') : t('Mark as unread')}</ContextMenuItem>
        {onFlag ? <ContextMenuItem icon={<Flag />} onSelect={onFlag}>{flagLabel}</ContextMenuItem> : null}
        <ContextMenuSub>
          <ContextMenuSubTrigger>{t('Categorize')}</ContextMenuSubTrigger>
          <ContextMenuSubContent>
            {['Finance', 'Project', 'Travel', 'HR'].map((name) => <ContextMenuItem key={name} onSelect={onCategorize} icon={<Tag />}>{t(name)}</ContextMenuItem>)}
          </ContextMenuSubContent>
        </ContextMenuSub>
        <ContextMenuItem icon={<Archive />} onSelect={onArchive}>{t('Archive')}</ContextMenuItem>
        <ContextMenuItem icon={<Trash2 />} destructive onSelect={onDelete}>{t('Delete')}</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuItem icon={<Sparkles />} onSelect={onAskAi}>{t('Ask AI about this message')}</ContextMenuItem>
        <ContextMenuItem onSelect={() => document.dispatchEvent(new CustomEvent('mailagent:summarize', { detail: item.id }))}>{t('Summarize')}</ContextMenuItem>
        <ContextMenuItem onSelect={() => document.dispatchEvent(new CustomEvent('mailagent:open-window', { detail: item.id }))}>{t('Open in new window')}</ContextMenuItem>
        <ContextMenuItem onSelect={() => document.dispatchEvent(new CustomEvent('mailagent:view-source', { detail: item.id }))}>{t('View source')}</ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}

function SelectCell({ unread, selected, onSelect }: { unread: boolean; selected: boolean; onSelect: (mode: 'single' | 'toggle') => void }) {
  return (
    <span className="relative flex size-6 items-center justify-center">
      {unread ? <span className={cn('absolute size-2 rounded-full bg-surface-brand-primary transition-opacity', selected ? 'opacity-0' : 'group-hover/row:opacity-0')} aria-label="Unread" /> : null}
      <span className={cn('absolute transition-opacity', selected ? 'opacity-100' : 'opacity-0 group-hover/row:opacity-100')}>
        <Checkbox
          checked={selected}
          onClick={(event) => {
            event.stopPropagation();
            onSelect('toggle');
          }}
          aria-label="Select"
        />
      </span>
    </span>
  );
}

function RowIcons({ item, time, compact, className }: { item: ConversationSummary; time: string; compact?: boolean; className?: string }) {
  return (
    <span className={cn('flex shrink-0 items-center gap-1.5', className)}>
      {item.hasAttachments ? <Paperclip className="size-3.5 text-content-default-secondary" /> : null}
      {item.flagged ? <Flag className="size-3.5 fill-content-negative-primary text-content-negative-primary" /> : null}
      {item.aiTriage ? <Sparkles className="size-3.5 text-content-ai-primary" /> : null}
      <span className={cn('text-xs text-content-default-secondary tabular', compact ? 'w-10 text-end' : '')}>{time}</span>
    </span>
  );
}
