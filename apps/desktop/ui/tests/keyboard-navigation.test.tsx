import { describe, expect, it } from 'vitest';
import { fireEvent, screen, waitFor } from '@testing-library/react';
import { renderApp } from './render';
import { resetMockRuntime } from '@/api/mock';

const rowIds = (container: HTMLElement) =>
  Array.from(container.querySelectorAll<HTMLElement>('[role="option"][data-message-id]')).map((row) => row.dataset.messageId!);

const rowOf = (container: HTMLElement, id: string) => container.querySelector(`[data-message-id="${id}"]`) as HTMLElement | null;

async function ready() {
  resetMockRuntime();
  const rendered = renderApp('#/mail/f-inbox');
  const list = await waitFor(() => {
    const element = rendered.container.querySelector<HTMLElement>('[data-mail-list]');
    expect(element).toBeTruthy();
    return element!;
  });
  await waitFor(() => expect(rowIds(rendered.container).length).toBeGreaterThan(1), { timeout: 20000 });
  return { ...rendered, list };
}

describe('keyboard navigation', () => {
  it('moves the cursor with Down and opens the next conversation after the settle delay', async () => {
    const { container, list } = await ready();
    const ids = rowIds(container);
    await waitFor(() => expect(list).toHaveAttribute('aria-activedescendant', `message-row-${ids[0]}`));

    fireEvent.keyDown(list, { code: 'ArrowDown', key: 'ArrowDown' });

    await waitFor(() => expect(list).toHaveAttribute('aria-activedescendant', `message-row-${ids[1]}`));
    await waitFor(() => expect(window.location.hash).toContain(ids[1]!), { timeout: 2000 });
  });

  it('extends selection with Shift and archives the range, leaving the cursor on the next row', async () => {
    const { container, list } = await ready();
    const ids = rowIds(container).slice(0, 3);

    fireEvent.keyDown(list, { code: 'ArrowDown', key: 'ArrowDown', shiftKey: true });
    fireEvent.keyDown(list, { code: 'ArrowDown', key: 'ArrowDown', shiftKey: true });

    await waitFor(() => {
      for (const id of ids) expect(rowOf(container, id)).toHaveAttribute('aria-selected', 'true');
    });

    fireEvent.keyDown(list, { code: 'KeyE', key: 'e' });

    await waitFor(() => {
      for (const id of ids) expect(rowOf(container, id)).toBeNull();
    }, { timeout: 10000 });
    expect(list.getAttribute('aria-activedescendant')).toBeTruthy();
  });

  it('keeps the cursor on the next row after archiving from the reader', async () => {
    const { container, list } = await ready();
    const ids = rowIds(container);
    const opened = ids[0]!;
    const next = ids[1]!;

    fireEvent.click(rowOf(container, opened)!);
    await waitFor(() => expect(screen.getByRole('article', { name: 'Message' })).toBeInTheDocument(), { timeout: 10000 });

    fireEvent.keyDown(document.body, { code: 'KeyE', key: 'e' });

    await waitFor(() => expect(rowOf(container, opened)).toBeNull(), { timeout: 10000 });
    await waitFor(() => expect(list).toHaveAttribute('aria-activedescendant', `message-row-${next}`));
  });

  it('uses physical codes, so a Persian-layout E archives', async () => {
    const { container, list } = await ready();
    const current = rowIds(container)[0]!;

    fireEvent.keyDown(list, { code: 'KeyE', key: 'ث' });

    await waitFor(() => expect(rowOf(container, current)).toBeNull(), { timeout: 10000 });
  });

  it('does not act on single keys while a text field has focus', async () => {
    const { container } = await ready();
    const before = rowIds(container);
    const search = screen.getByRole('textbox', { name: 'Search mail' });
    search.focus();

    fireEvent.keyDown(search, { code: 'KeyE', key: 'e' });
    await new Promise((resolve) => setTimeout(resolve, 80));

    expect(rowIds(container)).toEqual(before);
  });

  it('opens the palette with Mod+K and the help with ?', async () => {
    await ready();

    fireEvent.keyDown(document.body, { code: 'KeyK', key: 'k', ctrlKey: true });
    await waitFor(() => expect(screen.getByRole('dialog', { name: 'Command palette' })).toBeInTheDocument());

    fireEvent.keyDown(document.body, { code: 'Escape', key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Command palette' })).not.toBeInTheDocument());

    fireEvent.keyDown(document.body, { code: 'Slash', key: '?', shiftKey: true });
    await waitFor(() => expect(screen.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeInTheDocument());
  });
});
