import { Forward } from 'lucide-react';
import type { QuotedMessage } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Avatar } from '@/components/ui/avatar';
import { RecipientChip } from './recipient-chip';

/**
 * The header block of a forwarded message, shown as UI instead of as the first
 * lines of the content.
 */
export function ForwardedStrip({ headers }: { headers: QuotedMessage['headers'] }) {
  const { t, bdi } = useI18n();
  const from = headers.from;
  return (
    <section
      aria-label={t('Forwarded message')}
      className="rounded-lg border border-border-default-secondary bg-surface-default-secondary/60 px-3 py-2"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="inline-flex items-center gap-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">
          <Forward data-mirror-rtl className="size-3" />
          {t('Forwarded message')}
        </span>
      </div>
      <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
        {from ? <Avatar name={from.name} email={from.email} size={20} /> : null}
        <span className="text-xs font-medium text-content-default-primary" dir={detectDirection(from?.name ?? '')}>
          {bdi(from?.name || from?.email || t('Unknown sender'))}
        </span>
        {headers.sent ? <span className="text-2xs text-content-default-secondary">{headers.sent}</span> : null}
      </div>
      {headers.to.length || headers.cc.length ? (
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
          {headers.to.length ? <span className="text-2xs text-content-default-secondary">{t('to')}</span> : null}
          {headers.to.slice(0, 3).map((person) => (
            <RecipientChip key={`to-${person.email}-${person.name}`} contact={person} compact className="h-5 text-2xs" />
          ))}
          {headers.to.length > 3 ? <span className="text-2xs text-content-default-secondary">+{headers.to.length - 3}</span> : null}
          {headers.cc.length ? <span className="text-2xs text-content-default-secondary">{t('cc')}</span> : null}
          {headers.cc.slice(0, 3).map((person) => (
            <RecipientChip key={`cc-${person.email}-${person.name}`} contact={person} compact className="h-5 text-2xs" />
          ))}
          {headers.cc.length > 3 ? <span className="text-2xs text-content-default-secondary">+{headers.cc.length - 3}</span> : null}
        </div>
      ) : null}
      {headers.subject ? (
        <div className="mt-1 text-2xs text-content-default-secondary">
          {t('Subject')}: <span className="text-content-default-primary" dir={detectDirection(headers.subject)}>{bdi(headers.subject)}</span>
        </div>
      ) : null}
    </section>
  );
}
