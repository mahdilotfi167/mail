import {
  Languages,
  MailOpen,
  PenLine,
  Reply,
} from 'lucide-react';
import { useI18n } from '@/i18n/i18n';
import { SparkleDisc } from '@/components/brand/brand-mark';

export const SUGGESTIONS = [
  { icon: PenLine, label: 'Draft a professional email' },
  { icon: Reply, label: 'Help me reply to the open email' },
  { icon: MailOpen, label: 'Summarize my unread mail' },
  { icon: Languages, label: 'Translate the open email' },
] as const;

export function EmptyState({
  onSuggestion,
  disabled,
}: {
  onSuggestion: (prompt: string) => void;
  disabled?: boolean;
}) {
  const { t } = useI18n();

  return (
    <div className="flex h-full flex-col items-center justify-center px-4 py-8 text-center">
      <SparkleDisc />
      <h2 className="mt-5 max-w-xs text-balance text-lg font-bold leading-snug text-content-default-primary">
        {t('How can I help?')}
      </h2>
      <p className="mt-2 max-w-sm text-pretty text-[12.5px] leading-relaxed text-content-default-secondary">
        {t(
          'Ask a question, draft a reply, or paste text to summarize or translate.',
        )}
      </p>

      <div className="mt-6 grid w-full max-w-sm grid-cols-2 gap-2">
        {SUGGESTIONS.map((suggestion) => {
          const Icon = suggestion.icon;
          return (
            <button
              key={suggestion.label}
              type="button"
              disabled={disabled}
              onClick={() => onSuggestion(t(suggestion.label))}
              className="flex min-h-16 w-full items-start gap-2 rounded-xl border border-border-default-secondary bg-surface-default-primary px-3 py-2.5 text-start text-[11.5px] leading-snug text-content-default-primary transition-colors hover:border-border-default-primary hover:bg-surface-default-secondary"
            >
              <Icon
                className="mt-0.5 size-3.5 shrink-0 text-content-brand-primary"
                aria-hidden="true"
              />
              <span>{t(suggestion.label)}</span>
            </button>
          );
        })}
      </div>

      <p className="mt-8 max-w-xs text-[10.5px] leading-relaxed text-content-default-secondary">
        {t('Keep a signed-in Outlook tab open to use mailbox tools.')}
      </p>
    </div>
  );
}
