import { describe, expect, it } from 'vitest';
import type { ConversationSummary } from '@/api/types';
import { activeStickyIndex, buildRows, withStickyIndex } from '@/lib/message-groups';

const t = (key: string) => key;
const now = new Date('2026-12-09T12:00:00Z');

function summary(id: string, receivedAt: string): ConversationSummary {
  return {
    id,
    accountId: 'acc',
    folderId: 'inbox',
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

describe('message list date headers', () => {
  it('inserts one header per run of same-period rows', () => {
    const rows = buildRows(
      [summary('a', '2026-12-09T08:00:00Z'), summary('b', '2026-12-09T07:00:00Z'), summary('c', '2026-12-08T07:00:00Z')],
      t,
      now,
    );
    expect(rows.map((row) => (row.type === 'group' ? row.label : row.item.id))).toEqual([
      'Today',
      'a',
      'b',
      'Yesterday',
      'c',
    ]);
  });

  it('gives every header a unique key even when a period repeats', () => {
    // Rows out of date order make the same month appear twice.
    const rows = buildRows(
      [
        summary('a', '2026-07-27T08:00:00Z'),
        summary('b', '2026-08-10T08:00:00Z'),
        summary('c', '2026-07-26T08:00:00Z'),
        summary('d', '2026-08-03T08:00:00Z'),
      ],
      t,
      now,
    );
    const keys = rows.filter((row) => row.type === 'group').map((row) => row.key);
    expect(keys).toHaveLength(4);
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe('pinned date header', () => {
  const rows = buildRows(
    [
      summary('a', '2026-12-09T08:00:00Z'),
      summary('b', '2026-12-09T07:00:00Z'),
      summary('c', '2026-12-08T07:00:00Z'),
      summary('d', '2026-12-08T06:00:00Z'),
    ],
    t,
    now,
  );
  // 0 Today, 1 a, 2 b, 3 Yesterday, 4 c, 5 d

  it('is the last header at or above the first visible row', () => {
    expect(activeStickyIndex(rows, 0)).toBe(0);
    expect(activeStickyIndex(rows, 2)).toBe(0);
    expect(activeStickyIndex(rows, 3)).toBe(3);
    expect(activeStickyIndex(rows, 5)).toBe(3);
  });

  it('does not run past the end of the list', () => {
    expect(activeStickyIndex(rows, 99)).toBe(3);
    expect(activeStickyIndex([], 0)).toBeUndefined();
  });

  it('is kept in the rendered window after it has scrolled out of range', () => {
    // The window shows rows 4-5 only; the Yesterday header (3) is just above it
    // and Today (0) is far above. Without the header in the DOM nothing can pin.
    expect(withStickyIndex([4, 5], 3)).toEqual([3, 4, 5]);
    expect(withStickyIndex([4, 5], 0)).toEqual([0, 4, 5]);
  });

  it('adds nothing when the header is already in range or there is none', () => {
    expect(withStickyIndex([3, 4, 5], 3)).toEqual([3, 4, 5]);
    expect(withStickyIndex([0, 1], undefined)).toEqual([0, 1]);
  });
});
