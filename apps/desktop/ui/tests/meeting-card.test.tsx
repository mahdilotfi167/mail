import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Contact, MailMessage, Meeting } from '@/api/types';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { MeetingCard } from '@/components/mail/meeting-card';

const mailCommand = vi.fn();
const openExternalUrl = vi.fn();
const toast = vi.fn();

vi.mock('@/api/client', async (original) => ({ ...(await original<typeof import('@/api/client')>()), mailCommand: (...args: unknown[]) => mailCommand(...args) }));
vi.mock('@/api/attachments', async (original) => ({ ...(await original<typeof import('@/api/attachments')>()), openExternalUrl: (url: string) => openExternalUrl(url) }));
vi.mock('@/app/app-context', () => ({ useApp: () => ({ toast, activeAccountId: 'acct' }) }));

const person = (name: string, email: string): Contact => ({ name, email });

// Names are wrapped in invisible direction marks so mixed scripts stay in order.
const isolate = /[\u2066-\u2069\u200e\u200f\u061c]/g;
const text = (value: string | null | undefined) => (value ?? '').replace(isolate, '');


function meeting(overrides: Partial<Meeting> = {}): Meeting {
  return {
    id: 'm1',
    title: 'Sprint review',
    start: '2026-12-17T09:00:00Z',
    end: '2026-12-17T10:30:00Z',
    timeZone: '(UTC+03:30) Tehran',
    organizer: person('Ashkan Sedighi', 'a@example.test'),
    attendees: [person('Ashkan Sedighi', 'a@example.test'), person('Mehdi Lotfi', 'm@example.test')],
    myResponse: 'needs-action',
    kind: 'request',
    invitees: [
      { contact: person('Ashkan Sedighi', 'a@example.test'), optional: false, response: 'accepted' },
      { contact: person('Mehdi Lotfi', 'm@example.test'), optional: false, response: 'needs-action' },
    ],
    ...overrides,
  };
}

const message = { id: 'msg-1', conversationId: 'c1', from: person('Ashkan', 'a@example.test') } as MailMessage;

function mount(value: Meeting, mail = message) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <MeetingCard meeting={value} message={mail} />
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  mailCommand.mockReset();
  openExternalUrl.mockReset();
  toast.mockReset();
});

