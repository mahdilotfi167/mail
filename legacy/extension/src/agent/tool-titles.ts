import { isStaticToolUIPart } from 'ai';
import { obj } from '@/owa/client';
import { safeText } from '@/owa/normalize';
import type { AgentMessage } from './messages';

type TitleKind = 'message' | 'conversation' | 'meeting' | 'folder' | 'attachment';
type Translate = (key: string) => string;

export function toolData(output: unknown): Record<string, unknown> {
  const { ok, data } = obj(output);
  if (ok !== true || typeof data !== 'string') return {};
  try { return obj(JSON.parse(data.split('\n')[1] ?? '')); } catch { return {}; }
}

const entries = (value: unknown) => Array.isArray(value) ? value : [];

export function shortTitle(value: unknown, t: Translate, kind: TitleKind = 'message') {
  if (typeof value !== 'string') return t(kind === 'message' || kind === 'conversation' ? 'Subject unavailable' : 'Name unavailable');
  const title = safeText(value).replace(/[\s\u0000-\u001f\u007f]+/gu, ' ').trim();
  if (!title) return t(kind === 'message' || kind === 'conversation' ? 'No subject' : 'No name');
  const chars = Array.from(title);
  return chars.length > 72 ? `${chars.slice(0, 71).join('').trimEnd()}…` : title;
}

export type ToolTitles = ReturnType<typeof toolTitlesFor>;

export const titleLabels = ['Messages', 'Conversations', 'Conversation', 'Events', 'Reference item', 'Meeting', 'Draft',
  'Attachment', 'Destination folder', 'Folder', 'Calendar', 'Current message', 'Subject unavailable', 'No subject', 'Name unavailable', 'No name'] as const;

export function toolTitlesFor(messages: AgentMessage[], revision?: string) {
  // Only presentation metadata: keys never leave this lookup for the UI.
  const titles = new Map<string, string>();
  const keyFor = (kind: TitleKind, id: string, changeKey?: string) => JSON.stringify([kind, id, changeKey]);
  const remember = (kind: TitleKind, row: unknown, field = 'subject') => {
    const data = obj(row);
    if (typeof data.id !== 'string' || typeof data[field] !== 'string') return;
    titles.set(keyFor(kind, data.id), data[field]);
    if (typeof data.changeKey === 'string') titles.set(keyFor(kind, data.id, data.changeKey), data[field]);
  };
  const rememberMail = (row: unknown) => {
    remember('message', row);
    for (const attachment of entries(obj(row).attachments)) remember('attachment', attachment, 'name');
  };
  for (const message of messages) {
    if (!revision || message.metadata?.exchangeRevision !== revision) continue;
    for (const part of message.parts) {
      if (!isStaticToolUIPart(part) || part.state !== 'output-available' || part.preliminary) continue;
      const data = toolData(part.output);
      switch (part.type) {
        case 'tool-read_message': rememberMail(data); break;
        case 'tool-list_messages': case 'tool-read_conversation': entries(data.messages).forEach(rememberMail); break;
        // A thread's subject does not identify any individual message in it.
        case 'tool-search_mail': entries(data.conversations).forEach(row => remember('conversation', row)); break;
        case 'tool-list_folders': entries(data.folders).forEach(row => remember('folder', row, 'name')); break;
        case 'tool-list_calendars': entries(data.calendars).forEach(row => remember('folder', row, 'name')); break;
        case 'tool-list_calendar': entries(data.events).forEach(row => remember('meeting', row)); break;
      }
    }
  }
  return (kind: TitleKind, ref: unknown) => {
    const { id, changeKey } = typeof ref === 'string' ? { id: ref, changeKey: undefined } : obj(ref);
    if (typeof id !== 'string') return undefined;
    const revision = typeof changeKey === 'string' ? changeKey : undefined;
    const title = titles.get(keyFor(kind, id, revision));
    // Meeting invitations also appear in mail listings; retain exact change-key matching.
    return title ?? (kind === 'meeting' ? titles.get(keyFor('message', id, revision)) : undefined);
  };
}
