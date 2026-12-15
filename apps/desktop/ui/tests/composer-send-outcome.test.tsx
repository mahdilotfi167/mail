import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { AppProvider } from '@/app/app-context';
import { ActionProvider } from '@/app/actions';
import { TooltipProvider } from '@/components/ui/tooltip';
import { Toasts } from '@/components/states/toasts';
import { Composer } from '@/components/composer/composer';
import { mockDispatch, resetMockRuntime } from '@/api/mock';
import type { ComposerDraft } from '@/api/types';

/**
 * W5/W6/W7: what the composer does with the runtime's answers. The runtime is
 * replaced by a recorder so the test controls each answer and sees every
 * request the composer makes.
 */
type Call = { op: string; draft?: ComposerDraft; receipt?: string };
const calls: Call[] = [];
const confirmed = { status: 'confirmed', messageId: null, undoSeconds: 0 };
let sendResult: () => Promise<unknown>;
let saveResult: (draft: ComposerDraft | undefined) => unknown;
let saveCount = 0;

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (command: string, args?: { request?: Record<string, unknown> }) => {
    if (command !== 'mail_command' || !args?.request) throw new Error(`unexpected command ${command}`);
    const request = args.request as { op: string; draft?: ComposerDraft };
    if (request.op === 'save_draft') {
      calls.push({ op: request.op, draft: structuredClone(request.draft) });
      saveCount += 1;
      return saveResult(request.draft);
    }
    if (request.op === 'send_message') {
      calls.push({ op: request.op, draft: structuredClone(request.draft) });
      return sendResult();
    }
    if (request.op === 'acknowledge_composer_send') {
      calls.push({ op: request.op, receipt: args.request.receipt as string });
      return { acknowledged: true };
    }
    return mockDispatch(request as never);
  }),
}));

const BLANK: ComposerDraft = { accountId: 'acc-1', to: [], cc: [], bcc: [], subject: '', body: '', attachments: [], kind: 'new' };

function mount(onClose = vi.fn(), initial = BLANK) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={0}>
            <ActionProvider>
              <AppProvider>
                <Composer initial={initial} originalText={initial.replyTo ? 'Original before reply' : undefined} onClose={onClose} />
                <Toasts />
              </AppProvider>
            </ActionProvider>
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
  return onClose;
}

async function fill(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByPlaceholderText('Type a name or address'), 'someone@bluteam.ir{Enter}');
  await user.type(screen.getByLabelText('Subject'), 'Outcome test');
  await user.type(screen.getByPlaceholderText('Write your message…'), 'Body text');
}

async function press(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'Send' }));
  const anyway = await screen.findByRole('button', { name: 'Send anyway' }, { timeout: 500 }).catch(() => null);
  if (anyway) await user.click(anyway);
}

const sends = () => calls.filter((call) => call.op === 'send_message');
const saves = () => calls.filter((call) => call.op === 'save_draft');

