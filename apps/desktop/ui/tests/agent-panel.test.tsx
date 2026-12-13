import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { emitMockLive } from '@/api/live';
import { resetMockRuntime } from '@/api/mock';
import { AppProvider } from '@/app/app-context';
import { SettingsProvider } from '@/app/settings-context';
import { AgentPanel } from '@/components/ai/agent-panel';
import { TooltipProvider } from '@/components/ui/tooltip';
import { I18nProvider } from '@/i18n/i18n';
import { liveTurns } from '@/lib/agent-live';
import type { LiveAgentEnvelope } from '@/api/types';

function mount() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 0 }, mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={0}>
            <AppProvider>
              <AgentPanel width={420} />
            </AppProvider>
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  window.location.hash = '#/mail/f-inbox';
  resetMockRuntime();
  liveTurns.reset();
});
afterEach(() => liveTurns.reset());

describe('assistant panel', () => {
  it('opens the history in place of the chat, never beside it', async () => {
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.queryByPlaceholderText('Ask about your mail…')).not.toBeInTheDocument();
    const history = screen.getByRole('region', { name: 'History' });
    expect(history).toBeVisible();
    expect(within(history).getByRole('button', { name: 'Back to chat' })).toBeVisible();
    expect(input).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Back to chat' }));
    expect(await screen.findByPlaceholderText('Ask about your mail…')).toBeVisible();
  });

  it('lists chats under a date heading and filters them by search', async () => {
    const user = userEvent.setup();
    mount();
    await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.click(screen.getByRole('button', { name: 'History' }));
    const history = screen.getByRole('region', { name: 'History' });
    expect(within(history).getAllByRole('heading', { level: 3 }).length).toBeGreaterThan(0);
    const buttons = within(history).getAllByRole('button').filter((button) => button.hasAttribute('aria-current') || button.querySelector('span'));
    expect(buttons.length).toBeGreaterThan(1);
    await user.type(within(history).getByLabelText('Search chats'), 'zzzz-no-such-chat');
    expect(within(history).getByText('No chats match.')).toBeVisible();
  });

  it('picks a chat from the history and returns to it', async () => {
    const user = userEvent.setup();
    mount();
    await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.click(screen.getByRole('button', { name: 'History' }));
    const history = screen.getByRole('region', { name: 'History' });
    const items = within(history).getAllByRole('listitem');
    await user.click(within(items[0]!).getByRole('button'));
    expect(await screen.findByPlaceholderText('Ask about your mail…')).toBeVisible();
    expect(screen.queryByRole('region', { name: 'History' })).not.toBeInTheDocument();
  });

  it('shows real context usage instead of a fixed 10%', async () => {
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    const before = screen.getByRole('img', { name: /Context used/ });
    expect(before).not.toHaveAttribute('aria-label', expect.stringContaining('12.4'));
    await user.type(input, 'Summarize unread mail{Enter}');
    await waitFor(() => expect(screen.getByText(/Here is what I found/)).toBeInTheDocument(), { timeout: 10000 });
    const after = screen.getByRole('img', { name: /Context used/ });
    expect(after.getAttribute('aria-label')).toMatch(/of .*tokens/);
    expect(after.textContent).not.toBe('10%');
  });

  it('writes the answer progressively while the turn is still running', async () => {
    localStorage.setItem('mailagent:mock-agent-stream-ms', '30');
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.type(input, 'Summarize unread mail{Enter}');
    // Part of the answer is on screen while Stop is still offered.
    await waitFor(() => expect(screen.getByText(/Here is what/)).toBeInTheDocument(), { timeout: 10000 });
    expect(screen.getByRole('button', { name: /Stop/ })).toBeVisible();
    expect(screen.queryByText(/need action\./)).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/need action\./)).toBeInTheDocument(), { timeout: 10000 });
    await waitFor(() => expect(screen.queryByRole('button', { name: /Stop/ })).not.toBeInTheDocument());
  }, 30000);

  it('shows the tool row running first, then completed', async () => {
    localStorage.setItem('mailagent:mock-agent-stream-ms', '40');
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.type(input, 'Summarize unread mail{Enter}');
    await waitFor(() => expect(screen.getByText(/Search mail/)).toBeInTheDocument(), { timeout: 10000 });
    await waitFor(() => expect(screen.getByText(/Searched your mail/)).toBeInTheDocument(), { timeout: 10000 });
  }, 30000);

  it('stops a running turn without losing what was written', async () => {
    localStorage.setItem('mailagent:mock-agent-stream-ms', '40');
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.type(input, 'Summarize unread mail{Enter}');
    await waitFor(() => expect(screen.getByText(/Here is what/)).toBeInTheDocument(), { timeout: 10000 });
    await user.click(screen.getByRole('button', { name: /Stop/ }));
    await waitFor(() => expect(screen.queryByRole('button', { name: /Stop/ })).not.toBeInTheDocument(), { timeout: 10000 });
    expect(screen.getByText(/Here is what/)).toBeInTheDocument();
    expect(screen.queryByText(/need action\./)).not.toBeInTheDocument();
  }, 30000);

  it('renders a Persian table and bullet list from an answer with the right direction', async () => {
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    await user.type(input, 'یک جدول از جلسه‌ها بده table{Enter}');
    const table = await screen.findByRole('table', {}, { timeout: 10000 });
    expect(table).toHaveAttribute('dir', 'rtl');
    const list = table.closest('[data-streamdown], .agent-markdown')!.querySelector('ul');
    expect(list).toHaveAttribute('dir', 'rtl');
  }, 30000);

  it('keeps a turn visible if the panel is closed and reopened while it runs', async () => {
    const first = mount();
    await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    first.unmount();
    // Nothing started in this chat, so nothing is shown; the store survives remounts.
    liveTurns.start('thread-1', 'question', 0);
    const envelope: LiveAgentEnvelope = { type: 'text', messageId: 'm9', delta: 'kept', threadId: 'thread-1', runId: 'r9', seq: 1 };
    act(() => emitMockLive(envelope));
    await waitFor(() => expect(liveTurns.get('thread-1')?.messages[0]?.parts[0]).toEqual({ type: 'text', text: 'kept' }));
    mount();
    expect(await screen.findByText('kept', {}, { timeout: 20000 })).toBeInTheDocument();
  });
});
