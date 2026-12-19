import { useEffect, useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Cloud, HardDrive, Sparkles } from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { ProviderKind, ProviderView, Settings, TriageModelConfig } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useBootstrap, useProviderList, useTriageStatus } from '@/data/hooks';
import { useI18n } from '@/i18n/i18n';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';

type BackfillChoice = 'new' | '3' | '14';

function providerHost(provider: ProviderView | undefined): string {
  return provider?.host ?? 'local';
}

function isLocalHost(host: string): boolean {
  return host === 'local' || host === 'this computer';
}

export function TriageSettingsCard() {
  const { t, number } = useI18n();
  const { activeAccountId, toast } = useApp();
  const { settings, setSettings } = useSettings();
  const bootstrap = useBootstrap();
  const triageQuery = useTriageStatus();
  const providersQuery = useProviderList();
  const client = useQueryClient();
  const status = triageQuery.data ?? bootstrap.data?.triageStatus;
  const profiles = providersQuery.data?.profiles ?? [];
  const configured = profiles.filter((profile) => profile.configured);
  const configuredModel = settings.triageModel ?? null;
  const providerKind = configuredModel?.provider ?? '';
  const providerView = configured.find((profile) => profile.kind === providerKind);

  const [draftProvider, setDraftProvider] = useState(providerKind);
  const [draftModel, setDraftModel] = useState(configuredModel?.model ?? '');
  const [draftWindow, setDraftWindow] = useState<number | undefined>(configuredModel?.contextWindow);
  const [modelError, setModelError] = useState<string | null>(null);
  const [pending, setPending] = useState<{
    provider: string;
    model: string;
    contextWindow?: number;
    host: string;
    local: boolean;
  } | null>(null);
  const [consentBackfill, setConsentBackfill] = useState<BackfillChoice>('3');
  const [backfillOpen, setBackfillOpen] = useState(false);
  const [backfillChoice, setBackfillChoice] = useState<BackfillChoice>('3');
  const [clearOpen, setClearOpen] = useState(false);
  const [savedField, setSavedField] = useState<string | null>(null);

  useEffect(() => {
    setDraftProvider(providerKind);
    setDraftModel(configuredModel?.model ?? '');
    setDraftWindow(configuredModel?.contextWindow);
  }, [providerKind, configuredModel?.model, configuredModel?.contextWindow]);

  useEffect(() => {
    if (!savedField) return;
    const timer = window.setTimeout(() => setSavedField(null), 1500);
    return () => window.clearTimeout(timer);
  }, [savedField]);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: ['triage-status'] });
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['conversation'] });
  };

  const modelsQuery = useQuery({
    queryKey: ['triage-provider-models', draftProvider],
    queryFn: () => mailCommand('provider_models', { kind: draftProvider as ProviderKind }),
    enabled: Boolean(draftProvider) && configured.some((profile) => profile.kind === draftProvider),
    staleTime: 60_000,
  });
  const models = modelsQuery.data?.models ?? [];

  const estimate3 = useQuery({
    queryKey: ['triage-backfill-estimate', 3],
    queryFn: () => mailCommand('triage_backfill_estimate', { days: 3 }),
    enabled: Boolean(pending) || backfillOpen,
  });
  const estimate14 = useQuery({
    queryKey: ['triage-backfill-estimate', 14],
    queryFn: () => mailCommand('triage_backfill_estimate', { days: 14 }),
    enabled: Boolean(pending) || backfillOpen,
  });

  const updateSetting = async (patch: Partial<Settings>, field: string) => {
    setSettings(patch);
    try {
      await mailCommand('update_settings', { patch });
      setSavedField(field);
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const saveModel = async (provider: string, model: string, contextWindow: number | undefined, consentHost: string) => {
    try {
      await mailCommand('triage_set_model', {
        provider,
        model,
        contextWindow,
        consentHost,
      });
      refresh();
      return true;
    } catch (error) {
      setModelError(error instanceof Error ? error.message : t('Something went wrong.'));
      return false;
    }
  };

  const requestModelChange = (nextProvider: string, nextModel: string, nextWindow?: number) => {
    setModelError(null);
    if (!nextProvider) {
      setDraftProvider('');
      setDraftModel('');
      setDraftWindow(undefined);
      return;
    }
    if (!nextModel.trim()) return;
    const view = configured.find((profile) => profile.kind === nextProvider);
    if (!view) {
      setModelError(t('Set up this provider first.'));
      return;
    }
    const host = providerHost(view);
    const storedConsent = configuredModel?.consentHost;
    const sameHost = Boolean(storedConsent && storedConsent.toLowerCase() === host.toLowerCase());
    if (sameHost) {
      void saveModel(nextProvider, nextModel.trim(), nextWindow, host);
      return;
    }
    setPending({
      provider: nextProvider,
      model: nextModel.trim(),
      contextWindow: nextWindow,
      host,
      local: view.local || isLocalHost(host),
    });
    setConsentBackfill('3');
  };

  const chooseProvider = async (value: string) => {
    setDraftProvider(value);
    setDraftModel('');
    setDraftWindow(undefined);
    setModelError(null);
    if (!value) {
      try {
        await mailCommand('triage_set_model', { provider: null });
        setSettings({ triageModel: null });
        refresh();
      } catch (error) {
        toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
      }
    }
  };

  const confirmConsent = async () => {
    if (!pending) return;
    const ok = await saveModel(pending.provider, pending.model, pending.contextWindow, pending.host);
    if (!ok) return;
    setSettings({
      triageModel: {
        provider: pending.provider,
        model: pending.model,
        contextWindow: pending.contextWindow,
        consentHost: pending.host,
      },
    });
    if (consentBackfill === '3' || consentBackfill === '14') {
      try {
        await mailCommand('triage_backfill', { days: consentBackfill === '3' ? 3 : 14 });
      } catch {
        /* the model is saved; backfill can be retried later */
      }
    }
    setPending(null);
    refresh();
  };

  const runBackfill = async () => {
    if (backfillChoice !== 'new') {
      try {
        await mailCommand('triage_backfill', { days: backfillChoice === '3' ? 3 : 14 });
      } catch (error) {
        toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
      }
    }
    setBackfillOpen(false);
    refresh();
  };

  const clearAll = async () => {
    try {
      await mailCommand('triage_clear', { accountId: activeAccountId });
      setClearOpen(false);
      toast(t('Cleared all triage results'));
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const off = !configuredModel || status?.state === 'off';
  const unavailable = status?.state === 'unavailable';
  const statusText = (() => {
    if (off) return t('Triage is off. Choose a model to turn it on.');
    if (unavailable) return t('Model unavailable');
    if (status?.paused && status.capReachedUntil) return t('Paused: daily limit reached');
    if (status?.paused) return t('Triage is paused');
    if (status && (status.running || status.queued > 0)) return t('Triaging… {count} left', { count: status.queued });
    if (status?.lastError) return status.lastError;
    return t('Up to date');
  })();
  const unavailableCopy = unavailable && status?.unavailableReason
    ? status.unavailableReason === 'provider-removed'
      ? t('The provider was removed.')
      : status.unavailableReason === 'signed-out'
        ? t('The provider is signed out.')
        : t('The chosen model is no longer available.')
    : null;

  const selectedProviderDraft = configured.find((profile) => profile.kind === draftProvider);
  const host = selectedProviderDraft ? providerHost(selectedProviderDraft) : null;
  const modelsFailed = Boolean(modelsQuery.data?.error) || modelsQuery.isError;

  return (
    <section className="space-y-4 rounded-xl border border-border-default-secondary p-4">
      <div className="flex items-center gap-2">
        <Sparkles className="size-4 text-content-ai-primary" aria-hidden="true" />
        <h2 className="text-sm font-medium">{t('AI triage')}</h2>
        {savedField ? <span className="ms-auto text-2xs text-content-positive-primary">{t('Saved')}</span> : null}
      </div>

      <div
        className={cn(
          'rounded-lg px-3 py-2 text-sm',
          unavailable
            ? 'bg-surface-negative-secondary/50 text-content-negative-primary'
            : off
              ? 'bg-surface-default-secondary text-content-default-secondary'
              : 'bg-surface-ai-secondary text-content-ai-primary',
        )}
      >
        <div className="flex items-center gap-2">
          <span className="min-w-0 flex-1">{statusText}</span>
          {unavailable ? (
            <button type="button" onClick={() => navigate('/settings/ai')} className="text-xs font-medium underline">
              {t('Fix')}
            </button>
          ) : null}
        </div>
        {unavailableCopy ? <div className="mt-1 text-2xs">{unavailableCopy}</div> : null}
        {status?.lastError && !unavailable ? (
          <div className="mt-2 flex items-center gap-2 text-xs">
            <AlertCircle className="size-3.5 shrink-0" />
            <span className="min-w-0 flex-1">{status.lastError}</span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => {
                if (!configuredModel) return;
                void saveModel(
                  configuredModel.provider,
                  configuredModel.model,
                  configuredModel.contextWindow,
                  configuredModel.consentHost,
                );
              }}
            >
              {t('Try again')}
            </Button>
          </div>
        ) : null}
      </div>

      <div className="grid gap-1.5">
        <label className="text-sm" htmlFor="triage-provider">{t('Triage model')}</label>
        <div className="grid grid-cols-[180px_1fr] gap-2">
          <select
            id="triage-provider"
            value={draftProvider}
            onChange={(event) => void chooseProvider(event.target.value)}
            aria-label={t('Triage provider')}
            className="h-[var(--control-h)] rounded-lg border border-border-default-primary bg-surface-default-primary px-2 text-sm"
          >
            <option value="">{t('None · Triage is off')}</option>
            {configured.map((profile) => (
              <option key={profile.kind} value={profile.kind}>
                {profile.name}
              </option>
            ))}
          </select>
          <div className="min-w-0">
            <Input
              list="triage-model-options"
              value={draftModel}
              disabled={!draftProvider}
              onChange={(event) => { setDraftModel(event.target.value); setModelError(null); }}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault();
                  if (draftProvider && draftModel.trim()) requestModelChange(draftProvider, draftModel, draftWindow);
                }
              }}
              onBlur={() => {
                if (draftProvider && draftModel.trim() && draftModel !== (configuredModel?.model ?? '')) {
                  requestModelChange(draftProvider, draftModel, draftWindow);
                }
              }}
              placeholder={t('Choose a model')}
              aria-label={t('Triage model')}
              className="h-9 text-sm"
            />
            <datalist id="triage-model-options">
              {models.map((model) => (
                <option key={model.id} value={model.id}>{model.name}</option>
              ))}
            </datalist>
            {selectedProviderDraft ? (
              <div className="mt-1 flex items-center gap-1 text-2xs text-content-default-secondary">
                {selectedProviderDraft.local ? <HardDrive className="size-3" /> : <Cloud className="size-3" />}
                <span>
                  {selectedProviderDraft.local
                    ? t('Runs on this computer')
                    : t('Sends to {host}', { host: host ?? '' })}
                </span>
                {modelsFailed ? <span>· {t('Type a model id if the catalog is unavailable.')}</span> : null}
              </div>
            ) : (
              <div className="mt-1 text-2xs text-content-default-secondary">
                {t('Triage reads every new message in your Inbox and Sent Items. A small, fast model is enough, and a model that runs on this computer keeps your mail private.')}
              </div>
            )}
            {modelError ? <div className="mt-1 text-xs text-content-negative-primary">{modelError}</div> : null}
            <button type="button" onClick={() => navigate('/settings/ai')} className="mt-1 text-2xs text-content-brand-primary hover:underline">
              {t('Set up another provider')}
            </button>
          </div>
        </div>
      </div>

      <div className={cn('space-y-4', off && 'pointer-events-none opacity-50')} aria-disabled={off}>
        <div className="grid grid-cols-[220px_1fr] items-start gap-4">
          <span className="pt-1 text-sm">{t('Summary language')}</span>
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={settings.triageSummaryLanguage ?? 'ui'}
              disabled={off}
              onChange={(event) => void updateSetting({ triageSummaryLanguage: event.target.value as 'ui' | 'thread' }, 'language')}
              className="h-8 rounded-lg border border-border-default-primary bg-surface-default-primary px-2 text-sm"
            >
              <option value="ui">{t('Interface language')}</option>
              <option value="thread">{t('Language of the conversation')}</option>
            </select>
            {savedField === 'language' ? <span className="text-2xs text-content-positive-primary">{t('Saved')}</span> : null}
            <span className="w-full text-2xs text-content-default-secondary">
              {t('Applies to labels, reasons and summaries. Short conversations get no summary.')}
            </span>
          </div>
        </div>

        <div className="grid grid-cols-[220px_1fr] items-start gap-4">
          <span className="pt-1 text-sm">{t('Categories')}</span>
          <div>
            <div className="inline-flex rounded-lg border border-border-default-secondary p-0.5">
              {[
                { value: 'suggest', label: t('Suggest categories (recommended)') },
                { value: 'auto', label: t('Apply automatically') },
              ].map((option) => (
                <button
                  key={option.value}
                  type="button"
                  disabled={off}
                  aria-pressed={(settings.triageApplyCategories ?? 'suggest') === option.value}
                  onClick={() => void updateSetting({ triageApplyCategories: option.value as 'suggest' | 'auto' }, 'categories')}
                  className={cn(
                    'h-7 rounded-md px-2.5 text-sm',
                    (settings.triageApplyCategories ?? 'suggest') === option.value
                      ? 'bg-surface-selected font-medium text-content-brand-on-secondary'
                      : 'text-content-default-secondary hover:bg-surface-hover',
                  )}
                >
                  {option.label}
                </button>
              ))}
            </div>
            {(settings.triageApplyCategories ?? 'suggest') === 'auto' ? (
              <p className="mt-1 text-2xs text-content-default-secondary">
                {t('Adds categories from your list to your mail on the server. It never removes anything.')}
              </p>
            ) : null}
          </div>
        </div>

        <div className="grid grid-cols-[220px_1fr] items-center gap-4">
          <span className="text-sm">{t('Mark as overdue after')}</span>
          <div className="flex items-center gap-2">
            <Input
              type="number"
              min={1}
              max={30}
              disabled={off}
              value={settings.triageWaitingDays ?? 3}
              onChange={(event) => void updateSetting({ triageWaitingDays: Math.max(1, Math.min(30, Number(event.target.value) || 3)) }, 'waiting')}
              className="h-8 w-20"
              aria-label={t('Mark as overdue after')}
            />
            <span className="text-sm">{t('days')}</span>
          </div>
        </div>

        <div className="flex items-center gap-4">
          <div className="flex-1">
            <div className="text-sm">{t('Show AI summary instead of preview in the list')}</div>
          </div>
          <Switch
            aria-label={t('Show AI summary instead of preview in the list')}
            disabled={off}
            checked={settings.triageRowSummary ?? false}
            onCheckedChange={(checked) => void updateSetting({ triageRowSummary: checked }, 'row')}
          />
        </div>

        <div className="flex items-center gap-4">
          <div className="flex-1 text-sm">{t('Show all labels in the list')}</div>
          <Switch
            aria-label={t('Show all labels in the list')}
            disabled={off}
            checked={settings.triageShowAllLabels ?? false}
            onCheckedChange={(checked) => void updateSetting({ triageShowAllLabels: checked }, 'labels')}
          />
        </div>

        <div className="grid grid-cols-[220px_1fr] items-start gap-4">
          <span className="pt-1 text-sm">{t('Daily limit')}</span>
          <div>
            <div className="flex items-center gap-2">
              <Input
                type="number"
                min={10}
                max={2000}
                disabled={off}
                value={settings.triageDailyCap ?? 300}
                onChange={(event) => void updateSetting({ triageDailyCap: Math.max(10, Math.min(2000, Number(event.target.value) || 300)) }, 'cap')}
                className="h-8 w-24"
                aria-label={t('Daily limit')}
              />
              <span className="text-sm">{t('conversations')}</span>
              {savedField === 'cap' ? <span className="text-2xs text-content-positive-primary">{t('Saved')}</span> : null}
            </div>
            {status ? (
              <div className="mt-1 text-2xs text-content-default-secondary">
                {t('Today: {calls} conversations · about {tokens} tokens', {
                  calls: number(status.today.calls),
                  tokens: number(Math.round((status.today.inputTokens + status.today.outputTokens) / 1000)),
                })}
                {status.capReachedUntil ? ` · ${t('Resets {time}', { time: new Date(status.capReachedUntil).toLocaleTimeString() })}` : ''}
              </div>
            ) : null}
          </div>
        </div>

        <div className="flex items-center gap-4">
          <div className="flex-1 text-sm">{t('Pause triage')}</div>
          <Switch
            aria-label={t('Pause triage')}
            disabled={off}
            checked={settings.triagePaused ?? false}
            onCheckedChange={(checked) => void updateSetting({ triagePaused: checked }, 'paused')}
          />
        </div>
      </div>

      <div className="flex flex-wrap gap-2 border-t border-border-default-secondary pt-3">
        <Button variant="secondary" size="sm" disabled={off} onClick={() => { setBackfillChoice('3'); setBackfillOpen(true); }}>
          {t('Triage recent mail…')}
        </Button>
        <Button variant="secondary" size="sm" disabled={off} onClick={() => { setBackfillChoice('3'); setBackfillOpen(true); }}>
          {t('Re-run on recent mail…')}
        </Button>
        <Button variant="destructive" size="sm" onClick={() => setClearOpen(true)}>
          {t('Clear all triage results')}
        </Button>
      </div>

      <Dialog open={Boolean(pending)} onOpenChange={(open) => { if (!open) { setPending(null); setDraftProvider(providerKind); setDraftModel(configuredModel?.model ?? ''); setDraftWindow(configuredModel?.contextWindow); } }}>
        <DialogContent width={480} className="rounded-sheet">
          <DialogHeader title={t('Turn on AI triage?')} onClose={() => setPending(null)} closeLabel={t('Close')} />
          {pending ? (
            <div className="space-y-3 px-6 py-4 text-sm">
              <p>
                {t('Each new message in your Inbox and Sent Items, together with the rest of its conversation, will be sent to {host} (model {model}) to be labeled and, when a conversation is long, summarized.', {
                  host: pending.host,
                  model: pending.model,
                })}
              </p>
              <div className="flex items-center gap-2 text-xs text-content-default-secondary">
                {pending.local ? <HardDrive className="size-3.5" /> : <Cloud className="size-3.5" />}
                <span>{pending.local ? t('Runs on this computer') : t('Leaves this computer')}</span>
              </div>
              <p className="text-xs text-content-default-secondary">
                {t('Secrets and passwords are hidden by a best-effort filter. Other data is sent unchanged.')}
              </p>
              <fieldset className="space-y-2 rounded-lg border border-border-default-secondary p-3">
                <legend className="px-1 text-xs font-medium">{t('Also triage recent mail?')}</legend>
                {(
                  [
                    { value: 'new', label: t('Only new mail') },
                    { value: '3', label: t('Last 3 days · about {count} conversations', { count: number(estimate3.data?.conversations ?? 0) }) },
                    { value: '14', label: t('Last 14 days · about {count} conversations', { count: number(estimate14.data?.conversations ?? 0) }) },
                  ] as { value: BackfillChoice; label: string }[]
                ).map((option) => (
                  <label key={option.value} className="flex items-center gap-2 text-sm">
                    <input
                      type="radio"
                      name="triage-backfill-consent"
                      value={option.value}
                      checked={consentBackfill === option.value}
                      onChange={() => setConsentBackfill(option.value)}
                    />
                    {option.label}
                  </label>
                ))}
                <p className="text-2xs text-content-default-secondary">
                  {t('One model call per conversation. Your provider decides the cost.')}
                </p>
              </fieldset>
            </div>
          ) : null}
          <DialogFooter>
            <Button variant="ghost" onClick={() => setPending(null)}>{t('Cancel')}</Button>
            <Button variant="primary" onClick={() => void confirmConsent()}>{t('Turn on triage')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={backfillOpen} onOpenChange={setBackfillOpen}>
        <DialogContent width={480}>
          <DialogHeader title={t('Triage recent mail')} onClose={() => setBackfillOpen(false)} closeLabel={t('Close')} />
          <div className="space-y-2 px-6 py-4 text-sm">
            {(
              [
                { value: 'new', label: t('Only new mail') },
                { value: '3', label: t('Last 3 days · about {count} conversations', { count: number(estimate3.data?.conversations ?? 0) }) },
                { value: '14', label: t('Last 14 days · about {count} conversations', { count: number(estimate14.data?.conversations ?? 0) }) },
              ] as { value: BackfillChoice; label: string }[]
            ).map((option) => (
              <label key={option.value} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="triage-backfill"
                  value={option.value}
                  checked={backfillChoice === option.value}
                  onChange={() => setBackfillChoice(option.value)}
                />
                {option.label}
              </label>
            ))}
            <p className="text-2xs text-content-default-secondary">{t('One model call per conversation. Your provider decides the cost.')}</p>
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setBackfillOpen(false)}>{t('Cancel')}</Button>
            <Button variant="primary" onClick={() => void runBackfill()}>{t('Start triage')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={clearOpen} onOpenChange={setClearOpen}>
        <DialogContent width={420}>
          <DialogHeader title={t('Clear all triage results')} onClose={() => setClearOpen(false)} closeLabel={t('Close')} />
          <div className="px-6 py-4 text-sm">
            {t('Clears every stored label, summary and suggestion for this account. The queue is cleared too.')}
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setClearOpen(false)}>{t('Cancel')}</Button>
            <Button variant="destructive" onClick={() => void clearAll()}>{t('Clear all triage results')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}
