import { useEffect, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  CheckCheck,
  ChevronDown,
  ListFilter,
  Loader2,
  MoreHorizontal,
  RefreshCw,
  Sparkles,
  ThumbsDown,
  ThumbsUp,
} from 'lucide-react';
import { mailCommand } from '@/api/client';
import type {
  TriageAction,
  TriageActionKind,
  TriageLabel,
  TriageResult,
} from '@/api/types';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useBootstrap } from '@/data/hooks';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Skeleton } from '@/components/ui/misc';
import { CategoryChip } from '@/components/ui/badge';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { isFocusedView, smartViewMeta } from '@/components/mail/smart-view-pill';
import { Tooltip } from '@/components/ui/tooltip';

const LABELS: TriageLabel[] = [
  'needs-reply',
  'waiting-reply',
  'needs-action',
  'fyi',
  'newsletter',
  'notification',
  'done',
];

const actionLabels: Record<TriageActionKind, { en: string; fa: string }> = {
  draft_reply: { en: 'Draft a reply', fa: 'تهیه پاسخ' },
  draft_followup: { en: 'Draft a follow-up', fa: 'تهیه پیگیری' },
  create_event: { en: 'Add to calendar', fa: 'افزودن به تقویم' },
  summarize: { en: 'Summarize', fa: 'خلاصه' },
  translate: { en: 'Translate', fa: 'ترجمه' },
  ask_about_attachment: { en: 'Ask about attachment', fa: 'پرسش دربارهٔ پیوست' },
  find_related: { en: 'Find related mail', fa: 'ایمیل‌های مرتبط' },
  create_rule: { en: 'Add a rule', fa: 'افزودن قانون' },
};

const actionPrompts: Record<TriageActionKind, { en: string; fa: string }> = {
  draft_reply: { en: 'Draft a reply to this conversation.', fa: 'به این گفت‌وگو پاسخ تهیه کن.' },
  draft_followup: { en: 'Draft a polite follow-up to this conversation.', fa: 'یک پیگیری مؤدبانه برای این گفت‌وگو تهیه کن.' },
  create_event: { en: 'Create a calendar event from this conversation.', fa: 'از این گفت‌وگو یک رویداد تقویمی بساز.' },
  summarize: { en: 'Summarize this conversation.', fa: 'این گفت‌وگو را خلاصه کن.' },
  translate: { en: 'Translate this conversation.', fa: 'این گفت‌وگو را ترجمه کن.' },
  ask_about_attachment: { en: 'What do the attachments in this conversation say?', fa: 'پیوست‌های این گفت‌وگو چه می‌گویند؟' },
  find_related: { en: 'Find mail related to this conversation.', fa: 'ایمیل‌های مرتبط با این گفت‌وگو را پیدا کن.' },
  create_rule: {
    en: "Create an inbox rule for emails like this one. If I haven't said what to do with them, ask me first.",
    fa: 'برای ایمیل‌هایی مانند این یک قانون صندوق ورودی بساز. اگر نگفته‌ام چه کاری انجام دهد، اول از من بپرس.',
  },
};

const errorCopy: Record<NonNullable<TriageResult['errorKind']>, string> = {
  auth: 'The provider rejected the sign-in.',
  rate: 'The provider rate limit was reached.',
  timeout: 'The model timed out.',
  invalid: 'The model answered in an unreadable way.',
  other: 'The model call failed.',
};

function actionName(kind: TriageActionKind, language: 'en' | 'fa'): string {
  return actionLabels[kind][language];
}

