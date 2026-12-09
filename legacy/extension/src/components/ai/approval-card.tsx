import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Info,
  ShieldCheck,
  X,
  XCircle,
} from 'lucide-react';
import type { ApprovalRequest } from '@/app/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';

export function ApprovalCard({
  approval,
  onApprove,
  onDeny,
}: {
  approval: ApprovalRequest;
  onApprove: (approval: ApprovalRequest) => void;
  onDeny: (approval: ApprovalRequest) => void;
}) {
  const { t } = useI18n();
  const pending = approval.status === 'pending';

  if (!pending) {
    const approved = approval.status === 'approved';
    return (
      <div
        className={cn(
          'flex items-center gap-2.5 rounded-xl border px-3 py-2.5',
          approved
            ? 'border-border-default-secondary bg-surface-default-primary'
            : 'border-border-default-secondary bg-surface-default-primary',
        )}
        role="status"
      >
        <span
          className={cn(
            'flex size-7 shrink-0 items-center justify-center rounded-full',
            approved
              ? 'bg-surface-positive-secondary text-content-positive-primary'
              : 'bg-surface-default-secondary text-content-default-secondary',
          )}
        >
          {approved ? (
            <CheckCircle2 className="size-4" aria-hidden="true" />
          ) : (
            <XCircle className="size-4" aria-hidden="true" />
          )}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[12.5px] font-medium text-content-default-primary">
            {approval.title}
          </span>
          <span className="block text-[11px] text-content-default-secondary">
            {approved ? t('Approved by you') : t('Denied by you')}
          </span>
        </span>
      </div>
    );
  }

  return (
    <>
      <div
        role="group"
        aria-labelledby={`approval-title-${approval.id}`}
        onKeyDown={(event) => {
          if (event.key === 'Escape' && !approval.denyDisabled) {
            event.preventDefault();
            onDeny(approval);
            return;
          }
        }}
        className="overflow-hidden rounded-2xl border border-border-brand-primary/55 bg-surface-default-primary"
      >
        <div className="flex items-start gap-3 border-b border-border-default-secondary bg-surface-brand-secondary px-4 py-3">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-default-primary text-content-brand-primary">
            <ShieldCheck className="size-4" aria-hidden="true" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <p className="text-[13px] font-bold text-content-brand-on-secondary">
                {t('Approval needed')}
              </p>
              {approval.risk === 'warning' ? (
                <span className="inline-flex items-center gap-1 rounded-full bg-surface-warning-secondary px-2 py-0.5 text-[10px] font-medium text-content-warning-on-secondary">
                  <AlertTriangle className="size-3" aria-hidden="true" />
                  {t(approval.warningLabel ?? 'Bulk action')}
                </span>
              ) : null}
            </div>
            <h3
              id={`approval-title-${approval.id}`}
              className="mt-1 font-content text-[15px] font-bold leading-snug text-content-default-primary"
              dir={detectDirection(approval.title)}
            >
              {approval.title}
            </h3>
            <p className="mt-1 font-content text-xs leading-relaxed text-content-default-secondary" dir={detectDirection(approval.description)}>
              {approval.description}
            </p>
          </div>
        </div>

        <div className="space-y-3 px-4 py-3.5">
          <dl className="overflow-hidden rounded-lg border border-border-default-secondary">
            {approval.details.map((detail, index) => (
              <div
                key={`${detail.label}-${index}`}
                className="flex items-start gap-3 border-b border-border-default-secondary px-3 py-2 last:border-b-0"
              >
                <dt className="w-16 shrink-0 pt-px text-[9.5px] font-medium uppercase tracking-[0.06em] text-content-default-secondary">
                  {t(detail.label)}
                </dt>
                <dd
                  className={cn(
                    'min-w-0 flex-1 whitespace-pre-wrap break-words font-content text-[11.5px] leading-snug text-content-default-primary',
                    detail.emphasize && 'font-medium',
                  )}
                  dir={detectDirection(detail.value)}
                >
                  {detail.value}
                </dd>
              </div>
            ))}
          </dl>

          {approval.bodyPreview ? (
            <div className="rounded-lg border border-border-default-secondary bg-surface-default-secondary/60 px-3 py-2.5">
              <p className="mb-1 text-[10px] font-medium uppercase tracking-[0.06em] text-content-default-secondary">
                {t('Draft preview')}
              </p>
              <p
                dir={detectDirection(approval.bodyPreview ?? '')}
                className="max-h-64 overflow-auto whitespace-pre-wrap break-words font-content text-[11.5px] leading-relaxed text-content-default-primary"
              >
                {approval.bodyPreview}
              </p>
            </div>
          ) : null}

          {approval.note ? (
            <div className="flex items-start gap-2 rounded-lg bg-surface-default-secondary px-2.5 py-2 text-[11px] leading-relaxed text-content-default-secondary">
              <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
              <span dir={detectDirection(approval.note)} className="font-content">{approval.note}</span>
            </div>
          ) : null}

          <div className="flex flex-wrap items-center gap-2 pt-0.5">
            <Button
              type="button"
              variant="primary"
              disabled={approval.approveDisabled}
              onClick={() => onApprove(approval)}
            >
              <Check aria-hidden="true" />
              {t('Approve')}
            </Button>
            <Button
              type="button"
              variant="outline"
              disabled={approval.denyDisabled}
              onClick={() => onDeny(approval)}
              title={`${t('Deny')} (Esc)`}
            >
              <X aria-hidden="true" />
              {t('Deny')}
            </Button>
          </div>
          <p className="text-[10.5px] text-content-default-secondary">
            {t('Nothing changes until you approve.')}
          </p>
        </div>
      </div>

    </>
  );
}
