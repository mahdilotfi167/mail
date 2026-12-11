import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUp,
  ChevronDown,
  Cloud,
  HardDrive,
  History,
  MoreHorizontal,
  Plus,
  RefreshCw,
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
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Textarea } from '@/components/ui/input';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Tooltip } from '@/components/ui/tooltip';
import { ChatMessage } from '@/components/ai/chat-message';
import { ProviderChip } from '@/components/ai/provider-chip';
import { ContextMeter } from '@/components/ai/tool-line';
import { EmptyState } from '@/components/states/empty-state';
import { BannerStack } from '@/components/states/banners';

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
  const [sending, setSending] = useState(false);
  const [hiddenCount, setHiddenCount] = useState(0);
  const [contextOpen, setContextOpen] = useState(Boolean(route.name === 'mail' && route.conversationId));
  const [showHistory, setShowHistory] = useState(full);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (thread) return;
    setThread(bootstrap.data?.agent.activeThread);
  }, [bootstrap.data?.agent.activeThread, thread]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight });
  }, [thread?.messages.length]);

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

  const suggestions = messageOpen
    ? ['Summarize this', 'Draft a reply', 'Translate this email', 'Find related mail']
    : ['Summarize unread', 'What needs my reply?', 'What’s on my calendar today?', 'Find attachments from last week'];

  const send = async (value = text) => {
    const trimmed = value.trim();
    if (!trimmed || sending) return;
    setText('');
    setSending(true);
    setHiddenCount(0);
    try {
      const response = await actions.send.mutateAsync({ threadId: thread?.id, text: trimmed, context: messageOpen ? {} : undefined });
      setThread(response.thread);
      setHiddenCount(response.redactions?.hidden ?? 0);
      if (response.pendingApproval) setPendingApproval(response.pendingApproval);
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    } finally {
      setSending(false);
    }
  };

  const startNew = async () => {
    try {
      const response = await actions.newThread.mutateAsync();
      setThread(response.thread);
      setText('');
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

  const chooseThread = async (threadId: string) => {
    navigate(`/agent/${threadId}`);
    const found = bootstrap.data?.agent.threads.find((item) => item.id === threadId);
    if (found) setThread(found);
  };

  const panel = (
    <aside
      aria-label={t('Assistant')}
      data-agent-panel
      className={cn(
        'flex h-full min-h-0 flex-col border-s border-border-default-secondary bg-surface-default-primary',
        overlay && 'absolute inset-y-0 end-0 z-40 shadow-dialog',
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
      <div className="flex min-h-0 flex-1">
        {showHistory ? (
          <div className="w-60 shrink-0 overflow-y-auto border-e border-border-default-secondary p-2">
            <div className="mb-1 px-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{t('History')}</div>
            {(bootstrap.data?.agent.threads ?? []).map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => void chooseThread(item.id)}
                className={cn('flex w-full flex-col gap-0.5 rounded-md px-2 py-1.5 text-start hover:bg-surface-hover', item.id === thread?.id && 'bg-surface-selected')}
              >
                <span className="w-full truncate text-sm">{item.title}</span>
                <span className="text-2xs text-content-default-secondary">{new Date(item.updatedAt).toLocaleDateString()}</span>
              </button>
            ))}
            <Button variant="ghost" size="sm" className="mt-2 w-full justify-start" onClick={() => void startNew()}><Plus className="size-3.5" /> {t('New chat')}</Button>
          </div>
        ) : null}

        <div className="flex min-w-0 flex-1 flex-col">
          <div ref={scrollRef} className={cn('min-h-0 flex-1 overflow-y-auto px-3 py-3', full && 'mx-auto w-full max-w-[760px]')}>
            {!thread || thread.messages.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center">
                <div className="mb-2 flex size-16 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
                  <Sparkles className="size-8" aria-hidden="true" />
                </div>
                <h2 className="text-lg font-medium">{t('Ask about your mail')}</h2>
                <p className="mt-1 max-w-[280px] text-center text-sm text-content-default-secondary">{messageOpen ? t('This email') : t('Your inbox is empty.')}</p>
                <div className="mt-4 flex flex-wrap justify-center gap-1.5">
                  {suggestions.map((suggestion) => (
                    <button key={suggestion} type="button" onClick={() => void send(t(suggestion))} className="inline-flex h-7 items-center gap-1 rounded-full border border-border-default-secondary bg-surface-default-primary px-2.5 text-xs hover:bg-surface-hover">
                      <Sparkles className="size-3 text-content-ai-primary" /> {t(suggestion)}
                    </button>
                  ))}
                </div>
              </div>
            ) : (
              <div className="space-y-3">
                {thread.messages.map((message, messageIndex) => (
                  <ChatMessage
                    key={`${message.id}-${messageIndex}`}
                    message={message}
                    approvalState={pendingApproval ? 'pending' : message.parts.some((part) => part.type === 'approval') ? 'approved' : undefined}
                    onApprovalReview={() => void reviewApproval()}
                  />
                ))}
                {sending ? (
                  <div className="flex items-center gap-2 text-xs text-content-default-secondary"><RefreshCw className="size-3.5 animate-spin" /> {t('Thinking…')}</div>
                ) : null}
              </div>
            )}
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
                  if (event.key === 'Enter' && !event.shiftKey) {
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
                  <Button variant="ghost" size="sm" onClick={() => thread && void actions.stop.mutateAsync(thread.id)}><StopCircle className="size-4" /> {t('Stop')}</Button>
                ) : (
                  <Button variant="primary" size="icon" className="size-7 rounded-lg" disabled={!text.trim()} onClick={() => void send()} aria-label={t('Send')}><ArrowUp className="size-4" /></Button>
                )}
              </div>
            </div>
            <div className="mt-1.5 flex items-center justify-between">
              <ContextMeter used={12_400} total={128_000} />
              <ProviderChip provider={provider} compact />
            </div>
          </div>
        </div>
      </div>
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
