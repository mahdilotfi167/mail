import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  Archive,
  ArrowLeft,
  ArrowRight,
  ChevronDown,
  ChevronUp,
  Download,
  Flag,
  FolderInput,
  Mail,
  MailOpen,
  MoreHorizontal,
  Paperclip,
  Printer,
  Reply,
  ReplyAll,
  Forward,
  Sparkles,
  Tag,
  Trash2,
  X,
} from 'lucide-react';
import type { MailMessage } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { navigate } from '@/router';
import { useConversation, useMessageActions } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Badge, CategoryChip } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Skeleton } from '@/components/ui/misc';
import { Tooltip } from '@/components/ui/tooltip';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Dialog, DialogContent, DialogHeader } from '@/components/ui/dialog';
import { EmptyState } from '@/components/states/empty-state';
import { AiBlock } from '@/components/ai/ai-block';
import { MailRefChip } from '@/components/ai/mail-ref-chip';
import { PrivacyBadge } from '@/components/ai/privacy-badge';
import { AttachmentTile } from './attachment-tile';
import { MailBodyFrame } from './mail-body-frame';
import { MeetingCard } from './meeting-card';
import { RecipientChip } from './recipient-chip';

const categoryNames: Record<string, string> = { red: 'Finance', blue: 'Project', teal: 'Travel', purple: 'HR', gray: 'Newsletter', green: 'Personal', orange: 'Travel', yellow: 'FYI', pink: 'Family', brown: 'Work' };

