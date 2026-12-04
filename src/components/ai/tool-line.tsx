import {
  AlertCircle,
  Archive,
  CalendarDays,
  Check,
  ChevronDown,
  Loader2,
  MailOpen,
  PencilLine,
  Search,
  Users,
} from 'lucide-react';
import { Collapsible as CollapsiblePrimitive } from 'radix-ui';
import { useState } from 'react';
import type { ToolCall } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';

const TOOL_ICONS: Record<string, typeof Search> = {
  search_mail: Search,
  read_message: MailOpen,
  read_conversation: MailOpen,
  list_calendar: CalendarDays,
  find_people: Users,
  create_draft: PencilLine,
  send_message: PencilLine,
  move_messages: Archive,
  delete_messages: Archive,
  mark_read: Check,
};

export function ToolLine({
  tool,
  onRetry,
}: {
  tool: ToolCall;
  onRetry?: (tool: ToolCall) => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const Icon = TOOL_ICONS[tool.name] ?? Search;
  const hasDetails = tool.input.length > 0 || tool.output.length > 0 || tool.error;

  return (
    <CollapsiblePrimitive.Root
      open={open}
      onOpenChange={setOpen}
      className={cn(
        'group/tool overflow-hidden rounded-xl border transition-colors',
        tool.status === 'error'
          ? 'border-content-negative-primary/35 bg-surface-negative-secondary/35'
          : 'border-border-default-secondary bg-surface-default-primary',
      )}
    >
      <CollapsiblePrimitive.Trigger
        type="button"
        disabled={!hasDetails}
        className={cn(
          'flex min-h-11 w-full items-center gap-2.5 px-2.5 text-start transition-colors',
          hasDetails && 'hover:bg-surface-default-secondary/70',
          !hasDetails && 'cursor-default',
        )}
      >
        <span
          className={cn(
            'flex size-7 shrink-0 items-center justify-center rounded-lg',
            tool.status === 'error'
              ? 'bg-surface-negative-secondary text-content-negative-primary'
              : tool.status === 'running'
                ? 'bg-surface-brand-secondary text-content-brand-primary'
                : 'bg-surface-default-secondary text-content-default-secondary',
          )}
        >
          {tool.status === 'running' ? (
            <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
          ) : tool.status === 'error' ? (
            <AlertCircle className="size-3.5" aria-hidden="true" />
          ) : (
            <Icon className="size-3.5" aria-hidden="true" />
          )}
        </span>

        <span className="min-w-0 flex-1">
          <span className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0 text-[12.5px] leading-snug">
            <span className="font-content font-medium text-content-default-primary" dir={detectDirection(tool.label)}>
              {tool.label}
            </span>
            {tool.summary ? (
              <span className="font-content text-content-default-secondary" dir={detectDirection(tool.summary)}>
                · {tool.summary}
              </span>
            ) : null}
          </span>
        </span>

        {tool.status === 'error' ? (
          <span className="shrink-0 text-[11px] font-medium text-content-negative-primary">
            {t('error')}
          </span>
        ) : null}

        {hasDetails ? (
          <ChevronDown
            className="size-3.5 shrink-0 text-content-default-secondary transition-transform group-data-[state=open]/tool:rotate-180"
            aria-hidden="true"
          />
        ) : null}
      </CollapsiblePrimitive.Trigger>

      <CollapsiblePrimitive.Content className="overflow-hidden">
        <div className="border-t border-border-default-secondary/70 px-3 py-3">
          {tool.error ? (
            <div className="mb-3 flex items-start gap-2 rounded-lg bg-surface-negative-secondary px-2.5 py-2 text-xs leading-relaxed text-content-negative-on-secondary">
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
              <span dir={detectDirection(tool.error)}>{tool.error}</span>
            </div>
          ) : null}

          <div className="grid gap-3 sm:grid-cols-2">
            {tool.input.length > 0 ? (
              <DetailList title={t('Input')} rows={tool.input} />
            ) : null}
            {tool.output.length > 0 ? (
              <DetailList title={t('Output')} rows={tool.output} />
            ) : null}
          </div>

          <div className="mt-3 flex items-center justify-between gap-2">
            <span className="font-mono text-[10px] text-content-default-secondary">
              {tool.duration ?? ''}
            </span>
            {tool.status === 'error' && onRetry && !tool.output.some((row) => row.value === 'execution-denied') ? (
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => onRetry(tool)}
              >
                {t('Retry')}
              </Button>
            ) : null}
          </div>
        </div>
      </CollapsiblePrimitive.Content>
    </CollapsiblePrimitive.Root>
  );
}

function DetailList({
  title,
  rows,
}: {
  title: string;
  rows: Array<{ label: string; value: string }>;
}) {
  return (
    <div className="min-w-0">
      <p className="mb-1.5 text-[10px] font-bold uppercase tracking-[0.08em] text-content-default-secondary">
        {title}
      </p>
      <dl className="space-y-1">
        {rows.map((row, index) => (
          <div
            key={`${row.label}-${index}`}
            className="grid grid-cols-[minmax(4rem,auto)_1fr] gap-2 text-[11.5px] leading-snug"
          >
            <dt className="font-content text-content-default-secondary">
              {row.label}
            </dt>
            <dd className="min-w-0 font-content text-content-default-primary" dir={detectDirection(row.value)}>
              {row.value}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