describe('meeting invitation', () => {
  it('shows what, when, where, who and the answer buttons', () => {
    mount(meeting({ location: 'Room 4', recurring: true, conflictCount: 2 }));
    const card = screen.getByRole('region', { name: 'Meeting invitation' });
    expect(within(card).getByRole('heading', { level: 3 }).textContent).toSatisfy((value: string) => text(value) === 'Sprint review');
    expect(within(card).getByText('(UTC+03:30) Tehran')).toBeInTheDocument();
    expect(within(card).getByText('Room 4')).toBeInTheDocument();
    expect(text(card.textContent)).toContain('Organizer: Ashkan Sedighi');
    expect(within(card).getByText('Recurring')).toBeInTheDocument();
    expect(text(card.textContent)).toContain('2 conflicting meetings');
    for (const name of ['Accept', 'Tentative', 'Decline']) {
      expect(within(card).getByRole('button', { name })).toBeEnabled();
    }
    expect(within(card).getByText('Waiting for your response')).toBeInTheDocument();
  });

  it('says so when there is no location instead of leaving a blank', () => {
    mount(meeting());
    expect(screen.getByText('No location')).toBeInTheDocument();
  });

  it('lists the invitees with the answer recorded for each', () => {
    mount(meeting());
    const list = screen.getByRole('list', { name: 'Invitees' });
    const items = within(list).getAllByRole('listitem').map((item) => text(item.textContent));
    expect(items).toEqual(['Ashkan Sedighi· Accept', 'Mehdi Lotfi']);
  });

  it('shortens a long invitee list and can show all of it', async () => {
    const many = Array.from({ length: 7 }, (_, index) => ({ contact: person(`Guest ${index}`, `g${index}@example.test`), optional: index > 4, response: 'needs-action' as const }));
    mount(meeting({ invitees: many }));
    expect(screen.getAllByRole('listitem')).toHaveLength(4);
    await userEvent.click(screen.getByRole('button', { name: 'Show all' }));
    expect(screen.getAllByRole('listitem')).toHaveLength(7);
    expect(screen.getAllByText('(optional)')).toHaveLength(2);
  });

  it('sends the chosen answer and then shows it as the current one', async () => {
    mailCommand.mockResolvedValue({ message: { meeting: meeting({ myResponse: 'accepted' }) } });
    mount(meeting());
    await userEvent.click(screen.getByRole('button', { name: 'Accept' }));
    await waitFor(() => expect(mailCommand).toHaveBeenCalledWith('respond_to_meeting', { accountId: 'acct', messageId: 'msg-1', response: 'accepted' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Accept' })).toHaveAttribute('aria-pressed', 'true'));
    expect(screen.getByText('Your response was sent to the organizer')).toBeInTheDocument();
    expect(mailCommand).toHaveBeenCalledTimes(1);
  });

  it('sends tentative and decline as themselves', async () => {
    mailCommand.mockResolvedValue({ message: { meeting: meeting() } });
    mount(meeting());
    await userEvent.click(screen.getByRole('button', { name: 'Tentative' }));
    await waitFor(() => expect(mailCommand).toHaveBeenLastCalledWith('respond_to_meeting', expect.objectContaining({ response: 'tentative' })));
    await userEvent.click(screen.getByRole('button', { name: 'Decline' }));
    await waitFor(() => expect(mailCommand).toHaveBeenLastCalledWith('respond_to_meeting', expect.objectContaining({ response: 'declined' })));
  });

  it('keeps the buttons as they were and shows the reason when sending fails', async () => {
    mailCommand.mockRejectedValue(new Error('The response could not be sent. Check your mailbox before trying again'));
    mount(meeting());
    await userEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('The response could not be sent');
    expect(screen.getByRole('button', { name: 'Accept' })).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByText('Waiting for your response')).toBeInTheDocument();
    expect(toast).not.toHaveBeenCalled();
  });

  it('opens the join link through the app, not as a bare link', async () => {
    mount(meeting({ onlineUrl: 'https://teams.microsoft.com/l/meetup-join/abc' }));
    await userEvent.click(screen.getByRole('button', { name: 'Join' }));
    expect(openExternalUrl).toHaveBeenCalledWith('https://teams.microsoft.com/l/meetup-join/abc');
  });

  it('has no Join button when the invitation carries no link', () => {
    mount(meeting());
    expect(screen.queryByRole('button', { name: 'Join' })).toBeNull();
  });

  it('does not offer buttons that Exchange cannot honour', () => {
    mount(meeting());
    expect(screen.queryByText('Edit response before sending')).toBeNull();
    expect(screen.queryByText("Don't send a response")).toBeNull();
  });

  it('shows a multi-day or all-day meeting without inventing a clock time', () => {
    mount(meeting({ allDay: true, start: '2026-12-17T00:00:00Z', end: '2026-12-17T00:00:00Z' }));
    const card = screen.getByRole('region', { name: 'Meeting invitation' });
    const withoutZone = text(card.textContent).replace('(UTC+03:30) Tehran', '');
    expect(withoutZone).not.toMatch(/\d:\d\d/);
    expect(withoutZone).toMatch(/Dec 17/);
  });
});

describe('an invitation that cannot be answered', () => {
  it('has no buttons once a newer version exists, and says why', () => {
    mount(meeting({ outOfDate: true }));
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
    expect(screen.getByText('Updated invitation exists')).toBeInTheDocument();
  });
});

describe('meeting cancellation', () => {
  it('says it is canceled, keeps the old time visible, and offers no answer', () => {
    mount(meeting({ kind: 'cancellation', onlineUrl: 'https://meet.google.com/x' }));
    const card = screen.getByRole('region', { name: 'Meeting canceled' });
    expect(within(card).getByText('Canceled')).toBeInTheDocument();
    expect(text(within(card).getByRole('heading', { level: 3 }).textContent)).toBe('Sprint review');
    expect(text(card.textContent)).toMatch(/Dec 17/);
    expect(within(card).queryByRole('button')).toBeNull();
  });
});

describe('meeting response', () => {
  const responder = person('Invited Attendee', 'attendee@example.test');
  const responseMail = { ...message, from: responder };

  it.each([
    ['accepted', 'Accept'],
    ['tentative', 'Tentative'],
    ['declined', 'Decline'],
  ] as const)('shows that someone %s, not the reader', (answer, label) => {
    mount(meeting({ kind: 'response', replier: { contact: responder, response: answer } }), responseMail);
    const card = screen.getByRole('region', { name: 'Meeting response' });
    expect(text(card.textContent)).toContain(`Invited Attendee responded: ${label}`);
    expect(text(card.textContent)).toContain('Organizer: Ashkan Sedighi');
    expect(text(card.textContent)).not.toContain('Organizer: Invited Attendee');
    expect(within(card).queryByRole('button', { name: 'Accept' })).toBeNull();
    expect(within(card).queryByText('Waiting for your response')).toBeNull();
  });

  it('still shows the answer when the organizer was not supplied', () => {
    mount(meeting({ kind: 'response', organizer: undefined, replier: { contact: responder, response: 'accepted' } }), responseMail);
    const card = screen.getByRole('region', { name: 'Meeting response' });
    expect(text(card.textContent)).toContain('Invited Attendee responded: Accept');
    expect(text(card.textContent)).not.toContain('Organizer:');
    expect(within(card).queryByRole('button')).toBeNull();
  });
});
