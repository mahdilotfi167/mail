import { useEffect, useState } from 'react';
import type { Approval, PendingApprovals } from '@/api/types';
import { approvalDecide, approvalFocus, approvalList } from '@/api/approval';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { EmptyState } from '@/components/states/empty-state';
import { ShieldCheck } from 'lucide-react';
import { ApprovalSheet } from './approval-sheet';

export function ApprovalDialog() {
  const { approvalOpen, setApprovalOpen, pendingApproval, setPendingApproval, toast } = useApp();
  const { t } = useI18n();
  const [pending, setPending] = useState<PendingApprovals | null>(null);
  const [index, setIndex] = useState(0);

  useEffect(() => {
    if (!approvalOpen) return;
    void approvalFocus().catch(() => undefined);
    void approvalList().then((result) => {
      setPending(result);
      setIndex(0);
      setPendingApproval(result.approval ?? undefined);
    });
  }, [approvalOpen, setPendingApproval]);

  useEffect(() => {
    if (!approvalOpen) return;
    const onMessage = (event: MessageEvent) => {
      if (event.data?.type === 'mailagent:approval-decided') {
        void approvalList().then((result) => {
          setPending(result);
          setPendingApproval(result.approval ?? undefined);
          if (result.pendingCount === 0) setApprovalOpen(false);
        });
      }
    };
    const onStorage = (event: StorageEvent) => {
      if (event.key === 'mailagent:mock-approval-decision:v1') {
        void approvalList().then((result) => {
          setPending(result);
          setPendingApproval(result.approval ?? undefined);
        });
      }
    };
    window.addEventListener('message', onMessage);
    window.addEventListener('storage', onStorage);
    return () => {
      window.removeEventListener('message', onMessage);
      window.removeEventListener('storage', onStorage);
    };
  }, [approvalOpen, setApprovalOpen, setPendingApproval]);

  if (!approvalOpen) return null;
  const current: Approval | undefined = pending?.approval ?? pendingApproval;
  if (!current) {
    return (
      <Dialog open onOpenChange={() => setApprovalOpen(false)}>
        <DialogContent width={520}>
          <EmptyState icon={<ShieldCheck />} title={t('No approvals')} description={t('Approvals')} action={{ label: t('Close'), onClick: () => setApprovalOpen(false) }} />
        </DialogContent>
      </Dialog>
    );
  }

  return (
    <Dialog open onOpenChange={(open) => !open && setApprovalOpen(false)}>
      <DialogContent width={560} className="p-0" aria-label={t('Approval required')}>
        <div className="max-h-[min(720px,calc(100vh-48px))] overflow-hidden">
          <ApprovalSheet
            approval={current}
            index={index}
            count={pending?.pendingCount ?? 1}
            embedded
            onClose={() => setApprovalOpen(false)}
            onDecide={async (decision) => {
              const result = await approvalDecide(current.id, decision);
              setPending(result.next);
              setIndex(0);
              setPendingApproval(result.next.approval ?? undefined);
              toast(decision === 'approve' ? t('Approved by you') : t('Denied by you'));
              if (result.next.pendingCount === 0 || result.status === 'expired' || result.status === 'stale') setApprovalOpen(false);
            }}
          />
        </div>
      </DialogContent>
    </Dialog>
  );
}
