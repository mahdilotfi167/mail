import type { ComposerDraft, Contact, MailMessage } from '@/api/types';

export type ResponseKind = 'reply' | 'reply-all' | 'forward';

/** Use the latest exact item in the selected row's folder, never its aggregate participants. */
export function responseSource(messages: MailMessage[], accountId: string, folderId: string): MailMessage | undefined {
  return messages.filter((message) => message.accountId === accountId && message.folderId === folderId)
    .sort((a, b) => Date.parse(a.receivedAt) - Date.parse(b.receivedAt)).at(-1);
}

const address = (email: string) => email.trim().toLowerCase();
const isSmtp = (email: string) => /^[^\s@<>;,:"]+@[^\s@<>;,:"]+$/.test(email);

export function responseDraft(message: MailMessage, kind: ResponseKind, accountEmail: string): ComposerDraft | null {
  if (!message.id || !message.accountId || message.draft || message.meeting || message.bcc.length || !isSmtp(address(accountEmail))) return null;
  if (kind === 'forward' && message.attachments.length > 0) return null;

  const seen = new Set([address(accountEmail)]);
  const unique = (contacts: Contact[]) => contacts.flatMap((contact) => {
    const key = address(contact.email);
    if (!isSmtp(key) || seen.has(key)) return [];
    seen.add(key);
    return [{ ...contact, email: contact.email.trim() }];
  });
  const ownMessage = message.isMe || address(message.from.email) === address(accountEmail);
  const replyTargets = message.replyTo.length ? message.replyTo : ownMessage ? message.to : [message.from];
  const to = kind === 'forward' ? [] : unique(replyTargets);
  if (kind === 'reply-all') to.push(...unique(message.to));
  const cc = kind === 'reply-all' ? unique(message.cc) : [];
  const prefix = kind === 'forward' ? 'FW:' : 'RE:';
  const subject = (kind === 'forward' ? /^fw(?:d)?:/i : /^re:/i).test(message.subject.trimStart())
    ? message.subject : `${prefix} ${message.subject}`;

  return {
    accountId: message.accountId, to, cc, bcc: [], subject, body: '', attachments: [],
    replyTo: message.id, kind,
  };
}