export function Reader({ conversationId, folderId }: { conversationId?: string; folderId: string }) {
  const { t, bdi, date, time, number, list, listTime } = useI18n();
  const { settings } = useSettings();
  const {
    activeAccountId,
    accounts,
    folders,
    openComposer,
    setAgentOpen,
    toast,
    selectedIds,
    reviewApproval,
  } = useApp();
  const query = useConversation(activeAccountId, conversationId ?? null);
  const actions = useMessageActions();
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [recipientsOpen, setRecipientsOpen] = useState(false);
  const [summaryOpen, setSummaryOpen] = useState(false);
  const [allowedRemote, setAllowedRemote] = useState<Set<string>>(new Set());
  const [zoom, setZoom] = useState(1);
  const [sourceOpen, setSourceOpen] = useState(false);

  const summary = query.data?.summary;
  const messages = useMemo(
    () => [...(query.data?.messages ?? [])].sort((a, b) => Date.parse(a.receivedAt) - Date.parse(b.receivedAt)),
    [query.data?.messages],
  );
  const latest = messages.at(-1);
  const folder = folders.find((item) => item.id === folderId);

  useEffect(() => {
    setRecipientsOpen(false);
    setSummaryOpen(messages.length > 4);
    setAllowedRemote(new Set());
    setZoom(1);
    setExpanded(new Set());
  }, [conversationId, messages.length]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey)) return;
      if (event.key === '+' || event.key === '=') {
        event.preventDefault();
        setZoom((current) => Math.min(2, current + 0.1));
      } else if (event.key === '-') {
        event.preventDefault();
        setZoom((current) => Math.max(0.5, current - 0.1));
      } else if (event.key === '0') {
        event.preventDefault();
        setZoom(1);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  if (!conversationId) {
    return (
      <div className="flex h-full flex-1 items-center justify-center bg-surface-default-primary">
        <EmptyState icon={<Mail />} title={t('Select a message to read it.')} description={t('Nothing selected')} />
      </div>
    );
  }

  if (query.isLoading) {
    return <ReaderSkeleton />;
  }
  if (query.isError) {
    return (
      <div className="flex h-full flex-1 items-center justify-center">
        <EmptyState icon={<AlertTriangle />} title={query.error instanceof Error ? query.error.message : t('Something went wrong.')} action={{ label: t('Retry'), onClick: () => void query.refetch() }} />
      </div>
    );
  }
  if (!summary || !latest) {
    return (
      <div className="flex h-full flex-1 items-center justify-center">
        <EmptyState icon={<Mail />} title={t('The message is no longer available.')} />
      </div>
    );
  }

  const isExpanded = (message: MailMessage) => message.unread || message.id === latest.id || expanded.has(message.id);
  const toggleMessage = (id: string) => {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };
  const expandAll = () => setExpanded(new Set(messages.map((message) => message.id)));
  const collapseAll = () => setExpanded(new Set());

  const replyDraft = (kind: 'reply' | 'reply-all' | 'forward') => {
    const subject = kind === 'forward' ? `${t('Forward')}: ${latest.subject}` : latest.subject.startsWith('Re:') ? latest.subject : `Re: ${latest.subject}`;
    const recipients = kind === 'forward' ? [] : [latest.from];
    const cc = kind === 'reply-all' ? [...latest.to, ...latest.cc].filter((person) => person.email !== activeAccountId && person.email !== latest.from.email) : [];
    const quote = latest.body.text ?? (latest.body.html ? latest.body.html.replace(/<[^>]+>/g, ' ').slice(0, 4000) : '');
    openComposer({
      inline: true,
      sourceMessageId: latest.id,
      draft: {
        accountId: activeAccountId,
        to: recipients,
        cc,
        bcc: [],
        subject,
        body: kind === 'forward' ? `\n\n---------- Forwarded message ----------\n${quote}` : `\n\n> ${quote.replace(/\n/g, '\n> ')}`,
        attachments: kind === 'forward' ? latest.attachments : [],
        replyTo: latest.id,
        kind,
      },
    });
  };

  const markRead = (read: boolean) => {
    if (!summary) return;
    void actions.markRead.mutateAsync({ accountId: activeAccountId, ids: [summary.id], read });
    toast(read ? t('Mark read') : t('Mark unread'));
    if (!read) navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const archive = () => {
    if (!summary) return;
    void actions.archive.mutateAsync({ accountId: activeAccountId, ids: [summary.id] });
    toast(t('Archived'), { actionLabel: t('Undo') });
    navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const remove = () => {
    if (!summary) return;
    void actions.remove.mutateAsync({ accountId: activeAccountId, ids: [summary.id] });
    toast(t('Deleted'), { actionLabel: t('Undo') });
    navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const flag = () => {
    if (!summary) return;
    void actions.toggleFlag.mutateAsync({ accountId: activeAccountId, ids: [summary.id] });
    toast(t('Flag'));
  };

  const recipients = latest.to;
  const others = recipients.filter((person) => person.email !== (accounts.find((item) => item.id === activeAccountId)?.email ?? ''));
  const recipientsSummary = others.length > 0
    ? t('to me, {names}', { names: others.slice(0, 2).map((person) => person.name).join(', ') })
    : t('to me');

  const displayNameMismatch = (() => {
    const display = latest.from.name;
    const match = display.match(/[^\s<>]+@[^\s<>]+\.[^\s<>]+/);
    return match && match[0].toLowerCase() !== latest.from.email.toLowerCase() ? match[0] : null;
  })();

  return (
    <article aria-label={t('Message')} className="flex h-full min-w-0 flex-1 flex-col bg-surface-default-primary">
      <div className="flex h-[var(--toolbar-h)] shrink-0 items-center gap-0.5 border-b border-border-default-secondary px-2">
        <Tooltip content={t('Reply')}><IconButton label={t('Reply')} onClick={() => replyDraft('reply')}><Reply data-mirror-rtl /></IconButton></Tooltip>
        <Tooltip content={t('Reply all')}><IconButton label={t('Reply all')} onClick={() => replyDraft('reply-all')}><ReplyAll data-mirror-rtl /></IconButton></Tooltip>
        <Tooltip content={t('Forward')}><IconButton label={t('Forward')} onClick={() => replyDraft('forward')}><Forward data-mirror-rtl /></IconButton></Tooltip>
        <span className="mx-1 h-5 w-px bg-border-default-secondary" />
        <Tooltip content={t('Archive')}><IconButton label={t('Archive')} onClick={archive}><Archive /></IconButton></Tooltip>
        <Tooltip content={t('Delete')}><IconButton label={t('Delete')} onClick={remove}><Trash2 /></IconButton></Tooltip>
        <DropdownMenu>
          <DropdownMenuTrigger asChild><IconButton label={t('Move to…')}><FolderInput /></IconButton></DropdownMenuTrigger>
          <DropdownMenuContent><DropdownMenuItem onSelect={() => toast(t('Moved'))}>{t('Archive')}</DropdownMenuItem><DropdownMenuItem onSelect={() => toast(t('Moved'))}>{t('Projects')}</DropdownMenuItem><DropdownMenuItem onSelect={() => toast(t('Moved'))}>{t('Finance')}</DropdownMenuItem></DropdownMenuContent>
        </DropdownMenu>
        <Tooltip content={t('Flag')}><IconButton label={t('Flag')} onClick={flag} tone={latest.flagged ? 'negative' : 'default'}><Flag className={cn(latest.flagged && 'fill-content-negative-primary')} /></IconButton></Tooltip>
        <Tooltip content={t('Categorize')}><IconButton label={t('Categorize')} onClick={() => toast(t('Categorized'))}><Tag /></IconButton></Tooltip>
        <Tooltip content={t('Mark unread')}><IconButton label={t('Mark unread')} onClick={() => markRead(false)}><MailOpen /></IconButton></Tooltip>
        <DropdownMenu>
          <DropdownMenuTrigger asChild><IconButton label={t('More')}><MoreHorizontal /></IconButton></DropdownMenuTrigger>
          <DropdownMenuContent align="start">
            <DropdownMenuLabel>{latest.subject}</DropdownMenuLabel>
            <DropdownMenuItem icon={<Printer />} onSelect={() => window.print()}>{t('Print')}</DropdownMenuItem>
            <DropdownMenuItem icon={<Mail />} onSelect={() => setSourceOpen(true)}>{t('View source')}</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => document.dispatchEvent(new CustomEvent('mailagent:open-window', { detail: latest.id }))}>{t('Open in new window')}</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => toast(t('Report junk'))}>{t('Report junk')}</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => toast(t('Block sender'))}>{t('Block sender')}</DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={expandAll}>{t('Expand all')}</DropdownMenuItem>
            <DropdownMenuItem onSelect={collapseAll}>{t('Collapse all')}</DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => setZoom((current) => Math.min(2, current + 0.1))}>Zoom +</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => setZoom((current) => Math.max(0.5, current - 0.1))}>Zoom −</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => setZoom(1)}>Zoom 100%</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <div className="ms-auto flex items-center gap-1">
          <Button variant="soft" size="sm" onClick={() => { setAgentOpen(true); document.dispatchEvent(new CustomEvent('mailagent:agent-context', { detail: latest.id })); }}>
            <Sparkles className="size-4" /> {t('Ask AI')}
          </Button>
          <IconButton label={t('Previous')} size="sm" onClick={() => document.dispatchEvent(new CustomEvent('mailagent:prev-message'))}><ArrowLeft data-mirror-rtl /></IconButton>
          <IconButton label={t('Next')} size="sm" onClick={() => document.dispatchEvent(new CustomEvent('mailagent:next-message'))}><ArrowRight data-mirror-rtl /></IconButton>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <header className="border-b border-border-default-secondary px-6 pb-4 pt-5">
          <div className="flex flex-wrap items-start gap-2">
            <h1 className="min-w-0 flex-1 text-xl font-medium leading-7" dir={detectDirection(summary.subject)}>{bdi(summary.subject)}</h1>
            <div className="flex shrink-0 items-center gap-1">
              {summary.flagged ? <Flag className="size-4 fill-content-negative-primary text-content-negative-primary" aria-label={t('Flagged')} /> : null}
            </div>
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-1.5">
            {latest.categories.map((color) => <CategoryChip key={color} name={t(categoryNames[color] ?? 'Category')} color={color} />)}
          </div>
          <div className="mt-4 flex items-start gap-3">
            <Avatar name={latest.from.name} email={latest.from.email} size={40} />
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-base font-medium text-content-default-primary" dir={detectDirection(latest.from.name)}>{bdi(latest.from.name)}</span>
                {latest.externalSender ? <Badge tone="warning">{t('External')}</Badge> : null}
                <span className="text-xs text-content-default-secondary" dir="ltr">{bdi(`<${latest.from.email}>`)}</span>
              </div>
              <button type="button" onClick={() => setRecipientsOpen((current) => !current)} className="mt-0.5 text-xs text-content-default-secondary hover:text-content-default-primary">
                {recipientsSummary} <ChevronDown className="inline size-3" />
              </button>
              {recipientsOpen ? (
                <div className="mt-1.5 flex flex-wrap gap-1">
                  {[latest.from, ...latest.to, ...latest.cc].map((contact) => (
                    <RecipientChip key={`${contact.email}-${contact.name}`} contact={contact} external={contact.external} compact />
                  ))}
                </div>
              ) : null}
            </div>
            <div className="shrink-0 text-end text-xs text-content-default-secondary">
              <div>{date(latest.receivedAt, { weekday: 'short', month: 'short', day: 'numeric' })}</div>
              <div>{time(latest.receivedAt)}</div>
            </div>
          </div>

          {displayNameMismatch ? (
            <WarningBanner tone="negative" icon={<AlertTriangle />}>
              {t("The sender's name looks like {name}, but the address is {address}.", { name: displayNameMismatch, address: latest.from.email })}
            </WarningBanner>
          ) : latest.externalSender && settings.warnExternal ? (
            <WarningBanner tone="warning" icon={<AlertTriangle />}>
              {t('This message is from outside your organization.')} <Badge tone="warning">{t('External')}</Badge>
            </WarningBanner>
          ) : null}

          {latest.remoteContent && latest.body.html && !allowedRemote.has(latest.id) ? (
            <WarningBanner tone="warning" icon={<AlertTriangle />} action={
              <span className="flex gap-1">
                <Button variant="ghost" size="sm" className="h-7 text-current" onClick={() => setAllowedRemote((current) => new Set(current).add(latest.id))}>{t('Show pictures')}</Button>
                <Button variant="ghost" size="sm" className="h-7 text-current" onClick={() => { setAllowedRemote((current) => new Set(current).add(latest.id)); toast(t('Always show from {sender}', { sender: latest.from.email })); }}>{t('Always show from {sender}', { sender: latest.from.name })}</Button>
              </span>
            }>
              {t('Pictures in this message are hidden to protect your privacy.')}
            </WarningBanner>
          ) : null}
        </header>

        <div className="mx-auto w-full max-w-[980px] px-6 pb-10 pt-4">
          <div className="mb-3 flex items-center justify-between">
            <Button variant="soft" size="sm" onClick={() => setSummaryOpen((current) => !current)}>
              <Sparkles className="size-4" /> {summaryOpen ? t('Hide details') : t('Summarize this thread')}
            </Button>
            <PrivacyBadge provider={settings.providers.find((provider) => provider.configured)?.name} compact />
          </div>
          {summaryOpen ? (
            <AiBlock label="AI summary" model={settings.defaultModel} className="mb-4" onCopy={() => toast(t('Copied'))} onRegenerate={() => toast(t('Regenerate'))}>
              <ul className="list-disc space-y-1 ps-4">
                <li>{t('Sara asks two questions about the Q4 budget and needs a reply before Thursday.')}</li>
                <li>{t('The travel line already includes the Tehran offsite; the contractor budget can move to Q1.')}</li>
                <li>{t('The Atlas launch review is Thursday at 12:00 and conflicts with the weekly sync.')}</li>
              </ul>
              <div className="mt-2 flex flex-wrap items-center gap-1.5">
                <span className="text-2xs text-content-default-secondary">{t('Sources')}:</span>
                {messages.slice(-3).map((message) => (
                  <MailRefChip key={message.id} mail={{ id: message.id, subject: message.subject, receivedAt: message.receivedAt, participants: [message.from], unreadCount: message.unread ? 1 : 0, folderId }} />
                ))}
              </div>
            </AiBlock>
          ) : null}

          {latest.meeting ? <div className="mb-4"><MeetingCard meeting={latest.meeting} message={latest} onResponded={() => toast(t('Send response now'))} /></div> : null}

          {latest.attachments.length > 0 ? (
            <section className="mb-4" aria-label={t('Attachments')}>
              <div className="mb-1.5 flex items-center gap-2">
                <h2 className="text-sm font-medium">{t('Attachments')} <span className="text-content-default-secondary">({number(latest.attachments.length)})</span></h2>
                <div className="ms-auto flex items-center gap-1">
                  <Button variant="ghost" size="sm" onClick={() => toast(t('Saved'))}><Download className="size-3.5" /> {t('Save all')}</Button>
                  <Button variant="ghost" size="sm" onClick={() => { setAgentOpen(true); document.dispatchEvent(new CustomEvent('mailagent:agent-context', { detail: latest.id })); }}><Sparkles className="size-3.5" /> {t('Ask AI about attachments')}</Button>
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                {latest.attachments.map((attachment) => (
                  <AttachmentTile key={attachment.id} attachment={attachment} onOpen={() => toast(attachment.name)} onSave={() => toast(t('Saved'))} onAskAi={() => setAgentOpen(true)} />
                ))}
              </div>
            </section>
          ) : null}

          {messages.slice(0, -1).map((message) => {
            const open = isExpanded(message);
            return (
              <section key={message.id} className="mb-2 overflow-hidden rounded-xl border border-border-default-secondary">
                <button type="button" onClick={() => toggleMessage(message.id)} className="flex min-h-12 w-full items-center gap-2 bg-surface-default-primary px-3 text-start hover:bg-surface-hover">
                  <Avatar name={message.from.name} email={message.from.email} size={24} />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-baseline gap-1.5">
                      <span className={cn('truncate text-sm', message.unread ? 'font-bold' : 'font-medium')} dir={detectDirection(message.from.name)}>{bdi(message.from.name)}</span>
                      <span className="shrink-0 text-2xs text-content-default-secondary">{listTime(message.receivedAt)}</span>
                    </span>
                    <span className="block truncate text-xs text-content-default-secondary" dir={detectDirection(message.preview)}>{bdi(message.preview)}</span>
                  </span>
                  {message.unread ? <span className="size-2 rounded-full bg-surface-brand-primary" /> : null}
                  {open ? <ChevronUp className="size-4 text-content-default-secondary" /> : <ChevronDown className="size-4 text-content-default-secondary" />}
                </button>
                {open ? (
                  <div className="border-t border-border-default-secondary px-4 py-3">
                    <div className="mb-2 flex items-center gap-1.5 text-2xs text-content-default-secondary">
                      <span>{t('To')}: {message.to.map((person) => person.name).join(', ')}</span>
                      <span className="ms-auto">{date(message.receivedAt, { month: 'short', day: 'numeric' })} · {time(message.receivedAt)}</span>
                    </div>
                    <MailBodyFrame body={message.body} allowRemoteImages={allowedRemote.has(message.id)} zoom={zoom} />
                  </div>
                ) : null}
              </section>
            );
          })}

          <div className="mt-2">
            <MailBodyFrame body={latest.body} allowRemoteImages={allowedRemote.has(latest.id)} zoom={zoom} />
          </div>

          {latest.body.html && latest.body.mode === 'paper' ? <div className="mt-1 text-2xs text-content-default-secondary">{t('Show rich mail in dark mode')}: {settings.richMailInDark ? t('On') : t('Off')}</div> : null}
        </div>
      </div>

      <Dialog open={sourceOpen} onOpenChange={setSourceOpen}>
        <DialogContent width={640}>
          <DialogHeader title={t('View source')} description={`${latest.from.name} <${latest.from.email}>`} onClose={() => setSourceOpen(false)} closeLabel={t('Close')} />
          <pre className="max-h-[420px] overflow-auto bg-surface-default-secondary p-4 font-mono text-xs leading-relaxed" dir="ltr">
{`Message-ID: <${latest.id}@bluteam.ir>
From: ${latest.from.name} <${latest.from.email}>
To: ${latest.to.map((person) => person.email).join(', ')}
Subject: ${latest.subject}
Date: ${latest.receivedAt}
X-Change-Key: ck-${latest.id}
Content-Type: text/${latest.body.mode === 'text' ? 'plain' : 'html'}; charset=utf-8`}
          </pre>
        </DialogContent>
      </Dialog>
    </article>
  );
}

