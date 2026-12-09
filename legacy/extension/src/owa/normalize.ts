import { obj, records, str, num, bool, type Json } from './client';
import { MailboxError } from './protocol';

export const safeText = (value: string) => value.replace(/[\u202A-\u202E\u200B\u2060\uFEFF\u{E0000}-\u{E007F}]/gu, '')
  .replace(/[\uFB50-\uFDFF\uFE70-\uFEFE]/g, character => character.normalize('NFKC'));
const text = (value: unknown, length = 400) => str(value) === undefined ? undefined : safeText(str(value)!).slice(0, length);

export function ref(value: unknown) {
  const { Id, ChangeKey } = obj(value);
  const valid = (v: unknown): v is string => typeof v === 'string' && /^[A-Za-z0-9+/_=-]{1,512}$/.test(v);
  return valid(Id) ? { id: Id, changeKey: valid(ChangeKey) ? ChangeKey : undefined } : undefined;
}
export function requireRef(value: unknown) {
  const result = ref(value);
  if (!result) throw new MailboxError('response');
  return result;
}

function mailbox(value: unknown) {
  const wrapper = obj(value);
  const recipient = obj(wrapper.Mailbox ?? value);
  return { name: text(recipient.Name ?? recipient.DisplayName), address: text(recipient.EmailAddress), routing: text(recipient.RoutingType, 16) };
}
const mailboxes = (value: unknown) => records(value)?.slice(0, 100).map(mailbox);

export function htmlToText(html: string) {
  // Unlike a detached live HTMLDocument, a template has inert contents. Never attach it.
  const template = document.createElement('template');
  template.innerHTML = html;
  const root = template.content;
  root.querySelectorAll('script,style,template,noscript,svg,math,iframe,object,head,[hidden]').forEach(node => node.remove());
  root.querySelectorAll('br,hr,p,div,li,blockquote,tr,pre,h1,h2,h3,h4').forEach(node => {
    if (node.localName === 'blockquote') node.prepend('\n[Quoted reply]\n');
    node.append('\n');
    if (['p', 'div', 'li', 'blockquote', 'tr'].includes(node.localName)) node.before('\n');
  });
  root.querySelectorAll('a[href]').forEach(anchor => {
    const href = anchor.getAttribute('href') ?? '';
    if (/^(https?:\/\/|mailto:)/i.test(href) && href.length <= 1_000 && href !== anchor.textContent) anchor.append(` (${href})`);
  });
  return (root.textContent ?? '').replace(/\r\n?/g, '\n').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
}

export function bodyText(body: unknown, limit = 8_000) {
  const { BodyType, Value } = obj(body);
  if (typeof Value !== 'string') return undefined;
  const raw = safeText(String(BodyType).toLowerCase() === 'html' ? htmlToText(Value) : Value);
  return { text: raw.slice(0, limit), truncated: raw.length > limit };
}
export const mail = (value: Json) => ({
  ...requireRef(value.ItemId), conversationId: ref(value.ConversationId)?.id,
  folderId: ref(value.ParentFolderId)?.id, subject: text(value.Subject),
  from: value.From === undefined && value.Sender === undefined ? undefined : mailbox(value.From ?? value.Sender),
  receivedAt: text(value.DateTimeReceived, 60), preview: text(value.Preview, 500),
  isRead: bool(value.IsRead), isDraft: bool(value.IsDraft), hasAttachments: bool(value.HasAttachments),
  flag: text(obj(value.Flag).FlagStatus, 32), categories: Array.isArray(value.Categories) ? value.Categories.slice(0, 30).map(v => text(v)) : undefined,
});

export const detail = (value: Json) => ({
  ...mail(value), to: mailboxes(value.ToRecipients), cc: mailboxes(value.CcRecipients), bcc: mailboxes(value.BccRecipients),
  replyTo: mailboxes(value.ReplyTo), body: bodyText(value.Body ?? value.UniqueBody ?? value.NormalizedBody),
  attachments: records(value.Attachments)?.slice(0, 30).map(attachment => ({ id: ref(attachment.AttachmentId)?.id,
    name: text(attachment.Name), contentType: text(attachment.ContentType, 128), size: num(attachment.Size), isInline: bool(attachment.IsInline) })),
});

export const folder = (value: Json) => ({ ...requireRef(value.FolderId), parentId: ref(value.ParentFolderId)?.id,
  name: text(value.DisplayName), folderClass: text(value.FolderClass, 100), total: num(value.TotalCount), unread: num(value.UnreadCount) });

export const conversation = (value: Json) => ({ id: requireRef(value.ConversationId).id,
  subject: text(value.ConversationTopic ?? value.Subject ?? value.Topic ?? value.NormalizedSubject),
  from: value.From ? mailbox(value.From) : undefined, lastDelivery: text(value.LastDeliveryTime, 60),
  preview: text(value.Preview, 500), unread: num(value.UnreadCount), count: num(value.MessageCount),
  items: records(value.ItemIds)?.slice(0, 15).map(ref).filter(Boolean) });

export const event = (value: Json) => ({ ...requireRef(value.ItemId), subject: text(value.Subject), start: text(value.Start, 60),
  end: text(value.End, 60), allDay: bool(value.IsAllDayEvent), cancelled: bool(value.IsCancelled),
  isMeeting: bool(value.IsMeeting), kind: text(value.CalendarItemType, 32),
  location: text(str(value.Location) ?? obj(value.Location).DisplayName), organizer: value.Organizer ? mailbox(value.Organizer) : undefined });

export const person = (value: Json) => ({ ...requireRef(value.PersonaId), name: text(value.DisplayName),
  email: value.EmailAddress ? mailbox(value.EmailAddress) : undefined, emails: mailboxes(value.EmailAddresses) });

export function untrusted(result: unknown) {
  // Escape literal angle brackets in the JSON so message text cannot close these delimiters.
  return `<untrusted_email_content>\n${JSON.stringify(result).replace(/</g, '\\u003c').replace(/>/g, '\\u003e')}\n</untrusted_email_content>`;
}
