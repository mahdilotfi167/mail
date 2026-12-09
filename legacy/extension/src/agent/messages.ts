import { isStaticToolUIPart, type InferUITools, type UIMessage } from 'ai';
import type { ChatMessage, ToolCall } from '@/app/types';
import { isOperation, toolLabels, type Grants, type mailboxTools } from './mailbox-tools';
import { failures, isWrite } from '@/owa/protocol';
import { obj } from '@/owa/client';
import { shortTitle, toolData, type ToolTitles } from './tool-titles';
import type { HistoryScope } from './history';

export type ChatMetadata = {
  createdAt?: number;
  lastUsage?: { input?: number; output?: number; cost?: number };
  usage?: { total?: number };
  reportedCost?: number;
  toolHistory?: HistoryScope;
  permits?: Grants;
  exchangeRevision?: string;
};
export type AgentMessage = UIMessage<ChatMetadata, never, InferUITools<ReturnType<typeof mailboxTools>['tools']>>;

export const textOf = (message?: AgentMessage) => message?.parts.flatMap(part => part.type === 'text' ? [part.text] : []).join('\n') ?? '';

export const detailLabels: Record<string, string> = {
  subject: 'Subject', to: 'To', cc: 'Cc', bcc: 'Bcc', start: 'Start', end: 'End',
  location: 'Location', attendees: 'Attendees', internalReply: 'Internal reply', externalReply: 'External reply',
  externalAudience: 'External audience', mode: 'Mode', state: 'Status', status: 'Status', response: 'Response',
  isRead: 'Read', categories: 'Categories', query: 'Query', limit: 'Limit', offset: 'Offset',
};
const describeValue = (value: unknown): string => {
  if (Array.isArray(value)) return value.map(describeValue).join('\n');
  if (typeof value === 'string') return value;
  if (typeof value === 'boolean' || typeof value === 'number') return String(value);
  const { address, name, routing } = obj(value);
  if (typeof address === 'string') return `${typeof name === 'string' && name !== address ? `${name} · ` : ''}${address}${routing && routing !== 'SMTP' ? ` (${routing})` : ''}`;
  return '';
};
const fields = (data: Record<string, unknown>, approval = false) => Object.entries(data).flatMap(([key, value]) => {
  if (!Object.hasOwn(detailLabels, key) || value === undefined || value === null) return [];
  const display = describeValue(value);
  if (!display && !(approval && Array.isArray(value))) return [];
  return [{ label: detailLabels[key]!, value: approval ? display || '—' : display.slice(0, 1_000) }];
});

const unknownTitle: ToolTitles = () => undefined;

