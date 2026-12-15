import { useMemo, useState } from 'react';
import {
  AlertTriangle,
  ChevronDown,
  ChevronUp,
  Flag,
  Forward,
  Mail,
  MoreHorizontal,
  Paperclip,
  Pencil,
  Reply,
  ReplyAll,
  Sun,
} from 'lucide-react';
import type { Attachment, MailMessage } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { AttachmentList } from './attachment-list';
import { MailContent } from './content/mail-content';
import { MailErrorBoundary } from '@/components/states/error-boundary';
import { MeetingCard } from './meeting-card';
import { QuotedHistory, RecipientDetails, RecipientLine } from './quoted-history';
import { ForwardedStrip } from './forwarded-strip';
import { RecipientChip } from './recipient-chip';

export interface MessageCardProps {
  message: MailMessage;
  threadSubject: string;
  accountEmail: string;
  accountId: string;
  expanded: boolean;
  flat: boolean;
  theme: 'light' | 'dark';
  zoom: number;
  allowRemoteImages: boolean;
  originalColors: boolean;
  paper?: boolean;
  onToggle: () => void;
  onShowRemote: () => void;
  onTrustSender: () => void;
  onToggleOriginal: () => void;
  onReply: (kind: 'reply' | 'reply-all' | 'forward') => void;
  onFlag?: () => void;
  flagPending?: boolean;
  /** Reopen this message in the composer. Only given for a saved draft. */
  onEditDraft?: () => void;
  onAskAi: (attachment?: Attachment) => void;
  onViewOriginal: () => void;
  onToast: (message: string) => void;
  onMailto?: (href: string) => void;
  onSelectionAsk?: (text: string) => void;
  warnExternal: boolean;
}

