import { Virtualizer, elementScroll, observeElementOffset, observeElementRect } from '@tanstack/virtual-core';
import { describe, expect, it } from 'vitest';
import type { ConversationSummary } from '@/api/types';
import { buildRows, rowKey, type MessageRow } from '@/lib/message-groups';

const t = (key: string) => key;
const now = new Date('2026-12-12T15:30:00');

function mail(id: string, receivedAt: string): ConversationSummary {
  return {
    id,
    accountId: 'a',
    folderId: 'f',
    subject: id,
    participants: [],
    preview: '',
    receivedAt,
    unreadCount: 0,
    messageCount: 1,
    hasAttachments: false,
    flagged: false,
    categories: [],
    importance: 'normal',
  } as ConversationSummary;
}

const today = (id: string, hh: string) => mail(id, `2026-12-12T${hh}:00`);
const earlier = (id: string) => mail(id, '2026-12-09T10:00:00');

describe('rowKey', () => {
  it('belongs to the row: the message id, or the header key', () => {
    const rows = buildRows([today('m1', '14:40'), earlier('m2')], t, now);
    expect(rows.map((row, index) => rowKey(row, index))).toEqual([
      `g-today@m1`,
      'm1',
      `g-week@m2`,
      'm2',
    ]);
  });

  it('is unique across a list, including a repeated date group', () => {
    const rows = buildRows([today('a', '15:00'), earlier('b'), today('c', '09:00')], t, now);
    const keys = rows.map((row, index) => rowKey(row, index));
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('falls back to the position only when there is no row', () => {
    expect(rowKey(undefined, 7)).toBe(7);
  });
});

/**
 * Heights are measured once per row and remembered by key. This drives one
 * virtualizer the way the list does: rows are measured, then a message arrives
 * at the top and the rows are handed to the same virtualizer again.
 */
const ESTIMATE = 76;
const realHeight = (row: MessageRow) => (row.type === 'group' ? 28 : row.item.id === 'm2' ? 120 : 76);

function drawnAfterArrival(keyed: (rows: MessageRow[]) => (index: number) => string | number) {
  const before = buildRows([today('m1', '14:40'), earlier('m2'), earlier('m3')], t, now);
  const after = buildRows([today('new', '15:16'), today('m1', '14:40'), earlier('m2'), earlier('m3')], t, now);

  const options = (rows: MessageRow[]) => ({
    count: rows.length,
    getScrollElement: () => null,
    estimateSize: () => ESTIMATE,
    getItemKey: keyed(rows),
    scrollToFn: elementScroll,
    observeElementRect,
    observeElementOffset,
    initialRect: { width: 400, height: 4000 },
  });
  const virtualizer = new Virtualizer<HTMLElement, HTMLElement>(options(before));
  virtualizer.getVirtualItems();
  before.forEach((row, index) => virtualizer.resizeItem(index, realHeight(row)));

  virtualizer.setOptions(options(after));
  const items = virtualizer.getVirtualItems();
  return { after, items, total: virtualizer.getTotalSize() };
}

describe('virtualized list after a message arrives at the top', () => {
  it('keeps each existing row at its own measured height when keyed by row', () => {
    const { after, items } = drawnAfterArrival((rows) => (index) => rowKey(rows[index], index));
    const sizeOf = (id: string) => {
      const index = after.findIndex((row) => row.type === 'item' && row.item.id === id);
      return items.find((item) => item.index === index)?.size;
    };
    expect(sizeOf('m2')).toBe(120);
    expect(sizeOf('m1')).toBe(76);
    expect(sizeOf('m3')).toBe(76);
    // Each row starts where the one above it ends, so none overlap and there is
    // no gap.
    items.forEach((item, position) => {
      if (position === 0) return expect(item.start).toBe(0);
      expect(item.start).toBe(items[position - 1]!.end);
    });
  });

  it('loses track of the rows when keyed by position, which is the reported overlap', () => {
    const { after, items } = drawnAfterArrival(() => (index) => index);
    const m2 = after.findIndex((row) => row.type === 'item' && row.item.id === 'm2');
    // The 120px height stayed at the position m2 used to have, so after the
    // shift it belongs to a different row and m2 is drawn at the wrong height.
    expect(items.find((item) => item.index === m2)?.size).not.toBe(120);
    expect(items.some((item) => item.size === 120)).toBe(true);
  });
});
