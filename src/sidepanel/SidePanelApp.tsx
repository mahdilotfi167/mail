import {
  ArrowDown,
  History as HistoryIcon,
  Plus,
  Settings2,
} from 'lucide-react';
import {
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react';
import { providerReadiness, useDemoStore } from '@/demo/store';
import {
  MAIL,
  MODELS,
  createApprovalOutcome,
  createInitialThreads,
  createReplyPlan,
  contextUsageFor,
  findModel,
} from '@/demo/mock-data';
import type {
  ChatMessage,
  ChatThread,
  ToolCall,
} from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { openOptionsAt } from '@/lib/navigation';
import { BrandMark } from '@/components/brand/brand-mark';
import { Button } from '@/components/ui/button';
import { Tooltip } from '@/components/ui/tooltip';
import { useToast } from '@/components/ui/toast';
import { HistorySheet } from '@/components/ai/history-sheet';
import { EmptyState } from '@/components/ai/empty-state';
import { ConnectCard } from '@/components/ai/connect-card';
import { ChatComposer } from '@/components/ai/chat-composer';
import { Message } from '@/components/ai/message';
import { ModelPicker } from '@/components/ai/model-picker';
import { LanguageMenu } from '@/components/app/language-menu';
import { ThemeMenu } from '@/components/app/theme-menu';
import { OwaStatusBadge } from '@/components/app/owa-status';

const THREADS_KEY = 'owaagent:threads:v1';
const ACTIVE_THREAD_KEY = 'owaagent:active-thread:v1';

function makeId(prefix: string): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
    return `${prefix}-${crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
}

function readStoredThreads(): ChatThread[] {
  try {
    const raw = localStorage.getItem(THREADS_KEY);
    if (raw === null) return createInitialThreads();
    const parsed = JSON.parse(raw) as ChatThread[];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return createInitialThreads();
  }
}

function readStoredActive(): string | null | undefined {
  try {
    const raw = localStorage.getItem(ACTIVE_THREAD_KEY);
    if (raw === null) return undefined;
    return raw || null;
  } catch {
    return undefined;
  }
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function patchMessage(
  threads: ChatThread[],
  threadId: string,
  messageId: string,
  updater: (message: ChatMessage) => ChatMessage,
): ChatThread[] {
  return threads.map((thread) => {
    if (thread.id !== threadId) return thread;
    return {
      ...thread,
      updatedAt: Date.now(),
      messages: thread.messages.map((message) =>
        message.id === messageId ? updater(message) : message,
      ),
    };
  });
}

function withUserMessage(thread: ChatThread, message: ChatMessage): ChatThread {
  const firstText = message.parts.find((part) => part.type === 'text');
  return {
    ...thread,
    title:
      thread.messages.length === 0 && firstText?.type === 'text'
        ? firstText.text.slice(0, 52)
        : thread.title,
    updatedAt: Date.now(),
    messages: [...thread.messages, message],
  };
}

export function SidePanelApp() {
  const { t, language, dir } = useI18n();
  const { state, selectedProfile, updateProfile } = useDemoStore();
  const { toast } = useToast();
  const readiness = providerReadiness(state, state.selectedProvider);
  const model = findModel(state.selectedProvider, selectedProfile.model);
  const contextWindow = model?.contextWindow ?? 200_000;

  const [threads, setThreads] = useState<ChatThread[]>(readStoredThreads);
  const [activeThreadId, setActiveThreadId] = useState<string | null>(() => {
    const stored = readStoredActive();
    if (stored !== undefined) return stored;
    return readStoredThreads()[0]?.id ?? null;
  });
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [attachCurrent, setAttachCurrent] = useState(true);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [streamingThreadId, setStreamingThreadId] = useState<string | null>(null);
  const [streamingMessageId, setStreamingMessageId] = useState<string | null>(null);
  const [atBottom, setAtBottom] = useState(true);

  const scrollRef = useRef<HTMLDivElement>(null);
  const stickToBottom = useRef(true);
  const runCounter = useRef(0);
  const activeRun = useRef<{
    threadId: string;
    messageId: string;
    runId: number;
  } | null>(null);
  const resolvedApprovals = useRef(new Set<string>());
  const timers = useRef(new Set<number>());

  const activeThread =
    threads.find((thread) => thread.id === activeThreadId) ?? null;
  const draftKey = activeThreadId ?? '__new__';
  const draft = drafts[draftKey] ?? '';
  const usedTokens = contextUsageFor(activeThread);
  const isStreaming = Boolean(streamingThreadId);

  const schedule = useCallback((callback: () => void, delay: number) => {
    const timer = window.setTimeout(() => {
      timers.current.delete(timer);
      callback();
    }, delay);
    timers.current.add(timer);
    return timer;
  }, []);

  useEffect(() => {
    const currentTimers = timers.current;
    return () => {
      runCounter.current += 1;
      for (const timer of currentTimers.values()) window.clearTimeout(timer);
    };
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      try {
        localStorage.setItem(THREADS_KEY, JSON.stringify(threads));
      } catch {
        /* ignore */
      }
    }, 260);
    return () => window.clearTimeout(timer);
  }, [threads]);

  useEffect(() => {
    try {
      localStorage.setItem(ACTIVE_THREAD_KEY, activeThreadId ?? '');
    } catch {
      /* ignore */
    }
  }, [activeThreadId]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key !== THREADS_KEY) return;
      runCounter.current += 1;
      activeRun.current = null;
      setStreamingThreadId(null);
      setStreamingMessageId(null);
      setThreads(readStoredThreads());
      setActiveThreadId((current) => {
        const next = readStoredThreads();
        return next.some((thread) => thread.id === current) ? current : null;
      });
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !stickToBottom.current) return;
    el.scrollTop = el.scrollHeight;
  }, [activeThread, activeThreadId]);

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 64;
    stickToBottom.current = nearBottom;
    setAtBottom(nearBottom);
  };

  const scrollToLatest = () => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
    stickToBottom.current = true;
    setAtBottom(true);
  };

  const stopStreaming = useCallback(() => {
    const run = activeRun.current;
    if (!run) return;
    runCounter.current += 1;
    activeRun.current = null;
    setStreamingThreadId(null);
    setStreamingMessageId(null);
    setThreads((current) =>
      patchMessage(current, run.threadId, run.messageId, (message) => ({
        ...message,
        status: 'complete',
        parts: message.parts.map((part) =>
          part.type === 'tools'
            ? {
                ...part,
                tools: part.tools.map((tool) =>
                  tool.status === 'running'
                    ? {
                        ...tool,
                        status: 'error' as const,
                        error: 'Stopped by the user.',
                      }
                    : tool,
                ),
              }
            : part,
        ),
      })),
    );
  }, []);

  const runAgent = useCallback(
    async (threadId: string, prompt: string) => {
      const runId = ++runCounter.current;
      const assistantId = makeId('msg');
      const assistant: ChatMessage = {
        id: assistantId,
        role: 'assistant',
        status: 'streaming',
        createdAt: Date.now(),
        parts: [],
      };

      activeRun.current = { threadId, messageId: assistantId, runId };
      setStreamingThreadId(threadId);
      setStreamingMessageId(assistantId);

      const plan = createReplyPlan(prompt, language);

      setThreads((current) => {
        if (!current.some((thread) => thread.id === threadId)) {
          const base: ChatThread = {
            id: threadId,
            title: prompt.slice(0, 52),
            updatedAt: Date.now(),
            messages: [],
          };
          return [
            ...current,
            {
              ...base,
              updatedAt: Date.now(),
              messages: [assistant],
            },
          ];
        }
        return current.map((thread) =>
          thread.id === threadId
            ? {
                ...thread,
                updatedAt: Date.now(),
                messages: [...thread.messages, assistant],
              }
            : thread,
        );
      });

      const alive = () => runCounter.current === runId;

      await pause(450);
      if (!alive()) return;

      setThreads((current) =>
        patchMessage(current, threadId, assistantId, (message) => ({
          ...message,
          parts: [
            ...message.parts,
            {
              type: 'reasoning',
              text: plan.reasoning,
              seconds: plan.reasoning.length > 140 ? 6 : 3,
            },
          ],
        })),
      );

      await pause(450);
      if (!alive()) return;

      const runningTools = plan.tools.map((tool) => ({
        ...tool,
        status: 'running' as const,
        duration: undefined,
      }));

      setThreads((current) =>
        patchMessage(current, threadId, assistantId, (message) => ({
          ...message,
          parts: [...message.parts, { type: 'tools', tools: runningTools }],
        })),
      );

      await pause(950);
      if (!alive()) return;

      setThreads((current) =>
        patchMessage(current, threadId, assistantId, (message) => ({
          ...message,
          parts: message.parts.map((part) =>
            part.type === 'tools'
              ? {
                  ...part,
                  tools: plan.tools.map((tool) => ({
                    ...tool,
                    status: 'completed' as const,
                  })),
                }
              : part,
          ),
        })),
      );

      await pause(280);
      if (!alive()) return;

      setThreads((current) =>
        patchMessage(current, threadId, assistantId, (message) => ({
          ...message,
          parts: [...message.parts, { type: 'text', text: '' }],
        })),
      );

      const chunks = plan.text.split(/(\s+)/).filter(Boolean);
      let acc = '';
      for (let index = 0; index < chunks.length; index += 2) {
        if (!alive()) return;
        acc += chunks.slice(index, index + 2).join('');
        const snapshot = acc;
        setThreads((current) =>
          patchMessage(current, threadId, assistantId, (message) => ({
            ...message,
            parts: message.parts.map((part) =>
              part.type === 'text' ? { ...part, text: snapshot } : part,
            ),
          })),
        );
        await pause(18);
      }

      if (!alive()) return;

      setThreads((current) =>
        patchMessage(current, threadId, assistantId, (message) => {
          const withApproval = plan.approval
            ? [
                ...message.parts,
                {
                  type: 'approval' as const,
                  approval: {
                    ...plan.approval,
                    id: makeId('approval'),
                    status: 'pending' as const,
                  },
                },
              ]
            : message.parts;
          return {
            ...message,
            status: 'complete',
            citations: plan.citations,
            parts: withApproval,
          };
        }),
      );

      activeRun.current = null;
      setStreamingThreadId(null);
      setStreamingMessageId(null);
    },
    [language],
  );

  const sendMessage = useCallback(
    (rawPrompt?: string) => {
      const prompt = (rawPrompt ?? draft).trim();
      if (!prompt || isStreaming) return;

      setDrafts((current) => ({ ...current, [draftKey]: '' }));

      const threadId = activeThreadId ?? makeId('thread');
      const userMessage: ChatMessage = {
        id: makeId('msg'),
        role: 'user',
        status: 'complete',
        createdAt: Date.now(),
        parts: [{ type: 'text', text: prompt }],
      };

      setThreads((current) => {
        const existing = current.find((thread) => thread.id === threadId);
        if (existing) {
          return current.map((thread) =>
            thread.id === threadId
              ? withUserMessage(existing, userMessage)
              : thread,
          );
        }
        const nextThread: ChatThread = {
          id: threadId,
          title: prompt.slice(0, 52),
          updatedAt: Date.now(),
          messages: [userMessage],
        };
        return [...current, nextThread];
      });

      setActiveThreadId(threadId);
      stickToBottom.current = true;
      setAtBottom(true);
      schedule(() => {
        void runAgent(threadId, prompt);
      }, 320);
    },
    [
      activeThreadId,
      draft,
      draftKey,
      isStreaming,
      runAgent,
      schedule,
    ],
  );

  const newChat = () => {
    stopStreaming();
    setActiveThreadId(null);
    setDrafts((current) => ({ ...current, __new__: '' }));
  };

  const selectThread = (id: string) => {
    stopStreaming();
    setActiveThreadId(id);
    stickToBottom.current = true;
    setAtBottom(true);
  };

  const deleteThread = (id: string) => {
    if (streamingThreadId === id) stopStreaming();
    setThreads((current) => current.filter((thread) => thread.id !== id));
    setActiveThreadId((current) => (current === id ? null : current));
  };

  const resolveApproval = (
    messageId: string,
    approvalId: string,
    approved: boolean,
  ) => {
    const thread = threads.find((item) => item.id === activeThreadId);
    if (!thread || resolvedApprovals.current.has(approvalId)) return;
    const message = thread.messages.find((item) => item.id === messageId);
    const part = message?.parts.find(
      (item) => item.type === 'approval' && item.approval.id === approvalId,
    );
    if (!part || part.type !== 'approval') return;
    if (part.approval.status !== 'pending') return;

    resolvedApprovals.current.add(approvalId);
    const approval = part.approval;

    setThreads((current) =>
      current.map((item) =>
        item.id !== thread.id
          ? item
          : {
              ...item,
              updatedAt: Date.now(),
              messages: item.messages.map((entry) =>
                entry.id !== messageId
                  ? entry
                  : {
                      ...entry,
                      parts: entry.parts.map((entryPart) =>
                        entryPart.type === 'approval' &&
                        entryPart.approval.id === approvalId
                          ? {
                              ...entryPart,
                              approval: {
                                ...entryPart.approval,
                                status: approved ? 'approved' : 'denied',
                              },
                            }
                          : entryPart,
                      ),
                    },
              ),
            },
      ),
    );

    toast({
      title: approved ? t('Approval recorded') : t('Denial recorded'),
      tone: approved ? 'positive' : 'info',
    });

    schedule(() => {
      const lastUserMessage = [...thread.messages]
        .reverse()
        .find((message) => message.role === 'user');
      const lastUserPart = lastUserMessage?.parts.find(
        (part) => part.type === 'text',
      );
      const lastUserText =
        lastUserPart?.type === 'text' ? lastUserPart.text : '';
      const explicitPersian = /\bpersian\b|فارسی/i.test(lastUserText);
      const explicitEnglish = /\benglish\b|انگلیسی/i.test(lastUserText);
      const outcomeLanguage: 'en' | 'fa' = explicitPersian
        ? 'fa'
        : explicitEnglish
          ? 'en'
          : lastUserText
            ? detectDirection(lastUserText) === 'rtl'
              ? 'fa'
              : 'en'
            : language;
      const outcome = createApprovalOutcome(approval, approved, outcomeLanguage);
      const outcomeMessage: ChatMessage = {
        id: makeId('msg'),
        role: 'assistant',
        status: 'complete',
        createdAt: Date.now(),
        parts: approved
          ? [
              { type: 'tools', tools: [outcome.tool] },
              { type: 'text', text: outcome.text },
            ]
          : [{ type: 'text', text: outcome.text }],
      };
      setThreads((current) =>
        current.map((item) =>
          item.id !== thread.id
            ? item
            : {
                ...item,
                updatedAt: Date.now(),
                messages: [...item.messages, outcomeMessage],
              },
        ),
      );
    }, 600);
  };

  const regenerate = (messageId: string) => {
    if (!activeThread) return;
    const index = activeThread.messages.findIndex(
      (message) => message.id === messageId,
    );
    if (index < 0) return;
    const userMessage = [...activeThread.messages.slice(0, index)]
      .reverse()
      .find((message) => message.role === 'user');
    const promptPart = userMessage?.parts.find((part) => part.type === 'text');
    if (!promptPart || promptPart.type !== 'text') return;

    stopStreaming();
    setThreads((current) =>
      current.map((thread) =>
        thread.id !== activeThread.id
          ? thread
          : {
              ...thread,
              updatedAt: Date.now(),
              messages: thread.messages.slice(0, index),
            },
      ),
    );
    schedule(() => {
      void runAgent(activeThread.id, promptPart.text);
    }, 260);
  };

  const retryTool = (tool: ToolCall) => {
    const threadId = activeThreadId;
    if (!threadId) return;
    setThreads((current) =>
      current.map((thread) =>
        thread.id !== threadId
          ? thread
          : {
              ...thread,
              messages: thread.messages.map((message) => ({
                ...message,
                parts: message.parts.map((part) =>
                  part.type === 'tools'
                    ? {
                        ...part,
                        tools: part.tools.map((entry) =>
                          entry.id === tool.id
                            ? { ...entry, status: 'running', error: undefined }
                            : entry,
                        ),
                      }
                    : part,
                ),
              })),
            },
      ),
    );
    schedule(() => {
      setThreads((current) =>
        current.map((thread) =>
          thread.id !== threadId
            ? thread
            : {
                ...thread,
                messages: thread.messages.map((message) => ({
                  ...message,
                  parts: message.parts.map((part) =>
                    part.type === 'tools'
                      ? {
                          ...part,
                          tools: part.tools.map((entry) =>
                            entry.id === tool.id
                              ? {
                                  ...entry,
                                  status: 'completed',
                                  duration: '0.9s',
                                  error: undefined,
                                }
                              : entry,
                          ),
                        }
                      : part,
                  ),
                })),
              },
        ),
      );
    }, 850);
  };

  const selectModel = (modelId: string) => {
    updateProfile(state.selectedProvider, { model: modelId });
  };

  const showEmpty = !activeThread || activeThread.messages.length === 0;
  const availableModels = MODELS[state.selectedProvider];

  return (
    <div className="flex h-dvh min-h-0 flex-col overflow-hidden bg-surface-default-primary text-content-default-primary">
      <header className="shrink-0 border-b border-border-default-secondary">
        <div className="flex h-12 items-center gap-1.5 px-2.5">
          <BrandMark size={26} />
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            <span className="hidden truncate text-[13px] font-bold tracking-tight min-[360px]:inline">
              {t('AI Mail Agent')}
            </span>
            <OwaStatusBadge />
          </div>
          <div className="flex items-center gap-0.5">
            <LanguageMenu />
            <ThemeMenu />
            <Tooltip content={t('History')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => setHistoryOpen(true)}
                aria-label={t('History')}
              >
                <HistoryIcon />
              </Button>
            </Tooltip>
            <Tooltip content={t('New chat')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={newChat}
                aria-label={t('New chat')}
              >
                <Plus />
              </Button>
            </Tooltip>
          </div>
        </div>

        {readiness.ready ? (
          <div className="flex items-center gap-2 px-2.5 pb-2.5">
            <ModelPicker
              providerId={state.selectedProvider}
              modelId={selectedProfile.model}
              onSelectModel={selectModel}
            />
            <Tooltip content={t('Settings')}>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => openOptionsAt(state.selectedProvider)}
                aria-label={t('Settings')}
              >
                <Settings2 />
              </Button>
            </Tooltip>
          </div>
        ) : null}
      </header>

      <h1 className="sr-only">{t('AI Mail Agent')}</h1>

      {!readiness.ready ? (
        <main className="min-h-0 flex-1">
          <ConnectCard />
        </main>
      ) : (
        <>
          <main className="relative min-h-0 flex-1">
            <div
              ref={scrollRef}
              onScroll={onScroll}
              className="thin-scrollbar h-full overflow-y-auto overscroll-contain"
              role="log"
              aria-label={t('Chat history')}
              aria-live="polite"
              aria-relevant="additions text"
            >
              {showEmpty ? (
                <EmptyState onSuggestion={(prompt) => sendMessage(prompt)} />
              ) : (
                <div
                  className="w-full space-y-5 px-3 py-4 sm:px-4"
                  dir={dir}
                >
                  {activeThread.messages.map((message, index) => (
                    <Message
                      key={message.id}
                      message={message}
                      streaming={
                        streamingThreadId === activeThread.id &&
                        streamingMessageId === message.id
                      }
                      isLast={index === activeThread.messages.length - 1}
                      onRetry={
                        index === activeThread.messages.length - 1 &&
                        message.role === 'assistant'
                          ? () => regenerate(message.id)
                          : undefined
                      }
                      onApprove={(messageId, approvalId) =>
                        resolveApproval(messageId, approvalId, true)
                      }
                      onDeny={(messageId, approvalId) =>
                        resolveApproval(messageId, approvalId, false)
                      }
                      onToolRetry={retryTool}
                    />
                  ))}
                  {isStreaming &&
                  activeThread.messages[activeThread.messages.length - 1]?.role ===
                    'user' ? (
                    <div className="flex items-center gap-2.5 text-[12px] text-content-default-secondary">
                      <span className="skeleton-shimmer h-2 w-24 rounded-full" />
                      <span>{t('Thinking…')}</span>
                    </div>
                  ) : null}
                </div>
              )}
            </div>

            {!atBottom && !showEmpty ? (
              <button
                type="button"
                onClick={scrollToLatest}
                aria-label={t('Scroll to latest')}
                className="absolute bottom-3 left-1/2 flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border-default-secondary bg-surface-default-primary text-content-default-secondary transition-colors hover:text-content-default-primary"
              >
                <ArrowDown className="size-4" aria-hidden="true" />
              </button>
            ) : null}
          </main>

          <ChatComposer
            value={draft}
            onChange={(value) =>
              setDrafts((current) => ({ ...current, [draftKey]: value }))
            }
            onSend={() => sendMessage()}
            onStop={stopStreaming}
            streaming={isStreaming}
            attachCurrent={attachCurrent}
            onToggleAttach={() => setAttachCurrent((value) => !value)}
            currentMail={MAIL.sara!}
            usedTokens={usedTokens}
            contextWindow={contextWindow}
            modelName={model?.name ?? availableModels[0]?.name ?? selectedProfile.model}
          />
        </>
      )}

      <HistorySheet
        open={historyOpen}
        onOpenChange={setHistoryOpen}
        threads={threads}
        activeThreadId={activeThreadId}
        onSelect={selectThread}
        onNewChat={newChat}
        onDelete={deleteThread}
      />
    </div>
  );
}
