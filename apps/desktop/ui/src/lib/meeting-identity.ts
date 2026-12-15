import type { MailMessage } from '@/api/types';

/**
 * Whether `candidate` is a later version of the same meeting occurrence than
 * `target`. Messages are only compared when the server named the meeting
 * (`identityKey` is the UID plus occurrence); a subject is never used. The
 * organizer's own counters decide first, and arrival order only breaks a tie.
 */
function isLater(candidate: MailMessage, target: MailMessage): boolean {
  const a = candidate.meeting;
  const b = target.meeting;
  if (!a || !b || !a.identityKey || a.identityKey !== b.identityKey) return false;
  if (a.sequence != null && b.sequence != null && a.sequence !== b.sequence) return a.sequence > b.sequence;
  if (a.stamp != null && b.stamp != null && a.stamp !== b.stamp) return a.stamp > b.stamp;
  const left = Date.parse(candidate.receivedAt);
  const right = Date.parse(target.receivedAt);
  return Number.isFinite(left) && Number.isFinite(right) && left > right;
}

/**
 * Ids of invitations that a later request or cancellation of the same meeting
 * occurrence replaces, so they must not offer Accept, Tentative or Decline even
 * when the server did not mark them out of date.
 */
export function supersededInvitationIds(messages: MailMessage[]): Set<string> {
  const ids = new Set<string>();
  for (const message of messages) {
    if (message.meeting?.kind !== 'request' || message.meeting.outOfDate) continue;
    const replaced = messages.some(
      (other) => other.id !== message.id && (other.meeting?.kind === 'request' || other.meeting?.kind === 'cancellation') && isLater(other, message),
    );
    if (replaced) ids.add(message.id);
  }
  return ids;
}

/** The same messages with every replaced invitation marked out of date. */
export function markSupersededInvitations(messages: MailMessage[]): MailMessage[] {
  const replaced = supersededInvitationIds(messages);
  if (replaced.size === 0) return messages;
  return messages.map((message) => (replaced.has(message.id) && message.meeting ? { ...message, meeting: { ...message.meeting, outOfDate: true } } : message));
}
