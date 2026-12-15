import { describe, expect, it } from 'vitest';
import type { MailMessage } from '@/api/types';
import { responseDraft, responseSource } from '@/lib/response-draft';

const person = (email: string) => ({ name: email, email });
const original: MailMessage = {
  id: 'exact-original', conversationId: 'conversation', accountId: 'a', folderId: 'inbox',
  from: person('author@example.test'), to: [person('MYSELF@example.test'), person('to@example.test')],
  cc: [person(' cc@example.test '), person('TO@example.test'), person('myself@example.test')],
  replyTo: [person('reply-to@example.test')], bcc: [],
  subject: 'thread', preview: '', unread: false, flagged: false, receivedAt: '2026-01-02T00:00:00Z',
  categories: [], importance: 'normal', body: { mode: 'text', text: 'Original body' },
  content: { text: 'Original body', split: 'none', quoted: [] }, isMe: false, attachments: [],
  externalSender: false, remoteContent: false,
};
const me = 'myself@example.test';

describe('native message response defaults', () => {
  it('uses Reply-To, preserves To/Cc roles, deduplicates and excludes the active account', () => {
    const reply = responseDraft(original, 'reply', me)!;
    expect(reply.to.map((item) => item.email)).toEqual(['reply-to@example.test']);
    expect(reply.cc).toEqual([]);
    const all = responseDraft(original, 'reply-all', me)!;
    expect(all.to.map((item) => item.email)).toEqual(['reply-to@example.test', 'to@example.test']);
    expect(all.cc.map((item) => item.email)).toEqual(['cc@example.test']);
    expect(all.bcc).toEqual([]);
    expect(all).toMatchObject({ replyTo: original.id, subject: 'RE: thread', body: '', attachments: [] });
  });

  it('does not reply to oneself on a Sent copy or prefill forward recipients', () => {
    const sent = { ...original, from: person(me), replyTo: [], isMe: true };
    expect(responseDraft(sent, 'reply-all', me)?.to).toEqual([person('to@example.test')]);
    expect(responseDraft({ ...sent, subject: 'rE: thread' }, 'reply', me)?.subject).toBe('rE: thread');
    expect(responseDraft(original, 'forward', me)).toMatchObject({ to: [], cc: [], bcc: [], subject: 'FW: thread', replyTo: original.id });
  });

  it('rejects invalid or unsupported source copies without exposing Bcc', () => {
    expect(responseDraft({ ...original, id: '' }, 'reply', me)).toBeNull();
    expect(responseDraft(original, 'reply', '')).toBeNull();
    expect(responseDraft({ ...original, draft: true }, 'reply-all', me)).toBeNull();
    expect(responseDraft({ ...original, bcc: [person('hidden@example.test')] }, 'reply-all', me)).toBeNull();
    expect(responseDraft({ ...original, attachments: [{ id: 'inline', name: 'photo', mime: 'image/png', kind: 'image', size: 2, inline: true }] }, 'forward', me)).toBeNull();
  });

  it('does not take a newer message in another folder or account as the original', () => {
    const wrongFolder = { ...original, id: 'wrong-folder', folderId: 'drafts', receivedAt: '2026-01-04T00:00:00Z' };
    const wrongAccount = { ...original, id: 'wrong-account', accountId: 'other', receivedAt: '2026-01-05T00:00:00Z' };
    expect(responseSource([wrongFolder, original, wrongAccount], 'a', 'inbox')?.id).toBe('exact-original');
    expect(responseSource([wrongFolder, wrongAccount], 'a', 'inbox')).toBeUndefined();
  });
});
