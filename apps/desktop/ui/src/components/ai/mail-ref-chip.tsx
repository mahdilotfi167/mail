import { Mail } from 'lucide-react';
import type { ConversationSummary } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { HoverCard, HoverCardContent, HoverCardTrigger } from '@/components/ui/hover-card';
import { Badge } from '@/components/ui/badge';
import { navigate } from '@/router';

export function MailRefChip({ mail }: { mail: Pick<ConversationSummary, 'id' | 'subject' | 'receivedAt' | 'participants' | 'unreadCount' | 'folderId'> }) {
  const { t, listTime, bdi } = useI18n();
  const sender = mail.participants[0];
  return (
    <HoverCard openDelay={260}>
      <HoverCardTrigger asChild>
        <button
          type="button"
          onClick={() => navigate(`/mail/${encodeURIComponent(mail.folderId)}/${encodeURIComponent(mail.id)}`)}
          className="inline-flex h-7 max-w-full items-center gap-1.5 rounded-full border border-border-default-secondary bg-surface-default-primary px-2 text-xs hover:bg-surface-hover"
        >
          <Mail className="size-3.5 shrink-0 text-content-default-secondary" />
          <bdi className="max-w-[110px] truncate font-medium text-content-default-primary" dir={detectDirection(sender?.name ?? '')}>{sender?.name ?? t('Mail')}</bdi>
          <bdi className="max-w-[200px] truncate text-content-default-secondary" dir={detectDirection(mail.subject)}>· {mail.subject}</bdi>
          <span className="shrink-0 text-content-default-secondary">{listTime(mail.receivedAt)}</span>
          {mail.unreadCount > 0 ? <span className="size-1.5 shrink-0 rounded-full bg-surface-brand-primary" aria-label={t('Unread')} /> : null}
        </button>
      </HoverCardTrigger>
      <HoverCardContent>
        <div className="text-sm font-medium" dir={detectDirection(mail.subject)}>{bdi(mail.subject)}</div>
        <div className="mt-1 text-xs text-content-default-secondary">{sender ? bdi(`${sender.name} <${sender.email}>`) : null}</div>
        <div className="mt-2 flex items-center gap-2 text-2xs text-content-default-secondary">
          <span>{listTime(mail.receivedAt)}</span>
          {mail.unreadCount > 0 ? <Badge tone="brand">{t('Unread')}</Badge> : null}
        </div>
      </HoverCardContent>
    </HoverCard>
  );
}