export function TriageCard({
  accountId,
  conversationId,
  triage,
  subject,
}: {
  accountId: string;
  conversationId: string;
  triage: TriageResult;
  subject?: string;
}) {
  const { t, language, number, time } = useI18n();
  const { settings } = useSettings();
  const { toast, setAgentOpen, setCurrentThreadId } = useApp();
  const bootstrap = useBootstrap();
  const client = useQueryClient();
  const [collapsed, setCollapsed] = useState(!isFocusedView(triage.view));
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [showDetails, setShowDetails] = useState(false);

  useEffect(() => {
    setCollapsed(triage.view ? !isFocusedView(triage.view) : false);
    setShowDetails(false);
  }, [conversationId]);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: ['conversation'] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
    void client.invalidateQueries({ queryKey: ['categories', accountId] });
  };

  const status = bootstrap.data?.triageStatus;
  const hasTriageModel = Boolean(status?.model) || Boolean(settings.triageModel);
  const modelName = triage.model ?? status?.model?.model;

  const runTriage = async (forceSummary: boolean) => {
    try {
      await mailCommand('triage_run', { accountId, conversationId, forceSummary });
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const changeView = async (view: TriageLabel | null) => {
    const previousView = triage.view;
    const previousSource = triage.viewSource;
    try {
      await mailCommand('triage_set_view', { conversationId, view });
      refresh();
      toast(t('Label changed'), {
        actionLabel: t('Undo'),
        action: () => {
          void mailCommand('triage_set_view', {
            conversationId,
            view: previousSource === 'user' ? previousView ?? null : null,
          }).then(refresh);
        },
      });
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const markDone = async (done: boolean) => {
    try {
      await mailCommand('triage_mark_done', { conversationId, done });
      refresh();
      toast(done ? t('Marked as done') : t('Conversation reopened'), {
        actionLabel: t('Undo'),
        action: () => {
          void mailCommand('triage_mark_done', { conversationId, done: !done }).then(refresh);
        },
      });
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const decideCategory = async (name: string, decision: 'accept' | 'dismiss') => {
    try {
      await mailCommand('triage_category', { conversationId, name, decision });
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const startAction = async (action: TriageAction) => {
    if (busyAction) return;
    setBusyAction(action.id);
    window.setTimeout(() => setBusyAction((current) => (current === action.id ? null : current)), 600);
    const storageKey = `mailagent:triage-action:${conversationId}:${action.kind}`;
    let threadId: string | undefined;
    try {
      const raw = localStorage.getItem(storageKey);
      if (raw) {
        const parsed = JSON.parse(raw) as { threadId?: string; at?: number };
        if (parsed.threadId && parsed.at && Date.now() - parsed.at < 30 * 60_000) {
          threadId = parsed.threadId;
        }
      }
    } catch {
      /* ignore */
    }
    try {
      if (!threadId) {
        threadId = (await mailCommand('agent_new_thread', {})).thread.id;
        try {
          localStorage.setItem(storageKey, JSON.stringify({ threadId, at: Date.now() }));
        } catch {
          /* ignore */
        }
      }
      const prompt = actionPrompts[action.kind][language === 'fa' ? 'fa' : 'en'];
      await mailCommand('agent_send', {
        threadId,
        text: prompt,
        context: {
          items: [{ kind: 'conversation', id: conversationId, origin: 'triage' }],
          origin: {
            type: 'triage',
            conversationId,
            actionId: action.id,
            kind: action.kind,
            hint: action.hint,
          },
        },
      });
      void client.invalidateQueries({ queryKey: ['bootstrap'] });
      void client.invalidateQueries({ queryKey: ['agent'] });
      setAgentOpen(true);
      setCurrentThreadId(threadId);
      window.dispatchEvent(new CustomEvent('mailagent:open-thread', { detail: threadId }));
    } catch (error) {
      setBusyAction(null);
      toast(error instanceof Error ? error.message : t('Something went wrong.'), {
        tone: 'negative',
        actionLabel: t('Try again'),
        action: () => void startAction(action),
      });
    }
  };

  if (triage.status === 'pending') {
    return (
      <section aria-label={t('AI summary')} className="rounded-xl border border-border-ai bg-surface-ai-secondary p-3">
        <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-content-ai-primary">
          <Sparkles className="size-3.5" aria-hidden="true" /> {t('AI summary')}
        </div>
        <div className="space-y-1.5 py-1">
          <Skeleton className="h-3.5 w-11/12" />
          <Skeleton className="h-3.5 w-9/12" />
          <Skeleton className="h-3.5 w-7/12" />
        </div>
        <p className="mt-2 text-2xs text-content-default-secondary">{t('Reading the conversation…')}</p>
      </section>
    );
  }

  if (triage.status === 'failed') {
    const kind = triage.errorKind ?? 'other';
    return (
      <section aria-label={t('AI summary')} className="rounded-xl border border-content-negative-primary/35 bg-surface-negative-secondary/40 p-3">
        <div className="flex flex-wrap items-center gap-2 text-sm">
          <AlertCircle className="size-4 shrink-0 text-content-negative-primary" aria-hidden="true" />
          <span className="font-medium text-content-default-primary">{t("Couldn't summarize this conversation.")}</span>
          <Button size="sm" variant="outline" className="ms-auto" onClick={() => void runTriage(false)}>
            {t('Try again')}
          </Button>
        </div>
        <button type="button" className="mt-1 text-2xs text-content-default-secondary underline" onClick={() => setShowDetails((value) => !value)}>
          {t('Details')}
        </button>
        {showDetails ? (
          <p className="mt-1 text-xs text-content-default-secondary">{t(errorCopy[kind])}</p>
        ) : null}
      </section>
    );
  }

  if (triage.status === 'off' || !triage.view) {
    return (
      <section aria-label={t('AI summary')} className="rounded-xl border border-border-ai bg-surface-ai-secondary p-2">
        {hasTriageModel ? (
          <Button size="sm" variant="soft" onClick={() => void runTriage(true)}>
            <Sparkles className="size-3.5" /> {t('Summarize')}
          </Button>
        ) : (
          <Button size="sm" variant="soft" onClick={() => navigate('/settings/agent')}>
            <Sparkles className="size-3.5" /> {t('Choose a triage model')}
          </Button>
        )}
      </section>
    );
  }

  const view = triage.view;
  const meta = smartViewMeta[view];
  const ViewIcon = meta.icon;
  const done = Boolean(triage.done);
  const overdue = Boolean(triage.overdue && triage.waitingDays);
  const skipped = triage.summaryState === 'skipped';
  const missing = triage.summaryState === 'missing';
  const suggested = triage.categories.filter((category) => category.state === 'suggested');
  const applied = triage.categories.filter((category) => category.state === 'applied');
  const actions = useMemo(() => triage.actions.slice(0, 3), [triage.actions]);
  const labelText = overdue
    ? t('Waiting · {days} d', { days: number(triage.waitingDays ?? 0) })
    : t(meta.label);

  const labelMenu = (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label={t('Change label')}
          aria-description={triage.reason ? t('AI · {reason}', { reason: triage.reason }) : labelText}
          title={triage.reason ? t('AI · {reason}', { reason: triage.reason }) : labelText}
          className={cn(
            'inline-flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border px-2 text-xs font-medium',
            overdue
              ? 'border-border-warning-primary bg-surface-warning-secondary text-content-warning-on-secondary'
              : 'border-border-ai bg-surface-ai-secondary text-content-ai-primary',
          )}
        >
          <ViewIcon className="size-3.5" aria-hidden="true" />
          {labelText}
          <ChevronDown className="size-3" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-56">
        <DropdownMenuLabel>{t('Change label')}</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={view} onValueChange={(value) => void changeView(value as TriageLabel)}>
          {LABELS.map((label) => (
            <DropdownMenuRadioItem key={label} value={label}>
              {t(smartViewMeta[label].label)}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
        {triage.viewSource === 'user' ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => void changeView(null)}>{t("Use the AI's label")}</DropdownMenuItem>
          </>
        ) : null}
        <DropdownMenuSeparator />
        <DropdownMenuItem
          icon={<CheckCheck />}
          onSelect={() => void markDone(!done)}
        >
          {done ? t('Reopen') : t('Mark as done')}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );

  return (
    <aside
      aria-label={t('AI summary')}
      className="rounded-xl border border-border-ai bg-surface-ai-secondary p-3"
      data-triage-card
    >
      <header className="flex items-center gap-1.5">
        <Sparkles className="size-3.5 shrink-0 text-content-ai-primary" aria-hidden="true" />
        <span className="text-xs font-medium text-content-ai-primary">{t('AI summary')}</span>
        {modelName ? <span className="truncate text-2xs text-content-default-secondary">{modelName}</span> : null}
        {triage.updatedAt ? <span className="text-2xs text-content-default-secondary">· {time(triage.updatedAt)}</span> : null}
        <div className="ms-auto flex items-center gap-0.5">
          {skipped || missing ? (
            <Button size="sm" variant="ghost" className="h-6 px-1.5 text-2xs" onClick={() => void runTriage(true)}>
              {t('Summarize')}
            </Button>
          ) : null}
          <Tooltip content={t('Regenerate')}>
            <IconButton label={t('Regenerate')} size="sm" onClick={() => void runTriage(false)}>
              <RefreshCw />
            </IconButton>
          </Tooltip>
          {!done ? (
            <IconButton label={collapsed ? t('Expand') : t('Collapse')} size="sm" onClick={() => setCollapsed((value) => !value)}>
              <ChevronDown className={cn('transition-transform', collapsed && 'rotate-180')} />
            </IconButton>
          ) : null}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label={t('More')} size="sm">
                <MoreHorizontal />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem icon={<ThumbsUp />}>{t('Helpful')}</DropdownMenuItem>
              <DropdownMenuItem icon={<ThumbsDown />}>{t('Not helpful')}</DropdownMenuItem>
              <DropdownMenuItem icon={<AlertCircle />}>{t('Report a problem')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>

      {triage.status === 'stale' ? (
        <div className="mt-2 flex items-center gap-2 rounded-lg bg-surface-warning-secondary px-2 py-1 text-xs text-content-warning-on-secondary">
          <span>{t('Summary is out of date')}</span>
          <button
            type="button"
            onClick={() => void runTriage(false)}
            className="font-medium underline underline-offset-2"
          >
            {t('Update')}
          </button>
        </div>
      ) : null}

      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        {labelMenu}
        {done ? (
          <button type="button" onClick={() => void markDone(false)} className="text-xs text-content-brand-primary underline underline-offset-2">
            {t('Reopen')}
          </button>
        ) : null}
        {applied.map((category) => (
          <CategoryChip key={category.name} name={category.name} color={category.color} />
        ))}
        {suggested.map((category) => (
          <CategoryChip
            key={category.name}
            name={category.name}
            color={category.color}
            variant="suggested"
            onAccept={() => void decideCategory(category.name, 'accept')}
            onDismiss={() => void decideCategory(category.name, 'dismiss')}
          />
        ))}
      </div>

      {done ? null : collapsed ? (
        <div className="mt-1.5 flex min-w-0 items-center gap-2 text-xs text-content-default-secondary">
          {!skipped && triage.summary ? (
            <span className="min-w-0 flex-1 truncate" dir={detectDirection(triage.summary)}>
              <bdi>{triage.summary.split('\n')[0]}</bdi>
            </span>
          ) : (
            <span className="min-w-0 flex-1 truncate" dir={detectDirection(triage.actionNeeded ?? triage.reason ?? '')}>
              <bdi>{triage.actionNeeded ?? triage.reason}</bdi>
            </span>
          )}
        </div>
      ) : (
        <div className={cn('mt-2 space-y-2', skipped && 'space-y-1.5')}>
          {triage.summaryState === 'present' && triage.summary ? (
            <p className="text-sm leading-relaxed text-content-default-primary" dir={detectDirection(triage.summary)}>
              <bdi>{triage.summary}</bdi>
            </p>
          ) : null}
          {missing ? (
            <div className="flex items-center gap-2 text-xs text-content-default-secondary">
              <span>{t('No summary yet')}</span>
              <button type="button" className="font-medium text-content-brand-primary underline" onClick={() => void runTriage(true)}>
                {t('Summarize')}
              </button>
            </div>
          ) : null}
          {triage.actionNeeded ? (
            <p className="text-xs text-content-default-primary" dir={detectDirection(triage.actionNeeded)}>
              <span className="font-medium text-content-default-secondary">{t('Action needed:')} </span>
              <bdi>{triage.actionNeeded}</bdi>
            </p>
          ) : skipped && triage.reason ? (
            <p className="text-xs text-content-default-primary" dir={detectDirection(triage.reason)}>
              <bdi>{triage.reason}</bdi>
            </p>
          ) : null}
          {actions.length > 0 ? (
            <div className="flex flex-wrap gap-1.5">
              {actions.map((action) => {
                const busy = busyAction === action.id;
                const ActionIcon = action.kind === 'create_rule' ? ListFilter : Sparkles;
                return (
                  <div key={action.id} className="flex max-w-full flex-col gap-0.5">
                    <button
                      type="button"
                      aria-busy={busy}
                      disabled={busy}
                      onClick={() => void startAction(action)}
                      className="inline-flex min-h-7 items-center gap-1.5 self-start rounded-full border border-border-ai bg-surface-default-primary px-2.5 text-xs font-medium text-content-ai-primary hover:bg-surface-ai-secondary disabled:opacity-60"
                    >
                      {busy ? <Loader2 className="size-3.5 animate-spin" /> : <ActionIcon className="size-3" aria-hidden="true" />}
                      {t(actionName(action.kind, language === 'fa' ? 'fa' : 'en'))}
                    </button>
                    {action.hint ? (
                      <span
                        title={action.hint}
                        className="max-w-[240px] truncate text-2xs text-content-default-secondary"
                        dir={detectDirection(action.hint)}
                      >
                        <bdi>{action.hint}</bdi>
                      </span>
                    ) : null}
                  </div>
                );
              })}
            </div>
          ) : null}
        </div>
      )}
      <p className="mt-2 text-2xs text-content-default-secondary">{t('AI can make mistakes. Check important details.')}</p>
    </aside>
  );
}
