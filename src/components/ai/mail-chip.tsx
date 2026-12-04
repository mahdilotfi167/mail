import { ExternalLink, Mail, Paperclip } from 'lucide-react';
import type { MailRef } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { openOwaMessage } from '@/lib/navigation';
import { useToast } from '@/components/ui/toast';
import { MailHoverCard } from '@/components/ui/hover-card';

export function MailChip({ mail }: { mail: MailRef }) {
  const { t, date, time } = useI18n();
  const { toast } = useToast();

  const open = () => {
    toast({ title: t('Opening in OWA…'), description: mail.subject });
    openOwaMessage(mail.id);
  };

  return (
    <MailHoverCard
      trigger={
        <button
          type="button"
          onClick={open}
          className="group inline-flex max-w-full items-center gap-1.5 rounded-full border border-border-default-secondary bg-surface-default-primary px-2.5 py-1.5 font-content text-start text-[11.5px] transition-colors hover:border-border-default-primary hover:bg-surface-default-secondary"
        >
          <Mail
            className="size-3.5 shrink-0 text-content-default-secondary"
            aria-hidden="true"
          />
          <span className="truncate font-medium text-content-default-primary" dir={detectDirection(mail.sender)}>
            {mail.sender}
          </span>
          <span className="text-content-default-secondary" aria-hidden="true">
            ·
          </span>
          <span className="truncate text-content-default-secondary" dir={detectDirection(mail.subject)}>
            {mail.subject}
          </span>
          <span className="shrink-0 text-content-default-secondary" aria-hidden="true">
            ·
          </span>
          <span className="shrink-0 text-content-default-secondary">
            {date(mail.receivedAt, { month: 'short', day: 'numeric' })}
          </span>
          {mail.unread ? (
            <span
              role="img"
              className="size-1.5 shrink-0 rounded-full bg-surface-brand-primary"
              aria-label={t('Unread')}
            />
          ) : null}
        </button>
      }
    >
      <div className="space-y-3 font-content">
        <div className="flex items-start gap-2.5">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-surface-brand-secondary text-[13px] font-bold text-content-brand-on-secondary">
            {mail.sender.slice(0, 1).toUpperCase()}
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-baseline justify-between gap-2">
              <p className="truncate text-[13px] font-bold text-content-default-primary" dir="auto">
                {mail.sender}
              </p>
              <span className="shrink-0 text-[10.5px] text-content-default-secondary">
                {date(mail.receivedAt, { month: 'short', day: 'numeric' })} ·{' '}
                {time(mail.receivedAt)}
              </span>
            </div>
            <p
              className="truncate text-[11px] text-content-default-secondary"
              dir="ltr"
            >
              {mail.address}
            </p>
          </div>
        </div>

        <div>
          <p className="text-[13px] font-medium leading-snug text-content-default-primary" dir={detectDirection(mail.subject)}>
            {mail.subject}
          </p>
          <p
            className="mt-1 line-clamp-3 text-xs leading-relaxed text-content-default-secondary"
            dir={detectDirection(mail.preview)}
          >
            {mail.preview}
          </p>
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-border-default-secondary pt-2.5">
          <div className="flex items-center gap-2 text-[10.5px] text-content-default-secondary">
            <span>{mail.folder}</span>
            {mail.attachmentCount ? (
              <span className="inline-flex items-center gap-1">
                <Paperclip className="size-3" aria-hidden="true" />
                {mail.attachmentCount}
              </span>
            ) : null}
          </div>
          <button
            type="button"
            onClick={open}
            className="inline-flex items-center gap-1.5 rounded-md px-1.5 py-1 text-[11px] font-medium text-content-brand-primary hover:bg-surface-brand-secondary"
          >
            {t('Open in OWA')}
            <ExternalLink className="size-3" aria-hidden="true" />
          </button>
        </div>
      </div>
    </MailHoverCard>
  );
}
