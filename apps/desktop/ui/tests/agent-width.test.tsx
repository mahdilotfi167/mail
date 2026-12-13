import { act, fireEvent, render, renderHook, screen } from '@testing-library/react';
import { useState, type ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { resetMockRuntime } from '@/api/mock';
import { AppProvider, useApp } from '@/app/app-context';
import { SettingsProvider } from '@/app/settings-context';
import { AgentPanel } from '@/components/ai/agent-panel';
import { Splitter } from '@/components/shell/splitter';
import { TooltipProvider } from '@/components/ui/tooltip';
import { I18nProvider } from '@/i18n/i18n';
import { liveTurns } from '@/lib/agent-live';
import {
  AGENT_MIN_WIDTH,
  OVERLAY_GUTTER,
  RAIL_WIDTH,
  READER_MIN_WIDTH,
  agentPanelMax,
  clampAgentWidth,
} from '@/lib/panel-limits';

describe('agentPanelMax', () => {
  it('gives the panel what the sidebar, list and a minimum reader leave over', () => {
    const max = agentPanelMax({ viewport: 1920, sidebar: 240, list: 380, overlay: false });
    expect(max).toBe(1920 - RAIL_WIDTH - 241 - 381 - READER_MIN_WIDTH - 1);
    expect(max).toBeGreaterThan(560);
  });

  it('gives it more room when the sidebar is collapsed or the list is hidden', () => {
    const base = { viewport: 1600, overlay: false };
    const full = agentPanelMax({ ...base, sidebar: 240, list: 380 });
    expect(agentPanelMax({ ...base, sidebar: 0, list: 380 })).toBe(full + 241);
    expect(agentPanelMax({ ...base, sidebar: 240, list: 0 })).toBe(full + 381);
    expect(agentPanelMax({ ...base, sidebar: 0, list: 0 })).toBe(full + 241 + 381);
  });

  it('leaves the reader its minimum width at the largest the panel can be', () => {
    const layout = { viewport: 1700, sidebar: 240, list: 380, overlay: false };
    const max = agentPanelMax(layout);
    const reader = layout.viewport - RAIL_WIDTH - 241 - 381 - 1 - max;
    expect(reader).toBe(READER_MIN_WIDTH);
  });

  it('lets a floating panel cover nearly the whole workspace', () => {
    expect(agentPanelMax({ viewport: 1200, sidebar: 0, list: 0, overlay: true })).toBe(1200 - RAIL_WIDTH - OVERLAY_GUTTER);
  });

  it('never goes below the panel minimum, even in a tiny window', () => {
    expect(agentPanelMax({ viewport: 700, sidebar: 240, list: 380, overlay: false })).toBe(AGENT_MIN_WIDTH);
    expect(agentPanelMax({ viewport: 300, sidebar: 0, list: 0, overlay: true })).toBe(AGENT_MIN_WIDTH);
  });
});

describe('clampAgentWidth', () => {
  it('draws the saved width within the current limits without changing it', () => {
    expect(clampAgentWidth(900, 700)).toBe(700);
    expect(clampAgentWidth(900, 1100)).toBe(900);
    expect(clampAgentWidth(100, 700)).toBe(AGENT_MIN_WIDTH);
  });
});

describe('Splitter with a changing limit', () => {
  function Harness({ max }: { max: number }) {
    const [value, setValue] = useState(400);
    return (
      <div>
        <Splitter value={value} onChange={setValue} min={340} max={max} invert label="Agent panel" />
        <output data-testid="value">{value}</output>
      </div>
    );
  }
  const value = () => Number(screen.getByTestId('value').textContent);

  it('exposes the live limit and honours it from the keyboard', () => {
    const { rerender } = render(<Harness max={1000} />);
    const handle = screen.getByRole('separator', { name: 'Agent panel' });
    expect(handle).toHaveAttribute('aria-valuemax', '1000');
    // `invert` makes the left arrow widen a panel on the end side.
    for (let i = 0; i < 60; i += 1) fireEvent.keyDown(handle, { key: 'ArrowLeft' });
    expect(value()).toBeGreaterThan(560);
    rerender(<Harness max={700} />);
    expect(handle).toHaveAttribute('aria-valuemax', '700');
  });

  it('stops dragging at the limit that applies now, not the one it started with', () => {
    const { rerender } = render(<Harness max={1000} />);
    const handle = screen.getByRole('separator', { name: 'Agent panel' });
    fireEvent.pointerDown(handle, { clientX: 1000 });
    rerender(<Harness max={600} />);
    fireEvent.pointerMove(window, { clientX: 100 });
    expect(value()).toBe(600);
    fireEvent.pointerUp(window);
  });
});

describe('saved agent width', () => {
  function Probe() {
    const { agentWidth, setAgentWidth } = useApp();
    return (
      <div>
        <output data-testid="width">{agentWidth}</output>
        <button onClick={() => setAgentWidth(1200)}>wide</button>
      </div>
    );
  }
  const wrap = (children: ReactNode) => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    return render(
      <QueryClientProvider client={client}>
        <SettingsProvider><I18nProvider><AppProvider>{children}</AppProvider></I18nProvider></SettingsProvider>
      </QueryClientProvider>,
    );
  };

  it('keeps a width above the old 560 px limit across a reload', async () => {
    localStorage.setItem('mailagent:agent-width:v1', '900');
    wrap(<Probe />);
    expect(await screen.findByTestId('width')).toHaveTextContent('900');
  });

  it('saves a wide width and still refuses one below the minimum', async () => {
    wrap(<Probe />);
    fireEvent.click(await screen.findByText('wide'));
    expect(screen.getByTestId('width')).toHaveTextContent('1200');
    expect(localStorage.getItem('mailagent:agent-width:v1')).toBe('1200');
  });

  it('ignores a stored width below the minimum', async () => {
    localStorage.setItem('mailagent:agent-width:v1', '120');
    wrap(<Probe />);
    expect(await screen.findByTestId('width')).toHaveTextContent('400');
  });
});

