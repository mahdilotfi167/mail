import {
  CalendarDays,
  Inbox,
  Languages,
  MailOpen,
  PenLine,
  Reply,
  Sparkles,
} from 'lucide-react';
import { SECONDARY_SUGGESTIONS, SUGGESTIONS } from '@/demo/mock-data';
import { useI18n } from '@/i18n/i18n';
import { SparkleDisc } from '@/components/brand/brand-mark';

const ICONS = {
  inbox: Inbox,
  reply: Reply,
  pen: PenLine,
  calendar: CalendarDays,
  languages: Languages,
  mail: MailOpen,
} as const;

export function EmptyState({
  onSuggestion,
}: {
  onSuggestion: (prompt: string) => void;
}) {
  const { t, language } = useI18n();
  const secondary =
    language === 'fa'
      ? ['Summarize in English', 'Translate this email']
      : SECONDARY_SUGGESTIONS;

  return (
    <div className="flex h-full flex-col items-center justify-center px-4 py-8 text-center">
      <SparkleDisc />
      <h2 className="mt-5 max-w-xs text-balance text-lg font-bold leading-snug text-content-default-primary">
        {t('How can I help with your mail?')}
      </h2>
      <p className="mt-2 max-w-sm text-pretty text-[12.5px] leading-relaxed text-content-default-secondary">
        {t(
          'Ask about unread mail, find a message, or draft a reply. I can read your mailbox and prepare actions for you to approve.',
        )}
      </p>

      <div className="mt-6 grid w-full max-w-sm grid-cols-2 gap-2">
        {SUGGESTIONS.map((suggestion) => {
          const Icon = ICONS[suggestion.icon];
          return (
            <button
              key={suggestion.id}
              type="button"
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

      <div className="mt-5 flex flex-wrap justify-center gap-x-3 gap-y-1">
        {secondary.map((label) => (
          <button
            key={label}
            type="button"
            onClick={() => onSuggestion(t(label))}
            className="inline-flex items-center gap-1.5 rounded-md px-1 py-0.5 text-[11px] text-content-default-secondary underline decoration-border-default-primary underline-offset-4 transition-colors hover:text-content-brand-primary"
          >
            <Sparkles className="size-3" aria-hidden="true" />
            {t(label)}
          </button>
        ))}
      </div>

      <p className="mt-8 max-w-xs text-[10.5px] leading-relaxed text-content-default-secondary">
        {t('Your mailbox session stays in your browser.')}
      </p>
    </div>
  );
}
