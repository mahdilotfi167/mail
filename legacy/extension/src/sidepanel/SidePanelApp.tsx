import { AlertTriangle, ArrowDown, History as HistoryIcon, Plus, Settings2 } from 'lucide-react';
import { useChat } from '@ai-sdk/react';
import { isStaticToolUIPart } from 'ai';
import { useEffect, useMemo, useRef, useState } from 'react';
import { approvalsComplete, createChatTransport } from '@/agent/chat';
import { canRegenerate, estimateTokens, historyBudget, historyDestination, matchesDestination, recentTurns, requestHistory } from '@/agent/history';
import { displayMessage, textOf, usageFor, type AgentMessage } from '@/agent/messages';
import { toolTitlesFor } from '@/agent/tool-titles';
import { useSettings, withProviderLock } from '@/storage/settings-context';
import { providerReadiness, saveModel, selectProvider } from '@/storage/settings';
import { ACTIVE_THREAD_KEY, createThread, deleteThread, listThreads, threadSnapshot, updateThread, watchHistory, type ChatThread } from '@/storage/threads';
import { errorKey } from '@/providers/network';
import { useI18n } from '@/i18n/i18n';
import { openOptionsAt } from '@/lib/navigation';
import { BrandMark } from '@/components/brand/brand-mark';
import { Button } from '@/components/ui/button';
import { Tooltip } from '@/components/ui/tooltip';
import { HistorySheet } from '@/components/ai/history-sheet';
import { EmptyState } from '@/components/ai/empty-state';
import { ConnectCard } from '@/components/ai/connect-card';
import { ChatComposer } from '@/components/ai/chat-composer';
import { Message } from '@/components/ai/message';
import { ModelPicker } from '@/components/ai/model-picker';
import { LanguageMenu } from '@/components/app/language-menu';
import { ThemeMenu } from '@/components/app/theme-menu';
import { useCodexModelBootstrap } from './codex-model';
import { MailboxStatus } from '@/components/app/mailbox-status';
import { failures } from '@/owa/protocol';

export function SidePanelApp() {
  const { t } = useI18n();
  const { loaded, failed } = useSettings();
  const [threads, setThreads] = useState<ChatThread[]>();
  const [opened, setOpened] = useState<{ id: string; thread?: ChatThread }>();
  const [storageError, setStorageError] = useState(false);

  useEffect(() => {
    let active = true;
    let request = 0;
    const refresh = () => {
      const current = ++request;
      void listThreads().then(items => {
        if (!active || current !== request) return;
        setStorageError(false);
        setThreads(items);
        setOpened(previous => {
          if (previous) return previous;
          const thread = items.find(item => item.id === localStorage.getItem(ACTIVE_THREAD_KEY));
          return { id: thread?.id ?? crypto.randomUUID(), thread };
        });
      }).catch(() => { if (active) setStorageError(true); });
    };
    const unsubscribe = watchHistory(change => {
      if (change.type !== 'put') {
        setOpened(previous => change.type === 'clear' || change.id === previous?.id ? { id: crypto.randomUUID() } : previous);
      }
      refresh();
    });
    refresh();
    return () => { active = false; unsubscribe(); };
  }, []);

  const openThread = (thread?: ChatThread) => {
    if (thread) localStorage.setItem(ACTIVE_THREAD_KEY, thread.id);
    else localStorage.removeItem(ACTIVE_THREAD_KEY);
    setOpened({ id: thread?.id ?? crypto.randomUUID(), thread });
  };

  if ((!opened || !threads || !loaded) && !storageError && !failed) {
    return <p role="status" className="p-4 text-sm">{t('Loading…')}</p>;
  }
  if ((!opened || !threads || !loaded) && (failed || storageError)) {
    return <p role="alert" className="p-4 text-sm">{t('Could not save or load local data. Try again.')}</p>;
  }
  if (!opened || !threads) return null;

  return <Conversation key={opened.id} id={opened.id} initial={opened.thread} threads={threads}
    onOpen={openThread} historyError={storageError} />;
}

