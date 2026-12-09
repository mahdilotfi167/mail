import { z } from 'zod';
import { bindingSchema, failures, isWrite, MailboxError, OWA_MESSAGE, type Binding, type Input, type MailboxOptions, type Operation, type Reply } from './protocol';
import { exchangePermission, isExchangePage, savedExchangeServer, type ExchangeServer } from './server-config';

async function mailboxTab(server: ExchangeServer) {
  if (typeof chrome === 'undefined' || !chrome.tabs?.query) throw new MailboxError('noTab');
  const tabs = await chrome.tabs.query({ url: exchangePermission(server.origin) });
  const matches = tabs.filter(tab => tab.id !== undefined && tab.url && isExchangePage(tab.url, server.origin));
  // Each window can have an active tab, so prefer the most recently used Outlook tab across windows.
  matches.sort((a, b) => (b.lastAccessed ?? 0) - (a.lastAccessed ?? 0) || Number(b.active) - Number(a.active));
  const tabId = matches[0]?.id;
  if (tabId === undefined) throw new MailboxError('noTab');
  return tabId;
}

async function message<T>(target: Omit<Binding, 'session' | 'mailboxId'>, args: object, writing = false): Promise<T> {
  const { tabId, documentId, origin, revision } = target;
  const server = await savedExchangeServer();
  if (server?.origin !== origin || server.revision !== revision) throw new MailboxError('stale');
  if (!await chrome.permissions.contains({ origins: [exchangePermission(origin)] })) throw new MailboxError('access');
  let reply: Reply<T>;
  try { reply = await chrome.tabs.sendMessage(tabId, { type: OWA_MESSAGE, origin, revision, ...args }, { documentId }); }
  catch { throw new MailboxError(writing ? 'uncertain' : 'noBridge'); }
  if (reply?.ok === true) return reply.value;
  throw new MailboxError(reply?.ok === false && Object.hasOwn(failures, reply.code) ? reply.code : writing ? 'uncertain' : 'response');
}

export async function connect(expected?: ExchangeServer) {
  const server = await savedExchangeServer();
  if (!server) throw new MailboxError('configure');
  if (expected && (expected.origin !== server.origin || expected.revision !== server.revision)) throw new MailboxError('stale');
  if (!await chrome.permissions.contains({ origins: [exchangePermission(server.origin)] })) throw new MailboxError('access');
  const tabId = await mailboxTab(server);
  let documentId: string | undefined;
  try {
    // Verify the tab again before injecting; the listener also refuses mismatched origins and paths.
    if (!isExchangePage((await chrome.tabs.get(tabId)).url ?? '', server.origin)) throw new MailboxError('stale');
    const [frame] = await chrome.scripting.executeScript({ target: { tabId, frameIds: [0] }, files: ['content/owa-bridge.js'], world: 'ISOLATED' });
    documentId = frame?.documentId;
  } catch (error) { throw error instanceof MailboxError ? error : new MailboxError('noBridge'); }
  if (!documentId) throw new MailboxError('noBridge');
  const target = { tabId, documentId, ...server };
  const status = z.object({ session: z.uuid(), mailboxId: z.string().min(1), version: z.string().optional(), mock: z.boolean().optional() }).safeParse(await message(target, { action: 'health' }));
  if (!status.success) throw new MailboxError('response');
  const { session, mailboxId, version, mock } = status.data;
  return { binding: { ...target, session, mailboxId }, version, mock };
}

export const permitSchema = z.object({ ticket: z.uuid(), expiresAt: z.number(), binding: bindingSchema, review: z.unknown().optional() });
export type Permit = z.infer<typeof permitSchema>;
export async function prepare(binding: Binding, name: Operation, input: unknown, options: MailboxOptions): Promise<Permit> {
  const result = await message<Record<string, unknown>>(binding, { action: 'prepare', session: binding.session, name, input, options });
  return permitSchema.parse({ ...result, binding });
}

export function invoke<K extends Operation>(binding: Binding, name: K, input: Input<K>, options: MailboxOptions, ticket?: string) {
  return message<unknown>(binding, { action: 'run', session: binding.session, name, input, options, ticket }, isWrite(name));
}
