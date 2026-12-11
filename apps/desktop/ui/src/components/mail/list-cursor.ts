import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';

export interface ListCursorOptions {
  itemIds: string[];
  openId?: string;
  selectedCount: number;
  rowIndexOf: (id: string) => number;
  scrollToIndex: (index: number) => void;
  onSelectRange: (ids: string[]) => void;
  onClearSelection: () => void;
  onOpen: (id: string) => void;
  autoOpenDelay?: number;
}

export interface ListCursor {
  cursorId: string | null;
  anchorId: string | null;
  setCursor: (id: string) => void;
  move: (delta: number, extend?: boolean) => void;
  moveTo: (id: string) => void;
  first: (extend?: boolean) => void;
  last: (extend?: boolean) => void;
  page: (delta: number, extend?: boolean) => void;
  selectCurrent: () => void;
  advanceAfterMutation: (removedIds: string[]) => void;
  focusList: () => void;
}

/**
 * The list cursor is a row id, never a DOM node. The virtualizer turns that id
 * back into an index and scrolls it into view.
 */
export function useListCursor(options: ListCursorOptions, containerRef: RefObject<HTMLElement | null>): ListCursor {
  const [cursorId, setCursorId] = useState<string | null>(null);
  const [anchorId, setAnchorId] = useState<string | null>(null);
  const openTimer = useRef<number | null>(null);
  const cursorRef = useRef<string | null>(null);
  const anchorRef = useRef<string | null>(null);
  const idsRef = useRef(options.itemIds);
  const selectedRef = useRef(options.selectedCount);
  const openRef = useRef(options.openId);
  const optionsRef = useRef(options);
  idsRef.current = options.itemIds;
  selectedRef.current = options.selectedCount;
  openRef.current = options.openId;
  optionsRef.current = options;

  const cancelOpen = useCallback(() => {
    if (openTimer.current) window.clearTimeout(openTimer.current);
    openTimer.current = null;
  }, []);

  const commitCursor = useCallback((id: string | null) => {
    cursorRef.current = id;
    setCursorId(id);
  }, []);

  const commitAnchor = useCallback((id: string | null) => {
    anchorRef.current = id;
    setAnchorId(id);
  }, []);

  const scroll = useCallback((id: string) => {
    const index = optionsRef.current.rowIndexOf(id);
    if (index < 0) return;
    optionsRef.current.scrollToIndex(index);
  }, []);

  const scheduleOpen = useCallback(
    (id: string) => {
      cancelOpen();
      const current = optionsRef.current;
      if (selectedRef.current > 1) return;
      if (id === openRef.current) return;
      openTimer.current = window.setTimeout(() => {
        openTimer.current = null;
        const latest = optionsRef.current;
        if (latest.itemIds.includes(id)) latest.onOpen(id);
      }, current.autoOpenDelay ?? 120);
    },
    [cancelOpen],
  );

  const setCursor = useCallback(
    (id: string) => {
      cancelOpen();
      commitAnchor(null);
      commitCursor(id);
      scroll(id);
    },
    [cancelOpen, commitAnchor, commitCursor, scroll],
  );

  useEffect(() => {
    if (options.itemIds.length === 0) {
      if (cursorRef.current !== null) commitCursor(null);
      return;
    }
    const active = cursorRef.current;
    if (active && options.itemIds.includes(active)) return;
    const preferred = options.openId && options.itemIds.includes(options.openId) ? options.openId : options.itemIds[0]!;
    commitCursor(preferred);
  }, [commitCursor, options.itemIds, options.openId]);

  useEffect(() => {
    const ids = idsRef.current;
    if (options.openId && ids.includes(options.openId)) commitCursor(options.openId);
  }, [commitCursor, options.openId]);

  useEffect(() => cancelOpen, [cancelOpen]);

  const moveToIndex = useCallback(
    (index: number, extend = false) => {
      const ids = idsRef.current;
      if (ids.length === 0) return;
      const bounded = Math.max(0, Math.min(ids.length - 1, index));
      const nextId = ids[bounded]!;
      const current = cursorRef.current ?? openRef.current ?? ids[0]!;
      if (extend) {
        const anchor = anchorRef.current ?? current;
        commitAnchor(anchor);
        const anchorIndex = ids.indexOf(anchor);
        if (anchorIndex >= 0) {
          const start = Math.min(anchorIndex, bounded);
          const end = Math.max(anchorIndex, bounded);
          optionsRef.current.onSelectRange(ids.slice(start, end + 1));
        }
      } else {
        commitAnchor(null);
        optionsRef.current.onClearSelection();
        scheduleOpen(nextId);
      }
      commitCursor(nextId);
      scroll(nextId);
    },
    [commitAnchor, commitCursor, scheduleOpen, scroll],
  );

  const move = useCallback(
    (delta: number, extend = false) => {
      const ids = idsRef.current;
      if (ids.length === 0) return;
      const current = cursorRef.current ?? openRef.current ?? ids[0]!;
      const index = ids.indexOf(current);
      moveToIndex((index < 0 ? 0 : index) + delta, extend);
    },
    [moveToIndex],
  );

  const moveTo = useCallback(
    (id: string) => {
      const ids = idsRef.current;
      if (!ids.includes(id)) return;
      cancelOpen();
      commitAnchor(null);
      commitCursor(id);
      scroll(id);
    },
    [cancelOpen, commitAnchor, commitCursor, scroll],
  );

  const first = useCallback((extend = false) => moveToIndex(0, extend), [moveToIndex]);
  const last = useCallback((extend = false) => moveToIndex(idsRef.current.length - 1, extend), [moveToIndex]);
  const page = useCallback(
    (delta: number, extend = false) => move(delta * 10, extend),
    [move],
  );

  const selectCurrent = useCallback(() => {
    const current = cursorRef.current ?? openRef.current ?? idsRef.current[0];
    if (!current) return;
    optionsRef.current.onSelectRange([current]);
  }, []);

  const advanceAfterMutation = useCallback((removedIds: string[]) => {
    const ids = idsRef.current;
    if (ids.length === 0) return;
    const removed = new Set(removedIds);
    const firstRemoved = ids.findIndex((id) => removed.has(id));
    if (firstRemoved < 0) return;
    const remaining = ids.filter((id) => !removed.has(id));
    const next = remaining[Math.min(firstRemoved, remaining.length - 1)];
    if (!next) {
      commitCursor(null);
      return;
    }
    commitAnchor(null);
    commitCursor(next);
    scroll(next);
  }, [commitAnchor, commitCursor, scroll]);

  const focusList = useCallback(() => {
    containerRef.current?.focus({ preventScroll: true });
  }, [containerRef]);

  return {
    cursorId,
    anchorId,
    setCursor,
    move,
    moveTo,
    first,
    last,
    page,
    selectCurrent,
    advanceAfterMutation,
    focusList,
  };
}
