import { getToolName, isToolUIPart, type ModelMessage } from 'ai';
import type { ProviderId } from '@/providers/config';
import type { ExchangeServer } from '@/owa/server-config';
import { failures, isWrite } from '@/owa/protocol';
import { isOperation } from './mailbox-tools';
import type { AgentMessage } from './messages';

export type HistoryScope = Pick<ExchangeServer, 'origin' | 'revision'> & { provider: ProviderId; endpoint: string; mailboxId: string };
export type HistoryDestination = Omit<HistoryScope, 'mailboxId'>;
type Part = AgentMessage['parts'][number];

export const matchesDestination = (scope: HistoryScope | undefined, target: HistoryDestination) => scope?.provider === target.provider &&
  scope.endpoint === target.endpoint && scope.origin === target.origin && scope.revision === target.revision;

const encoder = new TextEncoder();
export const estimateTokens = (value: unknown) => Math.ceil(encoder.encode(JSON.stringify(value)).length / 3);
export const historyBudget = (contextWindow?: number) => contextWindow ? Math.min(24_000, Math.floor(contextWindow * 0.65)) : 24_000;

// Whole user-led turns keep assistant calls and their results together and leave a valid start to the prompt.
export function recentTurns<T extends { role: string }>(messages: T[], budget: number): T[] {
  let cost = 0, start = 0, kept = messages.length;
  for (let index = messages.length - 1; index >= 0; index--) {
    const message = messages[index]!;
    cost += estimateTokens(message) + 4;
    if (message.role === 'user') {
      if (kept !== messages.length && cost > budget) break;
      kept = index;
      start = index;
    }
  }
  return messages.slice(start);
}

function completedTool(part: Part, id: string): Part | undefined {
  if (!isToolUIPart(part) || part.providerExecuted) return;
  const toolName = getToolName(part);
  if (!isOperation(toolName)) return;
  // Historical calls are inert. Use the actual recorded arguments, independent of later schema changes.
  const base = { type: 'dynamic-tool' as const, toolName, toolCallId: id, input: part.input ?? {} };
  if (part.state === 'output-available' && !part.preliminary && part.output !== undefined) return { ...base, state: 'output-available', output: part.output };
  if (part.state === 'output-error') return { ...base, state: 'output-error', errorText: part.errorText };
  if (part.state === 'output-denied') return { ...base, state: 'output-error', errorText: part.approval?.reason ?? 'Tool execution was denied.' };
}

export function responseStep(message: AgentMessage) {
  let index = message.parts.length;
  while (index > 0 && message.parts[index - 1]?.type !== 'step-start') index--;
  return index;
}

export const historyDestination = (provider: ProviderId, endpoint: string, server: ExchangeServer): HistoryDestination => ({
  provider, endpoint: provider === 'custom' ? endpoint : '', origin: server.origin, revision: server.revision,
});

export function hasScopedToolHistory(messages: AgentMessage[], target: HistoryDestination) {
  return messages.some(message => matchesDestination(message.metadata?.toolHistory, target) &&
    message.parts.some(part => completedTool(part, 'history') !== undefined));
}

export function requestHistory(messages: AgentMessage[], target: HistoryDestination, mailboxId: string | undefined, continuation?: AgentMessage): AgentMessage[] {
  return messages.flatMap((message, messageIndex) => {
    if (message.role === 'system') return [];
    const scope = message.metadata?.toolHistory;
    const keepResults = Boolean(mailboxId && matchesDestination(scope, target) && scope?.mailboxId === mailboxId);
    const approvalStart = message === continuation ? responseStep(message) : Infinity;
    const parts = message.parts.flatMap<Part>((part, index) => {
      if (part.type === 'text' && part.text.trim()) return [{ type: 'text', text: part.text }];
      if (message.role !== 'assistant') return [];
      if (index >= approvalStart && isToolUIPart(part) && !part.providerExecuted && part.state === 'approval-responded') {
        // Only this explicit continuation can carry an approval response. Keep its original call ID for the UI and permit.
        return [part];
      }
      if ((keepResults || message === continuation) && part.type === 'step-start') return [{ type: 'step-start' }];
      const completed = keepResults && completedTool(part, `call_hist_${messageIndex}_${index}`);
      return completed ? [completed] : [];
    });
    return parts.some(part => part.type !== 'step-start') ? [{ id: message.id, role: message.role, parts }] : [];
  });
}

export function compactSteps(messages: ModelMessage[], budget: number) {
  const recent = recentTurns(messages, budget);
  return recent.length === messages.length ? {} : { messages: recent };
}

export function canRegenerate(message: AgentMessage | undefined) {
  // Regenerate replaces the entire assistant turn. Never erase the record of a write that ran or might have run.
  return !message?.parts.some(part => isToolUIPart(part) && isWrite(getToolName(part)) &&
    ((part.state === 'approval-responded' && part.approval.approved) || part.state === 'output-available' || part.state === 'output-error' ||
      (part.state === 'output-denied' && part.approval?.reason === failures.uncertain)));
}
