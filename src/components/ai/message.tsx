import {
  Check,
  Copy,
  RotateCcw,
  Sparkles,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import type { ChatMessage, ToolCall } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection, useLockedDirection } from '@/i18n/direction';
import { copyText } from '@/lib/clipboard';
import { cn } from '@/lib/utils';
import { AssistantAvatar } from '@/components/brand/brand-mark';
import { Button } from '@/components/ui/button';
import { Tooltip } from '@/components/ui/tooltip';
import { ApprovalCard } from './approval-card';
import { Markdown } from './markdown';
import { Reasoning } from './reasoning';
import { ToolLine } from './tool-line';
import { MailChip } from './mail-chip';

export function Message({
  message,
  streaming,
  isLast,
  onRetry,
  onApprove,
  onDeny,
  onToolRetry,
}: {
  message: ChatMessage;
  streaming: boolean;
  isLast: boolean;
  onRetry?: () => void;
  onApprove?: (messageId: string, approvalId: string) => void;
  onDeny?: (messageId: string, approvalId: string) => void;
  onToolRetry?: (tool: ToolCall) => void;
}) {
  const { t } = useI18n();

  if (message.role === 'user') {
    const text = message.parts
      .filter((part) => part.type === 'text')
      .map((part) => (part.type === 'text' ? part.text : ''))
      .join('\n');
    const direction = detectDirection(text);

    return (
      <div className="flex flex-col items-end gap-1">
        <div
          dir={direction}
          className={cn(
            'max-w-[86%] rounded-2xl rounded-ee-md bg-surface-brand-primary px-3.5 py-2.5 text-start font-content text-[14.5px] leading-relaxed text-content-brand-on-primary',
          )}
        >
          <p className="whitespace-pre-wrap break-words">{text}</p>
        </div>
        <span className="pe-1 text-[10px] text-content-default-secondary">
          <MessageTime value={message.createdAt} />
        </span>
      </div>
    );
  }

  return (
    <div className="flex items-start gap-2.5">
      <AssistantAvatar
        className={cn(
          'mt-0.5',
          streaming && 'ring-2 ring-surface-brand-secondary ring-offset-2 ring-offset-surface-default-primary',
        )}
      />
      <div className="min-w-0 flex-1 space-y-2">
        <AssistantParts
          message={message}
          streaming={streaming}
          onApprove={onApprove}
          onDeny={onDeny}
          onToolRetry={onToolRetry}
        />

        {message.citations && message.citations.length > 0 ? (
          <div className="border-t border-border-default-secondary pt-2.5">
            <p className="mb-1.5 text-[10px] font-medium uppercase tracking-[0.08em] text-content-default-secondary">
              {t('Mail references')}
            </p>
            <div className="flex flex-wrap gap-1.5">
              {message.citations.map((mail) => (
                <MailChip key={mail.id} mail={mail} />
              ))}
            </div>
          </div>
        ) : null}

        {!streaming ? (
          <AssistantFooter
            message={message}
            isLast={isLast}
            onRetry={onRetry}
          />
        ) : null}
      </div>
    </div>
  );
}

