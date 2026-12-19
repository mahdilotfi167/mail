import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Archive,
  ArrowLeft,
  ArrowRight,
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
} from 'lucide-react';
import type { Contact, MailMessage } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useAction, useRunAction } from '@/app/actions';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { navigate } from '@/router';
import { useConversation, useMessageActions } from '@/data/hooks';
import { mailCommand } from '@/api/client';
import { isTrustedImageSender, setTrustedImageSender } from '@/api/attachments';
import { selectionTextInside } from '@/lib/keymap';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { CategoryChip } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Skeleton } from '@/components/ui/misc';
import { Tooltip } from '@/components/ui/tooltip';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Dialog, DialogContent, DialogHeader } from '@/components/ui/dialog';
import { TriageCard } from '@/components/ai/triage-card';
import { CategoryPicker } from './category-picker';
import { EmptyState } from '@/components/states/empty-state';
import { MailBodyFrame } from './mail-body-frame';
import { MessageCard } from './message-card';
import { markSupersededInvitations } from '@/lib/meeting-identity';
import { responseDraft, responseSource, type ResponseKind } from '@/lib/response-draft';

const categoryNames: Record<string, string> = { red: 'Finance', blue: 'Project', teal: 'Travel', purple: 'HR', gray: 'Newsletter', green: 'Personal', orange: 'Travel', yellow: 'FYI', pink: 'Family', brown: 'Work' };

function originalColorsKey(email: string): string {
  return `mailagent:original-colors:${email.toLowerCase()}`;
}

