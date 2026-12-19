import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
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
import type { AgentThread, Approval, ConversationSummary, GetConversationResponse, RefInfo } from '@/api/types';
import { mailCommand } from '@/api/client';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { useRoute, navigate } from '@/router';
import { useAgentActions, useBootstrap, useConversation, useProviderActions, useProviderList } from '@/data/hooks';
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
import {
  AgentContextTray,
  MAX_CONTEXT_ITEMS,
  contextItemCount as countContextItems,
  conversationInChat,
  type PickedContext,
  type TrayItem,
} from './agent-context-tray';

/** Messages stay this wide however wide the panel gets, so lines stay readable. */
const READING_COLUMN = 'mx-auto w-full max-w-[760px]';

export function AgentPanel({ width, overlay = false, onClose, full = false }: { width?: number; overlay?: boolean; onClose?: () => void; full?: boolean }) {
  const { t, number } = useI18n();
  const { settings, setSettings } = useSettings();
  const route = useRoute();
  const { pendingApproval, setPendingApproval, reviewApproval, approvalOpen, toast, activeAccountId, selectedIds } = useApp();
  const queryClient = useQueryClient();
  const bootstrap = useBootstrap();
  const actions = useAgentActions();
  const providerActions = useProviderActions();
  const providers = useProviderList();
  const [thread, setThread] = useState<AgentThread | undefined>(bootstrap.data?.agent.activeThread);
  const [text, setText] = useState('');
  const [hiddenCount, setHiddenCount] = useState(0);
  const [manualItems, setManualItems] = useState<TrayItem[]>([]);
  const [dismissedAuto, setDismissedAuto] = useState<Set<string>>(new Set());
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerQuery, setPickerQuery] = useState('');
  const [dragOver, setDragOver] = useState(false);
  const mentionStart = useRef<number | null>(null);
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

  const openConversationId = route.name === 'mail' ? route.conversationId : undefined;
  const openConversation = useConversation(activeAccountId, openConversationId ?? null);

  const cachedSummaries = useCallback((): ConversationSummary[] => {
    const seen = new Map<string, ConversationSummary>();
    for (const query of queryClient.getQueryCache().findAll({ queryKey: ['conversations'] })) {
      const data = query.state.data as { pages?: { items?: ConversationSummary[] }[]; items?: ConversationSummary[] } | undefined;
      const pages = data?.pages ?? (data ? [data] : []);
      for (const page of pages) {
        for (const item of page?.items ?? []) {
          if (item?.id) seen.set(item.id, item);
        }
      }
    }
    for (const query of queryClient.getQueryCache().findAll({ queryKey: ['conversation'] })) {
      const data = query.state.data as GetConversationResponse | undefined;
      if (data?.summary) seen.set(data.summary.id, data.summary);
    }
    return [...seen.values()];
  }, [queryClient]);

  const alreadyInChat = useCallback(
    (conversationId: string, receivedAt?: string): boolean =>
      conversationInChat(thread?.refs, conversationId, receivedAt),
    [thread?.refs],
  );

  const selectionKey = `${openConversationId ?? ''}|${[...selectedIds].sort().join(',')}`;
  useEffect(() => {
    setDismissedAuto(new Set());
  }, [selectionKey]);

  const autoItems = useMemo<TrayItem[]>(() => {
    const items: TrayItem[] = [];
    if (selectedIds.size >= 2) {
      const ids = [...selectedIds];
      const summaries = cachedSummaries().filter((summary) => selectedIds.has(summary.id));
      const titlesOnly = summaries.length > 5 || ids.length > 5;
      const label = titlesOnly
        ? t('{count} selected · titles only', { count: ids.length })
        : t('{count} selected', { count: ids.length });
      const firstSummary = summaries[0];
      const allInChat = summaries.length === ids.length && summaries.every((summary) => alreadyInChat(summary.id, summary.receivedAt));
      items.push({
        id: `auto-selection:${ids.join(',')}`,
        kind: 'conversation',
        targetIds: ids,
        label,
        sublabel: firstSummary?.subject,
        origin: 'auto-selection',
        state: allInChat ? 'in-chat' : 'ready',
        tokens: ids.length * 640,
        isSelectionGroup: true,
      });
    } else if (openConversationId) {
      const summary = openConversation.data?.summary;
      const inChat = alreadyInChat(openConversationId, summary?.receivedAt);
      items.push({
        id: `auto-open:${openConversationId}`,
        kind: 'conversation',
        targetIds: [openConversationId],
        label: t('This email'),
        sublabel: summary?.subject,
        origin: 'auto-open',
        state: inChat ? 'in-chat' : 'ready',
        tokens: 640,
      });
    }
    return items.filter((item) => !dismissedAuto.has(item.id));
  }, [selectedIds, cachedSummaries, t, openConversationId, openConversation.data?.summary, alreadyInChat, dismissedAuto]);

  const allItems = useMemo(() => [...autoItems, ...manualItems], [autoItems, manualItems]);
  const contextItemCount = countContextItems(allItems);

  const addManual = useCallback(
    (picked: PickedContext, origin: 'manual' = 'manual') => {
      if (contextItemCount >= MAX_CONTEXT_ITEMS) {
        toast(t('You can add up to 8 items.'));
        return;
      }
      setManualItems((current) => {
        if (current.some((item) => item.kind === picked.kind && item.targetIds.length === 1 && item.targetIds[0] === picked.id)) return current;
        return [
          ...current,
          {
            id: `manual:${picked.kind}:${picked.id}:${Date.now()}`,
            kind: picked.kind,
            targetIds: [picked.id],
            label: picked.label,
            sublabel: picked.sublabel,
            origin,
            state: 'ready',
            tokens: picked.kind === 'person' ? 24 : picked.kind === 'event' ? 64 : 640,
          },
        ];
      });
    },
    [contextItemCount, toast, t],
  );

  useEffect(() => {
    const onContext = (event: Event) => {
      const detail = (event as CustomEvent<unknown>).detail;
      if (typeof detail !== 'string' || !detail.trim()) return;
      const summary = cachedSummaries().find((item) => item.id === detail);
      addManual({
        kind: summary ? 'conversation' : 'message',
        id: detail,
        label: summary?.subject ?? t('This email'),
        sublabel: summary?.participants[0]?.name,
      });
    };
    const onOpenThread = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      if (typeof detail !== 'string' || !detail) return;
      const found = bootstrap.data?.agent.threads.find((item) => item.id === detail);
      if (found) {
        setThread(found);
        return;
      }
      void mailCommand('agent_thread', { threadId: detail }).then(
        (response) => {
          setThread(response.thread);
          void queryClient.invalidateQueries({ queryKey: ['bootstrap'] });
        },
        () => undefined,
      );
    };
    const onOpenPicker = () => {
      setPickerQuery('');
      setPickerOpen(true);
    };
    document.addEventListener('mailagent:agent-context', onContext);
    document.addEventListener('mailagent:open-thread', onOpenThread);
    document.addEventListener('mailagent:add-context-shortcut', onOpenPicker);
    return () => {
      document.removeEventListener('mailagent:agent-context', onContext);
      document.removeEventListener('mailagent:open-thread', onOpenThread);
      document.removeEventListener('mailagent:add-context-shortcut', onOpenPicker);
    };
  }, [addManual, bootstrap.data?.agent.threads, cachedSummaries, queryClient, t]);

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

  const hasSelectionGroup = allItems.some((item) => item.isSelectionGroup && item.state !== 'in-chat');
  const hasAttachedContext = allItems.some((item) => item.state !== 'in-chat');
  const suggestions = hasSelectionGroup
    ? ['Compare these', 'Summarize these', 'Which of these need a reply?']
    : hasAttachedContext || messageOpen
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
      const contextRefs = allItems.flatMap((item) =>
        item.state === 'in-chat' || item.state === 'unavailable'
          ? []
          : item.targetIds.map((id) => ({ kind: item.kind, id, origin: item.origin })),
      );
      const response = await actions.send.mutateAsync({
        threadId: target.id,
        text: trimmed,
        context: contextRefs.length > 0 ? { items: contextRefs } : undefined,
      });
      liveTurns.settle(target.id, token);
      setThread(response.thread);
      setManualItems([]);
      setDismissedAuto(new Set());
      setPickerOpen(false);
      setPickerQuery('');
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
        'relative flex h-full min-h-0 shrink-0 flex-col border-s border-border-default-secondary bg-surface-default-primary',
        full && 'border-s-0',
      )}
      style={full ? undefined : { width }}
      onDragOver={(event) => {
        if (!event.dataTransfer.types.includes('application/x-mailagent-message-ids')) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = 'copy';
        setDragOver(true);
      }}
      onDragLeave={(event) => {
        if (event.currentTarget.contains(event.relatedTarget as Node | null)) return;
        setDragOver(false);
      }}
      onDrop={(event) => {
        const raw = event.dataTransfer.getData('application/x-mailagent-message-ids');
        setDragOver(false);
        if (!raw) return;
        event.preventDefault();
        try {
          const ids = JSON.parse(raw) as string[];
          const summaries = cachedSummaries();
          for (const id of ids) {
            const summary = summaries.find((item) => item.id === id);
            addManual({
              kind: 'conversation',
              id,
              label: summary?.subject ?? t('This email'),
              sublabel: summary?.participants[0]?.name,
            });
          }
        } catch {
          /* ignore */
        }
      }}
    >
      {dragOver ? (
        <div className="pointer-events-none absolute inset-1 z-40 flex items-center justify-center rounded-xl border-2 border-dashed border-border-brand-primary bg-surface-default-primary/85 text-sm font-medium text-content-brand-primary">
          {t('Drop to add as context')}
        </div>
      ) : null}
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
                      refs={thread?.refs as Record<string, RefInfo> | undefined}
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
                          refs={thread?.refs as Record<string, RefInfo> | undefined}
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
            <AgentContextTray
              accountId={activeAccountId}
              items={allItems}
              pickerOpen={pickerOpen}
              onPickerOpenChange={(open) => {
                setPickerOpen(open);
                if (!open) {
                  mentionStart.current = null;
                } else {
                  mentionStart.current = null;
                }
              }}
              pickerQuery={pickerQuery}
              onPickerQueryChange={setPickerQuery}
              hostLabel={provider?.local ? t('Runs on this computer') : provider?.host ? t('Sends to {host}', { host: provider.host }) : undefined}
              onPick={(picked) => {
                addManual(picked);
                setPickerOpen(false);
                setPickerQuery('');
                if (mentionStart.current !== null) {
                  const start = mentionStart.current;
                  mentionStart.current = null;
                  setText((current) => current.slice(0, start).trimEnd());
                }
              }}
              onRemove={(item) => {
                if (item.origin === 'manual') {
                  setManualItems((current) => current.filter((entry) => entry.id !== item.id));
                } else {
                  setDismissedAuto((current) => new Set(current).add(item.id));
                }
              }}
              onPin={(item) => {
                setDismissedAuto((current) => new Set(current).add(item.id));
                const summary = item.kind === 'conversation' ? cachedSummaries().find((entry) => entry.id === item.targetIds[0]) : undefined;
                addManual({
                  kind: item.kind,
                  id: item.targetIds[0] ?? item.id,
                  label: summary?.subject ?? (item.isSelectionGroup ? t('{count} selected', { count: item.targetIds.length }) : item.label),
                  sublabel: summary?.participants[0]?.name,
                });
              }}
              onRemoveLast={() => {
                setManualItems((current) => current.slice(0, -1));
              }}
            />
            <div className="relative rounded-xl border border-border-default-primary bg-surface-default-primary p-1.5 field-shell">
              <Textarea
                bare
                value={text}
                onChange={(event) => {
                  const value = event.target.value;
                  setText(value);
                  const mention = value.match(/@([^\s@]*)$/);
                  if (mention && mention.index !== undefined) {
                    mentionStart.current = mention.index;
                    setPickerQuery(mention[1] ?? '');
                    setPickerOpen(true);
                  }
                }}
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
