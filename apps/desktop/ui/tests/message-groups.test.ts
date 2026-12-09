import { describe, expect, it } from 'vitest';
import type { ConversationSummary } from '@/api/types';
import { buildRows } from '@/lib/message-groups';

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
