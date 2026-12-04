import type { UIMessage } from 'ai';
import type { ChatMessage } from '@/app/types';

export type ChatMetadata = {
  createdAt?: number;
  lastUsage?: { input?: number; output?: number; cost?: number };
  usage?: { total?: number };
};
export type AgentMessage = UIMessage<ChatMetadata, never, {}>;

export const textOf = (message?: AgentMessage) => message?.parts.flatMap(part => part.type === 'text' ? [part.text] : []).join('\n') ?? '';

export function displayMessage(message: AgentMessage, streaming: boolean, fallbackDate: number): ChatMessage {
  return {
    id: message.id, role: message.role === 'user' ? 'user' : 'assistant',
    createdAt: message.metadata?.createdAt ?? fallbackDate,
    status: streaming ? 'streaming' : 'complete',
    parts: message.parts.flatMap<ChatMessage['parts'][number]>(part =>
      (part.type === 'text' || part.type === 'reasoning') && part.text ? [{ type: part.type, text: part.text }] : []),
  };
}

export function usageFor(messages: AgentMessage[]) {
  const billed = messages.flatMap(message => message.metadata?.usage?.total == null ? [] : [message.metadata.usage.total]);
  const costs = messages.flatMap(message => message.metadata?.lastUsage?.cost == null ? [] : [message.metadata.lastUsage.cost]);
  // Future request context can only be estimated here: it includes new
  // history and may use a different model's tokenizer.
  const encoder = new TextEncoder();
  const context = messages.reduce((total, message) => total + Math.ceil(encoder.encode(textOf(message)).length / 4) + 4, 0);
  return {
    context,
    totalTokens: billed.length ? billed.reduce((sum, value) => sum + value, 0) : undefined,
    reportedCost: costs.length ? costs.reduce((sum, value) => sum + value, 0) : undefined,
  };
}
