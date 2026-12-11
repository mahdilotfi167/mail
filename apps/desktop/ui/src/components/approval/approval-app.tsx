import { useEffect, useState } from 'react';
import { ShieldCheck } from 'lucide-react';
import { approvalDecide, approvalList } from '@/api/approval';
import type { PendingApprovals } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { EmptyState } from '@/components/states/empty-state';
import { Button } from '@/components/ui/button';
import { ApprovalSheet } from '@/components/approval/approval-sheet';
import '@/styles/index.css';

export function ApprovalApp() {
  const { t } = useI18n();
  const [pending, setPending] = useState<PendingApprovals | null>(null);
  const [decided, setDecided] = useState<'approved' | 'denied' | null>(null);

  const refresh = () => {
    void approvalList().then(setPending);
  };

  useEffect(() => {
    refresh();
  }, []);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === 'mailagent:mock-approval-decision:v1') refresh();
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  const approval = pending?.approval ?? null;

  if (!approval) {
    return (
      <main className="flex h-full flex-col bg-surface-default-primary">
        <header className="flex h-14 items-center gap-2 border-b border-border-default-secondary px-4">
          <span className="flex size-8 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary"><ShieldCheck className="size-5" /></span>
          <span className="text-base font-medium">{t('Approval required')}</span>
        </header>
        <div className="flex flex-1 items-center justify-center">
          <EmptyState
            icon={<ShieldCheck />}
            title={decided === 'approved' ? t('Approved by you') : decided === 'denied' ? t('Denied by you') : t('No approvals')}
            description={t('Approvals')}
            action={{ label: t('Close'), onClick: () => window.close() }}
          />
        </div>
      </main>
    );
  }

  return (
    <main data-approval className="h-full bg-surface-default-primary">
      <ApprovalSheet
        approval={approval}
        index={pending?.index ?? 0}
        count={pending?.pendingCount ?? 1}
        onClose={() => window.close()}
        onDecide={async (decision) => {
          const result = await approvalDecide(approval.id, decision);
          setDecided(decision === 'approve' ? 'approved' : 'denied');
          setPending(result.next);
          if (result.next.pendingCount > 0) {
            // The sheet re-renders with the next pending approval.
            setDecided(null);
          } else {
            window.setTimeout(() => window.close(), 2500);
          }
        }}
      />
    </main>
  );
}
