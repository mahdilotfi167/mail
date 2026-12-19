import { CalendarDays, CheckCircle2, Copy, Layers, Mail, Paperclip, RotateCcw, User } from 'lucide-react';
import { useState } from 'react';
import type { AgentMessage, ContextChip, RefInfo } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';
import { Reasoning, ToolLine } from './tool-line';
import { Markdown } from './markdown';
import { CitationChip, citedRefs } from './citation-chip';

function contextIcon(kind: ContextChip['kind']) {
  if (kind === 'person') return User;
  if (kind === 'event') return CalendarDays;
  if (kind === 'attachment') return Paperclip;
  if (kind === 'message' || kind === 'conversation') return Mail;
  return Layers;
}

function StoredContextChips({ chips, refs }: { chips: ContextChip[]; refs?: Record<string, RefInfo> }) {
  const { t } = useI18n();
  if (chips.length === 0) return null;
  return (
    <div className="mb-1 flex flex-wrap justify-end gap-1" aria-label={t('Attached context')}>
      {chips.map((chip) => {
        const info = refs?.[chip.ref];
        if (info) {
          return <CitationChip key={`${chip.ref}-${chip.label}`} refId={chip.ref} info={info} unavailable={chip.state === 'unavailable'} />;
        }
        const Icon = contextIcon(chip.kind);
        return (
          <span
            key={`${chip.ref}-${chip.label}`}
            className={cn(
              'inline-flex h-6 max-w-[240px] items-center gap-1 rounded-full border border-border-default-secondary bg-surface-default-primary px-2 text-2xs text-content-default-primary',
              chip.state === 'unavailable' && 'line-through opacity-60',
            )}
            title={chip.label}
          >
            <Icon className="size-3 shrink-0" aria-hidden="true" />
            <bdi className="truncate" dir="auto">{chip.label}</bdi>
          </span>
        );
      })}
    </div>
  );
}

export function ChatMessage({
  message,
  onRetry,
  onApprovalReview,
  approvalState,
  streaming = false,
  refs,
}: {
  message: AgentMessage;
  onRetry?: () => void;
  onApprovalReview?: (approvalId: string) => void;
  approvalState?: 'pending' | 'approved' | 'denied';
  /** This message is still being written. Only its last part is growing. */
  streaming?: boolean;
  refs?: Record<string, RefInfo>;
}) {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  const user = message.role === 'user';
  const text = message.parts
    .filter((part): part is { type: 'text'; text: string } => part.type === 'text')
    .map((part) => part.text)
    .join('\n\n');
  const contextChips = message.parts.flatMap((part) => (part.type === 'context' ? part.items : []));
  const sources = !user ? citedRefs(text, refs) : [];

  if (user) {
    return (
      <div className="flex flex-col items-end gap-1">
        <StoredContextChips chips={contextChips} refs={refs} />
        <div
          className="max-w-[88%] rounded-2xl rounded-ee-md bg-surface-default-secondary px-3 py-2 text-sm leading-relaxed text-content-default-primary"
          dir={detectDirection(message.text ?? '')}
        >
          {message.text}
        </div>
      </div>
    );
  }

  return (
    <article className="group/message space-y-2">
      {message.parts.map((part, index) => {
        const growing = streaming && index === message.parts.length - 1;
        if (part.type === 'reasoning') return <Reasoning key={`r-${index}`} text={part.text} durationMs={part.durationMs} streaming={growing} />;
        if (part.type === 'tool') return <ToolLine key={part.tool.id} tool={part.tool} />;
        if (part.type === 'context') return null;
        if (part.type === 'approval') {
          if (approvalState === 'pending' || approvalState === undefined) {
            return (
              <div key={`a-${index}`} className="rounded-xl border border-border-brand-primary bg-surface-default-primary p-3">
                <div className="flex items-center gap-2">
                  <span className="flex size-7 items-center justify-center rounded-lg bg-surface-brand-secondary text-content-brand-primary">
                    <CheckCircle2 className="size-4" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-medium">{t('Waiting for your approval')}</div>
                    <div className="text-2xs text-content-default-secondary">{t('Review the exact action before approving.')}</div>
                  </div>
                  <Button size="sm" variant="soft" onClick={() => onApprovalReview?.(part.approvalId)}>{t('Review')}</Button>
                </div>
              </div>
            );
          }
          return (
            <div key={`a-${index}`} className="flex items-center gap-2 rounded-xl border border-border-default-secondary bg-surface-default-primary px-3 py-2">
              <CheckCircle2 className={cn('size-4', approvalState === 'approved' ? 'text-content-positive-primary' : 'text-content-default-secondary')} />
              <span className="text-xs font-medium">{approvalState === 'approved' ? t('Approved by you') : t('Denied by you')}</span>
            </div>
          );
        }
        return (
          <div key={`t-${index}`} className="text-base leading-relaxed text-content-default-primary">
            <Markdown streaming={growing} refs={refs}>{part.text}</Markdown>
          </div>
        );
      })}
      {sources.length >= 3 && !streaming && refs ? (
        <details className="rounded-lg border border-border-default-secondary bg-surface-default-primary/50 px-2 py-1">
          <summary className="cursor-pointer text-2xs text-content-default-secondary">
            {t('Sources ({count})', { count: sources.length })}
          </summary>
          <div className="mt-1 flex flex-wrap gap-1">
            {sources.map((refId) => {
              const info = refs[refId];
              return info ? <CitationChip key={refId} refId={refId} info={info} /> : null;
            })}
          </div>
        </details>
      ) : null}
      {text && !streaming ? (
        <div className="flex items-center gap-0.5 opacity-0 transition-opacity group-hover/message:opacity-100">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              void navigator.clipboard?.writeText(text);
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1200);
            }}
          >
            <Copy className="size-3.5" /> {copied ? t('Copied') : t('Copy')}
          </Button>
          {onRetry ? <Button variant="ghost" size="sm" onClick={onRetry}><RotateCcw className="size-3.5" /> {t('Retry')}</Button> : null}
        </div>
      ) : null}
    </article>
  );
}
