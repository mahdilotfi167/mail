import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mockDispatch, resetMockRuntime } from '@/api/mock';

const key = 'mailagent:mock-agent-delay-ms';
let previous: string | null;

beforeEach(() => {
  previous = localStorage.getItem(key);
  localStorage.removeItem(key);
  resetMockRuntime();
  vi.useFakeTimers();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  if (previous === null) localStorage.removeItem(key);
  else localStorage.setItem(key, previous);
  resetMockRuntime();
});

async function setup() {
  const { thread } = await mockDispatch({ op: 'agent_new_thread' });
  return {
    send: () => mockDispatch({ op: 'agent_send', threadId: thread.id, text: 'Summarize unread' }),
    read: () => mockDispatch({ op: 'agent_thread', threadId: thread.id }),
  };
}

describe('mock agent delay', () => {
  it.each([null, 'bogus', 'Infinity', '-1', '0'])('keeps the normal path immediate for %s', async (value) => {
    if (value !== null) localStorage.setItem(key, value);
    const { send } = await setup();
    expect((await send()).thread.messages).toHaveLength(2);
  });

  it('keeps the normal path immediate when storage cannot be read', async () => {
    const { send } = await setup();
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => { throw new Error('Storage unavailable'); });
    expect((await send()).thread.messages).toHaveLength(2);
  });

  it.each([[1400, 1400], [20_000, 10_000]])('delays %d ms (effective %d) before mutating the thread', async (requested, effective) => {
    localStorage.setItem(key, String(requested));
    const { send, read } = await setup();
    const response = send();
    await vi.advanceTimersByTimeAsync(effective - 1);
    expect((await read()).thread.messages).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect((await response).thread.messages.map(({ role }) => role)).toEqual(['user', 'assistant']);
  });
});
