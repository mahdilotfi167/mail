import { describe, expect, it } from 'vitest';
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { renderApp } from './render';
import { resetMockRuntime } from '@/api/mock';

describe('mail flow', () => {
  it('opens a conversation, shows the reader, and supports search and bulk selection', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    const { container } = renderApp('#/mail/f-inbox');

    await waitFor(() => expect(container.querySelector('[data-message-id="c-budget"]')).toBeTruthy(), { timeout: 20000 });

    // Two selected rows show the bulk toolbar; one does not.
    const first = container.querySelector('[data-message-id="c-meeting"]') as HTMLElement;
    const second = container.querySelector('[data-message-id="c-invoice"]') as HTMLElement;
    fireEvent.click(first, { ctrlKey: true });
    fireEvent.click(second, { ctrlKey: true });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Clear selection' })).toBeInTheDocument());
    await user.click(screen.getByRole('button', { name: 'Clear selection' }));

    const row = container.querySelector('[data-message-id="c-budget"]') as HTMLElement;
    fireEvent.click(row);

    await waitFor(() => expect(screen.getByRole('article', { name: 'Message' })).toBeInTheDocument(), { timeout: 10000 });
    const reader = screen.getByRole('article', { name: 'Message' });
    expect(within(reader).getByText(/Q4 budget review/)).toBeInTheDocument();
    expect(within(reader).getByText('budget-q4.xlsx')).toBeInTheDocument();
    expect(within(reader).getByRole('button', { name: 'Summarize' })).toBeInTheDocument();
    // The old fixture summary must never appear on real threads.
    expect(within(reader).queryByText('Sara asks two questions about the Q4 budget and needs a reply before Thursday.')).toBeNull();

    await user.click(within(reader).getByRole('button', { name: 'Summarize' }));
    expect(screen.queryByText('Sara asks two questions about the Q4 budget and needs a reply before Thursday.')).toBeNull();

    // Search replaces the list and offers server/AI follow-ups.
    const search = screen.getByRole('textbox', { name: 'Search mail' });
    await user.type(search, 'invoice');
    await waitFor(() => expect(screen.getByText(/Results for/)).toBeInTheDocument());
    expect(screen.getByText('Search the server too')).toBeInTheDocument();
    expect(screen.getByText('Ask AI instead')).toBeInTheDocument();
    await user.keyboard('{Escape}');
  });

  it('sends a composed message through the pre-send flow', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/mail/f-inbox');
    await waitFor(() => expect(screen.getByRole('textbox', { name: 'Search mail' })).toBeInTheDocument());

    document.dispatchEvent(new CustomEvent('mailagent:compose-new'));
    await waitFor(() => expect(screen.getByPlaceholderText('Write your message…')).toBeInTheDocument(), { timeout: 10000 });

    const to = screen.getByPlaceholderText('Type a name or address');
    await user.type(to, 'sara@bluteam.ir{Enter}');
    await user.type(screen.getByLabelText('Subject'), 'Budget follow-up');
    await user.type(screen.getByPlaceholderText('Write your message…'), 'Here is the revised plan.');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    await waitFor(() => expect(screen.queryByPlaceholderText('Write your message…')).not.toBeInTheDocument(), { timeout: 10000 });
    await waitFor(() => expect(screen.getByText(/Sending… Undo/)).toBeInTheDocument());
  });

  it('uses the agent panel and shows tool lines and approval', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/mail/f-inbox');
    await waitFor(() => expect(screen.getByRole('complementary', { name: 'Assistant' })).toBeInTheDocument(), { timeout: 20000 });

    expect(screen.getByText('Waiting for your approval')).toBeInTheDocument();
    expect(screen.getByText(/Searched Inbox/)).toBeInTheDocument();
    const input = screen.getByPlaceholderText('Ask about your mail…');
    await user.type(input, 'Summarize unread mail{Enter}');
    await waitFor(() => expect(screen.getByText(/Here is what I found/)).toBeInTheDocument(), { timeout: 10000 });
  });

  it('opens the trusted approval sheet and denies after the deliberate delay', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/mail/f-inbox');
    await waitFor(() => expect(screen.getByRole('complementary', { name: 'Assistant' })).toBeInTheDocument(), { timeout: 20000 });
    await user.click(screen.getByRole('button', { name: 'Review' }));
    await waitFor(() => expect(screen.getByText('Approval required')).toBeInTheDocument(), { timeout: 10000 });
    expect(screen.getByText('Save draft reply to Sara')).toBeInTheDocument();
    expect(screen.getByText(/outside your organization/)).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 1100));
    const deny = screen.getByRole('button', { name: /Deny/ });
    expect(deny).toBeEnabled();
    await user.click(deny);
    await waitFor(() => expect(screen.getByText('Denied by you')).toBeInTheDocument());
  });

  it('creates a calendar event from the week view', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/calendar/week');
    await waitFor(() => expect(screen.getByRole('button', { name: /New event/ })).toBeInTheDocument(), { timeout: 20000 });
    await user.click(screen.getByRole('button', { name: /New event/ }));
    await waitFor(() => expect(screen.getByRole('dialog')).toBeInTheDocument());
    await user.type(screen.getByPlaceholderText('Title'), 'Planning session');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(screen.getByText('Planning session')).toBeInTheDocument();
  });

  it('walks the onboarding demo path to sync', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/onboarding');
    expect(await screen.findByText('Your mail, with an assistant that asks first.', {}, { timeout: 20000 })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Continue' }));
    expect(screen.getByText('Add your account')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Connect demo' }));
    await waitFor(() => expect(screen.getAllByRole('dialog').length).toBeGreaterThan(0));
    const dialogs = screen.getAllByRole('dialog');
    const dialog = dialogs.at(-1)!;
    await user.click(within(dialog).getByRole('button', { name: 'Connect demo' }));
    await waitFor(() => expect(screen.getAllByText('Getting your folders…').length).toBeGreaterThan(0));
  });

  it('offers an explicit Exchange or local mock choice without a password field', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/onboarding');
    await user.click(await screen.findByRole('button', { name: 'Continue' }));
    expect(screen.getByText('Add your account')).toBeInTheDocument();

    // Browser dev/tests start on the mock path; production is one deliberate click away.
    expect(screen.getByRole('button', { name: 'Local mock' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Connect demo' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Production Exchange' }));
    expect(screen.getByRole('button', { name: 'Production Exchange' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText(/password is never entered here/i)).toBeInTheDocument();
    expect(screen.getByText(/Connects directly over HTTPS/i)).toBeInTheDocument();
    expect(document.querySelector('input[type="password"]')).toBeNull();
  });

  it('signs in to production Exchange without collecting a password in the webview', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/onboarding');
    await user.click(await screen.findByRole('button', { name: 'Continue' }));
    await user.click(screen.getByRole('button', { name: 'Production Exchange' }));

    await user.type(screen.getByPlaceholderText('you@example.com'), 'owner@example.test');
    await user.click(screen.getByRole('button', { name: 'Continue' }));
    await waitFor(
      () => expect(screen.getByDisplayValue('https://mail.example.test/EWS/Exchange.asmx')).toBeInTheDocument(),
      { timeout: 5000 },
    );
    expect(document.querySelector('input[type="password"]')).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(
      () => expect(screen.getByText('Mailbox connected')).toBeInTheDocument(),
      { timeout: 5000 },
    );
    expect(screen.getByText('Your mailbox is ready.')).toBeInTheDocument();
    expect(document.querySelector('input[type="password"]')).toBeNull();
  });

  it('shows a production sync failure honestly instead of fake progress', async () => {
    resetMockRuntime();
    const user = userEvent.setup();
    renderApp('#/onboarding');
    await user.click(await screen.findByRole('button', { name: 'Continue' }));
    await user.click(screen.getByRole('button', { name: 'Production Exchange' }));

    await user.type(screen.getByPlaceholderText('you@example.com'), 'sync-error@example.test');
    await user.click(screen.getByRole('button', { name: 'Continue' }));
    await waitFor(
      () => expect(screen.getByDisplayValue('https://mail.example.test/EWS/Exchange.asmx')).toBeInTheDocument(),
      { timeout: 5000 },
    );
    await user.click(screen.getByRole('button', { name: 'Sign in' }));

    expect(await screen.findByText('Connected, but sync failed', {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getAllByText('Could not synchronize the mailbox').length).toBeGreaterThan(0);
    expect(screen.queryByText(/Getting recent mail…/)).not.toBeInTheDocument();
  });
});
