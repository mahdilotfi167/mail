import { describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useRef } from 'react';
import { rubberBand, usePullToRefresh } from '@/lib/use-pull-to-refresh';
import { PullIndicator } from '@/components/mail/pull-indicator';

function Harness({ onRefresh, enabled = true, minDuration = 0 }: { onRefresh: () => Promise<unknown> | unknown; enabled?: boolean; minDuration?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const state = usePullToRefresh(ref, onRefresh, { enabled, threshold: 64, maxPull: 120, minDuration });
  return (
    <div>
      <div ref={ref} data-testid="list" />
      <span data-testid="state">{state.refreshing ? 'refreshing' : state.armed ? 'armed' : state.pull > 0 ? 'pulling' : 'idle'}</span>
      <span data-testid="pull">{state.pull.toFixed(2)}</span>
      <PullIndicator state={state} label="Pull to refresh" />
    </div>
  );
}

const touch = (clientY: number) => ({ touches: [{ clientY }] });

function drag(list: HTMLElement, from: number, to: number) {
  fireEvent.touchStart(list, touch(from));
  fireEvent.touchMove(list, touch(to));
}

describe('pull to refresh', () => {
  it('refreshes when the list is pulled past the threshold from the top', async () => {
    const onRefresh = vi.fn().mockResolvedValue(undefined);
    render(<Harness onRefresh={onRefresh} />);
    const list = screen.getByTestId('list');

    drag(list, 10, 200);
    expect(screen.getByTestId('state')).toHaveTextContent('armed');
    fireEvent.touchEnd(list);

    await waitFor(() => expect(onRefresh).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.getByTestId('state')).toHaveTextContent('idle'));
  });

  it('does not refresh for a short pull', () => {
    const onRefresh = vi.fn();
    render(<Harness onRefresh={onRefresh} />);
    const list = screen.getByTestId('list');

    drag(list, 10, 50);
    expect(screen.getByTestId('state')).toHaveTextContent('pulling');
    fireEvent.touchEnd(list);

    expect(onRefresh).not.toHaveBeenCalled();
    expect(screen.getByTestId('state')).toHaveTextContent('idle');
  });

  it('ignores a gesture that starts while the list is scrolled down', () => {
    const onRefresh = vi.fn();
    render(<Harness onRefresh={onRefresh} />);
    const list = screen.getByTestId('list');
    list.scrollTop = 300;

    drag(list, 10, 300);
    fireEvent.touchEnd(list);

    expect(onRefresh).not.toHaveBeenCalled();
    expect(screen.getByTestId('state')).toHaveTextContent('idle');
  });

  it('does not start a second refresh while one is running', async () => {
    let finish: () => void = () => {};
    const onRefresh = vi.fn(() => new Promise<void>((resolve) => { finish = resolve; }));
    render(<Harness onRefresh={onRefresh} />);
    const list = screen.getByTestId('list');

    drag(list, 10, 200);
    fireEvent.touchEnd(list);
    await waitFor(() => expect(screen.getByTestId('state')).toHaveTextContent('refreshing'));

    drag(list, 10, 200);
    fireEvent.touchEnd(list);
    expect(onRefresh).toHaveBeenCalledTimes(1);

    await act(async () => finish());
    await waitFor(() => expect(screen.getByTestId('state')).toHaveTextContent('idle'));
  });

  it('refreshes on trackpad overscroll at the top', async () => {
    vi.useFakeTimers();
    try {
      const onRefresh = vi.fn().mockResolvedValue(undefined);
      render(<Harness onRefresh={onRefresh} />);
      const list = screen.getByTestId('list');

      for (let i = 0; i < 4; i += 1) fireEvent.wheel(list, { deltaY: -50 });
      expect(screen.getByTestId('state')).toHaveTextContent('armed');
      await act(async () => {
        vi.advanceTimersByTime(300);
      });

      expect(onRefresh).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('ignores wheel momentum that began below the top', async () => {
    vi.useFakeTimers();
    try {
      const onRefresh = vi.fn();
      render(<Harness onRefresh={onRefresh} />);
      const list = screen.getByTestId('list');

      // Scrolling down first, then continuing up past the top, is one gesture.
      fireEvent.wheel(list, { deltaY: 40 });
      for (let i = 0; i < 6; i += 1) fireEvent.wheel(list, { deltaY: -50 });
      await act(async () => {
        vi.advanceTimersByTime(300);
      });

      expect(onRefresh).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it('does nothing when disabled', () => {
    const onRefresh = vi.fn();
    render(<Harness onRefresh={onRefresh} enabled={false} />);
    const list = screen.getByTestId('list');

    drag(list, 10, 200);
    fireEvent.touchEnd(list);

    expect(onRefresh).not.toHaveBeenCalled();
  });
});

describe('elasticity', () => {
  it('follows the finger closely at first and resists more the further it goes', () => {
    const max = 120;
    expect(rubberBand(0, max)).toBe(0);
    expect(rubberBand(-20, max)).toBe(0);
    // Early on the indicator keeps up with the finger.
    expect(rubberBand(10, max)).toBeGreaterThan(9);
    // Each extra pixel of drag moves it less than the one before.
    const steps = [0, 40, 80, 120, 160, 200, 240].map((raw) => rubberBand(raw, max));
    const gains = steps.slice(1).map((value, index) => value - steps[index]!);
    expect(gains).toEqual([...gains].sort((a, b) => b - a));
    // It never reaches the maximum, however far you drag.
    expect(rubberBand(5000, max)).toBeLessThanOrEqual(max);
    expect(rubberBand(300, max)).toBeLessThan(max);
  });

  it('keeps the visible pull below the maximum for a very long drag', () => {
    render(<Harness onRefresh={vi.fn()} />);
    const list = screen.getByTestId('list');

    drag(list, 0, 2000);

    expect(Number(screen.getByTestId('pull').textContent)).toBeLessThanOrEqual(120);
    expect(Number(screen.getByTestId('pull').textContent)).toBeGreaterThan(64);
  });

  it('springs back to rest when released short of the threshold', () => {
    render(<Harness onRefresh={vi.fn()} />);
    const list = screen.getByTestId('list');

    drag(list, 0, 60);
    expect(Number(screen.getByTestId('pull').textContent)).toBeGreaterThan(0);
    fireEvent.touchEnd(list);

    expect(Number(screen.getByTestId('pull').textContent)).toBe(0);
  });
});

describe('refresh display time', () => {
  it('keeps the loading indicator up for a minimum time even if the sync is instant', async () => {
    vi.useFakeTimers();
    try {
      const onRefresh = vi.fn().mockResolvedValue(undefined);
      render(<Harness onRefresh={onRefresh} minDuration={500} />);
      const list = screen.getByTestId('list');

      drag(list, 0, 200);
      await act(async () => {
        fireEvent.touchEnd(list);
      });
      expect(onRefresh).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId('state')).toHaveTextContent('refreshing');

      await act(async () => {
        vi.advanceTimersByTime(300);
      });
      expect(screen.getByTestId('state')).toHaveTextContent('refreshing');

      await act(async () => {
        vi.advanceTimersByTime(300);
      });
      expect(screen.getByTestId('state')).toHaveTextContent('idle');
    } finally {
      vi.useRealTimers();
    }
  });

  it('does not add extra delay when the sync is already slower than the minimum', async () => {
    vi.useFakeTimers();
    try {
      let finish: () => void = () => {};
      const onRefresh = vi.fn(() => new Promise<void>((resolve) => { finish = resolve; }));
      render(<Harness onRefresh={onRefresh} minDuration={500} />);
      const list = screen.getByTestId('list');

      drag(list, 0, 200);
      await act(async () => {
        fireEvent.touchEnd(list);
      });
      await act(async () => {
        vi.advanceTimersByTime(2000);
      });
      expect(screen.getByTestId('state')).toHaveTextContent('refreshing');

      await act(async () => finish());
      expect(screen.getByTestId('state')).toHaveTextContent('idle');
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('three-dot indicator', () => {
  const dots = () => document.querySelectorAll('[data-testid="pull-to-refresh"] [data-dot]');
  const opacity = (index: number) => Number((dots()[index] as HTMLElement).style.opacity);

  it('has three dots and is collapsed when idle', () => {
    render(<Harness onRefresh={vi.fn()} />);
    const indicator = screen.getByTestId('pull-to-refresh');

    expect(dots()).toHaveLength(3);
    expect(indicator).toHaveAttribute('data-state', 'idle');
    expect(indicator.style.height).toBe('0px');
  });

  it('reveals the dots one after another as the list is pulled', () => {
    render(<Harness onRefresh={vi.fn()} />);
    const list = screen.getByTestId('list');

    drag(list, 0, 30);
    const early = [opacity(0), opacity(1), opacity(2)];
    drag(list, 0, 100);
    const late = [opacity(0), opacity(1), opacity(2)];

    expect(early[0]).toBeGreaterThan(early[2]!);
    expect(late[2]!).toBeGreaterThan(early[2]!);
    expect(screen.getByTestId('pull-to-refresh')).toHaveAttribute('data-state', 'armed');
  });

  it('bounces the dots while refreshing and holds a fixed height', async () => {
    let finish: () => void = () => {};
    const onRefresh = vi.fn(() => new Promise<void>((resolve) => { finish = resolve; }));
    render(<Harness onRefresh={onRefresh} />);
    const list = screen.getByTestId('list');

    drag(list, 0, 200);
    fireEvent.touchEnd(list);

    await waitFor(() => expect(screen.getByTestId('pull-to-refresh')).toHaveAttribute('data-state', 'refreshing'));
    expect([...dots()].every((dot) => dot.classList.contains('pull-dot-bounce'))).toBe(true);
    expect(screen.getByTestId('pull-to-refresh').style.height).toBe('44px');

    await act(async () => finish());
    await waitFor(() => expect(screen.getByTestId('pull-to-refresh')).toHaveAttribute('data-state', 'idle'));
    expect(screen.getByTestId('pull-to-refresh').style.height).toBe('0px');
  });

  it('follows the finger without easing while dragging and springs when released', () => {
    render(<Harness onRefresh={vi.fn()} />);
    const list = screen.getByTestId('list');
    const indicator = screen.getByTestId('pull-to-refresh');

    drag(list, 0, 60);
    expect(indicator.style.transition).toBe('none');

    fireEvent.touchEnd(list);
    expect(indicator.style.transition).toContain('cubic-bezier');
  });
});
