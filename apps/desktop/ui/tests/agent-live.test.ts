import { describe, expect, it } from 'vitest';
import { applyLive, liveTurns, newTurn } from '@/lib/agent-live';
import type { LiveAgentEnvelope, ToolLine } from '@/api/types';

let seq = 0;
const at = (event: Record<string, unknown>, overrides: Partial<LiveAgentEnvelope> = {}) =>
  ({ threadId: 't1', runId: 'r1', seq: seq++, ...event, ...overrides }) as LiveAgentEnvelope;
const tool = (patch: Partial<ToolLine> = {}): ToolLine => ({
  id: 'c1', name: 'search_mail', label: 'Search mail', summary: 'Running', status: 'running', input: [], output: [], ...patch,
});

function run(events: LiveAgentEnvelope[]) {
  return events.reduce((turn, event) => applyLive(turn, event, 1_000), newTurn('t1', 'hi', 2));
}

describe('live assistant turn', () => {
  it('grows one text part token by token', () => {
    seq = 0;
    const turn = run([
      at({ type: 'text', messageId: 'm1', delta: 'سلام' }),
      at({ type: 'text', messageId: 'm1', delta: ' دنیا' }),
    ]);
    expect(turn.messages).toHaveLength(1);
    expect(turn.messages[0]!.parts).toEqual([{ type: 'text', text: 'سلام دنیا' }]);
  });

  it('keeps reasoning, tool and answer as separate ordered parts', () => {
    seq = 0;
    const turn = run([
      at({ type: 'reasoning', messageId: 'm1', delta: 'Think ' }),
      at({ type: 'reasoning', messageId: 'm1', delta: 'more' }),
      at({ type: 'tool', messageId: 'm1', tool: tool() }),
      at({ type: 'text', messageId: 'm1', delta: 'Done' }),
    ]);
    expect(turn.messages[0]!.parts.map((part) => part.type)).toEqual(['reasoning', 'tool', 'text']);
    expect(turn.messages[0]!.parts[0]).toMatchObject({ text: 'Think more' });
  });

  it('updates a tool row in place as it runs, gains input, then finishes', () => {
    seq = 0;
    const turn = run([
      at({ type: 'tool', messageId: 'm1', tool: tool() }),
      at({ type: 'tool', messageId: 'm1', tool: tool({ input: [{ label: 'query', value: 'invoice' }] }) }),
      at({ type: 'tool', messageId: 'm1', tool: tool({ status: 'completed', summary: '8 results', input: [{ label: 'query', value: 'invoice' }] }) }),
    ]);
    const parts = turn.messages[0]!.parts;
    expect(parts).toHaveLength(1);
    expect(parts[0]).toMatchObject({ type: 'tool', tool: { status: 'completed', summary: '8 results', input: [{ value: 'invoice' }] } });
  });

  it('puts text that follows a tool after it, not in the earlier text part', () => {
    seq = 0;
    const turn = run([
      at({ type: 'text', messageId: 'm1', delta: 'Checking.' }),
      at({ type: 'tool', messageId: 'm1', tool: tool() }),
      at({ type: 'text', messageId: 'm1', delta: 'Found it.' }),
    ]);
    expect(turn.messages[0]!.parts.map((part) => part.type)).toEqual(['text', 'tool', 'text']);
  });

  it('opens a new assistant message for a later model step', () => {
    seq = 0;
    const turn = run([
      at({ type: 'tool', messageId: 'm1', tool: tool() }),
      at({ type: 'tool', messageId: 'm1', tool: tool({ status: 'completed' }) }),
      at({ type: 'text', messageId: 'm2', delta: 'Final answer' }),
    ]);
    expect(turn.messages.map((message) => message.id)).toEqual(['m1', 'm2']);
  });

  it('ignores a replayed or out-of-order event, so text is never doubled', () => {
    seq = 0;
    const first = at({ type: 'text', messageId: 'm1', delta: 'Hello' });
    const turn = run([first, first, at({ type: 'text', messageId: 'm1', delta: '!' }, { seq: first.seq })]);
    expect(turn.messages[0]!.parts).toEqual([{ type: 'text', text: 'Hello' }]);
  });

  it('ignores events from another chat', () => {
    seq = 0;
    const turn = run([at({ type: 'text', messageId: 'm1', delta: 'Other' }, { threadId: 't2' })]);
    expect(turn.messages).toEqual([]);
  });

  it('records usage and errors without touching the text', () => {
    seq = 0;
    const turn = run([
      at({ type: 'usage', contextTokens: 1500, contextWindow: 50_000 }),
      at({ type: 'error', message: 'The model call failed.' }),
    ]);
    expect(turn.usage).toEqual({ used: 1500, window: 50_000 });
    expect(turn.error).toBe('The model call failed.');
    expect(turn.messages).toEqual([]);
  });

  it('adds an approval card once', () => {
    seq = 0;
    const turn = run([
      at({ type: 'approval', messageId: 'm1', approvalId: 'a1' }),
      at({ type: 'approval', messageId: 'm1', approvalId: 'a1' }),
    ]);
    expect(turn.messages[0]!.parts.filter((part) => part.type === 'approval')).toHaveLength(1);
  });

  it('lets only the request that started a draft settle or clear it', () => {
    liveTurns.reset();
    const first = liveTurns.start('t1', 'first', 0);
    const second = liveTurns.start('t1', 'second', 0);
    // A late request from the first turn must not touch the newer one.
    liveTurns.settle('t1', first);
    liveTurns.clear('t1', first);
    expect(liveTurns.get('t1')).toMatchObject({ userText: 'second', settled: false });
    liveTurns.settle('t1', second);
    expect(liveTurns.get('t1')?.settled).toBe(true);
    liveTurns.clear('t1', second);
    expect(liveTurns.get('t1')).toBeUndefined();
  });
});
