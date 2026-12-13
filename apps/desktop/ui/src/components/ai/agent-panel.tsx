import { useCallback, useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  Cloud,
  HardDrive,
  History,
  Plus,
  Sparkles,
  StopCircle,
  X,
} from 'lucide-react';
import type { AgentThread, Approval } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { useRoute, navigate } from '@/router';
import { useAgentActions, useBootstrap, useProviderActions, useProviderList } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Textarea } from '@/components/ui/input';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Tooltip } from '@/components/ui/tooltip';
import { ChatHistory } from '@/components/ai/chat-history';
import { ChatMessage } from '@/components/ai/chat-message';
import { liveTurns, useLiveTurn } from '@/lib/agent-live';
import { ProviderChip } from '@/components/ai/provider-chip';
import { ContextMeter } from '@/components/ai/tool-line';
import { BannerStack } from '@/components/states/banners';

/** Messages stay this wide however wide the panel gets, so lines stay readable. */
const READING_COLUMN = 'mx-auto w-full max-w-[760px]';

export function AgentPanel({ width, overlay = false, onClose, full = false }: { width?: number; overlay?: boolean; onClose?: () => void; full?: boolean }) {
  const { t, number } = useI18n();
  const { settings, setSettings } = useSettings();
  const route = useRoute();
  const { pendingApproval, setPendingApproval, reviewApproval, approvalOpen, toast } = useApp();
  const bootstrap = useBootstrap();
  const actions = useAgentActions();
  const providerActions = useProviderActions();
  const providers = useProviderList();
  const [thread, setThread] = useState<AgentThread | undefined>(bootstrap.data?.agent.activeThread);
  const [text, setText] = useState('');
  const [hiddenCount, setHiddenCount] = useState(0);
  const [contextOpen, setContextOpen] = useState(Boolean(route.name === 'mail' && route.conversationId));
  const [showHistory, setShowHistory] = useState(false);
  const [away, setAway] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const live = useLiveTurn(thread?.id);
  const sending = Boolean(live) && !live!.settled;

  useEffect(() => {
    if (thread) return;
    setThread(bootstrap.data?.agent.activeThread);
  }, [bootstrap.data?.agent.activeThread, thread]);

  // The full-page route can name a chat.
  const routedThread = route.name === 'agent' ? route.threadId : undefined;
  useEffect(() => {
    if (!routedThread || routedThread === thread?.id) return;
    const found = bootstrap.data?.agent.threads.find((item) => item.id === routedThread);
    if (found) setThread(found);
  }, [routedThread, bootstrap.data?.agent.threads, thread?.id]);

  const scrollToEnd = useCallback((smooth = false) => {
    const node = scrollRef.current;
    if (!node) return;
    node.scrollTo({ top: node.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
  }, []);

  // Follow the writing, but only while the reader is at the bottom. Scrolling
  // up to re-read stops the following until they come back down or send again.
  useEffect(() => {
    if (stick.current) scrollToEnd();
  }, [thread?.messages.length, live, scrollToEnd]);

  const onScroll = () => {
    const node = scrollRef.current;
    if (!node) return;
    const atEnd = node.scrollHeight - node.scrollTop - node.clientHeight < 48;
    stick.current = atEnd;
    setAway(!atEnd);
  };

  useEffect(() => {
    const onSelection = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      if (typeof detail === 'string' && detail.trim()) {
        setText(`Explain this from the message:\n\n“${detail.trim().slice(0, 2000)}”`);
      }
    };
    document.addEventListener('mailagent:ask-selection', onSelection);
    return () => document.removeEventListener('mailagent:ask-selection', onSelection);
  }, []);

  const messageOpen = route.name === 'mail' && Boolean(route.conversationId);
  const provider = providers.data?.profiles.find((item) => item.selected) ?? providers.data?.profiles.find((item) => item.configured);
  const model = settings.defaultModel ?? provider?.model;

  // Real figures only: the running turn's count, else the saved chat's, else
  // nothing. The window comes from the model; when it is unknown the meter shows
  // the token count without a percentage.
  const usedTokens = live?.usage?.used ?? thread?.usage?.used ?? 0;
  const windowTokens = live?.usage?.window ?? thread?.usage?.window ?? provider?.contextWindow;
  const estimated = live?.usage ? false : (thread?.usage?.estimated ?? false);

  const suggestions = messageOpen
    ? ['Summarize this', 'Draft a reply', 'Translate this email', 'Find related mail']
    : ['Summarize unread', 'What needs my reply?', 'What’s on my calendar today?', 'Find attachments from last week'];

  const send = async (value = text) => {
    const trimmed = value.trim();
    if (!trimmed || sending) return;
    setText('');
    setHiddenCount(0);
    setShowHistory(false);
    stick.current = true;
    setAway(false);
    let target = thread;
    let token: number | undefined;
    try {
      // The live steps are keyed by chat, so the chat has to exist before the turn.
      if (!target) {
        target = (await actions.newThread.mutateAsync()).thread;
        setThread(target);
      }
      token = liveTurns.start(target.id, trimmed, target.messages.length);
      const response = await actions.send.mutateAsync({ threadId: target.id, text: trimmed, context: messageOpen ? {} : undefined });
      liveTurns.settle(target.id, token);
      setThread(response.thread);
      setHiddenCount(response.redactions?.hidden ?? 0);
      if (response.pendingApproval) setPendingApproval(response.pendingApproval);
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    } finally {
      // The saved chat is now on screen, so the draft is no longer needed.
      if (target && token !== undefined) liveTurns.clear(target.id, token);
    }
  };

  const stop = () => {
    if (thread) void actions.stop.mutateAsync(thread.id);
  };

  const startNew = async () => {
    try {
      const response = await actions.newThread.mutateAsync();
      setThread(response.thread);
      setText('');
      setHiddenCount(0);
      setShowHistory(false);
      stick.current = true;
    } catch {
      /* ignore */
    }
  };

  useEffect(() => {
    let prompt: string | null = null;
    try {
      prompt = sessionStorage.getItem('mailagent:agent-prompt');
      if (prompt) sessionStorage.removeItem('mailagent:agent-prompt');
    } catch {
      /* ignore */
    }
    if (prompt) void send(prompt);
    // Run once when the panel opens with a prompt from search/command palette.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const chooseThread = (threadId: string) => {
    const found = bootstrap.data?.agent.threads.find((item) => item.id === threadId);
    if (found) setThread(found);
    if (route.name === 'agent') navigate(`/agent/${encodeURIComponent(threadId)}`);
    setShowHistory(false);
    stick.current = true;
  };

  const panel = (
    <aside
      aria-label={t('Assistant')}
      data-agent-panel
      className={cn(
        'flex h-full min-h-0 shrink-0 flex-col border-s border-border-default-secondary bg-surface-default-primary',
        full && 'border-s-0',
      )}
      style={full ? undefined : { width }}
    >
      <header className="flex h-12 shrink-0 items-center gap-1 border-b border-border-default-secondary px-2">
        <span className="flex size-7 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
          <Sparkles className="size-4" aria-hidden="true" />
        </span>
        <span className="truncate text-sm font-medium">{t('Assistant')}</span>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className="ms-2 inline-flex h-7 max-w-[170px] items-center gap-1 rounded-md border border-border-default-secondary px-1.5 text-xs text-content-default-secondary hover:bg-surface-hover">
              {provider?.local ? <HardDrive className="size-3.5" /> : <Cloud className="size-3.5" />}
              <span className="truncate">{model ?? t('Not connected')}</span>
              <ChevronDown className="size-3" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="w-64">
            <DropdownMenuLabel>{t('Change model')}</DropdownMenuLabel>
            <DropdownMenuRadioGroup
              value={model}
              onValueChange={(value) => {
                const next = providers.data?.profiles.find((item) => item.model === value);
                if (next) void providerActions.select.mutateAsync(next.kind);
                setSettings({ defaultModel: value });
              }}
            >
              {(providers.data?.profiles ?? [])
                .filter((item) => item.configured && item.model)
                .map((item) => (
                  <DropdownMenuRadioItem key={item.kind} value={item.model}>
                    <span className="flex w-full items-center gap-1.5">
                      {item.local ? <HardDrive className="size-3.5" /> : <Cloud className="size-3.5" />}
                      <span className="truncate">{item.model}</span>
                      <Badge tone="neutral" className="ms-auto">{item.name}</Badge>
                    </span>
                  </DropdownMenuRadioItem>
                ))}
            </DropdownMenuRadioGroup>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => navigate('/settings/ai')}>{t('AI settings')}</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <div className="ms-auto flex items-center gap-0.5">
          <Tooltip content={t('New chat')}><IconButton label={t('New chat')} size="sm" onClick={() => void startNew()}><Plus /></IconButton></Tooltip>
          <Tooltip content={t('History')}><IconButton label={t('History')} size="sm" active={showHistory} onClick={() => setShowHistory((current) => !current)}><History /></IconButton></Tooltip>
          {overlay || onClose ? <IconButton label={t('Close')} size="sm" onClick={onClose}><X /></IconButton> : null}
        </div>
      </header>

      <BannerStack includeProvider includeOffline={false} />
      {showHistory ? (
        <div className={cn('flex min-h-0 flex-1 flex-col', READING_COLUMN)} onKeyDown={(event) => { if (event.key === 'Escape') setShowHistory(false); }}>
          <ChatHistory
            threads={bootstrap.data?.agent.threads ?? []}
            currentId={thread?.id}
            onBack={() => setShowHistory(false)}
            onPick={chooseThread}
            onNew={() => void startNew()}
          />
        </div>
      ) : (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="relative min-h-0 flex-1">
            <div ref={scrollRef} onScroll={onScroll} className="h-full overflow-y-auto px-3 py-3">
              {(!thread || thread.messages.length === 0) && !live ? (
                <div className={cn('flex h-full flex-col items-center justify-center', READING_COLUMN)}>
                  <div className="mb-2 flex size-16 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
                    <Sparkles className="size-8" aria-hidden="true" />
                  </div>
                  <h2 className="text-lg font-medium">{t('Ask about your mail')}</h2>
                  <p className="mt-1 max-w-[280px] text-center text-sm text-content-default-secondary">{messageOpen ? t('This email') : t('Your inbox is empty.')}</p>
                  <div className="mt-4 flex flex-wrap justify-center gap-1.5">
                    {suggestions.map((suggestion) => (
                      <button key={suggestion} type="button" onClick={() => void send(t(suggestion))} className="inline-flex min-h-7 items-center gap-1 rounded-full border border-border-default-secondary bg-surface-default-primary px-2.5 py-1 text-xs hover:bg-surface-hover">
                        <Sparkles className="size-3 shrink-0 text-content-ai-primary" /> {t(suggestion)}
                      </button>
                    ))}
                  </div>
                </div>
              ) : (
                <div className={cn('space-y-3', READING_COLUMN)}>
                  {(live ? thread?.messages.slice(0, live.baseCount) : thread?.messages)?.map((message, messageIndex) => (
                    <ChatMessage
                      key={`${message.id}-${messageIndex}`}
                      message={message}
                      approvalState={pendingApproval ? 'pending' : message.parts.some((part) => part.type === 'approval') ? 'approved' : undefined}
                      onApprovalReview={() => void reviewApproval()}
                    />
                  ))}
                  {live ? (
                    <>
                      <ChatMessage message={{ id: `live-user-${live.baseCount}`, role: 'user', createdAt: '', text: live.userText, parts: [] }} />
                      {live.messages.map((message, index) => (
                        <ChatMessage
                          key={message.id}
                          message={message}
                          streaming={!live.settled && index === live.messages.length - 1}
                          approvalState={pendingApproval ? 'pending' : undefined}
                          onApprovalReview={() => void reviewApproval()}
                        />
                      ))}
                      {sending && (live.messages.length === 0 || !live.messages[live.messages.length - 1]!.parts.length) ? (
                        <div role="status" className="flex items-center gap-2 px-1 text-xs text-content-default-secondary">
                          <span className="flex gap-1" aria-hidden="true">
                            <span className="size-1.5 animate-pulse rounded-full bg-content-ai-primary" />
                            <span className="size-1.5 animate-pulse rounded-full bg-content-ai-primary [animation-delay:150ms]" />
                            <span className="size-1.5 animate-pulse rounded-full bg-content-ai-primary [animation-delay:300ms]" />
                          </span>
                          {t('Thinking…')}
                        </div>
                      ) : null}
                    </>
                  ) : null}
                </div>
              )}
            </div>
            {away ? (
              <button
                type="button"
                aria-label={t('Jump to latest')}
                onClick={() => { stick.current = true; setAway(false); scrollToEnd(true); }}
                className="absolute bottom-3 start-1/2 inline-flex size-8 -translate-x-1/2 items-center justify-center rounded-full border border-border-default-secondary bg-surface-default-primary text-content-default-secondary shadow-popover hover:text-content-default-primary rtl:translate-x-1/2"
              >
                <ArrowDown className="size-4" />
              </button>
            ) : null}
          </div>

          <div className="shrink-0 border-t border-border-default-secondary p-2">
            {hiddenCount > 0 ? (
              <div className="mb-1.5 text-2xs text-content-default-secondary">{t('Secrets hidden: {count}', { count: number(hiddenCount) })}</div>
            ) : null}
            <div className="mb-1.5 flex flex-wrap gap-1">
              {contextOpen && messageOpen ? (
                <span className="inline-flex h-6 items-center gap-1 rounded-full bg-surface-default-secondary px-2 text-2xs">
                  <MailIcon /> {t('This email')}
                  <button type="button" aria-label={t('Remove')} onClick={() => setContextOpen(false)} className="flex size-3.5 items-center justify-center rounded-full hover:bg-surface-hover"><X className="size-3" /></button>
                </span>
              ) : null}
            </div>
            <div className="relative rounded-xl border border-border-default-primary bg-surface-default-primary p-1.5 field-shell">
              <Textarea
                bare
                value={text}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
                    event.preventDefault();
                    void send();
                  } else if (event.key === 'Escape') {
                    event.preventDefault();
                    event.currentTarget.blur();
                    const list = document.querySelector<HTMLElement>('[data-mail-list]');
                    list?.focus({ preventScroll: true });
                  }
                }}
                rows={Math.min(8, Math.max(1, text.split('\n').length))}
                placeholder={t('Ask about your mail…')}
                className="max-h-40 min-h-8 resize-none border-0 bg-transparent px-1 py-1 text-sm"
              />
              <div className="flex items-center justify-end gap-1">
                {sending ? (
                  <Button variant="ghost" size="sm" onClick={stop}><StopCircle className="size-4" /> {t('Stop')}</Button>
                ) : (
                  <Button variant="primary" size="icon" className="size-7 rounded-lg" disabled={!text.trim()} onClick={() => void send()} aria-label={t('Send')}><ArrowUp className="size-4" /></Button>
                )}
              </div>
            </div>
            <div className="mt-1.5 flex items-center justify-between">
              <ContextMeter used={usedTokens} total={windowTokens} estimated={estimated} />
              <ProviderChip provider={provider} compact />
            </div>
          </div>
        </div>
      )}
    </aside>
  );

  if (!full) return panel;
  return <div className="flex min-h-0 flex-1">{panel}</div>;
}

function MailIcon() {
  return <span className="flex size-3.5 items-center justify-center rounded-[3px] bg-surface-brand-secondary text-content-brand-primary"><span className="block h-[2px] w-2 rounded bg-current" /></span>;
}

export function ApprovalPendingCard({ approval, onReview }: { approval: Approval; onReview: () => void }) {
  const { t } = useI18n();
  return (
    <div className="rounded-xl border border-border-brand-primary bg-surface-default-primary p-3">
      <div className="flex items-start gap-2">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface-brand-secondary text-content-brand-primary"><Sparkles className="size-4" /></span>
        <div className="min-w-0 flex-1">
          <div className="text-sm font-medium">{t(approval.actionTitle)}</div>
          <div className="text-2xs text-content-default-secondary">{t('Waiting for your approval')}</div>
        </div>
        <Button size="sm" variant="soft" onClick={onReview}>{t('Review')}</Button>
      </div>
    </div>
  );
}
