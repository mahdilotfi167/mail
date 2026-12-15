import { useMemo, useState } from 'react';
import { Ban, CalendarDays, Check, CircleHelp, Clock, MapPin, Repeat, Users, Video, X } from 'lucide-react';
import type { Contact, MailMessage, Meeting } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { openExternalUrl } from '@/api/attachments';
import { useCalendarActions } from '@/data/hooks';
import { useApp } from '@/app/app-context';

type Answer = Meeting['myResponse'];
type Choice = Exclude<Answer, 'needs-action'>;

const CHOICES: { value: Choice; label: string }[] = [
  { value: 'accepted', label: 'Accept' },
  { value: 'tentative', label: 'Tentative' },
  { value: 'declined', label: 'Decline' },
];

const ANSWER_LABEL: Record<Choice, string> = {
  accepted: 'Accept',
  tentative: 'Tentative',
  declined: 'Decline',
};

/** Whether the start and end fall on one calendar day in the reader's zone. */
function sameDay(a: Date, b: Date) {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

export function MeetingCard({
  meeting,
  message,
  onResponded,
}: {
  meeting: Meeting;
  message: MailMessage;
  onResponded?: (response: Answer) => void;
}) {
  const { t, date, time, bdi, number } = useI18n();
  const { toast, activeAccountId } = useApp();
  const actions = useCalendarActions();
  const [response, setResponse] = useState<Answer>(meeting.myResponse);
  const [error, setError] = useState<string | null>(null);

  const kind = meeting.kind ?? 'request';
  const cancelled = kind === 'cancellation';
  const answerable = kind === 'request' && !meeting.outOfDate;

  const when = useMemo(() => {
    const start = new Date(meeting.start);
    const end = new Date(meeting.end);
    if (Number.isNaN(start.getTime())) return '';
    const day = (value: Date) => date(value, { weekday: 'short', month: 'short', day: 'numeric' });
    if (meeting.allDay) {
      return Number.isNaN(end.getTime()) || sameDay(start, end) ? day(start) : `${day(start)} – ${day(end)}`;
    }
    if (Number.isNaN(end.getTime())) return `${day(start)} · ${time(start)}`;
    return sameDay(start, end)
      ? `${day(start)} · ${time(start)}–${time(end)}`
      : `${day(start)} ${time(start)} – ${day(end)} ${time(end)}`;
  }, [meeting.start, meeting.end, meeting.allDay, date, time]);

  const respond = async (next: Choice) => {
    setError(null);
    try {
      const result = await actions.respond.mutateAsync({ accountId: activeAccountId, messageId: message.id, response: next });
      setResponse(result.message.meeting?.myResponse ?? next);
      onResponded?.(next);
      toast(t(ANSWER_LABEL[next]));
    } catch (failure) {
      // The answer may or may not have reached the organizer, so the buttons
      // stay as they were and the reason is shown, never swallowed.
      setError(failure instanceof Error && failure.message ? failure.message : t('Something went wrong.'));
    }
  };

  const status = (() => {
    if (cancelled) return { tone: 'negative' as const, label: t('Canceled'), icon: <Ban className="size-3.5" aria-hidden="true" /> };
    if (kind === 'request' && meeting.outOfDate) return { tone: 'warning' as const, label: t('Updated invitation exists'), icon: <Clock className="size-3.5" aria-hidden="true" /> };
    if (kind === 'request' && response !== 'needs-action') {
      return {
        tone: response === 'accepted' ? ('positive' as const) : response === 'declined' ? ('negative' as const) : ('warning' as const),
        label: t(ANSWER_LABEL[response]),
        icon: null,
      };
    }
    return null;
  })();

  const title = bdi(meeting.title);
  const hasInvitees = (meeting.invitees?.length ?? 0) > 0;

  return (
    <section aria-label={t(cancelled ? 'Meeting canceled' : kind === 'response' ? 'Meeting response' : 'Meeting invitation')} className="overflow-hidden rounded-xl border border-border-default-secondary bg-surface-default-primary">
      <div className="flex items-start gap-3 p-4">
        <span className={cancelled ? 'flex size-10 shrink-0 items-center justify-center rounded-full bg-surface-negative-secondary text-content-negative-on-secondary' : 'flex size-10 shrink-0 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary'}>
          {cancelled ? <Ban className="size-5" aria-hidden="true" /> : <CalendarDays className="size-5" aria-hidden="true" />}
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className={cancelled ? 'text-lg font-medium line-through decoration-1' : 'text-lg font-medium'} dir={detectDirection(meeting.title)}>{title}</h3>
            {status ? <Badge tone={status.tone}>{status.icon}{status.label}</Badge> : null}
          </div>

          {kind === 'response' && meeting.replier ? (
            <p className="mt-1 flex items-center gap-1.5 text-sm">
              {meeting.replier.response === 'accepted' ? <Check className="size-4 text-content-positive-on-secondary" aria-hidden="true" /> : meeting.replier.response === 'declined' ? <X className="size-4 text-content-negative-on-secondary" aria-hidden="true" /> : <CircleHelp className="size-4 text-content-warning-on-secondary" aria-hidden="true" />}
              <span>
                {t('{name} responded: {answer}', {
                  name: meeting.replier.contact.name,
                  answer: meeting.replier.response === 'needs-action' ? t('No response') : t(ANSWER_LABEL[meeting.replier.response]),
                })}
              </span>
            </p>
          ) : null}

          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-content-default-secondary">
            {when ? <span className={cancelled ? 'inline-flex items-center gap-1.5 line-through decoration-1' : 'inline-flex items-center gap-1.5'}><Clock className="size-4" aria-hidden="true" />{when}</span> : null}
            {meeting.timeZone ? <span className="text-2xs" dir="auto">{meeting.timeZone}</span> : null}
            {meeting.recurring ? <span className="inline-flex items-center gap-1 text-xs"><Repeat className="size-3.5" aria-hidden="true" />{t('Recurring')}</span> : null}
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-content-default-secondary">
            <span className="inline-flex items-center gap-1.5"><MapPin className="size-4" aria-hidden="true" />{meeting.location ? <bdi>{meeting.location}</bdi> : t('No location')}</span>
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-content-default-secondary">
            {meeting.organizer ? <span className="inline-flex items-center gap-1.5"><Users className="size-3.5" aria-hidden="true" />{t('Organizer')}: {bdi(meeting.organizer.name)}</span> : null}
            {meeting.attendees.length > 0 ? <span>{t('attendees', { count: number(meeting.attendees.length) })}</span> : null}
            {meeting.onlineUrl && !cancelled ? (
              <button type="button" onClick={() => void openExternalUrl(meeting.onlineUrl!)} className="inline-flex items-center gap-1 text-content-brand-primary hover:underline">
                <Video className="size-3.5" aria-hidden="true" />{t('Join')}
              </button>
            ) : null}
          </div>

          {hasInvitees ? <Invitees invitees={meeting.invitees!} /> : null}

          {answerable && meeting.conflictCount ? (
            <div className="mt-2 inline-flex items-center gap-1.5 rounded-md bg-surface-warning-secondary px-2 py-1 text-xs text-content-warning-on-secondary">
              <Clock className="size-3.5" aria-hidden="true" />
              {t('{count} conflicting meetings', { count: number(meeting.conflictCount) })}
            </div>
          ) : null}
        </div>
      </div>

      {answerable ? (
        <div className="flex flex-wrap items-center gap-1.5 border-t border-border-default-secondary px-4 py-2.5">
          {CHOICES.map((choice) => (
            <Button
              key={choice.value}
              size="sm"
              variant={response === choice.value ? (choice.value === 'declined' ? 'destructive' : 'primary') : 'secondary'}
              loading={actions.respond.isPending && actions.respond.variables?.response === choice.value}
              disabled={actions.respond.isPending}
              aria-pressed={response === choice.value}
              onClick={() => void respond(choice.value)}
            >
              {t(choice.label)}
            </Button>
          ))}
          <span className="ms-auto text-xs text-content-default-secondary">
            {response === 'needs-action' ? t('Waiting for your response') : t('Your response was sent to the organizer')}
          </span>
        </div>
      ) : null}
      {error ? <div role="alert" className="border-t border-border-default-secondary bg-surface-negative-secondary px-4 py-2 text-sm text-content-negative-on-secondary">{error}</div> : null}
    </section>
  );
}

function Invitees({ invitees }: { invitees: NonNullable<Meeting['invitees']> }) {
  const { t, bdi } = useI18n();
  const [open, setOpen] = useState(false);
  const shown = open ? invitees : invitees.slice(0, 4);
  const mark = (answer: Answer) =>
    answer === 'accepted' ? t('Accept') : answer === 'declined' ? t('Decline') : answer === 'tentative' ? t('Tentative') : '';
  return (
    <div className="mt-2 text-xs text-content-default-secondary">
      <ul className="flex flex-wrap gap-x-3 gap-y-0.5" aria-label={t('Invitees')}>
        {shown.map((invitee: { contact: Contact; optional: boolean; response: Answer }, index) => (
          <li key={`${invitee.contact.email}-${index}`} className="inline-flex items-center gap-1">
            <span>{bdi(invitee.contact.name)}</span>
            {invitee.optional ? <span className="text-2xs">({t('optional')})</span> : null}
            {mark(invitee.response) ? <span className="text-2xs">· {mark(invitee.response)}</span> : null}
          </li>
        ))}
      </ul>
      {invitees.length > 4 ? (
        <button type="button" onClick={() => setOpen((value) => !value)} className="mt-0.5 text-content-brand-primary hover:underline">
          {open ? t('Show fewer') : t('Show all')}
        </button>
      ) : null}
    </div>
  );
}
