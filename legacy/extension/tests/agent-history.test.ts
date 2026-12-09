import { convertToModelMessages } from 'ai';
import { describe, expect, it } from 'vitest';
import { canRegenerate, historyDestination, recentTurns, requestHistory, type HistoryScope } from '../src/agent/history';
import type { AgentMessage } from '../src/agent/messages';

const target = historyDestination('custom', 'http://127.0.0.1:8080/v1', { origin: 'https://mail.example.test', revision: 'exchange-config' });
const scope: HistoryScope = { ...target, mailboxId: 'example-inbox' };
const user = (id: string, text = id): AgentMessage => ({ id, role: 'user', parts: [{ type: 'text', text }] });
const assistant = (...parts: AgentMessage['parts']): AgentMessage => ({ id: 'answer', role: 'assistant', metadata: { toolHistory: scope }, parts });
const draft = { mode: 'new', subject: 'Test', body: 'Test' } as const;
const approved = { type: 'tool-create_draft', toolCallId: 'pending', input: draft, state: 'approval-responded', approval: { id: 'approval', approved: true } } as const;
const read = { type: 'tool-read_message', toolCallId: 'read', input: { id: 'example-item' }, state: 'output-available', output: { ok: true, data: 'mail content' } } as const;
const saved = { ...approved, toolCallId: 'create', state: 'output-available', output: { ok: true, data: 'draft-id' } } as const;

describe('agent request history', () => {
  it('passes completed calls and results in order, even when the assistant gave no text', async () => {
    const raw = [user('start'), assistant({ type: 'step-start' }, read, { type: 'step-start' }, saved), user('follow-up')];
    const ui = requestHistory(raw, target, scope.mailboxId);
    const history = await convertToModelMessages(ui);
    expect(history.map(message => message.role)).toEqual(['user', 'assistant', 'tool', 'assistant', 'tool', 'user']);
    expect(history[1]?.content).toMatchObject([{ type: 'tool-call', toolName: 'read_message', input: { id: 'example-item' }, toolCallId: 'call_hist_1_1' }]);
    expect(history[2]?.content).toMatchObject([{ type: 'tool-result', toolCallId: 'call_hist_1_1', output: { value: read.output } }]);
    expect(history[4]?.content).toMatchObject([{ type: 'tool-result', toolCallId: 'call_hist_1_3', output: { value: saved.output } }]);
    expect(JSON.stringify(history)).not.toContain('tool-approval');
    expect(raw[1]?.parts[3]).toEqual(saved);
  });

  it('keeps denied and failed outcomes but does not restore pending or preliminary work', async () => {
    const denied = { ...approved, state: 'output-denied', approval: { id: 'approval', approved: false } } as const;
    const failed = { type: 'tool-read_message', toolCallId: 'failed', input: { id: 'missing' }, state: 'output-error', errorText: 'Not found' } as const;
    const history = await convertToModelMessages(requestHistory([user('start'), assistant(denied, failed, approved, { ...read, preliminary: true }), user('follow-up')], target, scope.mailboxId));
    expect(history[2]?.content).toMatchObject([
      { type: 'tool-result', output: { value: 'Tool execution was denied.' } },
      { type: 'tool-result', output: { value: 'Not found' } },
    ]);
    expect(JSON.stringify(history)).not.toMatch(/mail content|tool-approval/);
  });

  it('keeps the active approval IDs but strips other step approvals and sensitive metadata', () => {
    const last = assistant(approved, { type: 'step-start' }, { ...approved, toolCallId: 'live' });
    const history = requestHistory([user('start'), last], target, scope.mailboxId, last);
    expect(history[1]).toEqual({ id: 'answer', role: 'assistant', parts: [{ type: 'step-start' }, { ...approved, toolCallId: 'live' }] });
  });

  it('does not send unscoped results or results from a different provider, endpoint, or mailbox', () => {
    const messages = [user('start'), assistant(read, { type: 'text', text: 'I found an email.' }), user('follow-up')];
    for (const [destination, mailbox] of [
      [{ ...target, provider: 'openrouter' }, scope.mailboxId], [{ ...target, endpoint: 'https://other.example.test/v1' }, scope.mailboxId],
      [{ ...target, revision: 'new-server' }, scope.mailboxId], [target, 'other-inbox'], [target, undefined],
    ] as const) {
      expect(requestHistory(messages, destination, mailbox)[1]?.parts).toEqual([{ type: 'text', text: 'I found an email.' }]);
    }
    const legacy = { ...assistant(read), metadata: undefined };
    expect(requestHistory([user('start'), legacy, user('follow-up')], target, scope.mailboxId)).toHaveLength(2);
  });

  it('trims complete old turns and always keeps the latest user-led turn', () => {
    const history = requestHistory([user('old', 'a'.repeat(1_000)), assistant(read), user('new'), assistant(saved)], target, scope.mailboxId);
    expect(recentTurns(history, 100).map(message => message.id)).toEqual(['new', 'answer']);
  });

  it('allows regenerating reads but not a turn with a completed or possibly executed write', () => {
    expect(canRegenerate(assistant(read))).toBe(true);
    expect(canRegenerate(assistant(saved))).toBe(false);
    expect(canRegenerate(assistant(approved))).toBe(false);
  });
});