export function MessageCard({
  message,
  threadSubject,
  accountEmail,
  accountId,
  expanded,
  flat,
  theme,
  zoom,
  allowRemoteImages,
  originalColors,
  paper = false,
  onToggle,
  onShowRemote,
  onTrustSender,
  onToggleOriginal,
  onReply,
  onFlag,
  flagPending,
  onEditDraft,
  onAskAi,
  onViewOriginal,
  onToast,
  onMailto,
  onSelectionAsk,
  warnExternal,
}: MessageCardProps) {
  const { t, bdi, date, time } = useI18n();
  const [detailsOpen, setDetailsOpen] = useState(false);

  const displayNameMismatch = useMemo(() => {
    const display = message.from.name;
    const match = display.match(/[^\s<>]+@[^\s<>]+\.[^\s<>]+/);
    return match && match[0].toLowerCase() !== message.from.email.toLowerCase() ? match[0] : null;
  }, [message.from]);

  const preview = message.content.text?.trim() || message.preview;
  const summary = <RecipientLine to={message.to} cc={message.cc} me={accountEmail} />;
  const flagAction = onFlag ? (
    <IconButton label={t(message.flagged ? 'Clear flag' : 'Flag')} size="sm" disabled={flagPending} onClick={onFlag} tone={message.flagged ? 'negative' : 'default'}>
      <Flag className={cn('size-4', message.flagged && 'fill-content-negative-primary')} />
    </IconButton>
  ) : null;

  return (
    <section
      className={cn(
        'min-w-0 wrap-anywhere',
        !flat && 'overflow-hidden rounded-xl border border-border-default-secondary',
        flat && 'border-0',
      )}
      data-message-id={message.id}
      aria-label={message.subject}
    >
      {!expanded ? (
        <div className="flex items-start gap-2 px-3 py-2.5">
          <button
            type="button"
            onClick={onToggle}
            className="flex min-w-0 flex-1 items-start gap-2 text-start"
            aria-expanded={expanded}
          >
            <Avatar name={message.from.name} email={message.from.email} size={32} />
            <span className="min-w-0 flex-1">
              <span className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5">
                <span className={cn('truncate text-sm', message.unread ? 'font-bold' : 'font-medium')} dir={detectDirection(message.from.name)}>
                  {bdi(message.from.name || message.from.email)}
                </span>
                {message.isMe ? <Badge tone="neutral">{t('me')}</Badge> : null}
                {message.externalSender ? <Badge tone="warning">{t('External')}</Badge> : null}
                <span className="text-2xs text-content-default-secondary">{summary}</span>
                <span className="ms-auto shrink-0 text-2xs text-content-default-secondary">{date(message.receivedAt, { month: 'short', day: 'numeric' })} · {time(message.receivedAt)}</span>
              </span>
              <span className="mt-0.5 flex items-center gap-1.5">
                <span className="line-clamp-1 flex-1 text-xs text-content-default-secondary" dir={detectDirection(preview)}>
                  {bdi(preview)}
                </span>
                {message.attachments.some((attachment) => !attachment.inline) ? <Paperclip className="size-3 shrink-0 text-content-default-secondary" /> : null}
                {message.unread ? <span className="size-2 shrink-0 rounded-full bg-surface-brand-primary" /> : null}
              </span>
            </span>
          </button>
          {flagAction}
          <IconButton label={t('Expand')} size="sm" onClick={onToggle} className="shrink-0">
            <ChevronDown className="size-4" />
          </IconButton>
        </div>
      ) : null}

      {expanded ? (
        <div className="animate-fade-in px-4 pb-4 pt-3">
          <div className="flex flex-wrap items-start gap-2">
            <div className="flex min-w-0 flex-1 items-start gap-2">
              <Avatar name={message.from.name} email={message.from.email} size={28} />
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="min-w-0 truncate text-base font-medium text-content-default-primary" dir={detectDirection(message.from.name)}>{bdi(message.from.name || message.from.email)}</span>
                  {message.externalSender ? <Badge tone="warning">{t('External')}</Badge> : null}
                  <span className="font-mono text-2xs text-content-default-secondary" dir="ltr">{bdi(`<${message.from.email}>`)}</span>
                </div>
                <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                  {summary}
                  <button
                    type="button"
                    onClick={() => setDetailsOpen((open) => !open)}
                    className="inline-flex items-center gap-0.5 rounded px-1 text-2xs text-content-default-secondary hover:text-content-default-primary"
                    aria-expanded={detailsOpen}
                  >
                    <ChevronDown className={cn('size-3 transition-transform', detailsOpen && 'rotate-180')} />
                    {t('Details')}
                  </button>
                  <span className="ms-auto text-2xs text-content-default-secondary">{date(message.receivedAt, { weekday: 'short', month: 'short', day: 'numeric' })} · {time(message.receivedAt)}</span>
                </div>
              </div>
            </div>
            <div className="flex shrink-0 items-center gap-0.5">
              {flagAction}
              {message.draft && onEditDraft ? <Button variant="soft" size="sm" onClick={onEditDraft}><Pencil className="size-3.5" /> {t('Edit draft')}</Button> : null}
              {message.draft ? null : <IconButton label={t('Reply')} size="sm" onClick={() => onReply('reply')}><Reply data-mirror-rtl className="size-4" /></IconButton>}
              {message.draft ? null : <IconButton label={t('Reply all')} size="sm" onClick={() => onReply('reply-all')}><ReplyAll data-mirror-rtl className="size-4" /></IconButton>}
              {message.draft ? null : <IconButton label={t('Forward')} size="sm" onClick={() => onReply('forward')}><Forward data-mirror-rtl className="size-4" /></IconButton>}
              <DropdownMenu>
                <DropdownMenuTrigger asChild><IconButton label={t('More')} size="sm"><MoreHorizontal className="size-4" /></IconButton></DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-52">
                  <DropdownMenuItem icon={<Mail />} onSelect={onViewOriginal}>{t('View original')}</DropdownMenuItem>
                  <DropdownMenuItem icon={<Sun />} onSelect={onToggleOriginal}>{originalColors ? t('Match theme') : t('Original colors')}</DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => { void navigator.clipboard?.writeText(message.content.text ?? preview); onToast(t('Copied')); }}>{t('Copy text')}</DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => window.print()}>{t('Print this message')}</DropdownMenuItem>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem onSelect={onToggle}>{t('Collapse')}</DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
              <IconButton label={t('Collapse')} size="sm" onClick={onToggle}><ChevronUp className="size-4" /></IconButton>
            </div>
          </div>

          {detailsOpen ? (
            <div className="mt-3 grid gap-x-4 gap-y-2 rounded-lg bg-surface-default-secondary p-3 text-2xs sm:grid-cols-[auto_1fr]">
              <span className="text-content-default-secondary">{t('From')}</span>
              <div className="flex flex-wrap gap-1"><RecipientChip contact={message.from} external={message.from.external} compact /></div>
              {message.replyTo.length ? (
                <>
                  <span className="text-content-default-secondary">{t('Reply-To')}</span>
                  <RecipientDetails to={message.replyTo} cc={[]} bcc={[]} me={accountEmail} />
                </>
              ) : null}
              <span className="text-content-default-secondary">{t('To')}</span>
              <RecipientDetails to={message.to} cc={[]} bcc={[]} me={accountEmail} />
              {message.cc.length ? (
                <>
                  <span className="text-content-default-secondary">{t('Cc')}</span>
                  <RecipientDetails to={message.cc} cc={[]} bcc={[]} me={accountEmail} />
                </>
              ) : null}
              {message.bcc.length ? (
                <>
                  <span className="text-content-default-secondary">{t('Bcc')}</span>
                  <RecipientDetails to={message.bcc} cc={[]} bcc={[]} me={accountEmail} />
                </>
              ) : null}
              <span className="text-content-default-secondary">{t('Date')}</span>
              <span>{date(message.sentAt ?? message.receivedAt, { dateStyle: 'full' })} · {time(message.sentAt ?? message.receivedAt)}</span>
              {message.subject && message.subject !== threadSubject ? (
                <>
                  <span className="text-content-default-secondary">{t('Subject')}</span>
                  <span dir={detectDirection(message.subject)}>{bdi(message.subject)}</span>
                </>
              ) : null}
              <span className="text-content-default-secondary">{t('Importance')}</span>
              <span className="capitalize">{t(message.importance)}</span>
            </div>
          ) : null}

          {displayNameMismatch ? (
            <WarningBanner tone="negative" icon={<AlertTriangle />}>
              {t("The sender's name looks like {name}, but the address is {address}.", { name: displayNameMismatch, address: message.from.email })}
            </WarningBanner>
          ) : message.externalSender && warnExternal ? (
            <WarningBanner tone="warning" icon={<AlertTriangle />}>
              {t('This message is from outside your organization.')}
            </WarningBanner>
          ) : null}

          {message.remoteContent && message.content.html && !allowRemoteImages ? (
            <WarningBanner
              tone="warning"
              icon={<AlertTriangle />}
              action={
                <span className="flex min-w-0 flex-wrap gap-1">
                  <Button variant="ghost" size="sm" className="h-7 text-current" onClick={onShowRemote}>{t('Show pictures')}</Button>
                  <Button variant="ghost" size="sm" className="h-auto min-h-7 max-w-full whitespace-normal text-start text-current" onClick={onTrustSender}>
                    {t('Always show from {sender}', { sender: message.from.name })}
                  </Button>
                </span>
              }
            >
              {t('Pictures in this message are hidden to protect your privacy.')}
            </WarningBanner>
          ) : null}

          {message.meeting ? <div className="mt-3"><MeetingCard meeting={message.meeting} message={message} onResponded={() => onToast(t('Send response now'))} /></div> : null}

          {message.content.forwarded ? (
            <div className="mt-3"><ForwardedStrip headers={message.content.forwarded} /></div>
          ) : null}

          {message.content.forwarded && !message.content.html && !message.content.text ? (
            <p className="mt-3 text-sm text-content-default-secondary">{t('No message text')}</p>
          ) : (
          <div className="mt-3">
            <MailErrorBoundary text={message.content.text}>
              <MailContent
                accountId={accountId}
                messageId={message.id}
                content={message.content}
                attachments={message.attachments}
                allowRemoteImages={allowRemoteImages}
                zoom={zoom}
                originalColors={originalColors}
                theme={theme}
                paper={paper}
                onMailto={onMailto}
                onRequestRemoteImages={onShowRemote}
                onSelectionAsk={onSelectionAsk}
              />
            </MailErrorBoundary>
          </div>
          )}

          <QuotedHistory
            quoted={message.content.quoted}
            accountId={accountId}
            messageId={message.id}
            attachments={message.attachments}
            theme={theme}
            onMailto={onMailto}
          />

          <AttachmentList
            accountId={accountId}
            messageId={message.id}
            attachments={message.attachments}
            onAskAi={onAskAi}
            onToast={onToast}
          />

        </div>
      ) : null}
    </section>
  );
}

function WarningBanner({ tone, icon, action, children }: { tone: 'warning' | 'negative'; icon: React.ReactNode; action?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className={cn('mt-3 flex min-h-10 flex-wrap items-center gap-2 rounded-lg px-3 py-1.5 text-sm', tone === 'warning' ? 'bg-surface-warning-secondary text-content-warning-on-secondary' : 'bg-surface-negative-secondary text-content-negative-on-secondary')}>
      <span className="flex size-4 items-center justify-center [&_svg]:size-4">{icon}</span>
      <span className="min-w-0 flex-1">{children}</span>
      {action}
    </div>
  );
}
