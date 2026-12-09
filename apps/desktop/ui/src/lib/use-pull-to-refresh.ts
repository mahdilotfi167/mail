import { useEffect, useRef, useState, type RefObject } from 'react';

const WHEEL_IDLE_MS = 160;
const WHEEL_GAIN = 0.6;

export interface PullToRefresh {
  /** Visible, rubber-banded pull distance in px. */
  pull: number;
  /** 0 to 1: how close the pull is to the refresh threshold. */
  progress: number;
  /** A gesture is in progress, so the indicator must follow it without easing. */
  dragging: boolean;
  refreshing: boolean;
  /** Letting go now refreshes. */
  armed: boolean;
}

/**
 * Rubber-band resistance: follows the gesture 1:1 at first, then gets harder
 * to pull and approaches `max` without ever reaching it.
 */
export function rubberBand(raw: number, max: number): number {
  if (raw <= 0) return 0;
  return max * (1 - Math.exp(-raw / max));
}

/**
 * Pull-to-refresh for a scroll container.
 *
 * Works for touch drags and for wheel/trackpad overscroll. A gesture only
 * counts when it starts with the list already at the top, so scrolling up with
 * momentum and hitting the top never refreshes by accident. Mouse drags are
 * not used because list rows are draggable.
 */
export function usePullToRefresh(
  ref: RefObject<HTMLElement | null>,
  onRefresh: () => Promise<unknown> | unknown,
  {
    enabled = true,
    threshold = 64,
    maxPull = 120,
    minDuration = 500,
  }: { enabled?: boolean; threshold?: number; maxPull?: number; minDuration?: number } = {},
): PullToRefresh {
  const [pull, setPull] = useState(0);
  const [dragging, setDragging] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const refresh = useRef(onRefresh);
  const busy = useRef(false);

  useEffect(() => {
    refresh.current = onRefresh;
  });

  useEffect(() => {
    const element = ref.current;
    if (!element || !enabled) return;

    let touchStart: number | null = null;
    let raw = 0;
    let visible = 0;
    let wheelTimer: ReturnType<typeof setTimeout> | null = null;
    let wheelArmed = false;

    const show = (value: number) => {
      raw = value;
      visible = rubberBand(value, maxPull);
      setPull(visible);
    };

    const run = async () => {
      if (busy.current) return;
      busy.current = true;
      const startedAt = Date.now();
      setRefreshing(true);
      try {
        await refresh.current();
      } finally {
        const rest = minDuration - (Date.now() - startedAt);
        if (rest > 0) await new Promise((resolve) => setTimeout(resolve, rest));
        busy.current = false;
        setRefreshing(false);
      }
    };

    const release = () => {
      const passed = visible >= threshold;
      setDragging(false);
      show(0);
      if (passed) void run();
    };

    const restart = (timer: ReturnType<typeof setTimeout> | null, callback: () => void) => {
      if (timer !== null) clearTimeout(timer);
      return setTimeout(callback, WHEEL_IDLE_MS);
    };

    const onTouchStart = (event: TouchEvent) => {
      touchStart = element.scrollTop <= 0 && !busy.current ? (event.touches[0]?.clientY ?? null) : null;
    };

    const onTouchMove = (event: TouchEvent) => {
      if (touchStart === null) return;
      const delta = (event.touches[0]?.clientY ?? touchStart) - touchStart;
      if (delta <= 0 || element.scrollTop > 0) {
        touchStart = null;
        setDragging(false);
        show(0);
        return;
      }
      if (event.cancelable) event.preventDefault();
      setDragging(true);
      show(delta);
    };

    const onTouchEnd = () => {
      if (touchStart === null) return;
      touchStart = null;
      release();
    };

    const onWheel = (event: WheelEvent) => {
      if (busy.current) return;
      if (wheelTimer === null) wheelArmed = element.scrollTop <= 0 && event.deltaY < 0;
      if (!wheelArmed) {
        // Part of a scroll that began below the top, such as momentum.
        wheelTimer = restart(wheelTimer, () => {
          wheelTimer = null;
        });
        return;
      }
      setDragging(true);
      show(Math.max(raw - event.deltaY * WHEEL_GAIN, 0));
      wheelTimer = restart(wheelTimer, () => {
        wheelTimer = null;
        wheelArmed = false;
        release();
      });
    };

    element.addEventListener('touchstart', onTouchStart, { passive: true });
    element.addEventListener('touchmove', onTouchMove, { passive: false });
    element.addEventListener('touchend', onTouchEnd);
    element.addEventListener('touchcancel', onTouchEnd);
    element.addEventListener('wheel', onWheel, { passive: true });
    return () => {
      element.removeEventListener('touchstart', onTouchStart);
      element.removeEventListener('touchmove', onTouchMove);
      element.removeEventListener('touchend', onTouchEnd);
      element.removeEventListener('touchcancel', onTouchEnd);
      element.removeEventListener('wheel', onWheel);
      if (wheelTimer !== null) clearTimeout(wheelTimer);
      setPull(0);
      setDragging(false);
    };
  }, [ref, enabled, threshold, maxPull, minDuration]);

  return {
    pull,
    progress: Math.min(pull / threshold, 1),
    dragging,
    refreshing,
    armed: pull >= threshold,
  };
}
