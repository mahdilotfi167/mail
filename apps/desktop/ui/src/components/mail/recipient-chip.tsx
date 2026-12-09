import { Copy, Mail, Search } from 'lucide-react';
import type { Contact } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { HoverCard, HoverCardContent, HoverCardTrigger } from '@/components/ui/hover-card';
import { Button } from '@/components/ui/button';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';

export function RecipientChip({
  contact,
  external,
  newRecipient,
  onRemove,
  compact,
  className,
}: {
  contact: Contact;
  external?: boolean;
  newRecipient?: boolean;
  onRemove?: () => void;
  compact?: boolean;
  className?: string;
}) {
  const { t, bdi } = useI18n();
  const chip = (
    <span
      className={cn(
        'inline-flex h-7 max-w-[260px] shrink-0 items-center gap-1.5 rounded-full border border-border-default-secondary bg-surface-default-secondary ps-1 pe-2 text-sm',
        className,
      )}
    >
      <Avatar name={contact.name} email={contact.email} size={20} />
      <bdi className="min-w-0 truncate font-medium text-content-default-primary">{contact.name || contact.email}</bdi>
      {external ? <Badge tone="warning">{t('External')}</Badge> : null}
      {onRemove ? (
        <button
          type="button"
          onClick={(event) => {
            event.stopPropagation();
            onRemove();
          }}
          aria-label={`${t('Remove')} ${contact.name}`}
          className="-me-1 flex size-5 items-center justify-center rounded-full text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary"
        >
          ×
        </button>
      ) : null}
    </span>
  );
  if (compact) return chip;
  return (
    <HoverCard openDelay={260} closeDelay={100}>
      <HoverCardTrigger asChild>{chip}</HoverCardTrigger>
      <HoverCardContent>
        <div className="flex items-center gap-2.5">
          <Avatar name={contact.name} email={contact.email} size={36} />
          <div className="min-w-0">
            <div className="truncate text-sm font-medium" dir="auto">{contact.name}</div>
            <div className="truncate font-mono text-2xs text-content-default-secondary" dir="ltr">{bdi(contact.email)}</div>
          </div>
          {external ? <Badge tone="warning" className="ms-auto">{t('External')}</Badge> : null}
          {newRecipient ? <Badge tone="special" className="ms-auto">{t('New recipient')}</Badge> : null}
        </div>
        <div className="mt-2 flex items-center gap-1">
          <Button variant="ghost" size="sm" onClick={() => void navigator.clipboard?.writeText(contact.email)}>
            <Copy className="size-3.5" /> {t('Copy')}
          </Button>
          <Button variant="ghost" size="sm" onClick={() => navigate(`/composer/new`)}>
            <Mail className="size-3.5" /> {t('New message')}
          </Button>
          <Button variant="ghost" size="sm" onClick={() => navigate(`/mail/f-inbox?q=${encodeURIComponent(contact.email)}`)}>
            <Search className="size-3.5" /> {t('Show details')}
          </Button>
        </div>
      </HoverCardContent>
    </HoverCard>
  );
}
