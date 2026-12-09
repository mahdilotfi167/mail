import { openDB, type DBSchema } from 'idb';
import { textOf, type AgentMessage } from '@/agent/messages';

export interface ChatThread {
  id: string;
  title: string;
  updatedAt: number;
  messages: AgentMessage[];
}

interface ThreadsDB extends DBSchema { threads: { key: string; value: ChatThread } }
let database: ReturnType<typeof openDB<ThreadsDB>> | undefined;
const db = () => database ??= openDB<ThreadsDB>('owaagent:chat:v1', 1, {
  upgrade(database) { database.createObjectStore('threads', { keyPath: 'id' }); },
}).catch(error => { database = undefined; throw error; });

export const ACTIVE_THREAD_KEY = 'owaagent:active-chat:v1';
const CHANGE_CHANNEL = 'owaagent:chat-history';
export type HistoryChange = { id: string; type: 'put' | 'delete' } | { type: 'clear' };

const announce = (change: HistoryChange) => {
  const channel = new BroadcastChannel(CHANGE_CHANNEL);
  channel.postMessage(change);
  channel.close();
};

export function watchHistory(handler: (change: HistoryChange) => void) {
  const channel = new BroadcastChannel(CHANGE_CHANNEL);
  channel.onmessage = event => handler(event.data as HistoryChange);
  return () => channel.close();
}

export const listThreads = async () => (await db()).getAll('threads');
export const countThreads = async () => (await db()).count('threads');

export function threadSnapshot(id: string, messages: AgentMessage[], updatedAt = Date.now()): ChatThread {
  return { id, title: Array.from(textOf(messages.find(message => message.role === 'user')).trim()).slice(0, 60).join(''), updatedAt, messages };
}

export async function createThread(thread: ChatThread) {
  await (await db()).add('threads', thread);
  announce({ type: 'put', id: thread.id });
}

export async function updateThread(thread: ChatThread) {
  const tx = (await db()).transaction('threads', 'readwrite');
  const current = await tx.store.get(thread.id);
  // A late stream chunk cannot bring back a deleted or cleared conversation.
  const saved = Boolean(current && current.updatedAt <= thread.updatedAt);
  if (saved) await tx.store.put(thread);
  await tx.done;
  if (saved) announce({ type: 'put', id: thread.id });
  return saved;
}

export async function deleteThread(id: string) {
  await (await db()).delete('threads', id);
  announce({ type: 'delete', id });
}

export async function clearHistory() {
  await (await db()).clear('threads');
  localStorage.removeItem(ACTIVE_THREAD_KEY);
  announce({ type: 'clear' });
}
