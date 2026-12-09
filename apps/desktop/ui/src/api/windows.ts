/**
 * Window plumbing. Kept separate from mail IPC so the main window never needs
 * approval/open-window permissions except for its own windows.
 */
import { isTauri, nativeInvoke } from './native';
import type { ComposerDraft } from './types';

const COMPOSER_WIDTH = 760;
const COMPOSER_HEIGHT = 700;

export interface OpenComposerOptions {
  draft?: ComposerDraft;
  inline?: boolean;
}

export async function openComposerWindow(options: OpenComposerOptions = {}): Promise<boolean> {
  if (typeof window === 'undefined') return false;
  const draftId = options.draft?.id ?? 'new';
  try {
    localStorage.setItem('mailagent:composer-draft:v1', JSON.stringify(options.draft ?? { kind: 'new' }));
  } catch {
    /* ignore */
  }
  const url = new URL('index.html', window.location.href);
  url.hash = `/composer/${draftId}`;
  url.searchParams.set('window', 'composer');
  if (useBrowserMock()) {
    const opened = window.open(url.toString(), 'mailagent-composer', `popup,width=${COMPOSER_WIDTH},height=${COMPOSER_HEIGHT}`);
    return Boolean(opened);
  }
  if (!isTauri()) return false;
  try {
    await nativeInvoke('open_composer_window', { draftId: options.draft?.id ?? null, width: COMPOSER_WIDTH, height: COMPOSER_HEIGHT });
    return true;
  } catch {
    return false;
  }
}

export async function openMessageWindow(accountId: string, messageId: string): Promise<boolean> {
  if (typeof window === 'undefined') return false;
  const url = new URL('index.html', window.location.href);
  url.hash = `/mail/inbox/${encodeURIComponent(messageId)}`;
  url.searchParams.set('window', 'message');
  if (useBrowserMock()) {
    return Boolean(window.open(url.toString(), `mailagent-message-${messageId}`, 'popup,width=980,height=760'));
  }
  if (!isTauri()) return false;
  try {
    await nativeInvoke('open_message_window', { accountId, messageId });
    return true;
  } catch {
    return false;
  }
}

export async function openApprovalWindow(): Promise<boolean> {
  if (typeof window === 'undefined') return false;
  if (useBrowserMock()) {
    const url = new URL('approval.html', window.location.href);
    const opened = window.open(url.toString(), 'mailagent-approval', 'popup,width=560,height=720');
    if (opened) {
      opened.focus();
      return true;
    }
    return false;
  }
  if (!isTauri()) return false;
  try {
    await nativeInvoke('open_approval_window');
    return true;
  } catch {
    return false;
  }
}

function useBrowserMock(): boolean {
  if (typeof window === 'undefined') return true;
  const params = new URLSearchParams(window.location.search);
  if (params.get('mock') === '0') return false;
  if (params.get('mock') === '1') return true;
  return !isTauri();
}
