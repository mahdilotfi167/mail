import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { MailMessage } from '@/api/types';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { TooltipProvider } from '@/components/ui/tooltip';
import { MessageCard } from '@/components/mail/message-card';

function message(overrides: Partial<MailMessage>): MailMessage {
  return {
    id: 'draft-1',
    conversationId: 'c-1',
    accountId: 'acct',
    folderId: 'f-drafts',
    from: { name: 'Mehdi Lotfi', email: 'me@example.test' },
    to: [{ name: 'Sara', email: 'sara@example.test' }],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: 'Saved draft',
    preview: 'Body',
    receivedAt: '2026-12-13T10:00:00Z',
    unread: false,
    flagged: false,
    categories: [],
    importance: 'normal',
    body: { mode: 'text', text: 'Body' },
    content: { text: 'Body', split: 'none', quoted: [] },
    isMe: true,
    attachments: [],
    externalSender: false,
    remoteContent: false,
    draft: true,
    ...overrides,
  } as MailMessage;
}

function mount(value: MailMessage, onEditDraft?: () => void) {
  const client = new QueryClient();
  render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={0}>
            <MessageCard
              message={value}
              threadSubject="Saved draft"
              accountEmail="me@example.test"
              accountId="acct"
              expanded
              flat
              theme="light"
              zoom={1}
              allowRemoteImages={false}
              originalColors={false}
              onToggle={() => {}}
              onShowRemote={() => {}}
              onTrustSender={() => {}}
              onToggleOriginal={() => {}}
              onReply={() => {}}
              onEditDraft={onEditDraft}
              onAskAi={() => {}}
              onViewOriginal={() => {}}
              onToast={() => {}}
              warnExternal
            />
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
}

describe('a saved draft in the reader', () => {
  it('offers Edit draft, and not Reply, Reply all or Forward', async () => {
    const onEditDraft = vi.fn();
    mount(message({}), onEditDraft);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Edit draft' }));
    expect(onEditDraft).toHaveBeenCalledTimes(1);
    for (const name of ['Reply', 'Reply all', 'Forward']) expect(screen.queryByRole('button', { name })).not.toBeInTheDocument();
  });

  it('keeps Reply, Reply all and Forward on received mail and shows no Edit draft', () => {
    mount(message({ draft: false, id: 'm-1' }));
    for (const name of ['Reply', 'Reply all', 'Forward']) expect(screen.getByRole('button', { name })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Edit draft' })).not.toBeInTheDocument();
  });
});
