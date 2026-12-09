import { afterEach, describe, expect, it, vi } from 'vitest';
import { OWA_MESSAGE, type Reply } from '../src/owa/protocol';

const origin = 'https://mail.example.test';
const revision = '6a6814c2-9d79-4632-8d75-3db5b8a2c6e7';
const replyWithInbox = (id: string) => Response.json({ Body: { ResponseMessages: { Items: [
  { ResponseClass: 'Success', ResponseCode: 'NoError', Folders: [{ FolderId: { Id: id } }] },
] } } });

async function bridge() {
  vi.resetModules();
  const document = { cookie: 'X-OWA-CANARY=original', querySelector: () => null };
  const location = new URL(`${origin}/owa/`);
  const world = {};
  Object.assign(world, { top: world });
  vi.stubGlobal('window', world);
  vi.stubGlobal('document', document);
  vi.stubGlobal('location', location);
  vi.stubGlobal('__owaAgentBridgeV1', false);
  const config = vi.fn(async () => ({ origin, revision }));
  const addListener = vi.fn<(handler: (message: object, sender: chrome.runtime.MessageSender, reply: (value: Reply<unknown>) => void) => boolean) => void>();
  vi.stubGlobal('chrome', { runtime: { id: 'test-extension', getURL: (path: string) => `chrome-extension://test-extension/${path}`,
    sendMessage: config, onMessage: { addListener } } });
  const fetcher = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', fetcher);
  await import('../src/content/owa-bridge');
  const listener = addListener.mock.calls[0]![0];
  const send = (args: object) => new Promise<Reply<unknown>>(resolve => {
    expect(listener({ type: OWA_MESSAGE, origin, revision, ...args },
      { id: 'test-extension', url: 'chrome-extension://test-extension/sidepanel.html' }, resolve)).toBe(true);
  });
  return { document, config, fetcher, send };
}

afterEach(() => vi.unstubAllGlobals());

describe('read-only mailbox connection checks', () => {
  it('connects even when each successful Inbox response renews the token', async () => {
    const { document, fetcher, send } = await bridge();
    fetcher.mockImplementation(async () => {
      document.cookie = `X-OWA-CANARY=rotation-${fetcher.mock.calls.length}`;
      return replyWithInbox('same-inbox');
    });
    const first = await send({ action: 'health' });
    expect(first).toMatchObject({ ok: true, value: { mailboxId: 'same-inbox', session: expect.any(String) } });
    expect(await send({ action: 'health' })).toEqual(first);
    expect(fetcher.mock.calls.map(([, options]) => new Headers(options?.headers).get('X-OWA-CANARY')))
      .toEqual(['original', 'rotation-1']);
  });

  it('uses the renewed token for a previously approved write only after verifying the same Inbox', async () => {
    const { document, fetcher, send } = await bridge();
    fetcher.mockImplementationOnce(async () => replyWithInbox('first-inbox'));
    const old = await send({ action: 'health' });
    if (!old.ok) throw new Error('Expected initial connection');
    const { session } = old.value as { session: string };
    const input = { mode: 'new', subject: '', body: '' }, options = { timeZone: 'UTC' };
    const prepared = await send({ action: 'prepare', name: 'create_draft', session, input, options });
    if (!prepared.ok) throw new Error('Expected a pending approval');
    const { ticket } = prepared.value as { ticket: string };
    document.cookie = 'X-OWA-CANARY=renewed';
    fetcher.mockImplementationOnce(async () => {
      document.cookie = 'X-OWA-CANARY=verified';
      return replyWithInbox('first-inbox');
    }).mockImplementationOnce(async () => Response.json({ Body: { ResponseMessages: { Items: [
      { ResponseClass: 'Success', ResponseCode: 'NoError', Items: [{ ItemId: { Id: 'draft-id' } }] },
    ] } } }));
    expect(await send({ action: 'run', name: 'create_draft', session, input, options, ticket })).toMatchObject({ ok: true, value: { created: true } });
    expect(fetcher.mock.calls.map(([url, init]) => [new URL(String(url)).searchParams.get('action'), new Headers(init?.headers).get('X-OWA-CANARY')]))
      .toEqual([['GetFolder', 'original'], ['GetFolder', 'renewed'], ['CreateItem', 'verified']]);
    expect(await send({ action: 'run', name: 'create_draft', session, input, options, ticket })).toEqual({ ok: false, code: 'approval' });
    expect(fetcher).toHaveBeenCalledTimes(3);
  });

  it('invalidates earlier approvals when the Inbox changes', async () => {
    const { document, fetcher, send } = await bridge();
    fetcher.mockImplementationOnce(async () => replyWithInbox('first-inbox'));
    const old = await send({ action: 'health' });
    if (!old.ok) throw new Error('Expected initial connection');
    const { session } = old.value as { session: string };
    const input = { mode: 'new', subject: '', body: '' }, options = { timeZone: 'UTC' };
    const prepared = await send({ action: 'prepare', name: 'create_draft', session, input, options });
    if (!prepared.ok) throw new Error('Expected a pending approval');
    const { ticket } = prepared.value as { ticket: string };

    document.cookie = 'X-OWA-CANARY=changed';
    fetcher.mockImplementationOnce(async () => replyWithInbox('different-inbox'));
    expect(await send({ action: 'run', name: 'create_draft', session, input, options, ticket })).toEqual({ ok: false, code: 'stale' });
    expect(fetcher.mock.calls.map(([, options]) => new Headers(options?.headers).get('X-OWA-CANARY')))
      .toEqual(['original', 'changed']);
  });

  it('does not retry after a settings change', async () => {
    const { config, fetcher, send } = await bridge();
    fetcher.mockImplementationOnce(async () => {
      config.mockResolvedValue({ origin, revision: '6a6814c2-9d79-4632-8d75-3db5b8a2c6e8' });
      return replyWithInbox('first-inbox');
    });
    expect(await send({ action: 'health' })).toEqual({ ok: false, code: 'stale' });
    expect(fetcher).toHaveBeenCalledOnce();
  });

  it('does not trust an Inbox probe if the token changes again after response headers arrive', async () => {
    const { document, config, fetcher, send } = await bridge();
    fetcher.mockImplementation(async () => {
      document.cookie = 'X-OWA-CANARY=renewed';
      config.mockImplementation(async () => {
        document.cookie = 'X-OWA-CANARY=unexpected';
        return { origin, revision };
      });
      return replyWithInbox('first-inbox');
    });
    expect(await send({ action: 'health' })).toEqual({ ok: false, code: 'stale' });
    expect(fetcher).toHaveBeenCalledOnce();
  });
});
