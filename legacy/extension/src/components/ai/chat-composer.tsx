import { ArrowUp, Square } from 'lucide-react';
import {
  useEffect,
  useRef,
  type KeyboardEvent,
} from 'react';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { ContextMeter } from './context-meter';

export function ChatComposer({
  value,
  onChange,
  onSend,
  onStop,
  streaming,
  disabled,
  usedTokens,
  contextWindow,
  modelName,
  totalTokens,
  reportedCost,
}: {
  value: string;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
  streaming: boolean;
  disabled?: boolean;
  usedTokens: number;
  contextWindow?: number;
  modelName: string;
  totalTokens?: number;
  reportedCost?: number;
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
    if (!value.trim() || streaming || disabled) return;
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
        <textarea
          ref={textareaRef}
          data-slot="composer-input"
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={onKeyDown}
          dir={inputDirection}
          rows={1}
          placeholder={t('Message the assistant…')}
          aria-label={t('Message the assistant…')}
          className="max-h-[152px] min-h-[48px] w-full resize-none bg-transparent px-3.5 pb-2 pt-3 font-content text-[14.5px] leading-relaxed text-content-default-primary outline-none placeholder:text-content-default-tertiary"
        />

        <div className="flex items-center gap-1.5 px-2 pb-2">
          <div className="ms-auto flex items-center gap-1.5">
            <ContextMeter
              usedTokens={usedTokens}
              contextWindow={contextWindow}
              modelName={modelName}
              totalTokens={totalTokens}
              reportedCost={reportedCost}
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
                disabled={!value.trim() || disabled}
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
        {streaming ? t('The assistant is replying.') : t('Enter to send · Shift+Enter for a new line')}
      </p>
    </div>
  );
}
