import { describe, expect, it } from 'vitest';
import { displayMessage, type AgentMessage } from '../src/agent/messages';
import { toolTitlesFor } from '../src/agent/tool-titles';
import { untrusted } from '../src/owa/normalize';

const revision = 'configured-mailbox';
const a = { id: 'opaque-message-1', changeKey: 'opaque-version-1' };
const b = { id: 'opaque-message-2', changeKey: 'opaque-version-2' };
const c = { id: 'opaque-message-3', changeKey: 'opaque-version-3' };
const subject = 'پیگیری گزارش پروژه';
const longSubject = 'A long subject '.repeat(15);
const read = (type: 'tool-list_messages' | 'tool-read_conversation' | 'tool-read_message' | 'tool-search_mail', data: unknown, exchangeRevision = revision) => ({
  id: type, role: 'assistant' as const, metadata: { exchangeRevision },
  parts: [{ type, toolCallId: type, state: 'output-available', input: {}, output: { ok: true, data: untrusted(data) } }],
}) as AgentMessage;

describe('human-readable mailbox tool details', () => {
  it('uses earlier reads on the same mailbox for approval rows, with truncation and no raw identifiers', () => {
    const history = [read('tool-list_messages', { messages: [{ ...a, subject: longSubject }] }),
      read('tool-read_conversation', { messages: [{ ...b, subject }] })];
    const input = { items: [a, b, c], categories: ['Project'] };
    const message = { id: 'approval', role: 'assistant', metadata: { exchangeRevision: revision }, parts: [
      { type: 'tool-set_categories', toolCallId: 'categories', state: 'approval-requested', approval: { id: 'approval' }, input },
    ] } satisfies AgentMessage;
    const display = displayMessage(message, false, 0, undefined, false, false, revision, toolTitlesFor(history, revision));
    const [part] = display.parts;
    expect(part?.type).toBe('approval');
    if (part?.type !== 'approval') throw new Error('Expected an approval');
    const lines = part.approval.details.find(row => row.label === 'Messages')?.value.split('\n');
    expect(lines).toEqual(['3', expect.stringMatching(/^A long subject.*…$/), subject, 'Subject unavailable']);
    expect(Array.from(lines?.[1] ?? '').length).toBeLessThanOrEqual(72);
    expect(JSON.stringify(part)).not.toContain('opaque-');
    expect(message.parts[0]?.input).toEqual(input);
  });

  it('does not borrow a title from a different revision or mailbox or from a search thread', () => {
    const search = read('tool-search_mail', { conversations: [{ id: 'thread', subject: 'Thread topic', items: [c] }] });
    const lookup = toolTitlesFor([read('tool-read_message', { ...a, subject: 'Current' }),
      read('tool-read_message', { ...b, subject: 'Different mailbox' }, 'other'), search], revision);
    expect(lookup('message', a)).toBe('Current');
    expect(lookup('message', { ...a, changeKey: 'stale' })).toBeUndefined();
    expect(lookup('message', b)).toBeUndefined();
    expect(lookup('message', c)).toBeUndefined();
    expect(lookup('conversation', 'thread')).toBe('Thread topic');
  });

  it('shows readable tool inputs and outputs without echoing returned references', () => {
    const listing = read('tool-list_messages', { messages: [{ ...a, subject }] });
    const message = { id: 'move', role: 'assistant', metadata: { exchangeRevision: revision }, parts: [
      { type: 'tool-move_messages', toolCallId: 'move-call', state: 'output-available',
        input: { items: [a], destinationId: 'opaque-folder' }, output: { ok: true, data: untrusted({ affected: 1, items: [b] }) } },
    ] } satisfies AgentMessage;
    const lookup = toolTitlesFor([listing], revision);
    const listDisplay = displayMessage(listing, false, 0, undefined, false, false, revision, lookup);
    const movedDisplay = displayMessage(message, false, 0, undefined, false, false, revision, lookup);
    expect(listDisplay.parts[0]).toMatchObject({ tools: [{ output: expect.arrayContaining([{ label: 'Messages', value: subject }]) }] });
    expect(movedDisplay.parts[0]).toMatchObject({ tools: [{ input: [{ label: 'Messages', value: `1\n${subject}` },
      { label: 'Destination folder', value: 'Name unavailable' }], output: expect.arrayContaining([{ label: 'Messages', value: subject }]) }] });
    expect(JSON.stringify([listDisplay, movedDisplay])).not.toContain('opaque-');
  });
});
