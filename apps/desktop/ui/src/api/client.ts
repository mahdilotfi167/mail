/**
 * Public typed API bridge used by the UI.
 *
 * `mailCommand('list_conversations', { ...fields })` calls
 * `invoke('mail_command', { request: { op, ...fields } })` in Tauri, and the
 * seeded mock in browser dev/tests. Components never call `invoke` directly.
 */
import { mockDispatch } from './mock';
import { isTauri, nativeMailCommand } from './native';
import type { MailRequest, MailResponseMap } from './types';

export type MailFields<K extends MailRequest['op']> = Omit<Extract<MailRequest, { op: K }>, 'op'>;

export function useMock(): boolean {
  if (typeof window === 'undefined') return true;
  const params = new URLSearchParams(window.location.search);
  if (params.get('mock') === '0') return false;
  if (params.get('mock') === '1') return true;
  const env = (import.meta as ImportMeta & { env?: Record<string, string> }).env;
  if (env?.VITE_USE_MOCK === '1') return true;
  return !isTauri();
}

export async function mailCommand<K extends MailRequest['op']>(
  op: K,
  fields: MailFields<K>,
): Promise<MailResponseMap[K]> {
  const request = { op, ...fields } as Extract<MailRequest, { op: K }>;
  if (useMock()) return mockDispatch(request);
  return nativeMailCommand(request);
}

/** Developer/demo controls: seeds offline and error states in mock mode. */
export async function simulate(state: Parameters<typeof mockDispatch>[0] extends never ? never : {
  offline?: boolean;
  banners?: { id: string; kind: 'sign-in' | 'connection' | 'certificate' | 'provider' | 'offline' | 'conflict'; message: string; actionLabel?: string }[];
  sync?: MailResponseMap['sync_action']['sync'];
}) {
  if (useMock()) return mockDispatch({ op: 'simulate', state });
  return undefined;
}
