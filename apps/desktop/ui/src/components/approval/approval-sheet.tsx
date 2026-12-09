import { useEffect, useMemo, useState } from 'react';
import { AlertTriangle, Check, ChevronDown, Info, ShieldAlert, ShieldCheck, Users, X } from 'lucide-react';
import type { Approval } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { DialogFooter } from '@/components/ui/dialog';
import { cn } from '@/lib/utils';
import { RecipientChip } from '@/components/mail/recipient-chip';
import { AttachmentTile } from '@/components/mail/attachment-tile';

function approveLabel(approval: Approval, t: ReturnType<typeof useI18n>['t']): string {
  if (approval.op === 'send' || approval.op === 'send_message') return t('Approve and send');
  if (approval.op === 'save_draft') return t('Approve and save draft');
  if (approval.op === 'move') return t('Approve and move {count}', { count: approval.affected?.length ?? 0 });
  if (approval.op === 'delete') return t('Approve and delete {count}', { count: approval.affected?.length ?? 0 });
  return t('Approve');
}

function approvalIcon(kind: Approval['warnings'][number]['kind']) {
  if (kind === 'external') return AlertTriangle;
  if (kind === 'new-recipient') return Users;
  if (kind === 'bulk') return Info;
  if (kind === 'invitation') return Check;
  return Info;
}