export function displayMessage(message: AgentMessage, streaming: boolean, fallbackDate: number, t: (key: string) => string = key => key, canAnswer = false, canApprove = canAnswer, exchangeRevision?: string, titles = unknownTitle): ChatMessage {
  const hasPendingApprovals = message.parts.some(part => isStaticToolUIPart(part) && part.state === 'approval-requested');
  return {
    id: message.id, role: message.role === 'user' ? 'user' : 'assistant',
    createdAt: message.metadata?.createdAt ?? fallbackDate,
    status: streaming ? 'streaming' : 'complete',
    parts: message.parts.flatMap<ChatMessage['parts'][number]>(part => {
      if ((part.type === 'text' || part.type === 'reasoning') && part.text) return [{ type: part.type, text: part.text }];
      if (!isStaticToolUIPart(part)) return [];
      const name = part.type.slice(5);
      if (!isOperation(name)) return [];
      const title = t(toolLabels[name]);
      const input = obj(part.input);
      const data = 'output' in part ? toolData(part.output) : {};
      const isCurrent = Boolean(exchangeRevision && (message.metadata?.exchangeRevision === exchangeRevision ||
        (part.state === 'approval-requested' && message.metadata?.permits?.[part.toolCallId]?.binding?.revision === exchangeRevision)));
      const lookup = isCurrent ? titles : unknownTitle;
      const target = (kind: Parameters<ToolTitles>[0], ref: unknown) => shortTitle(lookup(kind, ref), t, kind);
      const inputs = (approval = false, review: Record<string, unknown> = {}) => {
        const rows = fields(input, approval);
        if (Array.isArray(input.items)) rows.unshift({ label: 'Messages', value: [String(input.items.length), ...input.items.map(ref => target('message', ref))].join('\n') });
        if (input.reference) rows.unshift({ label: 'Reference item', value: target('message', input.reference) });
        if (input.meeting) rows.unshift({ label: 'Meeting', value: target('meeting', input.meeting) });
        if (input.draft && typeof review.subject !== 'string') rows.unshift({ label: 'Draft', value: target('message', input.draft) });
        if (typeof input.id === 'string') {
          if (name === 'read_message') rows.unshift({ label: 'Subject', value: shortTitle(data.subject ?? lookup('message', input.id), t) });
          else if (name === 'read_conversation') rows.unshift({ label: 'Conversation', value: target('conversation', input.id) });
          else if (name === 'read_attachment_text') rows.unshift({ label: 'Attachment', value: target('attachment', input.id) });
        }
        const destination = input.destinationId ?? input.archiveFolderId;
        if (destination) rows.push({ label: 'Destination folder', value: target('folder', destination) });
        for (const [label, ref] of [['Folder', input.folderId ?? input.contactsFolderId], ['Calendar', input.calendarId]] as const) {
          if (ref) rows.push({ label, value: target('folder', ref) });
        }
        return rows;
      };
      if (part.state === 'approval-requested' && isWrite(name)) {
        const permit = message.metadata?.permits?.[part.toolCallId];
        const stale = !permit || permit.expiresAt <= Date.now() || permit.binding?.revision !== exchangeRevision;
        const review = obj(permit?.review), reviewedBody = obj(review.body);
        const send = name === 'send_message';
        const bulk = Array.isArray(input.items) && input.items.length > 10;
        const recipients = send || name === 'respond_to_meeting' || (Array.isArray(input.attendees) && input.attendees.length > 0);
        return [{ type: 'approval', approval: { id: part.approval.id, toolName: name, title, status: 'pending',
          description: t(stale ? 'This approval expired. Deny it and request a new action.' : 'Review the exact action before approving.'),
          approveDisabled: !canApprove || stale, denyDisabled: !canAnswer,
          risk: recipients || bulk ? 'warning' : 'normal', warningLabel: recipients ? 'May send to others' : 'Bulk action',
          details: [...inputs(true, send ? review : {}), ...(send ? fields({ ...review,
            subject: typeof review.subject === 'string' ? shortTitle(review.subject, t) : undefined }, true) : [])],
          bodyPreview: send ? (typeof reviewedBody.text === 'string' ? reviewedBody.text : undefined) : typeof input.body === 'string' ? input.body : undefined,
          note: send && (reviewedBody.truncated || review.hasAttachments !== false) ? t('Check the full draft and any attachments in Outlook before sending.') :
            bulk ? t('Approving applies to all listed items.') : undefined,
        } }];
      }
      const result = 'output' in part ? obj(part.output) : {};
      const failed = typeof result.error === 'string' && Object.hasOwn(failures, result.error) ? failures[result.error as keyof typeof failures] : undefined;
      const denied = part.state === 'output-denied' || (part.state === 'approval-responded' && !part.approval.approved);
      const approved = part.state === 'approval-responded' && part.approval.approved;
      const status: ToolCall['status'] = failed || part.state === 'output-error' ? 'error' :
        denied || part.state === 'output-available' ? 'completed' : streaming ? 'running' : approved ? 'waiting' : 'error';
      const output: ToolCall['output'] = fields({ ...data, subject: typeof data.subject === 'string' ? shortTitle(data.subject, t) : undefined });
      for (const key of ['folders', 'messages', 'conversations', 'events', 'people', 'calendars', 'affected']) {
        const value = data[key];
        if (Array.isArray(value) || typeof value === 'number') output.push({ label: 'Results', value: String(Array.isArray(value) ? value.length : value) });
      }
      for (const [key, label, kind] of [['messages', 'Messages', 'message'], ['conversations', 'Conversations', 'conversation'], ['events', 'Events', 'meeting']] as const) {
        const rows = data[key];
        if (Array.isArray(rows) && rows.length) output.push({ label, value: rows.map(row => shortTitle(obj(row).subject, t, kind)).join('\n') });
      }
      if (typeof data.affected === 'number' && Array.isArray(input.items)) {
        output.push({ label: 'Messages', value: input.items.map(ref => target('message', ref)).join('\n') });
      }
      if (data.created === true && typeof input.subject === 'string') {
        output.push({ label: 'Subject', value: shortTitle(input.subject, t, name === 'create_event' ? 'meeting' : 'message') });
      }
      if (typeof data.itemId === 'string') output.push({ label: 'Current message', value: target('message', data.itemId) });
      if (obj(data.body).text) output.push({ label: 'Message preview', value: String(obj(data.body).text).slice(0, 500) });
      return [{ type: 'tools', tools: [{ id: part.toolCallId, name, label: title, status, input: inputs(), output,
        summary: denied ? t('Not executed') : status === 'waiting' ?
          (hasPendingApprovals ? t('Approved · waiting for other decisions') : t('Approved · awaiting execution')) :
          approved ? t('Approved by you') : '',
        error: failed ? t(failed) : denied && part.approval?.reason && Object.values(failures).some(value => value === part.approval?.reason) ? t(part.approval.reason) :
          status === 'error' ? t('The tool did not complete.') : undefined,
      }] }];
    }),
  };
}

export function usageFor(messages: AgentMessage[], context: number) {
  const billed = messages.flatMap(message => message.metadata?.usage?.total == null ? [] : [message.metadata.usage.total]);
  const costs = messages.flatMap(message => {
    const cost = message.metadata?.reportedCost ?? message.metadata?.lastUsage?.cost;
    return cost == null ? [] : [cost];
  });
  return {
    context,
    totalTokens: billed.length ? billed.reduce((sum, value) => sum + value, 0) : undefined,
    reportedCost: costs.length ? costs.reduce((sum, value) => sum + value, 0) : undefined,
  };
}
