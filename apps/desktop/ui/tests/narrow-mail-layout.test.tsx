import { act, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { resetMockRuntime } from '@/api/mock';
import { messageListMax } from '@/lib/panel-limits';
import nativeConfig from '../../src-tauri/tauri.conf.json';
import { renderApp } from './render';

const wideListKey = 'mailagent:message-list-width:v1';

describe('main mail window size contract', () => {
  it('permits a 900×700 logical inner size in the native configuration', () => {
    const main = nativeConfig.app.windows.find((window) => window.label === 'main');
    expect(main?.resizable).toBe(true);
    expect(main?.minWidth).toBe(900);
    expect(main?.minHeight).toBeLessThanOrEqual(700);
  });

  it('budgets space for the reader, rail, splitters and any docked panels', () => {
    expect(messageListMax(900, 0, false)).toBe(483);
    expect(messageListMax(1200, 360, false)).toBe(422);
    expect(messageListMax(1440, 360, true)).toBe(321);
    expect(messageListMax(1920, 360, true)).toBe(560);
  });
});

describe('narrow mail workspace (component contract, not geometry)', () => {
  const originalWidth = window.innerWidth;

  function resize(width: number) {
    act(() => {
      Object.defineProperty(window, 'innerWidth', { configurable: true, value: width });
      window.dispatchEvent(new Event('resize'));
    });
  }

  afterEach(() => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: originalWidth });
    vi.restoreAllMocks();
  });

  it('keeps list and reader controls mounted, with folders on demand and a reversible list cap', async () => {
    resize(900);
    const matchMedia = window.matchMedia;
    vi.spyOn(window, 'matchMedia').mockImplementation((query) => ({
      ...matchMedia(query),
      get matches() {
        const max = /max-width: (\d+)px/.exec(query)?.[1];
        return max !== undefined && window.innerWidth <= Number(max);
      },
      addEventListener: (_type: string, listener: unknown) => window.addEventListener('resize', listener as EventListener),
      removeEventListener: (_type: string, listener: unknown) => window.removeEventListener('resize', listener as EventListener),
    }));
    resetMockRuntime();
    localStorage.setItem(wideListKey, '560');
    localStorage.setItem('mailagent:agent-open:v1', '0');
    renderApp('#/mail/f-inbox/c-budget');

    const reader = await screen.findByRole('article', { name: 'Message' });
    const list = screen.getByRole('region', { name: 'Messages' });
    const listbox = within(list).getByRole('listbox', { name: 'Inbox' });
    const handle = screen.getByRole('separator', { name: 'Message list' });
    expect(list).toHaveStyle({ width: '483px' });
    expect(handle).toHaveAttribute('aria-valuenow', '483');
    expect(handle).toHaveAttribute('aria-valuemax', '483');
    fireEvent.keyDown(handle, { key: 'ArrowRight' });
    expect(localStorage.getItem(wideListKey)).toBe('560');
    expect(within(list).getByRole('textbox', { name: 'Search mail' })).toBeEnabled();
    for (const name of ['Reply', 'Forward', 'Ask AI', 'Previous', 'Next']) {
      expect(within(reader).getAllByRole('button', { name })[0]).toBeEnabled();
    }

    fireEvent.click(within(list).getByRole('button', { name: 'Agent' }));
    const assistant = screen.getByRole('complementary', { name: 'Assistant' });
    expect(assistant.parentElement).toHaveClass('absolute');
    expect(list).toHaveStyle({ width: '483px' });
    fireEvent.click(within(assistant).getByRole('button', { name: 'Close' }));

    const folders = () => screen.getByRole('complementary', { name: 'Folders' });
    expect(screen.queryByRole('complementary', { name: 'Folders' })).not.toBeInTheDocument();
    fireEvent.click(within(list).getByRole('button', { name: 'Folders' }));
    expect(folders()).toBeInTheDocument();
    expect(screen.queryByRole('separator', { name: 'Sidebar' })).not.toBeInTheDocument();
    expect(list).toHaveStyle({ width: '483px' });

    // At 1200, the open folder drawer docks. Growing further restores the saved list width.
    resize(1200);
    expect(screen.getByRole('separator', { name: 'Sidebar' })).toBeInTheDocument();
    expect(handle).toHaveAttribute('aria-valuemax', '542');
    resize(1600);
    expect(handle).toHaveAttribute('aria-valuemax', '560');
    expect(list).toHaveStyle({ width: '560px' });
    expect(within(list).getByRole('listbox', { name: 'Inbox' })).toBe(listbox);
    expect(screen.getByRole('article', { name: 'Message' })).toBe(reader);
  });
});