function WarningBanner({ tone, icon, action, children }: { tone: 'warning' | 'negative'; icon: React.ReactNode; action?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className={cn('mt-3 flex min-h-10 flex-wrap items-center gap-2 rounded-lg px-3 py-1.5 text-sm', tone === 'warning' ? 'bg-surface-warning-secondary text-content-warning-on-secondary' : 'bg-surface-negative-secondary text-content-negative-on-secondary')}>
      <span className="flex size-4 items-center justify-center [&_svg]:size-4">{icon}</span>
      <span className="min-w-0 flex-1">{children}</span>
      {action}
    </div>
  );
}

function ReaderSkeleton() {
  return (
    <div className="flex h-full flex-1 flex-col bg-surface-default-primary">
      <div className="flex h-[var(--toolbar-h)] items-center gap-2 border-b border-border-default-secondary px-3">
        {Array.from({ length: 9 }).map((_, index) => <Skeleton key={index} className="size-8 rounded-lg" />)}
      </div>
      <div className="space-y-4 px-6 py-5">
        <Skeleton className="h-6 w-2/3" />
        <Skeleton className="h-4 w-1/3" />
        <div className="flex gap-3"><Skeleton className="size-10 rounded-full" /><div className="flex-1 space-y-2"><Skeleton className="h-4 w-1/4" /><Skeleton className="h-3 w-1/3" /></div></div>
        <Skeleton className="h-40 w-full rounded-xl" />
        <Skeleton className="h-64 w-full rounded-xl" />
      </div>
    </div>
  );
}