describe('composer send outcome', () => {
  beforeEach(() => {
    calls.length = 0;
    saveCount = 0;
    sendResult = async () => confirmed;
    saveResult = (draft) => ({ status: 'confirmed', draftId: draft?.id ?? `draft-${saveCount}`, savedAt: new Date().toISOString() });
    resetMockRuntime();
    Object.defineProperty(window, '__TAURI_INTERNALS__', { configurable: true, value: {} });
    window.history.replaceState(null, '', '/?mock=0');
  });

  it('W7: a confirmed send closes the composer and says it was sent, not that it failed', async () => {
    sendResult = async () => ({ ...confirmed, receipt: 'opaque-receipt', needsReconcile: true });
    const user = userEvent.setup();
    const onClose = mount();
    await fill(user);
    await press(user);

    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1), { timeout: 5000 });
    expect(sends()).toHaveLength(1);
    expect(calls.filter((call) => call.op === 'acknowledge_composer_send')).toEqual([
      { op: 'acknowledge_composer_send', receipt: 'opaque-receipt' },
    ]);
    expect(await screen.findByText('Message sent.')).toBeInTheDocument();
    expect(screen.queryByText(/couldn't complete/i)).not.toBeInTheDocument();
    // There is nothing to undo, so no Undo that does nothing is offered (W6).
    expect(screen.queryByRole('button', { name: 'Undo' })).not.toBeInTheDocument();
  });

  it('W7: explicit rejection keeps the composition and allows deliberate correction, not an automatic write', async () => {
    sendResult = async () => ({ status: 'rejected', error: 'Synthetic rejection' });
    const user = userEvent.setup();
    const onClose = mount();
    await fill(user);
    await press(user);

    expect(await screen.findByRole('alert')).toHaveTextContent('Synthetic rejection');
    expect(onClose).not.toHaveBeenCalled();
    expect(sends()).toHaveLength(1);
    expect(screen.getByLabelText('Subject')).toHaveValue('Outcome test');
    expect(screen.getByPlaceholderText('Write your message…')).toHaveValue('Body text');
    expect(saves()).toHaveLength(0);
    expect(screen.getByRole('button', { name: 'Send' })).toBeEnabled();
  });

  it.each(['unknown', 'IPC failure', 'old response', 'invalid confirmation'])('W7: %s never unlocks a new message or starts autosave', async (outcome) => {
    sendResult = async () => {
      if (outcome === 'IPC failure') throw 'Synthetic rejection'; // Text doesn't establish status.
      if (outcome === 'old response') return { messageId: 'legacy', undoSeconds: 0 };
      if (outcome === 'invalid confirmation') return { status: 'confirmed', receipt: 'bad' };
      return { status: 'unknown', error: 'Synthetic rejection' };
    };
    const user = userEvent.setup();
    const onClose = mount();
    await fill(user);
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(/a missing Sent copy does not prove/i);
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Send options' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Remove someone@bluteam.ir' })).toBeVisible();
    expect(screen.getByLabelText('Subject')).toHaveValue('Outcome test');
    const body = screen.getByPlaceholderText('Write your message…');
    expect(body).toHaveValue('Body text');
    await user.type(body, ' with new edits');
    await user.keyboard('{Control>}{Enter}{/Control}');
    if (outcome === 'unknown') await act(async () => { await new Promise((resolve) => setTimeout(resolve, 950)); });
    expect(onClose).not.toHaveBeenCalled();
    expect(calls.map((call) => call.op)).toEqual(['send_message']);
  });

  it('W7: a saved draft remains in the editor after an unknown result', async () => {
    sendResult = async () => ({ status: 'unknown', error: 'Draft update not confirmed' });
    const user = userEvent.setup();
    const onClose = mount(vi.fn(), { ...BLANK, id: 'existing-id' });
    await fill(user);
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Draft update not confirmed');
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    expect(sends()[0]?.draft?.id).toBe('existing-id');
    expect(saves()).toHaveLength(0);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('W7: an ambiguous autosave does not create another item or let Send through', async () => {
    saveResult = () => ({ status: 'unknown', error: 'Draft creation not confirmed' });
    const user = userEvent.setup();
    mount();
    await fill(user);
    expect(await screen.findByRole('alert', {}, { timeout: 5000 })).toHaveTextContent('Draft creation not confirmed');
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    expect(sends()).toHaveLength(0);
    expect(saves()).toHaveLength(1);
  });

  it('W7: an invalid recipient never dispatches Send or opens a bypass dialog', async () => {
    const user = userEvent.setup();
    mount();
    await user.type(screen.getByLabelText('To'), 'bad-address{Enter}');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByRole('alert')).toHaveTextContent("recipient addresses isn't valid");
    expect(screen.queryByRole('button', { name: 'Send anyway' })).not.toBeInTheDocument();
    expect(sends()).toHaveLength(0);
  });

  it('W7: Send cannot be started twice while the first is still in flight', async () => {
    let release: (value: unknown) => void = () => {};
    sendResult = () => new Promise((resolve) => { release = resolve; });
    const user = userEvent.setup();
    mount();
    await fill(user);
    await press(user);
    await waitFor(() => expect(sends()).toHaveLength(1));

    // The same send, asked for again with the keyboard action while in flight.
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }));
    });
    expect(screen.getByRole('button', { name: 'Sending…' })).toBeDisabled();
    await act(async () => release(confirmed));
    expect(sends()).toHaveLength(1);
  });

  it('W6: an undo window is only offered when the runtime reports one', async () => {
    sendResult = async () => ({ ...confirmed, messageId: 'm', undoToken: 'u', undoSeconds: 5 });
    const user = userEvent.setup();
    mount();
    await fill(user);
    await press(user);
    expect(await screen.findByRole('button', { name: 'Undo' })).toBeInTheDocument();
  });

  it('W5: autosave and send carry the draft id, so one message is one draft', async () => {
    const user = userEvent.setup();
    mount();
    await fill(user);
    await waitFor(() => expect(saves().length).toBeGreaterThan(0), { timeout: 5000 });
    expect(saves()[0]!.draft!.id).toBeUndefined();

    await user.type(screen.getByPlaceholderText('Write your message…'), ' more');
    await waitFor(() => expect(saves().length).toBeGreaterThan(1), { timeout: 5000 });
    const firstId = 'draft-1';
    for (const save of saves().slice(1)) expect(save.draft!.id).toBe(firstId);

    await press(user);
    await waitFor(() => expect(sends()).toHaveLength(1));
    expect(sends()[0]!.draft!.id).toBe(firstId);
  });

  const reply: ComposerDraft = {
    ...BLANK, kind: 'reply-all', replyTo: 'original-1', subject: 'RE: Marked original',
    to: [{ name: 'Original sender', email: 'old@bluteam.ir' }],
    cc: [{ name: 'Original Cc', email: 'cc@bluteam.ir' }],
  };

  it('W1: displays the quote separately and sends only the edited targets and prefix after Send', async () => {
    const user = userEvent.setup();
    const onClose = mount(vi.fn(), reply);
    expect(screen.getByText('Original before reply')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Remove Original sender' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Remove Original Cc' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Remove Original sender' }));
    await user.click(screen.getByRole('button', { name: 'Remove Original Cc' }));
    await user.type(screen.getByLabelText('To'), 'replacement@bluteam.ir');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sends()).toHaveLength(0);
    await user.type(screen.getByLabelText('To'), '{Enter}');
    await user.type(screen.getByPlaceholderText('Write your message…'), 'My new text');
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 950)); });
    expect(saves()).toHaveLength(0);
    expect(sends()).toHaveLength(0);
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(sends()).toEqual([{ op: 'send_message', draft: {
      ...reply, id: undefined, cc: [], to: [{ name: 'replacement@bluteam.ir', email: 'replacement@bluteam.ir' }], body: 'My new text',
    } }]);
  });

  it('W1: an ambiguous response stays visible and cannot recreate the staged draft', async () => {
    const user = userEvent.setup();
    sendResult = async () => ({ status: 'blocked', error: 'Check the exact draft in Outlook.' });
    const onClose = mount(vi.fn(), reply);
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Check the exact draft in Outlook.');
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    expect(sends()).toHaveLength(1);
    expect(saves()).toHaveLength(0);
    expect(onClose).not.toHaveBeenCalled();
  });
});
