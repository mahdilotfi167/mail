import { describe, expect, it } from 'vitest';
import {
  MISSING_REF_LINK_PREFIX,
  REF_LINK_PREFIX,
  citedRefs,
  preprocessCitations,
} from '@/components/ai/citation-chip';
import type { RefInfo } from '@/api/types';

const refs: Record<string, RefInfo> = {
  m1: {
    kind: 'mail',
    conversationId: 'c1',
    itemId: 'i1',
    subject: 'Budget review',
    from: { name: 'Sara Ahmadi', email: 'sara@example.test' },
    receivedAt: '2026-12-18T09:00:00Z',
  },
  p1: {
    kind: 'person',
    name: 'Sara Ahmadi',
    email: 'sara@example.test',
    title: 'Finance',
  },
  e1: {
    kind: 'event',
    eventId: 'ev1',
    calendarId: 'cal1',
    title: 'Budget review',
    start: '2026-12-20T10:00:00Z',
    end: '2026-12-20T11:00:00Z',
  },
  d1: { kind: 'draft', itemId: 'draft1', subject: 'Re: Budget review' },
};

describe('citation preprocessing', () => {
  it('turns known [[ref]] tokens into internal links and lists distinct refs in order', () => {
    const { text, cited } = preprocessCitations(
      'See [[m1]], then [[p1]], [[e1]], [[d1]] and [[m1]] again.',
      refs,
      false,
    );
    expect(text).toContain(`[m1](${REF_LINK_PREFIX}m1)`);
    expect(text).toContain(`[p1](${REF_LINK_PREFIX}p1)`);
    expect(text).toContain(`[e1](${REF_LINK_PREFIX}e1)`);
    expect(text).toContain(`[d1](${REF_LINK_PREFIX}d1)`);
    expect(cited).toEqual(['m1', 'p1', 'e1', 'd1']);
    expect(citedRefs('[[m1]] [[m1]] [[p1]]', refs)).toEqual(['m1', 'p1']);
  });

  it('marks unknown refs as missing links, never as chips, and leaves unknown prefixes literal', () => {
    const { text, cited } = preprocessCitations(
      'Missing [[m9]], wrong prefix [[z9]], wrong case [[M1]], malformed [[m1x]].',
      refs,
      false,
    );
    expect(text).toContain(`[m9](${MISSING_REF_LINK_PREFIX}m9)`);
    expect(text).toContain('[[z9]]');
    expect(text).toContain('[[M1]]');
    expect(text).toContain('[[m1x]]');
    expect(cited).toEqual([]);
  });

  it('leaves tokens inside inline code spans and fenced code blocks literal', () => {
    const input = [
      'Outside [[m1]] and `inside [[p1]]` then [[e1]].',
      '',
      '```ts',
      'const ref = "[[d1]]";',
      '```',
      '',
      '~~~',
      '[[m1]]',
      '~~~',
      'After [[p1]].',
    ].join('\n');
    const { text, cited } = preprocessCitations(input, refs, false);
    expect(text).toContain('`inside [[p1]]`');
    expect(text).toContain('const ref = "[[d1]]";');
    expect(text).toContain('~~~\n[[m1]]\n~~~');
    expect(text.match(/\[\[p1\]\]/g)).toHaveLength(1);
    expect(text.match(/\[p1\]\(/g)).toHaveLength(1);
    expect(text).toContain(`After [p1](${REF_LINK_PREFIX}p1).`);
    expect(text).toContain(`[m1](${REF_LINK_PREFIX}m1)`);
    expect(text).toContain(`[e1](${REF_LINK_PREFIX}e1)`);
    expect(cited).toEqual(['m1', 'e1', 'p1']);
  });

  it('hides an unterminated trailing token while streaming but completes finished tokens', () => {
    expect(preprocessCitations('Answer [[m1', refs, true)).toEqual({ text: 'Answer ', cited: [] });
    expect(preprocessCitations('Answer [[m1', refs, false).text).toBe('Answer [[m1');

    const finished = preprocessCitations('Answer [[m1]]', refs, true);
    expect(finished.text).toBe(`Answer [m1](${REF_LINK_PREFIX}m1)`);
    expect(finished.cited).toEqual(['m1']);

    const thinking = preprocessCitations('Answer [[m1]] and [[p', refs, true);
    expect(thinking.text).toBe(`Answer [m1](${REF_LINK_PREFIX}m1) and `);
    expect(thinking.cited).toEqual(['m1']);
  });

  it('works inside Persian paragraphs, lists and quoted text outside fenced code', () => {
    const input = 'خلاصهٔ گفت‌وگو [[m1]] است:\n\n- مورد اول [[p1]]\n- `[[e1]]` کد\n\n> نقل قول [[d1]]';
    const { text, cited } = preprocessCitations(input, refs, false);
    expect(text).toContain(`خلاصهٔ گفت‌وگو [m1](${REF_LINK_PREFIX}m1) است:`);
    expect(text).toContain(`- مورد اول [p1](${REF_LINK_PREFIX}p1)`);
    expect(text).toContain('`[[e1]]`');
    expect(text).toContain(`> نقل قول [d1](${REF_LINK_PREFIX}d1)`);
    expect(cited).toEqual(['m1', 'p1', 'd1']);
  });
});
