import { mockRuntime } from './mock';
import { useMock } from './client';
import { nativeApprovalDecide, nativeApprovalFocus, nativeApprovalList } from './native';
import type { ApprovalDecisionResult, PendingApprovals } from './types';

export async function approvalList(): Promise<PendingApprovals> {
  return useMock() ? mockRuntime().approvalList() : nativeApprovalList();
}

export async function approvalDecide(
  approvalId: string,
  decision: 'approve' | 'deny',
): Promise<ApprovalDecisionResult> {
  if (useMock()) {
    const result = await mockRuntime().approvalDecide(approvalId, decision);
    try {
      window.opener?.postMessage({ type: 'mailagent:approval-decided', approvalId, decision }, '*');
    } catch {
      /* ignore */
    }
    return result;
  }
  return nativeApprovalDecide(approvalId, decision);
}

export async function approvalFocus(): Promise<void> {
  if (useMock()) {
    window.focus();
    return;
  }
  await nativeApprovalFocus();
}

export function resetMockApproval() {
  mockRuntime().resetApproval();
}
