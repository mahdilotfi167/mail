import { ArrowUp, Check, Mail, Paperclip, Square, X } from 'lucide-react';
import {
  useEffect,
  useRef,
  type KeyboardEvent,
} from 'react';
import type { MailRef } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { ContextMeter } from './context-meter';

export function ChatComposer({
  value,
  onChange,
  onSend,
  onStop,
  streaming,
  attachCurrent,
  onToggleAttach,
  currentMail,
  usedTokens,
  contextWindow,
  modelName,
}: {
  value: string;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
  streaming: boolean;
  attachCurrent: boolean;
  onToggleAttach: () => void;
  currentMail: MailRef;
  usedTokens: number;
  contextWindow: number;
  modelName: string;
}) {
  const { t, dir } = useI18n();
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, 152)}px`;
  }, [value]);

  const submit = () => {
    if (!value.trim() || streaming) return;
    onSend();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== 'Enter' || event.shiftKey) return;
    if (event.nativeEvent.isComposing) return;
    event.preventDefault();
    submit();
  };

  const inputDirection =
    value.trim().length === 0 ? dir : detectDirection(value);

  return (
    <div className="border-t border-border-default-secondary bg-surface-default-primary p-3">
      <div className="composer-shell rounded-2xl border border-border-default-primary bg-surface-default-primary">
        {attachCurrent ? (
          <div className="flex items-center gap-2 border-b border-border-default-secondary px-3 py-2">
            <Mail className="size-3.5 shrink-0 text-content-brand-primary" aria-hidden="true" />
            <span className="shrink-0 text-[10.5px] font-medium text-content-default-secondary">
              {t('Current email')}
            </span>
            <span
              className="min-w-0 flex-1 truncate rounded-full bg-surface-brand-secondary px-2 py-0.5 text-[10.5px] text-content-brand-on-secondary"
              dir={detectDirection(currentMail.subject)}
            >
              {currentMail.subject}
            </span>
            <button
              type="button"
              onClick={onToggleAttach}
              aria-label={t('Remove current email from context')}
              className="flex size-5 shrink-0 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary"
            >
              <X className="size-3" aria-hidden="true" />
            </button>
          </div>
        ) : null}

        <textarea
          ref={textareaRef}
          data-slot="composer-input"
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={onKeyDown}
          dir={inputDirection}
          rows={1}
          placeholder={t('Ask about your mail…')}
          aria-label={t('Ask about your mail…')}
          className="max-h-[152px] min-h-[48px] w-full resize-none bg-transparent px-3.5 pb-2 pt-3 font-content text-[14.5px] leading-relaxed text-content-default-primary outline-none placeholder:text-content-default-tertiary"
        />

        <div className="flex items-center gap-1.5 px-2 pb-2">
          <button
            type="button"
            onClick={onToggleAttach}
            aria-pressed={attachCurrent}
            className={cn(
              'inline-flex h-8 min-w-0 items-center gap-1.5 rounded-lg px-2 text-[10.5px] font-medium transition-colors',
              attachCurrent
                ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                : 'text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary',
            )}
            title={t('Attach current email')}
          >
            {attachCurrent ? (
              <Check className="size-3.5 shrink-0" aria-hidden="true" />
            ) : (
              <Paperclip className="size-3.5 shrink-0" aria-hidden="true" />
            )}
            <span className="max-w-32 truncate">{t('Current email')}</span>
          </button>

          <div className="ms-auto flex items-center gap-1.5">
            <ContextMeter
              usedTokens={usedTokens}
              contextWindow={contextWindow}
              modelName={modelName}
            />
            {streaming ? (
              <button
                type="button"
                onClick={onStop}
                aria-label={t('Stop generating')}
                title={t('Stop generating')}
                className="flex size-10 items-center justify-center rounded-[10px] border border-border-default-primary text-content-default-primary transition-colors hover:bg-surface-default-secondary"
              >
                <Square className="size-3.5 fill-current" aria-hidden="true" />
              </button>
            ) : (
              <button
                type="button"
                onClick={submit}
                disabled={!value.trim()}
                aria-label={t('Send')}
                title={t('Send')}
                className="flex size-10 items-center justify-center rounded-[10px] bg-surface-brand-primary text-content-brand-on-primary transition-[opacity,background-color] hover:bg-[color-mix(in_oklab,var(--surface-brand-primary)_90%,var(--content-default-primary))] disabled:opacity-40"
              >
                <ArrowUp className="size-4" data-mirror-rtl aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      </div>
      <p className="mt-1.5 px-1 text-[10px] text-content-default-secondary">
        {streaming ? t('The assistant is preparing an approval or a reply.') : t('Enter to send · Shift+Enter for a new line')}
      </p>
    </div>
  );
}
