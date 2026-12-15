import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConversationSummary, MailMessage } from '@/api/types';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { TooltipProvider } from '@/components/ui/tooltip';
import { Reader } from '@/components/mail/reader';

const mailCommand = vi.fn();
const toast = vi.fn();
vi.mock('@/api/client', () => ({ mailCommand: (...args: unknown[]) => mailCommand(...args) }));
vi.mock('@/app/app-context', () => ({
  useApp: () => ({ activeAccountId: 'acct', accounts: [], categories: [], folders: [], toast }),
}));
vi.mock('@/app/actions', () => ({ useAction: () => {}, useRunAction: () => () => {} }));

function message(id: string, day: string, flagged: boolean): MailMessage {
  return {
    id, conversationId: 'thread', accountId: 'acct', folderId: 'inbox',
    from: { name: 'Example Sender', email: 'sender@example.test' }, to: [], cc: [], bcc: [], replyTo: [],
    subject: id, preview: 'Body', receivedAt: `2026-01-${day}T08:00:00Z`, unread: false, flagged,
    categories: [], importance: 'normal', body: { mode: 'paper', text: 'Body' },
    content: { text: 'Body', split: 'none', quoted: [] }, isMe: false, attachments: [],
    externalSender: false, remoteContent: false,
  };
}

function mount() {
  const client = new QueryClient({ defaultOptions: { mutations: { retry: 2, retryDelay: 0 } } });
  return render(
    <QueryClientProvider client={client}>
      <SettingsProvider><I18nProvider><TooltipProvider>
        <Reader conversationId="thread" folderId="inbox" />
      </TooltipProvider></I18nProvider></SettingsProvider>
    </QueryClientProvider>,
  );
}

describe('reader flags', () => {
  let older: MailMessage;
  let latest: MailMessage;
  const writes = () => mailCommand.mock.calls.filter(([op]) => op === 'toggle_flag');

  beforeEach(() => {
    older = message('older', '01', true);
    latest = message('latest', '02', false);
    mailCommand.mockReset();
    toast.mockReset();
  });

  function readConversation() {
    const summary: ConversationSummary = {
      id: 'thread', accountId: 'acct', folderId: 'inbox', participants: [], subject: 'Thread',
      preview: '', receivedAt: latest.receivedAt, unreadCount: 0, messageCount: 2, hasAttachments: false,
      flagged: older.flagged || latest.flagged, categories: [], importance: 'normal',
    };
    return { summary, messages: [older, latest] };
  }

  it('clears only the selected message; the latest message has a separate action', async () => {
    mailCommand.mockImplementation(async (op) => {
      if (op === 'get_conversation') return readConversation();
      older = { ...older, flagged: false };
      return { updated: 1 };
    });
    mount();
    const olderCard = await screen.findByRole('region', { name: 'older' });
    expect(screen.getByRole('button', { name: 'Flag latest message' })).toBeEnabled();
    fireEvent.click(within(olderCard).getByRole('button', { name: 'Clear flag' }));
    await waitFor(() => expect(within(olderCard).getByRole('button', { name: 'Flag' })).toBeEnabled());
    expect(writes()).toEqual([['toggle_flag', { accountId: 'acct', ids: ['older'], value: false }]]);
    expect(screen.queryByLabelText('Flagged')).not.toBeInTheDocument();
  });

  it('does not retry or render an optimistic flag after an ambiguous response', async () => {
    const warning = 'Exchange did not confirm the flag change. Check the message in Outlook before trying again.';
    mailCommand.mockImplementation(async (op) => {
      if (op === 'get_conversation') return readConversation();
      throw new Error(warning);
    });
    mount();
    const target = await screen.findByRole('button', { name: 'Flag latest message' });
    fireEvent.click(target);
    fireEvent.click(target);
    await waitFor(() => expect(toast).toHaveBeenCalledWith(warning, { tone: 'negative' }));
    expect(writes()).toEqual([['toggle_flag', { accountId: 'acct', ids: ['latest'], value: true }]]);
    expect(within(screen.getByRole('region', { name: 'latest' })).getByRole('button', { name: 'Flag' })).toBeEnabled();
  });
});
