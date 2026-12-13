import { useState } from 'react';
import {
  AlertCircle,
  CalendarDays,
  Check,
  ChevronDown,
  Clock,
  FileText,
  Folder,
  Loader2,
  MailOpen,
  Paperclip,
  PenLine,
  Search,
  Send,
  ShieldCheck,
  Tag,
  Trash2,
  Users,
  Wrench,
} from 'lucide-react';
import type { ToolLine as ToolLineType } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';

const icons: Record<string, typeof Search> = {
  search_mail: Search,
  read_message: MailOpen,
  list_folders: Folder,
  list_messages: MailOpen,
  find_people: Users,
  read_attachment: Paperclip,
  save_draft: PenLine,
  send_mail: Send,
  move_messages: Folder,
  delete_messages: Trash2,
  categorize_messages: Tag,
  list_calendar_events: CalendarDays,
  create_event: CalendarDays,
  approve: ShieldCheck,
};

export function ToolLine({ tool, onRetry }: { tool: ToolLineType; onRetry?: () => void }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const Icon = icons[tool.name] ?? FileText;
  const hasDetails = tool.input.length > 0 || tool.output.length > 0 || tool.error;
  return (
    <div
      className={cn(
        'group/tool overflow-hidden rounded-xl border bg-surface-default-primary',
        tool.status === 'error' ? 'border-content-negative-primary/35 bg-surface-negative-secondary/25' : 'border-border-default-secondary',
      )}
    >
      <button
        type="button"
        disabled={!hasDetails}
        onClick={() => hasDetails && setOpen((current) => !current)}
        aria-expanded={open}
        className={cn('flex min-h-9 w-full items-center gap-2.5 px-2.5 text-start', hasDetails && 'hover:bg-surface-hover', !hasDetails && 'cursor-default')}
      >
        <span
          className={cn(
            'flex size-6 shrink-0 items-center justify-center rounded-md',
            tool.status === 'error'
              ? 'bg-surface-negative-secondary text-content-negative-primary'
              : tool.status === 'running'
                ? 'bg-surface-brand-secondary text-content-brand-primary'
                : 'bg-surface-default-secondary text-content-default-secondary',
          )}
        >
          {tool.status === 'running' ? <Loader2 className="size-3.5 animate-spin" /> : tool.status === 'error' ? <AlertCircle className="size-3.5" /> : <Icon className="size-3.5" />}
        </span>
        <span className="min-w-0 flex-1 text-xs">
          <span className="font-medium text-content-default-primary" dir={detectDirection(tool.label)}>{tool.label}</span>
          {tool.summary ? <span className="text-content-default-secondary" dir={detectDirection(tool.summary)}> · {tool.summary}</span> : null}
        </span>
        {tool.status === 'error' ? <span className="text-2xs font-medium text-content-negative-primary">{t('Try again')}</span> : null}
        {hasDetails ? <ChevronDown className={cn('size-3.5 shrink-0 text-content-default-secondary transition-transform', open && 'rotate-180')} /> : null}
      </button>
      {open ? (
        <div className="border-t border-border-default-secondary px-3 py-2.5">
          {tool.error ? (
            <div className="mb-2 flex items-start gap-2 rounded-lg bg-surface-negative-secondary px-2 py-1.5 text-xs text-content-negative-on-secondary">
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
              <span dir={detectDirection(tool.error)}>{tool.error}</span>
            </div>
          ) : null}
          {tool.input.length > 0 ? <DetailRows title={t('Details')} rows={tool.input} /> : null}
          {tool.output.length > 0 ? <DetailRows title={t('Result')} rows={tool.output} /> : null}
          {tool.status === 'error' && onRetry ? (
            <Button variant="outline" size="sm" className="mt-2" onClick={onRetry}>{t('Try again')}</Button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function DetailRows({ title, rows }: { title: string; rows: { label: string; value: string }[] }) {
  return (
    <div className="mb-2 last:mb-0">
      <div className="mb-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{title}</div>
      <dl className="space-y-1">
        {rows.map((row) => (
          <div key={`${row.label}-${row.value}`} className="grid grid-cols-[110px_1fr] gap-2 text-xs">
            <dt className="truncate text-content-default-secondary">{row.label}</dt>
            <dd className="min-w-0 whitespace-pre-wrap break-words text-content-default-primary" dir={detectDirection(row.value)}>{row.value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export function Reasoning({ text, durationMs, streaming = false }: { text: string; durationMs: number; streaming?: boolean }) {
  const { t, number } = useI18n();
  const [toggled, setToggled] = useState<boolean | null>(null);
  // Thinking is visible while it happens, then folds away unless the user opened it.
  const open = toggled ?? streaming;
  const setOpen = (update: (current: boolean) => boolean) => setToggled(update(open));
  return (
    <div className="rounded-lg border border-border-default-secondary bg-surface-default-primary">
      <button type="button" onClick={() => setOpen((current) => !current)} className="flex h-8 w-full items-center gap-1.5 px-2 text-start text-xs text-content-default-secondary hover:bg-surface-hover">
        <span className={cn('size-1.5 rounded-full bg-content-ai-primary', streaming && 'animate-pulse')} aria-hidden="true" />
        {streaming ? t('Thinking…') : durationMs >= 1000 ? t('Thought for {seconds} s', { seconds: number(Math.round(durationMs / 1000)) }) : t('Thought')}
        <ChevronDown className={cn('ms-auto size-3.5 transition-transform', open && 'rotate-180')} />
      </button>
      {open ? (
        <p className="max-h-40 overflow-y-auto whitespace-pre-wrap border-t border-border-default-secondary px-3 py-2 text-xs leading-relaxed text-content-default-secondary" dir={detectDirection(text)}>
          {text}
        </p>
      ) : null}
    </div>
  );
}

export function ContextMeter({ used, total, estimated = false }: { used: number; total?: number; estimated?: boolean }) {
  const { t, percent, compactNumber } = useI18n();
  const known = typeof total === 'number' && total > 0;
  const ratio = known ? Math.min(1, used / total) : 0;
  const circumference = 2 * Math.PI * 6;
  const tone = ratio >= 0.9 ? 'var(--content-negative-primary)' : ratio >= 0.75 ? 'var(--content-warning-primary)' : 'var(--content-ai-primary)';
  const label = known
    ? t('{used} of {total} tokens', { used: compactNumber(used), total: compactNumber(total) })
    : t('{used} tokens', { used: compactNumber(used) });
  const title = `${t('Context used')}: ${estimated ? t('about {value}', { value: label }) : label}`;
  return (
    <span role="img" aria-label={title} className="inline-flex items-center gap-1.5 text-2xs text-content-default-secondary" title={title}>
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="6" fill="none" stroke="var(--border-default-secondary)" strokeWidth="2" />
        {known ? (
          <circle
            cx="8"
            cy="8"
            r="6"
            fill="none"
            stroke={tone}
            strokeWidth="2"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={circumference * (1 - ratio)}
            transform="rotate(-90 8 8)"
            className="transition-[stroke-dashoffset] duration-300"
          />
        ) : null}
      </svg>
      <span>{known ? `${estimated ? '~' : ''}${percent(ratio)}` : `${estimated ? '~' : ''}${compactNumber(used)}`}</span>
    </span>
  );
}

export function StatusIcon() {
  return <Check className="size-3.5 text-content-positive-primary" />;
}

export { Clock, Wrench };
