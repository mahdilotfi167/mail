import { useState } from 'react';
import { ChevronDown } from 'lucide-react';
import type { Attachment, QuotedMessage } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Avatar } from '@/components/ui/avatar';
import { cn } from '@/lib/utils';
import { MailContent } from './content/mail-content';
import { MailErrorBoundary } from '@/components/states/error-boundary';
import { RecipientChip } from './recipient-chip';

/**
 * Quoted history that is not already represented by a message card. Shown as
 * compact cards, never as raw "From: … Sent: …" text.
 */
export function QuotedHistory({
  quoted,
  accountId,
  messageId,
  attachments,
  theme,
  onMailto,
}: {
  quoted: QuotedMessage[];
  accountId: string;
  messageId: string;
  attachments: Attachment[];
  theme: 'light' | 'dark';
  onMailto?: (href: string) => void;
}) {
  const { t, number, bdi } = useI18n();
  const visible = quoted.filter((part) => !part.inThreadMessageId);
  const [open, setOpen] = useState(false);

  if (!visible.length) return null;

  return (
    <div className="mt-3">
      <button
        type="button"
        onClick={() => setOpen((current) => !current)}
        className="inline-flex items-center gap-1 rounded-full border border-border-default-secondary bg-surface-default-secondary px-2.5 py-1 text-2xs font-medium text-content-default-secondary hover:bg-surface-hover hover:text-content-default-primary"
        aria-expanded={open}
      >
        <span aria-hidden="true">···</span>
        {visible.length === 1
          ? t('{count} earlier message', { count: number(visible.length) })
          : t('{count} earlier messages', { count: number(visible.length) })}
        <ChevronDown className={cn('size-3 transition-transform', open && 'rotate-180')} />
      </button>

      {open ? (
        <div className="mt-2 space-y-2 border-s-2 border-border-default-secondary ps-3">
          {visible.map((part, index) => {
            const headers = part.headers;
            const from = headers.from;
            return (
              <section
                key={`${from?.email ?? 'quote'}-${index}`}
                className="rounded-lg border border-border-default-secondary bg-surface-default-secondary/50 px-3 py-2"
              >
                <div className="mb-1.5 flex flex-wrap items-center gap-1.5">
                  {from ? <Avatar name={from.name} email={from.email} size={20} /> : null}
                  <span className="text-xs font-medium text-content-default-primary" dir={detectDirection(from?.name ?? '')}>
                    {bdi(from?.name || from?.email || t('Unknown sender'))}
                  </span>
                  {headers.sent ? <span className="text-2xs text-content-default-secondary">{headers.sent}</span> : null}
                  {headers.to.slice(0, 2).map((person) => (
                    <RecipientChip key={`to-${person.email}`} contact={person} compact className="h-5 text-2xs" />
                  ))}
                  {headers.cc.slice(0, 2).map((person) => (
                    <RecipientChip key={`cc-${person.email}`} contact={person} compact className="h-5 text-2xs" />
                  ))}
                </div>
                {headers.subject ? (
                  <div className="mb-1 text-2xs text-content-default-secondary">{t('Subject')}: {bdi(headers.subject)}</div>
                ) : null}
                <div className="opacity-90">
                  {!part.html && !part.text ? (
                    <p className="text-2xs text-content-default-secondary">{t('No message text')}</p>
                  ) : null}
                  {part.html || part.text ? (
                    <MailErrorBoundary text={part.text}>
                      <MailContent
                        accountId={accountId}
                        messageId={`${messageId}-quote-${index}`}
                        content={{ html: part.html, text: part.text, split: 'none', quoted: [] }}
                        attachments={attachments}
                        theme={theme}
                        zoom={0.95}
                        onMailto={onMailto}
                      />
                    </MailErrorBoundary>
                  ) : null}
                </div>
              </section>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

/** Compact To/Cc chips used by quoted cards and the details grid. */
export function RecipientLine({
  to,
  cc,
  me,
  max = 2,
}: {
  to: { name: string; email: string }[];
  cc: { name: string; email: string }[];
  me: string;
  max?: number;
}) {
  const { t } = useI18n();
  const name = (person: { name: string; email: string }) => (
    person.email.toLowerCase() === me.toLowerCase() ? t('me') : person.name || person.email
  );
  const toNames = to.map(name);
  const ccNames = cc.map(name);
  const visibleTo = toNames.slice(0, max);
  const extraTo = toNames.length - visibleTo.length;
  const visibleCc = ccNames.slice(0, max);
  const extraCc = ccNames.length - visibleCc.length;
  return (
    <span className="text-2xs text-content-default-secondary">
      {visibleTo.length ? <>{t('to')} <b className="font-medium text-content-default-primary">{visibleTo.join(', ')}</b>{extraTo > 0 ? ` +${extraTo}` : ''}</> : null}
      {visibleCc.length ? <> · {t('cc')} <b className="font-medium text-content-default-primary">{visibleCc.join(', ')}</b>{extraCc > 0 ? ` +${extraCc}` : ''}</> : null}
      {!visibleTo.length && !visibleCc.length ? t('to me') : null}
    </span>
  );
}

/** Full recipient list used inside the details grid. */
export function RecipientDetails({
  to,
  cc,
  bcc,
  me,
}: {
  to: { id?: string; name: string; email: string; external?: boolean }[];
  cc: { id?: string; name: string; email: string; external?: boolean }[];
  bcc: { id?: string; name: string; email: string; external?: boolean }[];
  me: string;
}) {
  const people = [...to, ...cc, ...bcc];
  if (!people.length) return null;
  return (
    <div className="flex flex-wrap gap-1">
      {people.map((person) => (
        <RecipientChip
          key={`${person.email}-${person.name}`}
          contact={person.email.toLowerCase() === me.toLowerCase() ? { ...person, name: person.name || person.email } : person}
          external={person.external}
          compact
        />
      ))}
    </div>
  );
}