export function ApprovalSheet({
  approval,
  index,
  count,
  onDecide,
  onClose,
  embedded = false,
  stale = false,
  expired = false,
}: {
  approval: Approval;
  index: number;
  count: number;
  onDecide: (decision: 'approve' | 'deny') => Promise<void> | void;
  onClose?: () => void;
  embedded?: boolean;
  stale?: boolean;
  expired?: boolean;
}) {
  const { t, bdi, date, number } = useI18n();
  const [now, setNow] = useState(Date.now());
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [explanationOpen, setExplanationOpen] = useState(false);

  const expiresAt = Date.parse(approval.expiresAt);
  const remaining = Math.max(0, Math.round((expiresAt - now) / 1000));
  const isExpired = expired || remaining <= 0;

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    const delay = window.setTimeout(() => setReady(true), 1000);
    return () => {
      window.clearInterval(timer);
      window.clearTimeout(delay);
    };
  }, [approval.id, approval.body, approval.subject]);

  useEffect(() => {
    setReady(false);
    const delay = window.setTimeout(() => setReady(true), 1000);
    return () => window.clearTimeout(delay);
  }, [approval.id, approval.changeKey]);

  const minutes = Math.floor(remaining / 60);
  const seconds = remaining % 60;
  const countdown = `${number(minutes, { minimumIntegerDigits: 2 })}:${number(seconds, { minimumIntegerDigits: 2 })}`;
  const disabled = !ready || busy || isExpired || stale;
  const bodyParagraphs = useMemo(() => (approval.body ?? '').split(/\n{2,}/), [approval.body]);

  const decide = async (decision: 'approve' | 'deny') => {
    if (disabled) return;
    setBusy(true);
    try {
      await onDecide(decision);
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !isExpired) {
        event.preventDefault();
        void decide('deny');
      } else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter' && !disabled) {
        event.preventDefault();
        void decide('approve');
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  });

  return (
    <div className={cn('flex flex-col bg-surface-default-primary', embedded ? 'max-h-[80vh]' : 'h-full')}>
      <header className="flex h-14 shrink-0 items-center gap-2 border-b border-border-default-secondary px-4">
        <span className="flex size-8 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
          <ShieldCheck className="size-5" aria-hidden="true" />
        </span>
        <span className="text-base font-medium">{t('Approval required')}</span>
        {count > 1 ? <Badge tone="neutral" className="ms-2">{t('{current} of {total}', { current: number(index + 1), total: number(count) })}</Badge> : null}
        <span className="ms-auto flex items-center gap-2">
          <Avatar name="Mina Lotfi" email="mina@bluteam.ir" size={24} />
          <span className="text-2xs text-content-default-secondary" dir="ltr">mina@bluteam.ir</span>
        </span>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
        <h1 className="text-lg font-medium" dir={detectDirection(approval.actionTitle)}>{t(approval.actionTitle)}</h1>
        <div className="mt-0.5 text-xs text-content-default-secondary">{t('Requested by: {source}', { source: approval.source })}</div>

        {(isExpired || stale) ? (
          <div className="mt-3 flex items-start gap-2 rounded-lg border border-content-negative-primary/30 bg-surface-negative-secondary px-3 py-2 text-sm text-content-negative-on-secondary">
            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
            {stale ? t('This message changed since the assistant prepared this action.') : t('This approval expired. Ask the assistant again.')}
          </div>
        ) : null}

        {approval.warnings.length > 0 ? (
          <div className="mt-3 space-y-1.5">
            {approval.warnings.map((warning) => {
              const Icon = approvalIcon(warning.kind);
              return (
                <div
                  key={warning.kind + warning.text}
                  className={cn(
                    'flex items-start gap-2 rounded-lg px-2.5 py-2 text-sm',
                    warning.kind === 'external' || warning.kind === 'bulk' || warning.kind === 'cross-thread'
                      ? 'bg-surface-warning-secondary text-content-warning-on-secondary'
                      : warning.kind === 'new-recipient'
                        ? 'bg-surface-special-secondary text-content-special-primary'
                        : 'bg-surface-default-secondary text-content-default-secondary',
                  )}
                >
                  <Icon className="mt-0.5 size-4 shrink-0" />
                  <span>{t(warning.text)}</span>
                </div>
              );
            })}
          </div>
        ) : null}

        {approval.recipients?.length ? (
          <section className="mt-3">
            <div className="mb-1 text-xs font-medium text-content-default-secondary">{t('To')}</div>
            <div className="flex flex-wrap gap-1.5">
              {approval.recipients.map((recipient) => (
                <RecipientChip key={recipient.contact.email + recipient.contact.name} contact={recipient.contact} external={recipient.external} newRecipient={recipient.newRecipient} compact />
              ))}
            </div>
          </section>
        ) : null}

        {approval.subject ? (
          <section className="mt-3">
            <div className="mb-1 text-xs font-medium text-content-default-secondary">{t('Subject')}</div>
            <div className="rounded-lg border border-border-default-secondary px-2.5 py-1.5 text-sm" dir={detectDirection(approval.subject)}>{bdi(approval.subject)}</div>
          </section>
        ) : null}

        {approval.body ? (
          <section className="mt-3">
            <div className="mb-1 flex items-center gap-2 text-xs font-medium text-content-default-secondary">
              {t('Message')}
              <Badge tone="ai">{t(approval.bodyLabel ?? 'From the email')}</Badge>
            </div>
            <div className="max-h-60 overflow-y-auto rounded-lg border border-border-default-secondary bg-surface-default-primary px-3 py-2 text-sm leading-relaxed" dir="auto">
              {bodyParagraphs.map((paragraph, paragraphIndex) => (
                <p key={paragraphIndex} className="mb-2 whitespace-pre-wrap last:mb-0" dir={detectDirection(paragraph)}>{paragraph}</p>
              ))}
            </div>
          </section>
        ) : null}

        {approval.affected?.length ? (
          <section className="mt-3">
            <div className="mb-1 text-xs font-medium text-content-default-secondary">{t('Affected messages')}</div>
            <ul className="divide-y divide-border-default-secondary rounded-lg border border-border-default-secondary">
              {approval.affected.slice(0, 25).map((item) => (
                <li key={item.id} className="flex items-center gap-2 px-2.5 py-1.5 text-xs">
                  <span className="max-w-[110px] truncate text-content-default-secondary">{bdi(item.sender)}</span>
                  <span className="min-w-0 flex-1 truncate" dir={detectDirection(item.subject)}>{bdi(item.subject)}</span>
                  <span className="shrink-0 text-content-default-secondary">{date(item.date, { month: 'short', day: 'numeric' })}</span>
                </li>
              ))}
            </ul>
            {approval.affected.length > 25 ? <div className="mt-1 text-2xs text-content-default-secondary">{t('and {count} more', { count: number(approval.affected.length - 25) })}</div> : null}
          </section>
        ) : null}

        {approval.attachments?.length ? (
          <section className="mt-3">
            <div className="mb-1 text-xs font-medium text-content-default-secondary">{t('Attachments')}</div>
            <div className="flex flex-wrap gap-2">
              {approval.attachments.map((attachment) => (
                <AttachmentTile key={attachment.id} attachment={attachment} />
              ))}
            </div>
          </section>
        ) : null}

        {approval.explanation ? (
          <div className="mt-3 rounded-lg border border-border-default-secondary">
            <button type="button" onClick={() => setExplanationOpen((current) => !current)} className="flex h-8 w-full items-center gap-1.5 px-2 text-start text-xs text-content-default-secondary">
              <ChevronDown className={cn('size-3.5 transition-transform', explanationOpen && 'rotate-180')} />
              {t("Agent's explanation")}
            </button>
            {explanationOpen ? (
              <div className="border-t border-border-default-secondary px-3 py-2">
                <div className="mb-1 text-2xs text-content-default-secondary">{t('Written by the assistant. It may be wrong.')}</div>
                <p className="text-sm leading-relaxed" dir={detectDirection(approval.explanation)}>{approval.explanation}</p>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>

      <DialogFooter className="shrink-0">
        <div className="flex items-center gap-2">
          <Button variant="secondary" disabled={disabled} onClick={() => void decide('deny')}>
            <X className="size-4" /> {t('Deny')} <span className="text-2xs opacity-70">Esc</span>
          </Button>
          {!isExpired && !stale ? <span className="text-2xs text-content-default-secondary">{t('Expires in {time}', { time: countdown })}</span> : null}
        </div>
        {isExpired || stale ? (
          <Button variant="secondary" onClick={onClose}>{t('Close')}</Button>
        ) : (
          <Button variant="primary" disabled={disabled} onClick={() => void decide('approve')} aria-disabled={disabled}>
            <ShieldCheck className="size-4" /> {approveLabel(approval, t)} <span className="text-2xs opacity-70">⌘⏎</span>
          </Button>
        )}
      </DialogFooter>
    </div>
  );
}