describe('assistant reading column', () => {
  beforeEach(() => {
    window.location.hash = '#/mail/f-inbox';
    resetMockRuntime();
    liveTurns.reset();
  });
  afterEach(() => liveTurns.reset());

  function mount(width: number) {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 0 }, mutations: { retry: false } } });
    return render(
      <QueryClientProvider client={client}>
        <SettingsProvider>
          <I18nProvider>
            <TooltipProvider delayDuration={0}>
              <AppProvider>
                <AgentPanel width={width} />
              </AppProvider>
            </TooltipProvider>
          </I18nProvider>
        </SettingsProvider>
      </QueryClientProvider>,
    );
  }

  it('fills a wide panel with the header and input but caps the messages at 760 px', async () => {
    mount(1100);
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    const panel = screen.getByRole('complementary', { name: 'Assistant' });
    expect(panel).toHaveStyle({ width: '1100px' });
    // The input row is not capped; it spans the panel.
    expect(input.closest('.field-shell')?.parentElement?.className).not.toMatch(/max-w-\[760px\]/);
    // The welcome column, and so the messages that replace it, are capped and centred.
    const capped = panel.querySelector('.max-w-\\[760px\\]');
    expect(capped).not.toBeNull();
    expect(capped?.className).toMatch(/mx-auto/);
  });

  it('keeps the chat list in the same capped column', async () => {
    mount(1100);
    await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    const history = screen.getByRole('region', { name: 'History' });
    expect(history.parentElement?.className).toMatch(/max-w-\[760px\]/);
  });
});

describe('panel width hook', () => {
  it('reads the window width and follows a resize', async () => {
    const { useViewportWidth } = await import('@/lib/panel-limits');
    const { result } = renderHook(() => useViewportWidth());
    const before = result.current;
    act(() => {
      Object.defineProperty(window, 'innerWidth', { configurable: true, value: before + 300 });
      window.dispatchEvent(new Event('resize'));
    });
    expect(result.current).toBe(before + 300);
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: before });
  });
});
