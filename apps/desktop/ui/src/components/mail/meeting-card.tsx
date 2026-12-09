import { useMemo, useState } from 'react';
import { CalendarDays, ChevronDown, Clock, MapPin, Users, Video } from 'lucide-react';
import type { MailMessage, Meeting } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { useCalendarActions } from '@/data/hooks';
import { useApp } from '@/app/app-context';
import { cn } from '@/lib/utils';

export function MeetingCard({
  meeting,
  message,
  onResponded,
}: {
  meeting: Meeting;
  message: MailMessage;
  onResponded?: (response: Meeting['myResponse']) => void;
}) {
  const { t, date, time, bdi, number } = useI18n();
  const { toast, activeAccountId } = useApp();
  const actions = useCalendarActions();
  const [response, setResponse] = useState<Meeting['myResponse']>(meeting.myResponse);

  const when = useMemo(() => {
    const start = new Date(meeting.start);
    const end = new Date(meeting.end);
    return `${date(start, { weekday: 'short', month: 'short', day: 'numeric' })} · ${time(start)}–${time(end)}`;
  }, [meeting.start, meeting.end, date, time]);

  const respond = async (next: 'accepted' | 'tentative' | 'declined', send: boolean) => {
    if (send) {
      try {
        await actions.respond.mutateAsync({ accountId: activeAccountId, messageId: message.id, response: next });
      } catch {
        /* the mock still reflects the local change */
      }
    }
    setResponse(next);
    onResponded?.(next);
    toast(next === 'accepted' ? t('Accept') : next === 'declined' ? t('Decline') : t('Tentative'));
  };

  const options: { value: 'accepted' | 'tentative' | 'declined'; label: string }[] = [
    { value: 'accepted', label: t('Accept') },
    { value: 'tentative', label: t('Tentative') },
    { value: 'declined', label: t('Decline') },
  ];

  return (
    <section aria-label={t('Meeting invitation')} className="overflow-hidden rounded-xl border border-border-default-secondary bg-surface-default-primary">
      <div className="flex items-start gap-3 p-4">
        <span className="flex size-10 shrink-0 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
          <CalendarDays className="size-5" aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-lg font-medium" dir={detectDirection(meeting.title)}>{bdi(meeting.title)}</h3>
            {meeting.myResponse !== 'needs-action' ? (
              <Badge tone={meeting.myResponse === 'accepted' ? 'positive' : meeting.myResponse === 'declined' ? 'negative' : 'warning'}>
                {t(meeting.myResponse === 'accepted' ? 'Accept' : meeting.myResponse === 'declined' ? 'Decline' : 'Tentative')}
              </Badge>
            ) : null}
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-content-default-secondary">
            <span className="inline-flex items-center gap-1.5"><Clock className="size-4" />{when}</span>
            <span className="text-2xs">{meeting.timeZone}</span>
            {meeting.location ? <span className="inline-flex items-center gap-1.5"><MapPin className="size-4" />{meeting.location}</span> : null}
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-content-default-secondary">
            <span className="inline-flex items-center gap-1.5"><Users className="size-3.5" />{t('Organizer')}: {bdi(meeting.organizer.name)}</span>
            <span>{t('attendees', { count: number(meeting.attendees.length + 1) })}</span>
            {meeting.onlineUrl ? <a href={meeting.onlineUrl} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-content-brand-primary"><Video className="size-3.5" />{t('Join')}</a> : null}
          </div>
          {meeting.conflicts?.length ? (
            <div className="mt-2 inline-flex items-center gap-1.5 rounded-md bg-surface-warning-secondary px-2 py-1 text-xs text-content-warning-on-secondary">
              <Clock className="size-3.5" />
              {t('Conflicts with: {items}', { items: meeting.conflicts.join(', ') })}
            </div>
          ) : null}
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-1.5 border-t border-border-default-secondary px-4 py-2.5">
        {options.map((option) => (
          <div key={option.value} className="inline-flex">
            <Button
              size="sm"
              variant={response === option.value ? (option.value === 'declined' ? 'destructive' : 'primary') : 'secondary'}
              className="rounded-e-none"
              onClick={() => void respond(option.value as 'accepted' | 'tentative' | 'declined', true)}
            >
              {option.label}
            </Button>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button size="sm" variant={response === option.value ? 'primary' : 'secondary'} className="rounded-s-none border-s border-black/10 px-1">
                  <ChevronDown className="size-3.5" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onSelect={() => void respond(option.value as 'accepted' | 'tentative' | 'declined', true)}>{t('Send response now')}</DropdownMenuItem>
                <DropdownMenuItem onSelect={() => void respond(option.value as 'accepted' | 'tentative' | 'declined', false)}>{t('Edit response before sending')}</DropdownMenuItem>
                <DropdownMenuItem onSelect={() => void respond(option.value as 'accepted' | 'tentative' | 'declined', false)}>{t("Don't send a response")}</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        ))}
        <div className={cn('ms-auto hidden text-xs text-content-default-secondary sm:block')}>
          {meeting.myResponse === 'needs-action' ? t('Waiting for your approval') : null}
        </div>
      </div>
    </section>
  );
}
