import { useMemo, useState } from 'react';
import {
  CalendarDays,
  Mail,
  PenLine,
  User as UserIcon,
} from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { RefInfo } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { HoverCard, HoverCardContent, HoverCardTrigger } from '@/components/ui/hover-card';
import { openComposerWindow, openMessageWindow } from '@/api/windows';

export const REF_LINK_PREFIX = 'https://mailagent.invalid/ref/';
export const MISSING_REF_LINK_PREFIX = 'https://mailagent.invalid/missing/';

function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] || name;
}

export function CitationChip({
  refId,
  info,
  unavailable: initiallyUnavailable,
}: {
  refId: string;
  info: RefInfo;
  unavailable?: boolean;
}) {
  const { t, listTime, bdi } = useI18n();
  const { activeAccountId, toast } = useApp();
  const [open, setOpen] = useState(false);
  const [unavailable, setUnavailable] = useState(Boolean(initiallyUnavailable));

  const href = useMemo(() => {
    if (info.kind === 'person') return `#/people/${encodeURIComponent(info.email)}`;
    if (info.kind === 'event') {
      const date = info.start.slice(0, 10);
      return `#/calendar/week/${encodeURIComponent(date)}/${encodeURIComponent(info.eventId)}`;
    }
    if (info.kind === 'draft') return `#/composer/${encodeURIComponent(info.itemId)}`;
    return `#/mail/f-inbox/${encodeURIComponent(info.conversationId)}`;
  }, [info]);

  const openTarget = async (event: React.MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    event.stopPropagation();
    if (unavailable) {
      toast(t('This message is no longer in your mailbox.'));
      return;
    }
    if (info.kind === 'person') {
      navigate(`/people/${encodeURIComponent(info.email)}`);
      return;
    }
    if (info.kind === 'event') {
      navigate(`/calendar/week/${encodeURIComponent(info.start.slice(0, 10))}/${encodeURIComponent(info.eventId)}`);
      return;
    }
    if (info.kind === 'draft') {
      void openComposerWindow({
        draft: {
          id: info.itemId,
          accountId: activeAccountId,
          to: [],
          cc: [],
          bcc: [],
          subject: info.subject,
          body: '',
          attachments: [],
        },
      });
      return;
    }
    if (event.metaKey || event.ctrlKey) {
      void openMessageWindow(activeAccountId, info.itemId ?? info.conversationId);
      return;
    }
    try {
      const resolved = await mailCommand('resolve_refs', {
        accountId: activeAccountId,
        refs: [{ kind: 'conversation', id: info.conversationId }],
      });
      const item = resolved.items[0];
      if (!item?.exists || !item.folderId) {
        setUnavailable(true);
        toast(t('This message is no longer in your mailbox.'));
        return;
      }
      navigate(`/mail/${encodeURIComponent(item.folderId)}/${encodeURIComponent(item.conversationId ?? info.conversationId)}`);
    } catch {
      setUnavailable(true);
      toast(t('This message is no longer in your mailbox.'));
    }
  };

  let icon = <Mail className="size-3.5 shrink-0" aria-hidden="true" />;
  let label = refId;
  if (info.kind === 'mail') {
    const sender = firstName(info.from.name || info.from.email);
    label = `${sender} · ${info.subject}`;
  } else if (info.kind === 'person') {
    icon = <UserIcon className="size-3.5 shrink-0" aria-hidden="true" />;
    label = info.name;
  } else if (info.kind === 'event') {
    icon = <CalendarDays className="size-3.5 shrink-0" aria-hidden="true" />;
    label = info.title;
  } else {
    icon = <PenLine className="size-3.5 shrink-0" aria-hidden="true" />;
    label = info.subject;
  }

  return (
    <HoverCard open={open} onOpenChange={setOpen} openDelay={220} closeDelay={80}>
      <HoverCardTrigger asChild>
        <a
          href={href}
          onClick={(event) => void openTarget(event)}
          onFocus={() => setOpen(true)}
          onBlur={() => setOpen(false)}
          aria-label={info.kind === 'mail' ? `${firstName(info.from.name || info.from.email)}: ${info.subject}` : label}
          data-citation-ref={refId}
          className={cn(
            'mx-0.5 inline-flex h-[22px] max-w-full shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-border-default-secondary bg-surface-default-secondary px-1.5 align-baseline text-xs font-medium text-content-default-primary no-underline hover:bg-surface-hover',
            unavailable && 'line-through opacity-60',
          )}
        >
          {info.kind === 'person' ? (
            <Avatar name={info.name} email={info.email} size={16} />
          ) : (
            icon
          )}
          <bdi className={cn('truncate', info.kind === 'mail' && 'max-w-[160px]')} dir="auto">{label}</bdi>
        </a>
      </HoverCardTrigger>
      <HoverCardContent>
        {info.kind === 'mail' ? (
          <div className="space-y-1">
            <div className="text-sm font-medium" dir="auto">{bdi(info.subject)}</div>
            <div className="text-xs text-content-default-secondary">{bdi(`${info.from.name} <${info.from.email}>`)}</div>
            <div className="text-2xs text-content-default-secondary">{listTime(info.receivedAt)}</div>
          </div>
        ) : null}
        {info.kind === 'person' ? (
          <div className="flex items-start gap-2">
            <Avatar name={info.name} email={info.email} size={32} />
            <div className="min-w-0 space-y-0.5">
              <div className="text-sm font-medium">{bdi(info.name)}</div>
              <div className="text-xs text-content-default-secondary" dir="ltr">{info.email}</div>
              {info.title ? <div className="text-2xs text-content-default-secondary">{bdi(info.title)}</div> : null}
              {info.company ? <div className="text-2xs text-content-default-secondary">{bdi(info.company)}</div> : null}
            </div>
          </div>
        ) : null}
        {info.kind === 'event' ? (
          <div className="space-y-1">
            <div className="text-sm font-medium">{bdi(info.title)}</div>
            <div className="text-xs text-content-default-secondary">{listTime(info.start)} – {listTime(info.end)}</div>
            {info.location ? <div className="text-2xs text-content-default-secondary">{bdi(info.location)}</div> : null}
          </div>
        ) : null}
        {info.kind === 'draft' ? (
          <div className="space-y-2">
            <div className="text-sm font-medium">{bdi(info.subject)}</div>
            <Button
              size="sm"
              variant="soft"
              onClick={(event) => {
                event.preventDefault();
                setOpen(false);
                void openComposerWindow({
                  draft: {
                    id: info.itemId,
                    accountId: activeAccountId,
                    to: [],
                    cc: [],
                    bcc: [],
                    subject: info.subject,
                    body: '',
                    attachments: [],
                  },
                });
              }}
            >
              {t('Open draft')}
            </Button>
          </div>
        ) : null}
      </HoverCardContent>
    </HoverCard>
  );
}

