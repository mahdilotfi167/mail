import { describe, expect, it } from 'vitest';
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { renderApp } from './render';
import { resetMockRuntime } from '@/api/mock';

const rowOf = (container: HTMLElement, id: string) => container.querySelector(`[data-message-id="${id}"]`) as HTMLElement;
const toast = (text: string) => screen.getAllByText(text).some((node) => node.closest('[role="status"]'));
const buttonIn = (row: HTMLElement, name: string) => within(row).getByRole('button', { name });

async function ready(id: string) {
  resetMockRuntime();
  const { container } = renderApp('#/mail/f-inbox');
  await waitFor(() => expect(rowOf(container, id)).toBeTruthy(), { timeout: 20000 });
  return container;
}

describe('message row action buttons', () => {
  it('"Mark read" marks an unread message as read', async () => {
    const container = await ready('c-budget');
    const row = rowOf(container, 'c-budget');
    expect(within(row).getByLabelText('Unread')).toBeInTheDocument();

    fireEvent.click(buttonIn(row, 'Mark read'));

    await waitFor(() => expect(within(rowOf(container, 'c-budget')).queryByLabelText('Unread')).not.toBeInTheDocument());
    // The button now offers the opposite action.
    expect(buttonIn(rowOf(container, 'c-budget'), 'Mark unread')).toBeInTheDocument();
  });

  it('"Mark unread" marks a read message as unread again', async () => {
    const container = await ready('c-budget');
    fireEvent.click(buttonIn(rowOf(container, 'c-budget'), 'Mark read'));
    await waitFor(() => expect(within(rowOf(container, 'c-budget')).queryByLabelText('Unread')).not.toBeInTheDocument());

    fireEvent.click(buttonIn(rowOf(container, 'c-budget'), 'Mark unread'));

    await waitFor(() => expect(within(rowOf(container, 'c-budget')).getByLabelText('Unread')).toBeInTheDocument());
    expect(buttonIn(rowOf(container, 'c-budget'), 'Mark read')).toBeInTheDocument();
  });

  it('"Flag" flags the message and shows the flag on the row', async () => {
    const container = await ready('c-meeting');
    const before = within(rowOf(container, 'c-meeting')).queryByLabelText('Flagged') !== null;

    fireEvent.click(buttonIn(rowOf(container, 'c-meeting'), 'Flag'));

    await waitFor(() => {
      const after = within(rowOf(container, 'c-meeting')).queryByLabelText('Flagged') !== null;
      expect(after).toBe(!before);
    });
  });

  it('"Delete" removes the message from the inbox and confirms with a toast', async () => {
    const container = await ready('c-invoice');

    fireEvent.click(buttonIn(rowOf(container, 'c-invoice'), 'Delete'));

    await waitFor(() => expect(rowOf(container, 'c-invoice')).toBeNull());
    await waitFor(() => expect(toast('Deleted')).toBe(true));
  });

  it('"Archive" removes the message from the inbox and confirms with a toast', async () => {
    const container = await ready('c-meeting');

    fireEvent.click(buttonIn(rowOf(container, 'c-meeting'), 'Archive'));

    await waitFor(() => expect(rowOf(container, 'c-meeting')).toBeNull());
    await waitFor(() => expect(toast('Archived')).toBe(true));
  });

  it('clicking a button acts on the row without opening or selecting it', async () => {
    const container = await ready('c-budget');
    const hashBefore = window.location.hash;

    fireEvent.click(buttonIn(rowOf(container, 'c-budget'), 'Mark read'));

    await waitFor(() => expect(within(rowOf(container, 'c-budget')).queryByLabelText('Unread')).not.toBeInTheDocument());
    expect(window.location.hash).toBe(hashBefore);
    expect(rowOf(container, 'c-budget')).toHaveAttribute('aria-selected', 'false');
  });
});
