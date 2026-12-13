import { CheckCircle2, Copy, RotateCcw, User } from 'lucide-react';
import { useState } from 'react';
import type { AgentMessage } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';
import { Reasoning, ToolLine } from './tool-line';
import { Markdown } from './markdown';

export function ChatMessage({
  message,
  onRetry,
  onApprovalReview,
  approvalState,
  streaming = false,
}: {
  message: AgentMessage;
  onRetry?: () => void;
  onApprovalReview?: (approvalId: string) => void;
  approvalState?: 'pending' | 'approved' | 'denied';
  /** This message is still being written. Only its last part is growing. */
  streaming?: boolean;
}) {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  const user = message.role === 'user';
  const text = message.parts.filter((part) => part.type === 'text').map((part) => part.text).join('\n\n');

  if (user) {
    return (
      <div className="flex justify-end">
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
            <Markdown streaming={growing}>{part.text}</Markdown>
          </div>
        );
      })}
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
