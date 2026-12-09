import { z } from 'zod';
import { canaryCookie, createClient } from '@/owa/client';
import { health, inspectDraft, operate } from '@/owa/operations';
import { isWrite, MailboxError, optionsSchema, OWA_MESSAGE, schemas, type Operation, type Reply } from '@/owa/protocol';
import { isExchangePage, parseExchangeServer } from '@/owa/server-config';
import { randomOwaId } from '@/owa/random-id';

const request = z.object({ type: z.literal(OWA_MESSAGE), action: z.enum(['health', 'prepare', 'run']),
  origin: z.string(), revision: z.uuid(), session: z.uuid().optional(), name: z.string().optional(), input: z.unknown().optional(), options: optionsSchema.optional(), ticket: z.uuid().optional() });
const tickets = new Map<string, { key: string; expiresAt: number }>();
const TTL = 15 * 60_000;
let lastCanary: string | undefined;
let lastRevision: string | undefined;
let mailboxId: string | undefined;
let session = randomOwaId();
let reads = 0;
let writing = false;
let networkQueue = Promise.resolve();

function invalidateSession() {
  mailboxId = undefined;
  lastCanary = undefined;
  session = randomOwaId();
  tickets.clear();
}

function cookie(origin: string, revision: string) {
  if (revision !== lastRevision) {
    lastRevision = revision;
    invalidateSession();
  }
  if (!isExchangePage(location.href, origin) ||
      /^\/owa\/auth(?:\/|$)/i.test(location.pathname) || document.querySelector('input[type="password"]')) {
    invalidateSession();
    throw new MailboxError('signIn');
  }
  const canary = canaryCookie(document.cookie);
  if (!canary) { invalidateSession(); throw new MailboxError('signIn'); }
  return canary;
}

function serial<T>(run: () => Promise<T>) {
  const result = networkQueue.then(run);
  networkQueue = result.then(() => undefined, () => undefined);
  return result;
}

async function handle(message: z.infer<typeof request>) {
  const { origin, revision } = message;
  if (!isExchangePage(location.href, origin)) throw new MailboxError('stale');
  const assertCurrent = async () => {
    const stored = parseExchangeServer(await chrome.runtime.sendMessage({ type: 'owaagent:bridge-config' }));
    if (stored?.origin !== origin || stored.revision !== revision) throw new MailboxError('stale');
  };
  await assertCurrent();
  const currentCanary = () => cookie(origin, revision);
  const invalidateOnAuthError = (error: unknown) => {
    if (error instanceof MailboxError && (error.code === 'signIn' || error.code === 'canary')) invalidateSession();
  };
  const probe = async () => {
    let refreshedCanary: string | undefined;
    try {
      const state = await health(createClient(origin, currentCanary, async (url, init) => {
        const response = await fetch(url, init);
        if (response.ok) refreshedCanary = currentCanary();
        return response;
      }));
      await assertCurrent();
      if (currentCanary() !== refreshedCanary) throw new MailboxError('stale');
      // The canary protects requests, not mailbox identity. Exchange can renew it
      // on every successful response. Only a different Inbox invalidates approvals.
      if (mailboxId !== state.mailboxId) invalidateSession();
      mailboxId = state.mailboxId;
      lastCanary = refreshedCanary;
      return state;
    } catch (error) {
      invalidateOnAuthError(error);
      throw error;
    }
  };
  if (message.action === 'health') {
    if (reads >= 3 || writing) throw new MailboxError('busy');
    reads++;
    try { return await serial(async () => { await assertCurrent(); return { ...await probe(), session }; }); }
    finally { reads--; }
  }
  const assertSession = () => {
    currentCanary();
    if (!mailboxId || message.session !== session) throw new MailboxError('stale');
  };
  const verifyMailbox = async () => {
    await assertCurrent();
    assertSession();
    if (currentCanary() !== lastCanary) await probe();
    assertSession();
  };
  const fetchOwa = createClient(origin, () => {
    assertSession();
    const canary = currentCanary();
    if (canary !== lastCanary) throw new MailboxError('stale');
    return canary;
  });
  const boundCall = (beforeRequest?: (action: Parameters<typeof fetchOwa>[0]) => void): typeof fetchOwa => (...args) => serial(async () => {
    await verifyMailbox();
    if (currentCanary() !== lastCanary) throw new MailboxError('stale');
    beforeRequest?.(args[0]);
    try { return await fetchOwa(...args); }
    catch (error) {
      invalidateOnAuthError(error);
      throw error;
    }
  });
  assertSession();
  if (!message.name || !Object.hasOwn(schemas, message.name) || !message.options) throw new MailboxError('input');
  const name = message.name as Operation;
  const parsed = schemas[name].safeParse(message.input);
  if (!parsed.success) throw new MailboxError('input');
  const input = parsed.data;
  const write = isWrite(name);
  if (writing || reads >= 3) throw new MailboxError('busy');
  const key = JSON.stringify([name, input, message.options]);
  if (message.action === 'prepare') {
    if (!write) throw new MailboxError('input');
    reads++;
    try {
      const review = name === 'send_message' ? await inspectDraft(boundCall(), schemas.send_message.parse(input)) : undefined;
      await serial(verifyMailbox);
      const now = Date.now();
      for (const [id, ticket] of tickets) if (ticket.expiresAt <= now) tickets.delete(id);
      if (tickets.size >= 100) throw new MailboxError('limit');
      const ticket = randomOwaId(), expiresAt = now + TTL;
      tickets.set(ticket, { key, expiresAt });
      return { ticket, expiresAt, review };
    } finally { reads--; }
  }
  if (!write) {
    reads++;
    try {
      const value = await operate(name, input, boundCall(), message.options);
      await serial(verifyMailbox);
      return value;
    } finally { reads--; }
  }
  const ticket = message.ticket && tickets.get(message.ticket);
  if (!ticket || ticket.key !== key || ticket.expiresAt <= Date.now()) throw new MailboxError('approval');
  tickets.delete(message.ticket!);
  writing = true;
  let sent = false;
  try {
    return await operate(name, input, boundCall(action => {
      if (['CreateItem', 'SendItem', 'MoveItem', 'UpdateItem', 'SetMailboxAutoReplyConfiguration'].includes(action)) sent = true;
    }), message.options);
  } catch (error) {
    // A failed batch may have succeeded for some items. Never retry a submitted mutation.
    if (sent) throw new MailboxError('uncertain');
    throw error;
  } finally { writing = false; }
}

// Repeated health checks may inject this bundle into the same isolated world.
const world = globalThis as typeof globalThis & { __owaAgentBridgeV1?: boolean };
if (window === window.top && isExchangePage(location.href, location.origin) && !world.__owaAgentBridgeV1) {
  world.__owaAgentBridgeV1 = true;
  chrome.runtime.onMessage.addListener((message, sender, reply: (value: Reply<unknown>) => void) => {
    if (sender.id !== chrome.runtime.id ||
        !['sidepanel.html', 'options.html'].some(path => chrome.runtime.getURL(path) === sender.url?.split(/[?#]/)[0])) return;
    const parsed = request.safeParse(message);
    if (!parsed.success) return;
    if (parsed.data.action !== 'health' && sender.url?.split(/[?#]/)[0] !== chrome.runtime.getURL('sidepanel.html')) return;
    void handle(parsed.data).then(value => reply({ ok: true, value }), error => reply({ ok: false, code: error instanceof MailboxError ? error.code : 'response' }));
    return true;
  });
}