export function Reader({ conversationId, folderId }: { conversationId?: string; folderId: string }) {
  const { t, bdi, number } = useI18n();
  const { settings, dark } = useSettings();
  const {
    activeAccountId,
    accounts,
    folders,
    openComposer,
    composer,
    setAgentOpen,
    toast,
  } = useApp();
  const query = useConversation(activeAccountId, conversationId ?? null);
  const actions = useMessageActions();
  const runAction = useRunAction();
  const [moveOpen, setMoveOpen] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [allowedRemote, setAllowedRemote] = useState<Set<string>>(new Set());
  const [originalColors, setOriginalColors] = useState<Set<string>>(new Set());
  const [zoom, setZoom] = useState(1);
  const [categorizeOpen, setCategorizeOpen] = useState(false);
  const [sourceOpen, setSourceOpen] = useState(false);
  const [originalMessage, setOriginalMessage] = useState<MailMessage | null>(null);
  const [scrolled, setScrolled] = useState(false);
  const [focusIndex, setFocusIndex] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const flagPending = useRef(false);

  const summary = query.data?.summary;
  const messages = useMemo(
    () => markSupersededInvitations([...(query.data?.messages ?? [])].sort((a, b) => Date.parse(a.receivedAt) - Date.parse(b.receivedAt))),
    [query.data?.messages],
  );
  const latest = messages.at(-1);
  const responseMessage = responseSource(messages, activeAccountId, folderId) ?? latest;
  const folder = folders.find((item) => item.id === folderId);
  const accountEmail = accounts.find((account) => account.id === activeAccountId)?.email ?? '';
  const theme = dark ? 'dark' : 'light';

  useEffect(() => {
    const initial = new Set<string>();
    const trusted = new Set<string>();
    const original = new Set<string>();
    for (const message of messages) {
      if (message.unread || message.id === messages.at(-1)?.id) initial.add(message.id);
      if (isTrustedImageSender(message.from.email)) trusted.add(message.id);
      try {
        const stored = localStorage.getItem(originalColorsKey(message.from.email));
        if (stored === '1' || (stored === null && settings.richMailInDark)) original.add(message.id);
      } catch {
        /* ignore */
      }
    }
    setExpanded(initial);
    setAllowedRemote(trusted);
    setOriginalColors(original);
    setZoom(1);
    setFocusIndex(0);
    setScrolled(false);
  }, [conversationId, messages, settings.richMailInDark]);

  const participants = useMemo(() => {
    const seen = new Map<string, Contact>();
    for (const message of messages) {
      for (const person of [message.from, ...message.to, ...message.cc]) {
        if (person.email.toLowerCase() === accountEmail.toLowerCase()) continue;
        const key = person.email.toLowerCase();
        if (!seen.has(key)) seen.set(key, person);
      }
    }
    return [...seen.values()];
  }, [messages, accountEmail]);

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

  const toggleMessage = (id: string) => {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };
  const moveFocus = (delta: number) => {
    setFocusIndex((current) => {
      const next = Math.max(0, Math.min(messages.length - 1, current + delta));
      const card = scrollRef.current?.querySelector(`[data-message-id="${CSS.escape(messages[next]!.id)}"]`);
      card?.scrollIntoView({ block: 'nearest', behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
      return next;
    });
  };
  const zoomBy = (delta: number) => setZoom((current) => Math.max(0.5, Math.min(2, Number((current + delta).toFixed(1)))));
  const zoomReset = () => setZoom(1);
  const expandAll = () => setExpanded(new Set(messages.map((message) => message.id)));
  const collapseAll = () => setExpanded(new Set());

  const replyDraft = (kind: ResponseKind, message: MailMessage) => {
    if (composer) {
      toast(t('Close the current composer first.'), { tone: 'negative' });
      return;
    }
    const draft = responseDraft(message, kind, accountEmail);
    if (!draft) {
      const reason = kind === 'forward' && message.attachments.length > 0
        ? "Forwarding messages with attachments isn't supported yet." : 'This message cannot be replied to or forwarded.';
      toast(t(reason), { tone: 'negative' });
      return;
    }
    openComposer({ inline: true, sourceMessageId: message.id, draft, originalText: message.body.text ?? message.content.text });
  };

  const editDraft = (message: MailMessage) => {
    if (composer) {
      toast(t('Close the current composer first.'), { tone: 'negative' });
      return;
    }
    openComposer({
      inline: true,
      draft: {
        id: message.id,
        accountId: activeAccountId,
        to: message.to,
        cc: message.cc,
        bcc: message.bcc,
        subject: message.subject,
        body: message.body.text ?? message.content.text ?? '',
        attachments: [],
        kind: 'new',
      },
    });
  };

  const openMailto = (href: string) => {
    try {
      const url = new URL(href);
      const addresses = decodeURIComponent(url.pathname)
        .split(',')
        .map((address) => address.trim())
        .filter(Boolean);
      const to: Contact[] = addresses.map((email) => ({ name: email, email }));
      openComposer({
        inline: true,
        draft: {
          accountId: activeAccountId,
          to,
          cc: [],
          bcc: [],
          subject: url.searchParams.get('subject') ?? '',
          body: url.searchParams.get('body') ?? '',
          attachments: [],
          kind: 'new',
        },
      });
    } catch {
      toast(t('Something went wrong.'));
    }
  };

  const markRead = (read: boolean) => {
    void actions.markRead.mutateAsync({ accountId: activeAccountId, ids: [summary.id], read });
    toast(read ? t('Mark read') : t('Mark unread'));
    if (!read) navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const archive = () => {
    runAction('list-advance', 'list');
    void actions.archive.mutateAsync({ accountId: activeAccountId, ids: [summary.id] });
    toast(t('Archived'), { actionLabel: t('Undo') });
    navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const remove = () => {
    runAction('list-advance', 'list');
    void actions.remove.mutateAsync({ accountId: activeAccountId, ids: [summary.id] });
    toast(t('Deleted'), { actionLabel: t('Undo') });
    navigate(`/mail/${encodeURIComponent(folderId)}`);
  };

  const flag = async (message = latest) => {
    if (flagPending.current) return;
    flagPending.current = true;
    try {
      const result = await actions.toggleFlag.mutateAsync({ accountId: activeAccountId, ids: [message.id], value: !message.flagged });
      if (result.needsReconcile) toast(t('Sync to refresh the message flag.'));
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    } finally {
      flagPending.current = false;
    }
  };
  const flagLabel = messages.length > 1
    ? t(latest.flagged ? 'Clear latest message flag' : 'Flag latest message')
    : t(latest.flagged ? 'Clear flag' : 'Flag');

  const moveTo = (target: string) => {
    void actions.move.mutateAsync({ accountId: activeAccountId, ids: [summary.id], folderId: target });
    toast(t('Moved'));
  };

  const attachmentCount = messages.reduce((count, message) => count + message.attachments.filter((attachment) => !attachment.inline).length, 0);

  const allowRemote = (message: MailMessage) => {
    setAllowedRemote((current) => new Set(current).add(message.id));
  };
  const trustSender = (message: MailMessage) => {
    allowRemote(message);
    void setTrustedImageSender(message.from.email, true);
    toast(t('Always show from {sender}', { sender: message.from.name }));
  };
  const toggleOriginal = (message: MailMessage) => {
    setOriginalColors((current) => {
      const next = new Set(current);
      const enabled = !next.has(message.id);
      // The choice is remembered per sender, so apply it to that sender's
      // messages in this thread immediately.
      for (const item of messages) {
        if (item.from.email.toLowerCase() !== message.from.email.toLowerCase()) continue;
        if (enabled) next.add(item.id);
        else next.delete(item.id);
      }
      try {
        localStorage.setItem(originalColorsKey(message.from.email), enabled ? '1' : '0');
      } catch {
        /* ignore */
      }
      return next;
    });
  };

  const openAgent = (message?: MailMessage) => {
    setAgentOpen(true);
    document.dispatchEvent(new CustomEvent('mailagent:agent-context', { detail: message?.id ?? latest.id }));
  };

  const askAi = () => {
    const selected = selectionTextInside('[data-mail-reader]');
    if (selected) {
      setAgentOpen(true);
      document.dispatchEvent(new CustomEvent('mailagent:ask-selection', { detail: selected }));
      return true;
    }
    openAgent(latest);
    return true;
  };

  return (
    <article aria-label={t('Message')} data-mail-reader className="flex h-full min-w-0 flex-1 flex-col bg-surface-default-primary" dir="auto">
      <div className="flex min-h-[var(--toolbar-h)] shrink-0 flex-wrap content-center items-center gap-x-0.5 gap-y-1 border-b border-border-default-secondary px-2 py-1">
        <Tooltip content={t('Reply')}><IconButton label={t('Reply')} onClick={() => void runAction('reply', 'reader')}><Reply data-mirror-rtl /></IconButton></Tooltip>
        <Tooltip content={t('Reply all')}><IconButton label={t('Reply all')} onClick={() => void runAction('reply-all', 'reader')}><ReplyAll data-mirror-rtl /></IconButton></Tooltip>
        <Tooltip content={t('Forward')}><IconButton label={t('Forward')} onClick={() => void runAction('forward', 'reader')}><Forward data-mirror-rtl /></IconButton></Tooltip>
        <span className="mx-1 h-5 w-px bg-border-default-secondary" />
        <Tooltip content={t('Archive')}><IconButton label={t('Archive')} onClick={() => void runAction('archive', 'reader')}><Archive /></IconButton></Tooltip>
        <Tooltip content={t('Delete')}><IconButton label={t('Delete')} onClick={() => void runAction('delete', 'reader')}><Trash2 /></IconButton></Tooltip>
        <DropdownMenu>
          <DropdownMenuTrigger asChild><IconButton label={t('Move to…')}><FolderInput /></IconButton></DropdownMenuTrigger>
          <DropdownMenuContent className="max-h-72 overflow-auto">
            <DropdownMenuLabel>{t('Move to…')}</DropdownMenuLabel>
            {folders.filter((item) => item.id !== folderId && item.accountId === activeAccountId).map((item) => (
              <DropdownMenuItem key={item.id} onSelect={() => moveTo(item.id)}>{item.name}</DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
        <Tooltip content={flagLabel}><IconButton label={flagLabel} disabled={actions.toggleFlag.isPending} onClick={() => void flag()} tone={latest.flagged ? 'negative' : 'default'}><Flag className={cn(latest.flagged && 'fill-content-negative-primary')} /></IconButton></Tooltip>
        <CategoryPicker
          accountId={activeAccountId}
          ids={[summary.id]}
          summaries={[summary]}
          open={categorizeOpen}
          onOpenChange={setCategorizeOpen}
          trigger={
            <IconButton label={t('Categorize')}>
              <Tag />
            </IconButton>
          }
        />
        <Tooltip content={t('Mark unread')}><IconButton label={t('Mark unread')} onClick={() => void runAction('mark-unread', 'reader')}><MailOpen /></IconButton></Tooltip>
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
        <div className="ms-auto flex shrink-0 items-center gap-1">
          <Button variant="soft" size="sm" onClick={() => void runAction('ask-ai', 'reader')}>
            <Sparkles className="size-4" /> {t('Ask AI')}
          </Button>
          <IconButton label={t('Previous')} size="sm" onClick={() => void runAction('previous', 'reader')}><ArrowLeft data-mirror-rtl /></IconButton>
          <IconButton label={t('Next')} size="sm" onClick={() => void runAction('next', 'reader')}><ArrowRight data-mirror-rtl /></IconButton>
        </div>
      </div>

      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto" onScroll={(event) => setScrolled(event.currentTarget.scrollTop > 48)}>
        <header className={cn('sticky top-0 z-10 wrap-anywhere border-b border-border-default-secondary bg-surface-default-primary/95 px-6 backdrop-blur transition-[padding]', scrolled ? 'py-2' : 'pb-4 pt-5')}>
          <div className="flex flex-wrap items-start gap-2">
            <h1 className={cn('min-w-0 flex-1 font-medium leading-7', scrolled ? 'text-lg' : 'text-xl')} dir={detectDirection(summary.subject)}>{bdi(summary.subject)}</h1>
            <div className="flex shrink-0 items-center gap-1">
              {summary.flagged ? <Flag className="size-4 fill-content-negative-primary text-content-negative-primary" aria-label={t('Flagged')} /> : null}
            </div>
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-1.5">
            {(summary.categoryTags ?? summary.categories.map((color) => ({ name: t(categoryNames[color] ?? 'Category'), color }))).map((tag) => (
              <CategoryChip key={tag.name} name={tag.name} color={tag.color} />
            ))}
            <span className="text-2xs text-content-default-secondary">{number(messages.length)} {t('messages')}</span>
            {participants.length ? (
              <span className="flex items-center gap-1">
                <span className="flex -space-x-1.5 rtl:space-x-reverse">
                  {participants.slice(0, 3).map((person) => <Avatar key={person.email} name={person.name} email={person.email} size={18} />)}
                </span>
                <span className="text-2xs text-content-default-secondary">
                  {participants.slice(0, 3).map((person) => person.name || person.email).join(', ')}
                  {participants.length > 3 ? ` +${participants.length - 3}` : ''}
                </span>
              </span>
            ) : null}
            {attachmentCount ? (
              <button
                type="button"
                onClick={() => scrollRef.current?.querySelector('[data-mail-attachments]')?.scrollIntoView({ block: 'nearest' })}
                className="inline-flex items-center gap-1 rounded-full border border-border-default-secondary px-2 py-0.5 text-2xs text-content-default-secondary hover:text-content-default-primary"
              >
                <Paperclip className="size-3" /> {number(attachmentCount)} {t('attachments')}
              </button>
            ) : null}
            <Button variant="ghost" size="sm" className="h-6 px-1.5 text-2xs" onClick={() => openAgent(latest)}>
              <Sparkles className="size-3" /> {t('Summarize')}
            </Button>
            {folder ? <span className="ms-auto text-2xs text-content-default-secondary">{folder.name}</span> : null}
          </div>
        </header>

        {query.data?.triage ? (
          <div className="px-6 pt-3">
            <TriageCard
              accountId={activeAccountId}
              conversationId={summary.id}
              triage={query.data.triage}
              subject={summary.subject}
            />
          </div>
        ) : null}

        <div className="mx-auto w-full max-w-[980px] px-6 pb-10 pt-3">
          <div className="space-y-2">
            {messages.map((message) => (
              <MessageCard
                key={message.id}
                message={message}
                threadSubject={summary.subject}
                accountEmail={accountEmail}
                accountId={activeAccountId}
                expanded={expanded.has(message.id)}
                flat={messages.length === 1}
                theme={theme}
                zoom={zoom}
                allowRemoteImages={allowedRemote.has(message.id) || isTrustedImageSender(message.from.email)}
                originalColors={originalColors.has(message.id)}
                onToggle={() => toggleMessage(message.id)}
                onShowRemote={() => allowRemote(message)}
                onTrustSender={() => trustSender(message)}
                onToggleOriginal={() => toggleOriginal(message)}
                onReply={(kind) => replyDraft(kind, message)}
                onFlag={messages.length > 1 ? () => void flag(message) : undefined}
                flagPending={actions.toggleFlag.isPending}
                onEditDraft={message.draft ? () => editDraft(message) : undefined}
                onAskAi={() => openAgent(message)}
                onViewOriginal={() => setOriginalMessage(message)}
                onToast={toast}
                onMailto={openMailto}
                onSelectionAsk={(text) => {
                  setAgentOpen(true);
                  document.dispatchEvent(new CustomEvent('mailagent:ask-selection', { detail: text }));
                }}
                warnExternal={settings.warnExternal}
              />
            ))}
          </div>
        </div>
      </div>

      <Dialog open={sourceOpen} onOpenChange={setSourceOpen}>
        <DialogContent width={720}>
          <DialogHeader title={t('View source')} description={t('Sanitized message source')} onClose={() => setSourceOpen(false)} closeLabel={t('Close')} />
          <pre className="max-h-[460px] overflow-auto whitespace-pre-wrap break-all bg-surface-default-secondary p-4 font-mono text-xs leading-relaxed" dir="ltr">
            {latest.body.html ?? latest.body.text ?? ''}
          </pre>
        </DialogContent>
      </Dialog>

      <Dialog open={Boolean(originalMessage)} onOpenChange={(open) => { if (!open) setOriginalMessage(null); }}>
        <DialogContent width={860}>
          <DialogHeader
            title={t('View original')}
            description={originalMessage ? `${originalMessage.from.name} <${originalMessage.from.email}>` : undefined}
            onClose={() => setOriginalMessage(null)}
            closeLabel={t('Close')}
          />
          <div className="max-h-[70vh] overflow-auto rounded-lg border border-border-default-secondary p-3">
            {originalMessage ? <MailBodyFrame body={originalMessage.body} allowRemoteImages={allowedRemote.has(originalMessage.id)} /> : null}
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={moveOpen} onOpenChange={setMoveOpen}>
        <DialogContent width={420}>
          <DialogHeader title={t('Move to…')} onClose={() => setMoveOpen(false)} closeLabel={t('Close')} />
          <div className="space-y-1 px-4 py-3">
            {folders.filter((item) => item.id !== folderId && item.accountId === activeAccountId).map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => {
                  setMoveOpen(false);
                  moveTo(item.id);
                }}
                className="flex h-9 w-full items-center rounded-md px-2 text-start text-sm hover:bg-surface-hover"
              >
                {t(item.name)}
              </button>
            ))}
          </div>
        </DialogContent>
      </Dialog>

      <ReaderKeyboardActions
        next={() => moveFocus(1)}
        previous={() => moveFocus(-1)}
        open={() => {
          const message = messages[focusIndex];
          if (!message) return false;
          toggleMessage(message.id);
          return true;
        }}
        back={() => {
          navigate(`/mail/${encodeURIComponent(folderId)}`);
          return true;
        }}
        archive={archive}
        remove={remove}
        markRead={() => markRead(true)}
        markUnread={() => markRead(false)}
        flag={flag}
        move={() => { setMoveOpen(true); return true; }}
        reply={() => replyDraft('reply', responseMessage ?? latest)}
        replyAll={() => replyDraft('reply-all', responseMessage ?? latest)}
        forward={() => replyDraft('forward', responseMessage ?? latest)}
        askAi={askAi}
        categorize={() => { setCategorizeOpen(true); return true; }}
        markDone={() => { void mailCommand('triage_mark_done', { conversationId: summary.id, done: true }).then(() => toast(t('Marked as done')), (error) => toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' })); return true; }}
        zoomIn={() => zoomBy(0.1)}
        zoomOut={() => zoomBy(-0.1)}
        zoomReset={zoomReset}
      />
    </article>
  );
}

function ReaderKeyboardActions({
  next,
  previous,
  open,
  back,
  archive,
  remove,
  markRead,
  markUnread,
  flag,
  move,
  reply,
  replyAll,
  forward,
  askAi,
  categorize,
  markDone,
  zoomIn,
  zoomOut,
  zoomReset,
}: {
  next: () => void;
  previous: () => void;
  open: () => boolean;
  back: () => boolean;
  archive: () => void;
  remove: () => void;
  markRead: () => void;
  markUnread: () => void;
  flag: () => void;
  move: () => boolean;
  reply: () => void;
  replyAll: () => void;
  forward: () => void;
  askAi: () => boolean;
  categorize: () => boolean;
  markDone: () => boolean;
  zoomIn: () => void;
  zoomOut: () => void;
  zoomReset: () => void;
}) {
  useAction('next', next, { when: ['reader'] });
  useAction('previous', previous, { when: ['reader'] });
  useAction('reader-next', next, { when: ['reader'] });
  useAction('reader-previous', previous, { when: ['reader'] });
  useAction('open', open, { when: ['reader'] });
  useAction('back', back, { when: ['reader'] });
  useAction('archive', () => { archive(); return true; }, { when: ['reader'] });
  useAction('delete', () => { remove(); return true; }, { when: ['reader'] });
  useAction('mark-read', () => { markRead(); return true; }, { when: ['reader'] });
  useAction('mark-unread', () => { markUnread(); return true; }, { when: ['reader'] });
  useAction('flag', () => { flag(); return true; }, { when: ['reader'] });
  useAction('move', move, { when: ['reader'] });
  useAction('reply', () => { reply(); return true; }, { when: ['reader'] });
  useAction('reply-all', () => { replyAll(); return true; }, { when: ['reader'] });
  useAction('forward', () => { forward(); return true; }, { when: ['reader'] });
  useAction('ask-ai', askAi, { when: ['reader'] });
  useAction('categorize', categorize, { when: ['reader'] });
  useAction('mark-done', markDone, { when: ['reader'] });
  useAction('zoom-in', () => { zoomIn(); return true; }, { when: ['reader'] });
  useAction('zoom-out', () => { zoomOut(); return true; }, { when: ['reader'] });
  useAction('zoom-reset', () => { zoomReset(); return true; }, { when: ['reader'] });
  return null;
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
