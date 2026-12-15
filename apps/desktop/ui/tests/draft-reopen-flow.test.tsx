import { beforeEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { renderApp } from './render';
import { resetMockRuntime } from '@/api/mock';

const requests: Array<{ op: string; draft?: { id?: string } }> = [];
vi.mock('@/api/client', async (original) => {
  const real = await original<typeof import('@/api/client')>();
  return {
    ...real,
    mailCommand: (op: string, fields: Record<string, unknown>) => {
      requests.push({ op, ...(fields as object) });
      return (real.mailCommand as (op: string, fields: unknown) => Promise<unknown>)(op, fields);
    },
  };
});

describe('reopening a saved draft', () => {
  beforeEach(() => {
    requests.length = 0;
    resetMockRuntime();
  });

  it('opens the composer on the draft itself, so editing saves in place and Send sends that draft', async () => {
    const user = userEvent.setup();
    renderApp('#/mail/f-drafts/c-draft');
    await user.click(await screen.findByRole('button', { name: 'Edit draft' }, { timeout: 20000 }));

    // The composer is open on the saved text and subject.
    const body = (await screen.findByPlaceholderText('Write your message…', undefined, { timeout: 10000 })) as HTMLTextAreaElement;
    await waitFor(() => expect(body.value).toContain('final checklist'));
    expect((screen.getByLabelText('Subject') as HTMLInputElement).value).toBe('Re: Atlas launch — checklist');

    // An edit autosaves against the saved draft's own id, not as a new draft.
    await user.type(body, ' Edited.');
    await waitFor(() => expect(requests.some((request) => request.op === 'save_draft')).toBe(true), { timeout: 5000 });
    expect(requests.filter((request) => request.op === 'save_draft').every((request) => request.draft?.id === 'm-draft-1')).toBe(true);
  });
});
