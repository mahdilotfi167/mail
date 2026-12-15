import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { MailMessage, Meeting } from '@/api/types';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { TooltipProvider } from '@/components/ui/tooltip';
import { MessageCard } from '@/components/mail/message-card';
import { markSupersededInvitations, supersededInvitationIds } from '@/lib/meeting-identity';

vi.mock('@/api/client', async (original) => ({ ...(await original<typeof import('@/api/client')>()), mailCommand: vi.fn() }));
vi.mock('@/app/app-context', () => ({ useApp: () => ({ toast: vi.fn(), activeAccountId: 'acct' }) }));

const person = { name: 'Organizer', email: 'o@example.test' };

function invitation(id: string, receivedAt: string, meeting: Partial<Meeting> = {}): MailMessage {
  return {
    id,
    conversationId: 'c-1',
    accountId: 'acct',
    folderId: 'inbox',
    from: person,
    to: [],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: 'Weekly sync',
    preview: '',
    receivedAt,
    unread: false,
    flagged: false,
    categories: [],
    importance: 'normal',
    body: { mode: 'text', text: 'Join us' },
    content: { text: 'Join us', split: 'none', quoted: [] },
    isMe: false,
    attachments: [],
    externalSender: false,
    remoteContent: false,
    meeting: {
      id,
      title: 'Weekly sync',
      start: '2026-12-17T03:00:00Z',
      end: '2026-12-17T03:30:00Z',
      timeZone: 'UTC',
      organizer: person,
      attendees: [person],
      myResponse: 'accepted',
      kind: 'request',
      identityKey: 'uid:series-1',
      ...meeting,
    },
  } as MailMessage;
}

const old = invitation('old', '2026-12-09T10:00:00Z', { sequence: 0 });
const update = invitation('new', '2026-12-09T10:05:00Z', { sequence: 1, start: '2026-12-17T04:00:00Z', end: '2026-12-17T04:30:00Z' });

function card(message: MailMessage) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  const noop = () => undefined;
  return render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider>
            <MessageCard
              message={message}
              threadSubject="Weekly sync"
              accountEmail="me@example.test"
              accountId="acct"
              expanded
              flat
              theme="light"
              zoom={1}
              allowRemoteImages={false}
              originalColors={false}
              onToggle={noop}
              onShowRemote={noop}
              onTrustSender={noop}
              onToggleOriginal={noop}
              onReply={noop}
              onAskAi={noop}
              onViewOriginal={noop}
              onToast={noop}
              warnExternal={false}
            />
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
}

describe('a newer request of the same meeting occurrence', () => {
  beforeEach(() => vi.clearAllMocks());

  it('hides the controls of the older one even when the server omitted outOfDate', () => {
    const [shownOld, shownNew] = markSupersededInvitations([old, update]);
    expect(shownOld!.meeting!.outOfDate).toBe(true);
    expect(shownNew!.meeting!.outOfDate).toBeUndefined();

    const first = card(shownOld!);
    expect(screen.getByText('Updated invitation exists')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Tentative' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Decline' })).toBeNull();
    first.unmount();

    const second = card(shownNew!);
    const region = screen.getByRole('region', { name: 'Meeting invitation' });
    for (const name of ['Accept', 'Tentative', 'Decline']) expect(within(region).getByRole('button', { name })).toBeEnabled();
    second.unmount();
  });

  it('does not depend on the order the messages arrive in the list', () => {
    expect([...supersededInvitationIds([update, old])]).toEqual(['old']);
    expect([...supersededInvitationIds([old, update])]).toEqual(['old']);
  });
});

describe('invitations that must not replace each other', () => {
  it('keeps other occurrences of one series, and other meetings, answerable', () => {
    const monday = invitation('mon', '2026-12-09T10:00:00Z', { identityKey: 'uid:s|occ:2026-12-14', sequence: 0 });
    const tuesday = invitation('tue', '2026-12-09T10:01:00Z', { identityKey: 'uid:s|occ:2026-12-15', sequence: 0 });
    const mondayUpdate = invitation('mon2', '2026-12-09T10:20:00Z', { identityKey: 'uid:s|occ:2026-12-14', sequence: 1 });
    const unrelated = invitation('other', '2026-12-09T11:00:00Z', { identityKey: 'uid:other', sequence: 9 });
    expect([...supersededInvitationIds([monday, tuesday, mondayUpdate, unrelated])]).toEqual(['mon']);
  });

  it('never matches by subject: same title and sender without an identity stay answerable', () => {
    const a = invitation('a', '2026-12-09T10:00:00Z', { identityKey: undefined });
    const b = invitation('b', '2026-12-09T10:30:00Z', { identityKey: undefined });
    expect(supersededInvitationIds([a, b]).size).toBe(0);
    expect(markSupersededInvitations([a, b])).toEqual([a, b]);
  });

  it('lets the organizer counters win over arrival order, and breaks only true ties by arrival', () => {
    const higher = invitation('higher', '2026-12-09T10:00:00Z', { sequence: 4 });
    const lowerButLater = invitation('lower', '2026-12-09T10:30:00Z', { sequence: 3 });
    expect([...supersededInvitationIds([higher, lowerButLater])]).toEqual(['lower']);

    const copyA = invitation('copy-a', '2026-12-09T10:00:00Z', { sequence: 2 });
    const copyB = invitation('copy-b', '2026-12-09T10:00:05Z', { sequence: 2 });
    expect([...supersededInvitationIds([copyA, copyB])]).toEqual(['copy-a']);
  });

  it('shows one set of response controls for a thread of a request, its update and a cancellation', () => {
    const cancel = invitation('cancel', '2026-12-09T12:00:00Z', { kind: 'cancellation', sequence: 2, myResponse: 'needs-action' });
    const marked = markSupersededInvitations([old, update, cancel]);
    expect(marked.map((message) => message.meeting!.outOfDate === true)).toEqual([true, true, false]);
  });

  it('leaves ordinary mail and replies alone', () => {
    const plain = { ...old, id: 'plain', meeting: undefined } as MailMessage;
    const reply = invitation('reply', '2026-12-09T11:00:00Z', { kind: 'response', sequence: 7 });
    expect(markSupersededInvitations([plain, old, reply]).map((message) => message.meeting?.outOfDate)).toEqual([undefined, undefined, undefined]);
  });
});
