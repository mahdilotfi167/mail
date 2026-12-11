/**
 * Native transport. This is the only module that imports Tauri APIs for mail
 * IPC, so browser dev and tests can replace it wholesale with the mock.
 */
import { invoke } from '@tauri-apps/api/core';
import type {
  ApprovalDecisionResult,
  MailRequest,
  MailResponseMap,
  PendingApprovals,
} from './types';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * The one mail IPC entry point:
 *   invoke('mail_command', { request: { op: 'list_conversations', ... } })
 */
export async function nativeMailCommand<K extends MailRequest['op']>(
  request: Extract<MailRequest, { op: K }>,
): Promise<MailResponseMap[K]> {
  try {
    return await invoke<MailResponseMap[K]>('mail_command', { request });
  } catch (error) {
    // Tauri rejects with the native message as a plain string, not an Error.
    if (typeof error === 'string' && error) throw new Error(error);
    throw error;
  }
}

/** Export for the shell/window plumbing; commands live behind their own capability. */
export async function nativeInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export async function nativeApprovalList(): Promise<PendingApprovals> {
  return invoke<PendingApprovals>('approval_list');
}

export async function nativeApprovalDecide(
  approvalId: string,
  decision: 'approve' | 'deny',
): Promise<ApprovalDecisionResult> {
  return invoke<ApprovalDecisionResult>('approval_decide', { approvalId, decision });
}

export async function nativeApprovalFocus(): Promise<void> {
  await invoke('approval_focus');
}

/** Settings → Notifications: prove the OS notification path works. */
export async function sendTestNotification(): Promise<void> {
  if (!isTauri()) return;
  await invoke('send_test_notification');
}
