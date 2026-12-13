/**
 * The running assistant turn, kept outside any component.
 *
 * A turn is built from live events as they arrive. It lives here, not in the
 * panel, so closing and reopening the panel mid-turn does not lose it. The
 * stored thread stays the source of truth: when the turn ends the panel swaps
 * in the saved thread and this draft is dropped.
 */
import { useEffect, useSyncExternalStore } from 'react';
import { subscribeLive } from '@/api/live';
import type { AgentMessage, AgentPart, LiveAgentEnvelope } from '@/api/types';

export interface LiveTurn {
  /** Which request owns this draft, so a late request cannot touch a newer one. */
  token: number;
  threadId: string;
  userText: string;
  /** How many stored messages the thread had when the turn began. */
  baseCount: number;
  messages: AgentMessage[];
  reasoningStart: Record<string, number>;
  lastSeq: Record<string, number>;
  usage?: { used: number; window?: number };
  error?: string;
  /** The request has ended, one way or another. */
  settled: boolean;
}

export function newTurn(threadId: string, userText: string, baseCount: number, token = 0): LiveTurn {
  return { token, threadId, userText, baseCount, messages: [], reasoningStart: {}, lastSeq: {}, settled: false };
}

function withMessage(turn: LiveTurn, id: string, now: number, update: (message: AgentMessage) => AgentMessage): LiveTurn {
  const index = turn.messages.findIndex((message) => message.id === id);
  const current: AgentMessage =
    index >= 0 ? turn.messages[index]! : { id, role: 'assistant', createdAt: new Date(now).toISOString(), parts: [] };
  const next = update(current);
  const messages = [...turn.messages];
  if (index >= 0) messages[index] = next;
  else messages.push(next);
  return { ...turn, messages };
}

function appendText(parts: AgentPart[], delta: string): AgentPart[] {
  const last = parts[parts.length - 1];
  if (last?.type === 'text') return [...parts.slice(0, -1), { type: 'text', text: last.text + delta }];
  return [...parts, { type: 'text', text: delta }];
}

/** Pure: one event in, the next turn out. Duplicates and replays are ignored. */
export function applyLive(turn: LiveTurn, envelope: LiveAgentEnvelope, now: number): LiveTurn {
  if (envelope.threadId !== turn.threadId) return turn;
  const seen = turn.lastSeq[envelope.runId] ?? -1;
  if (envelope.seq <= seen) return turn;
  const base: LiveTurn = { ...turn, lastSeq: { ...turn.lastSeq, [envelope.runId]: envelope.seq } };

  switch (envelope.type) {
    case 'text':
      return withMessage(base, envelope.messageId, now, (message) => ({
        ...message,
        parts: appendText(message.parts, envelope.delta),
      }));
    case 'reasoning': {
      const started = base.reasoningStart[envelope.messageId] ?? now;
      const next = withMessage(base, envelope.messageId, now, (message) => {
        const last = message.parts[message.parts.length - 1];
        const durationMs = Math.max(0, now - started);
        const parts: AgentPart[] =
          last?.type === 'reasoning'
            ? [...message.parts.slice(0, -1), { type: 'reasoning', text: last.text + envelope.delta, durationMs }]
            : [...message.parts, { type: 'reasoning', text: envelope.delta, durationMs }];
        return { ...message, parts };
      });
      return { ...next, reasoningStart: { ...next.reasoningStart, [envelope.messageId]: started } };
    }
    case 'tool':
      return withMessage(base, envelope.messageId, now, (message) => {
        const at = message.parts.findIndex((part) => part.type === 'tool' && part.tool.id === envelope.tool.id);
        const part: AgentPart = { type: 'tool', tool: envelope.tool };
        if (at < 0) return { ...message, parts: [...message.parts, part] };
        const parts = [...message.parts];
        parts[at] = part;
        return { ...message, parts };
      });
    case 'approval':
      return withMessage(base, envelope.messageId, now, (message) =>
        message.parts.some((part) => part.type === 'approval' && part.approvalId === envelope.approvalId)
          ? message
          : { ...message, parts: [...message.parts, { type: 'approval', approvalId: envelope.approvalId }] },
      );
    case 'usage':
      return { ...base, usage: { used: envelope.contextTokens, window: envelope.contextWindow } };
    case 'error':
      return { ...base, error: envelope.message };
    case 'finish':
      return base;
  }
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

const turns = new Map<string, LiveTurn>();
const listeners = new Set<() => void>();
let version = 0;
let queue: LiveAgentEnvelope[] = [];
let scheduled = false;
let unsubscribe: (() => void) | undefined;

function notify() {
  version += 1;
  for (const listener of listeners) listener();
}

function flush() {
  scheduled = false;
  const batch = queue;
  queue = [];
  let changed = false;
  const now = Date.now();
  for (const envelope of batch) {
    const turn = turns.get(envelope.threadId);
    // Only the window that started a turn shows it.
    if (!turn) continue;
    const next = applyLive(turn, envelope, now);
    if (next !== turn) {
      turns.set(envelope.threadId, next);
      changed = true;
    }
  }
  if (changed) notify();
}

function schedule() {
  if (scheduled) return;
  scheduled = true;
  // One render per frame, however many tokens arrived.
  if (typeof window !== 'undefined' && typeof window.requestAnimationFrame === 'function') {
    window.requestAnimationFrame(flush);
  } else {
    setTimeout(flush, 16);
  }
}

function ensureSubscribed() {
  unsubscribe ??= subscribeLive((envelope) => {
    queue.push(envelope);
    schedule();
  });
}

let nextToken = 1;

export const liveTurns = {
  /** Begin a draft for a chat. The returned token must be passed back to end it. */
  start(threadId: string, userText: string, baseCount: number): number {
    ensureSubscribed();
    const token = nextToken++;
    turns.set(threadId, newTurn(threadId, userText, baseCount, token));
    notify();
    return token;
  },
  /** The request has ended; the draft stays visible until the saved chat is shown. */
  settle(threadId: string, token: number) {
    // Apply anything still queued so the last words are not lost.
    flush();
    const turn = turns.get(threadId);
    if (!turn || turn.token !== token || turn.settled) return;
    turns.set(threadId, { ...turn, settled: true });
    notify();
  },
  clear(threadId: string, token: number) {
    if (turns.get(threadId)?.token !== token) return;
    turns.delete(threadId);
    notify();
  },
  get(threadId: string | undefined): LiveTurn | undefined {
    return threadId ? turns.get(threadId) : undefined;
  },
  reset() {
    turns.clear();
    queue = [];
    notify();
  },
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
};

export function useLiveTurn(threadId: string | undefined): LiveTurn | undefined {
  useEffect(() => {
    ensureSubscribed();
  }, []);
  useSyncExternalStore(liveTurns.subscribe, () => version);
  return liveTurns.get(threadId);
}