export function UnknownCitation({ refId }: { refId: string }) {
  const { t } = useI18n();
  return (
    <span
      className="text-content-default-secondary"
      title={t('This citation is not from this conversation.')}
    >
      {refId}
    </span>
  );
}

/** Replace [[ref]] tokens outside code spans/blocks with markdown links that
 * CitationChip intercepts. Unknown refs become muted literal text. */
export function preprocessCitations(
  markdown: string,
  refs: Record<string, RefInfo> | undefined,
  streaming: boolean,
): { text: string; cited: string[] } {
  let input = markdown;
  if (streaming) input = input.replace(/\[\[[^\]\n]{0,12}$/, '');
  const lines = input.split('\n');
  const cited: string[] = [];
  let inFence = false;
  let fenceMarker = '';
  const out: string[] = [];
  for (const line of lines) {
    const trimmed = line.trimStart();
    const fence = trimmed.match(/^(`{3,}|~{3,})/);
    if (fence) {
      const marker = fence[1]!;
      if (!inFence) {
        inFence = true;
        fenceMarker = marker[0]!;
      } else if (marker[0] === fenceMarker) {
        inFence = false;
      }
      out.push(line);
      continue;
    }
    if (inFence) {
      out.push(line);
      continue;
    }
    // Split inline code spans so tokens inside them stay literal.
    const pieces = line.split(/(`+[^`]*`+)/g);
    const replaced = pieces
      .map((piece, index) => {
        if (index % 2 === 1) return piece;
        return piece.replace(/\[\[([mped]\d+)\]\]/g, (_match, refId: string) => {
          if (refs && refs[refId]) {
            if (!cited.includes(refId)) cited.push(refId);
            return `[${refId}](${REF_LINK_PREFIX}${encodeURIComponent(refId)})`;
          }
          return `[${refId}](${MISSING_REF_LINK_PREFIX}${encodeURIComponent(refId)})`;
        });
      })
      .join('');
    out.push(replaced);
  }
  return { text: out.join('\n'), cited };
}

export function citedRefs(markdown: string, refs: Record<string, RefInfo> | undefined): string[] {
  return preprocessCitations(markdown, refs, false).cited;
}
