import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import {
  AgentContextTray,
  MAX_CONTEXT_ITEMS,
  canAddContext,
  contextItemCount,
  conversationInChat,
  type TrayItem,
} from '@/components/ai/agent-context-tray';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { TooltipProvider } from '@/components/ui/tooltip';
import type { RefInfo } from '@/api/types';

function item(overrides: Partial<TrayItem>): TrayItem {
  return {
    id: 'auto-open:c1',
    kind: 'conversation',
    targetIds: ['c1'],
    label: 'This email',
    origin: 'auto-open',
    state: 'ready',
    tokens: 640,
    ...overrides,
  };
}

describe('context tray rules', () => {
  it('recognises a conversation already in the chat only at the same received time', () => {
    const refs: Record<string, RefInfo> = {
      m1: {
        kind: 'mail',
        conversationId: 'c1',
        subject: 'Budget review',
        from: { name: 'Sara', email: 'sara@example.test' },
        receivedAt: '2026-12-18T09:00:00Z',
      },
      e1: {
        kind: 'event',
        eventId: 'ev1',
        calendarId: 'cal1',
        title: 'Review',
        start: '2026-12-20T10:00:00Z',
        end: '2026-12-20T11:00:00Z',
      },
    };
    expect(conversationInChat(refs, 'c1', '2026-12-18T09:00:00Z')).toBe(true);
    expect(conversationInChat(refs, 'c1', '2026-12-18T10:00:00Z')).toBe(false);
    expect(conversationInChat(refs, 'c1')).toBe(true);
    expect(conversationInChat(refs, 'c2')).toBe(false);
    expect(conversationInChat(undefined, 'c1')).toBe(false);
  });

  it('counts selections as their item count, ignores in-chat items and stops at 8', () => {
    const single = item({ state: 'ready' });
    const inChat = item({ id: 'auto-open:c2', state: 'in-chat' });
    const selection = item({
      id: 'auto-selection:a,b,c,d',
      targetIds: ['a', 'b', 'c', 'd'],
      origin: 'auto-selection',
      isSelectionGroup: true,
    });
    expect(contextItemCount([single, inChat])).toBe(1);
    expect(contextItemCount([selection, single])).toBe(5);
    expect(canAddContext([selection, single, item({ id: 'm1', origin: 'manual' }), item({ id: 'm2', origin: 'manual' }), inChat])).toBe(true);
    expect(canAddContext([selection, single, item({ id: 'm1', origin: 'manual' }), item({ id: 'm2', origin: 'manual' }), item({ id: 'm3', origin: 'manual' }), inChat])).toBe(false);
    expect(MAX_CONTEXT_ITEMS).toBe(8);
  });
});

describe('AgentContextTray', () => {
  function mount(items: TrayItem[], onPin = vi.fn(), onRemove = vi.fn()) {
    render(
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={0}>
            <AgentContextTray
              accountId="acct"
              items={items}
              pickerOpen={false}
              onPickerOpenChange={vi.fn()}
              pickerQuery=""
              onPickerQueryChange={vi.fn()}
              onRemove={onRemove}
              onPin={onPin}
              onPick={vi.fn()}
            />
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>,
    );
    return { onPin, onRemove };
  }

  it('shows three chips, expands the rest and pins only auto-open items', async () => {
    const user = userEvent.setup();
    const items = [
      item({ label: 'This email' }),
      item({ id: 'manual:p1', kind: 'person', targetIds: ['p1'], label: 'Sara', origin: 'manual', state: 'ready' }),
      item({ id: 'pinned', label: 'Pinned mail', origin: 'auto-open', pinned: true }),
      item({ id: 'extra', label: 'Extra item', origin: 'manual', state: 'ready' }),
    ];
    const { onPin, onRemove } = mount(items);
    expect(screen.getByText('This email')).toBeVisible();
    expect(screen.queryByText('Extra item')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /Show .*1.* more context items/ }));
    expect(screen.getByText('Extra item')).toBeVisible();

    expect(screen.getByRole('button', { name: /Pin .*This email/ })).toBeVisible();
    expect(screen.queryByRole('button', { name: /Pin .*Pinned mail/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Pin .*Sara/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /Pin .*This email/ }));
    expect(onPin).toHaveBeenCalledWith(expect.objectContaining({ label: 'This email' }));
    await user.click(screen.getByRole('button', { name: /Remove .*Sara/ }));
    expect(onRemove).toHaveBeenCalledWith(expect.objectContaining({ label: 'Sara' }));
  });

  it('marks in-chat and unavailable chips and never pins them', () => {
    mount([
      item({ label: 'In chat mail', state: 'in-chat' }),
      item({ id: 'gone', label: 'Gone mail', state: 'unavailable' }),
    ]);
    expect(screen.getByText('In chat')).toBeVisible();
    expect(screen.queryByRole('button', { name: /Pin .*In chat mail/ })).not.toBeInTheDocument();
    expect(screen.getByText('Gone mail')).toHaveClass('line-through');
    expect(screen.getByRole('button', { name: /Remove .*Gone mail/ })).toBeVisible();
  });
});