function Conversation({ id, initial, threads, onOpen, historyError }: {
  id: string; initial?: ChatThread; threads: ChatThread[]; onOpen: (thread?: ChatThread) => void; historyError: boolean;
}) {
  const { t, dir } = useI18n();
  const { state, providerBusy } = useSettings();
  const exchangeReady = state.exchange?.hostAccess === true;
  const providerId = state.selectedProvider;
  const profile = state.profiles[providerId];
  const readiness = providerReadiness(state, providerId);
  const codexAuthorized = state.codex.phase === 'connected';
  const selectedCodexAuthorized = providerId === 'codex' && codexAuthorized;
  const needsCodexModel = selectedCodexAuthorized && profile.hostAccess && !profile.model;
  const showCodexRecovery = codexAuthorized && !readiness.ready;
  const codexModel = useCodexModelBootstrap(needsCodexModel);
  const model = profile.catalog?.find(item => item.id === profile.model);
  const contextWindow = model?.contextWindow;
  const transport = useMemo(() => createChatTransport(providerId, state.agent, contextWindow), [providerId, state.agent, contextWindow]);
  const [draft, setDraft] = useState('');
  const [historyOpen, setHistoryOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [turnError, setTurnError] = useState<string>();
  const [saveError, setSaveError] = useState(false);
  const [atBottom, setAtBottom] = useState(true);
  const scrollRef = useRef<HTMLDivElement>(null);
  const stickToBottom = useRef(true);
  const persisted = useRef(Boolean(initial));
  const inFlight = useRef(false);
  const mounted = useRef(true);
  const lastWrite = useRef(initial?.updatedAt ?? 0);

  const persist = (messages: AgentMessage[]) => {
    if (!persisted.current || !messages.length) return;
    const now = Math.max(Date.now(), lastWrite.current + 1);
    lastWrite.current = now;
    void updateThread(threadSnapshot(id, messages, now)).catch(() => { if (mounted.current) setSaveError(true); });
  };

  const chat = useChat<AgentMessage>({
    id, transport, messages: initial?.messages, throttle: 70,
    generateId: () => crypto.randomUUID(),
    onFinish: ({ messages, isAbort, isError, isDisconnect, finishReason }) => {
      persist(messages);
      if (!mounted.current || isAbort || isError) return;
      const last = messages.at(-1);
      if (isDisconnect || finishReason === 'interrupted') setTurnError(errorKey(undefined, 'network'));
      else if (last?.role !== 'assistant' || (!textOf(last).trim() && !last.parts.some(isStaticToolUIPart))) {
        setTurnError(errorKey(undefined, providerId === 'codex' ? 'codexBackend' : 'noAnswer'));
      }
    },
  });
  const { messages, stop, error } = chat;
  const streaming = chat.status === 'submitted' || chat.status === 'streaming';
  const busy = running || streaming;
  const last = messages.at(-1);
  const destination = state.exchange && historyDestination(providerId, profile.baseURL, state.exchange);
  const sameDestination = Boolean(destination && matchesDestination(last?.metadata?.toolHistory, destination));
  const retryable = canRegenerate(last);
  const pending = last?.role === 'assistant' ? last.parts.filter(isStaticToolUIPart).filter(part => part.state === 'approval-requested') : [];
  const usage = useMemo(() => {
    const target = state.exchange && historyDestination(providerId, profile.baseURL, state.exchange);
    const scope = target && messages.slice().reverse().find(message => matchesDestination(message.metadata?.toolHistory, target))?.metadata?.toolHistory;
    const context = target ? estimateTokens(recentTurns(requestHistory(messages, target, scope?.mailboxId), historyBudget(contextWindow))) : 0;
    return usageFor(messages, context);
  }, [messages, state.exchange, providerId, profile.baseURL, contextWindow]);
  const toolTitles = useMemo(() => toolTitlesFor(messages, state.exchange?.revision), [messages, state.exchange?.revision]);

  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; void stop(); };
  }, [stop]);

  useEffect(() => {
    // Keep an occasional partial snapshot without a write for every delta.
    if (streaming && Date.now() - lastWrite.current >= 750) persist(messages);
  }, [messages, streaming]);

  useEffect(() => {
    const el = scrollRef.current;
    if (el && stickToBottom.current) el.scrollTop = el.scrollHeight;
  }, [messages, busy]);

  const scrollToLatest = () => {
    stickToBottom.current = true;
    setAtBottom(true);
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  };

  const run = async (prompt?: string, decision?: { messageId: string; approvalId: string; approved: boolean }) => {
    if (inFlight.current || !exchangeReady || !readiness.ready || (prompt === undefined && !last)) return;
    if (!decision && (pending.length || (prompt === undefined && !retryable))) return;
    const part = decision && last?.id === decision.messageId ? pending.find(part => part.approval?.id === decision.approvalId) : undefined;
    if (decision && !part) return;
    inFlight.current = true;
    setRunning(true);
    setTurnError(undefined);
    chat.clearError();
    try {
      const ran = await withProviderLock(async () => {
        if (!mounted.current) return;
        scrollToLatest();
        if (decision && part) {
          const permit = last?.metadata?.permits?.[part.toolCallId];
          if (decision.approved && (!sameDestination || !permit || permit.expiresAt <= Date.now() || permit.binding?.revision !== state.exchange?.revision)) {
            setTurnError(failures.approval);
            return;
          }
          await chat.addToolApprovalResponse({ id: decision.approvalId, approved: decision.approved });
          // useChat's rendered messages are throttled, so read its current state, not this render's snapshot.
          let complete = false;
          chat.setMessages(current => {
            persist(current);
            complete = approvalsComplete(current);
            return current;
          });
          // Trigger explicitly so the existing provider lock covers the full continuation.
          if (mounted.current && complete && sameDestination) await chat.sendMessage(undefined, { metadata: { approvalMessageId: decision.messageId } });
          return;
        }
        if (prompt === undefined) {
          await chat.regenerate({ messageId: last?.id });
          return;
        }
        const message: AgentMessage = { id: crypto.randomUUID(), role: 'user', parts: [{ type: 'text', text: prompt }], metadata: { createdAt: Date.now() } };
        const snapshot = threadSnapshot(id, [...messages, message], Math.max(Date.now(), lastWrite.current + 1));
        if (!persisted.current) await createThread(snapshot);
        else if (!await updateThread(snapshot)) return;
        persisted.current = true;
        lastWrite.current = snapshot.updatedAt;
        if (!mounted.current) return;
        localStorage.setItem(ACTIVE_THREAD_KEY, id);
        setDraft('');
        await chat.sendMessage(message);
      });
      if (!ran) setTurnError('Wait for the current AI request to finish.');
    } catch (error) {
      if (mounted.current) setTurnError(errorKey(error, 'storage'));
    } finally {
      inFlight.current = false;
      if (mounted.current) setRunning(false);
    }
  };

  const pick = (modelId: string) => {
    void withProviderLock(() => saveModel(providerId, modelId)).then(ran => {
      if (!ran) setTurnError('Wait for the current AI request to finish.');
    }).catch(() => setSaveError(true));
  };
  const switchProvider = (id: typeof providerId) => {
    void selectProvider(id).then(changed => {
      if (!changed) setTurnError('Could not switch providers. Try again when the current request has finished.');
      else { chat.clearError(); setTurnError(undefined); }
    }).catch(() => setSaveError(true));
  };
  const remove = (threadId: string) => {
    if (inFlight.current) return;
    void deleteThread(threadId).then(() => { if (threadId === id) onOpen(); }).catch(() => setSaveError(true));
  };
  const send = (value: string) => { if (value.trim()) void run(value.trim()); };
  const newChat = () => { if (!inFlight.current) onOpen(); };
  const notice = error ? (Object.values(failures).some(value => value === error.message) ? error.message : errorKey(error, providerId === 'codex' ? 'codexBackend' : 'response')) : turnError;

  return (
    <div className="flex h-dvh min-h-0 flex-col overflow-hidden bg-surface-default-primary text-content-default-primary">
      <header className="shrink-0 border-b border-border-default-secondary">
        <div className="flex h-12 items-center gap-1.5 px-2.5">
          <BrandMark size={26} />
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            <span className="truncate text-[13px] font-bold tracking-tight">{t('AI Mail Agent')}</span>
          </div>
          <div className="flex items-center gap-0.5">
            <LanguageMenu />
            <ThemeMenu />
            <Tooltip content={t('History')}>
              <Button type="button" variant="ghost" size="icon-sm" onClick={() => setHistoryOpen(true)} aria-label={t('History')}>
                <HistoryIcon />
              </Button>
            </Tooltip>
            <Tooltip content={t('New chat')}>
              <Button type="button" variant="ghost" size="icon-sm" onClick={newChat} disabled={busy} aria-label={t('New chat')}>
                <Plus />
              </Button>
            </Tooltip>
          </div>
        </div>
        {readiness.ready || needsCodexModel ? (
          <div className="flex items-center gap-2 px-2.5 pb-2.5">
            <ModelPicker key={providerId} providerId={providerId} modelId={profile.model} catalog={profile.catalog} disabled={busy || providerBusy}
              onSelectModel={pick} onSelectProvider={switchProvider} />
            <Tooltip content={t('Settings')}>
              <Button type="button" variant="ghost" size="icon-sm" onClick={() => openOptionsAt(providerId)} aria-label={t('Settings')}>
                <Settings2 />
              </Button>
            </Tooltip>
          </div>
        ) : null}
        {exchangeReady ? <div className="px-2.5 pb-2.5"><MailboxStatus compact server={state.exchange} /></div> : null}
      </header>

      <h1 className="sr-only">{t('AI Mail Agent')}</h1>
      {!exchangeReady ? (
        <main className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 p-5 text-center">
          <h2 className="text-lg font-bold">{t('Connect your mailbox')}</h2>
          <p className="text-sm text-content-default-secondary">{t(state.exchange ? failures.access : failures.configure)}</p>
          <Button variant="primary" onClick={() => openOptionsAt('exchange')}>{t('Set up Exchange')}</Button>
        </main>
      ) : !readiness.ready && !showCodexRecovery && !messages.length ? (
        <main className="min-h-0 flex-1"><ConnectCard /></main>
      ) : (
        <>
          <main className="relative min-h-0 flex-1">
            <div ref={scrollRef} onScroll={() => {
              const el = scrollRef.current;
              if (!el) return;
              const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 64;
              stickToBottom.current = nearBottom;
              setAtBottom(nearBottom);
            }} className="thin-scrollbar h-full overflow-x-hidden overflow-y-auto overscroll-contain" role="log" aria-label={t('Chat history')} aria-live="polite" aria-relevant="additions text">
              {!messages.length ? (readiness.ready ? <EmptyState onSuggestion={send} disabled={busy || providerBusy} /> : null) : (
                <div className="w-full space-y-5 px-3 py-4 sm:px-4" dir={dir}>
                  {messages.map((message, index) => {
                    const isLast = index === messages.length - 1;
                    const live = streaming && isLast && message.role === 'assistant';
                    const canAnswer = isLast && !busy && !providerBusy && readiness.ready;
                    const display = displayMessage(message, live, initial?.updatedAt ?? 0, t, canAnswer, canAnswer &&
                      sameDestination, state.exchange?.revision, toolTitles);
                    if (!display.parts.length && !live) return null;
                    return <Message key={message.id} message={display} streaming={live} isLast={isLast}
                      onApprove={(messageId, approvalId) => void run(undefined, { messageId, approvalId, approved: true })}
                      onDeny={(messageId, approvalId) => void run(undefined, { messageId, approvalId, approved: false })}
                      onRetry={canAnswer && !pending.length && retryable ? () => void run() : undefined} />;
                  })}
                  {busy && last?.role === 'user' ? (
                    <div className="flex items-center gap-2.5 text-[12px] text-content-default-secondary" role="status">
                      <span className="skeleton-shimmer h-2 w-24 rounded-full" /><span>{t('Thinking…')}</span>
                    </div>
                  ) : null}
                  {notice ? (
                    <div className="flex items-start gap-2 rounded-lg bg-surface-negative-secondary p-3 text-xs text-content-negative-on-secondary" role="alert">
                      <AlertTriangle className="size-4 shrink-0" aria-hidden="true" />
                      <span className="flex-1">{t(notice)}</span>
                       {last && readiness.ready && !busy && !pending.length && retryable ? <Button type="button" size="sm" variant="ghost" onClick={() => void run()}>{t('Retry')}</Button> : null}
                    </div>
                  ) : null}
                  {!busy && !notice && last?.role === 'user' && readiness.ready ? (
                    <Button type="button" size="sm" variant="ghost" onClick={() => void run()} disabled={providerBusy}>{t('Regenerate response')}</Button>
                  ) : null}
                </div>
              )}
            </div>
            {!atBottom && messages.length ? (
              <button type="button" onClick={scrollToLatest} aria-label={t('Scroll to latest')}
                className="absolute bottom-3 left-1/2 flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border-default-secondary bg-surface-default-primary text-content-default-secondary hover:text-content-default-primary">
                <ArrowDown className="size-4" aria-hidden="true" />
              </button>
            ) : null}
          </main>
          {notice && !messages.length ? <p role="alert" className="px-3 py-2 text-xs text-content-negative-primary">{t(notice)}</p> : null}
          {readiness.ready ? <ChatComposer value={draft} onChange={setDraft} onSend={() => send(draft)} onStop={() => void stop()}
            streaming={streaming} disabled={busy || providerBusy || pending.length > 0} usedTokens={usage.context} contextWindow={contextWindow}
            modelName={model?.name ?? profile.model} totalTokens={usage.totalTokens} reportedCost={usage.reportedCost} /> : (
            showCodexRecovery ? (
              <div className="space-y-2 border-t border-border-default-secondary p-3 text-xs">
                <p className="font-medium text-content-positive-primary">{t('Authorized with OpenAI')}</p>
                <p className="text-content-default-secondary" role={codexModel.error ? 'alert' : 'status'}>
                  {t(selectedCodexAuthorized
                    ? !profile.hostAccess ? 'Allow provider site access to continue.'
                      : codexModel.error ?? 'Loading models…'
                    : 'Switch to your authorized Codex account to continue.')}
                </p>
                <div className="flex flex-wrap gap-2">
                  {!selectedCodexAuthorized ? (
                    <Button type="button" size="sm" variant="primary" disabled={providerBusy} onClick={() => switchProvider('codex')}>
                      {t('Use OpenAI Codex')}
                    </Button>
                  ) : null}
                  {needsCodexModel && codexModel.error ? (
                    <Button type="button" size="sm" variant="soft" disabled={providerBusy} onClick={codexModel.retry}>
                      {t('Retry models')}
                    </Button>
                  ) : null}
                  <Button type="button" size="sm" variant="outline" onClick={() => openOptionsAt('codex')}>
                    {t('Manage providers')}
                  </Button>
                </div>
              </div>
            ) : <div className="flex items-center gap-2 border-t border-border-default-secondary p-3 text-xs">
              <span className="flex-1">{t('Connect a provider to continue this conversation.')}</span>
              <Button type="button" size="sm" variant="outline" onClick={() => openOptionsAt(providerId)}>{t('Manage providers')}</Button>
            </div>
          )}
        </>
      )}
      {saveError || historyError ? <p className="px-3 py-2 text-xs text-content-negative-primary" role="alert">{t('Could not save or load local data. Try again.')}</p> : null}
      <HistorySheet open={historyOpen} onOpenChange={setHistoryOpen} threads={threads} activeThreadId={messages.length ? id : null}
        onSelect={threadId => { if (!inFlight.current && threadId !== id) onOpen(threads.find(thread => thread.id === threadId)); }}
        onNewChat={newChat} onDelete={remove} disabled={busy} />
    </div>
  );
}