function AssistantParts({
  message,
  streaming,
  onApprove,
  onDeny,
  onToolRetry,
}: {
  message: ChatMessage;
  streaming: boolean;
  onApprove?: (messageId: string, approvalId: string) => void;
  onDeny?: (messageId: string, approvalId: string) => void;
  onToolRetry?: (tool: ToolCall) => void;
}) {
  const { t } = useI18n();
  const textParts = message.parts.filter((part) => part.type === 'text');
  const latestText =
    textParts.length > 0 && textParts[textParts.length - 1]?.type === 'text'
      ? (textParts[textParts.length - 1] as { type: 'text'; text: string }).text
      : '';
  const direction = useLockedDirection(latestText, streaming);
  const empty = message.parts.length === 0;

  if (empty && streaming) {
    return <ThinkingShimmer label={t('Thinking…')} />;
  }

  return (
    <>
      {message.parts.map((part, index) => {
        if (part.type === 'reasoning') {
          return (
            <Reasoning
              key={`reasoning-${index}`}
              text={part.text}
              seconds={part.seconds}
            />
          );
        }

        if (part.type === 'tools') {
          return (
            <div key={`tools-${index}`} className="space-y-1.5">
              {part.tools.map((tool) => (
                <ToolLine key={tool.id} tool={tool} onRetry={onToolRetry} />
              ))}
            </div>
          );
        }

        if (part.type === 'text') {
          if (!part.text && streaming) {
            return <ThinkingShimmer key={`text-${index}`} label={t('Thinking…')} />;
          }
          return (
            <div
              key={`text-${index}`}
              dir={streaming ? direction : undefined}
              aria-live={streaming ? 'polite' : undefined}
              aria-busy={streaming || undefined}
            >
              <Markdown streaming={streaming}>{part.text}</Markdown>
            </div>
          );
        }

        if (part.type === 'approval') {
          return (
            <ApprovalCard
              key={`approval-${index}`}
              approval={part.approval}
              onApprove={(approval) =>
                onApprove?.(message.id, approval.id)
              }
              onDeny={(approval) => onDeny?.(message.id, approval.id)}
            />
          );
        }

        return null;
      })}

      {streaming ? <StreamingCaret /> : null}
    </>
  );
}

function StreamingCaret() {
  return (
    <span
      aria-hidden="true"
      className="inline-block size-1.5 animate-[blink_1.1s_steps(1)_infinite] rounded-full bg-content-brand-primary align-middle"
    />
  );
}

function ThinkingShimmer({ label }: { label: string }) {
  return (
    <div className="flex items-center gap-2.5 py-1 text-[12.5px] text-content-default-secondary" role="status">
      <Sparkles className="size-3.5 animate-pulse text-content-brand-primary" aria-hidden="true" />
      <span>{label}</span>
      <span className="flex items-center gap-1" aria-hidden="true">
        <span className="size-1 animate-pulse rounded-full bg-content-default-tertiary [animation-delay:0ms]" />
        <span className="size-1 animate-pulse rounded-full bg-content-default-tertiary [animation-delay:140ms]" />
        <span className="size-1 animate-pulse rounded-full bg-content-default-tertiary [animation-delay:280ms]" />
      </span>
    </div>
  );
}

function AssistantFooter({
  message,
  isLast,
  onRetry,
}: {
  message: ChatMessage;
  isLast: boolean;
  onRetry?: () => void;
}) {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  const text = useMemo(
    () =>
      message.parts
        .filter((part) => part.type === 'text')
        .map((part) => (part.type === 'text' ? part.text : ''))
        .join('\n\n'),
    [message.parts],
  );

  const handleCopy = async () => {
    if (await copyText(text)) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    }
  };

  return (
    <div className="flex min-h-7 items-center gap-1">
      <span className="me-1 text-[10px] text-content-default-secondary">
        <MessageTime value={message.createdAt} />
      </span>
      <Tooltip content={copied ? t('Copied') : t('Copy response')}>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          onClick={() => void handleCopy()}
          aria-label={t('Copy response')}
          className="size-7"
        >
          {copied ? (
            <Check className="size-3.5" aria-hidden="true" />
          ) : (
            <Copy className="size-3.5" aria-hidden="true" />
          )}
        </Button>
      </Tooltip>
      {isLast && onRetry ? (
        <Tooltip content={t('Regenerate response')}>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onRetry}
            aria-label={t('Regenerate response')}
            className="size-7"
          >
            <RotateCcw className="size-3.5" aria-hidden="true" />
          </Button>
        </Tooltip>
      ) : null}
    </div>
  );
}

function MessageTime({ value }: { value: number }) {
  const { time } = useI18n();
  return <time dateTime={new Date(value).toISOString()}>{time(value)}</time>;
}
