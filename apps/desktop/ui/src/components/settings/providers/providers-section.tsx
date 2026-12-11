import { useEffect, useMemo, useState } from 'react';
import { Check, Cloud, Eye, EyeOff, HardDrive, KeyRound, RefreshCw, ShieldCheck, Trash2 } from 'lucide-react';
import type { ModelSummary, ProviderAuthView, ProviderKind, ProviderStatus, ProviderView } from '@/api/types';
import { mailCommand } from '@/api/client';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { useProviderActions, useProviderList } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';

const providerCopy: Record<ProviderKind, { title: string; description: string; icon: typeof Cloud }> = {
  codex: {
    title: 'OpenAI Codex subscription',
    description: 'Authorize your ChatGPT account to use its Codex access. No API key.',
    icon: Cloud,
  },
  openrouter: {
    title: 'OpenRouter',
    description: "Choose from OpenRouter's model catalog using your own API key.",
    icon: Cloud,
  },
  custom: {
    title: 'OpenAI-compatible',
    description: 'Hosted APIs, Ollama, LM Studio, or your own gateway.',
    icon: HardDrive,
  },
};

const statusTone: Record<ProviderStatus, 'neutral' | 'positive' | 'warning' | 'negative' | 'brand'> = {
  'not-configured': 'neutral',
  'signed-out': 'neutral',
  pending: 'warning',
  connected: 'positive',
  error: 'negative',
};

export function ProvidersSection() {
  const { t } = useI18n();
  const { settings, setSettings } = useSettings();
  const providers = useProviderList();
  const actions = useProviderActions();
  const profiles = useMemo(() => providers.data?.profiles ?? [], [providers.data?.profiles]);
  const initial = profiles.find((item) => item.selected) ?? profiles.find((item) => item.configured);
  const [active, setActive] = useState<ProviderKind>(initial?.kind ?? 'openrouter');
  const profile = profiles.find((item) => item.kind === active);
  const [name, setName] = useState('');
  const [model, setModel] = useState('');
  const [baseUrl, setBaseUrl] = useState('');
  const [preset, setPreset] = useState('ollama');
  const [apiKey, setApiKey] = useState('');
  const [showKey, setShowKey] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [models, setModels] = useState<ModelSummary[]>([]);
  const [savedSnapshot, setSavedSnapshot] = useState('');
  const [auth, setAuth] = useState<ProviderAuthView | null>(null);

  useEffect(() => {
    if (!profile) return;
    setName(profile.name);
    setModel(profile.model);
    setBaseUrl(profile.baseUrl ?? '');
    setPreset(profile.preset ?? 'ollama');
    setApiKey('');
    setNotice(null);
    setModels([]);
    setSavedSnapshot(snapshot(profile.name, profile.model, profile.baseUrl ?? '', profile.preset ?? 'ollama'));
  }, [profile?.kind, profile?.name, profile?.model, profile?.baseUrl, profile?.preset]);

  useEffect(() => {
    if (active !== 'openrouter' || auth?.status !== 'pending') return;
    let stopped = false;
    const timer = window.setInterval(() => {
      void mailCommand('provider_auth_status', { kind: 'openrouter' }).then(
        (view) => {
          if (stopped) return;
          setAuth(view);
          if (view.status === 'connected') {
            setNotice(t('OpenRouter authorized. Enter a model ID and save to finish.'));
            void providers.refetch();
          } else if (view.status === 'error') {
            setNotice(view.error ?? t('OpenRouter sign-in failed.'));
          } else if (view.status === 'signed-out') {
            setNotice(t('Sign-in was cancelled.'));
          }
        },
        () => {
          if (!stopped) setNotice(t('OpenRouter sign-in failed.'));
        },
      );
    }, 1200);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [active, auth?.status, providers.refetch, t]);

  const startAuth = async () => {
    setNotice(null);
    try {
      const view = await actions.authStart.mutateAsync('openrouter');
      setAuth(view);
      setNotice(t('Finish signing in in your browser.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('OpenRouter sign-in failed.'));
    }
  };

  const cancelAuth = async () => {
    try {
      const view = await actions.authCancel.mutateAsync('openrouter');
      setAuth(view);
      setNotice(null);
    } catch {
      setAuth(null);
    }
  };

  const snapshotValue = snapshot(name, model, baseUrl, preset);
  const dirty = snapshotValue !== savedSnapshot;
  const busy = actions.save.isPending || actions.select.isPending || actions.test.isPending || actions.models.isPending;

  const save = async () => {
    setNotice(null);
    try {
      const response = await actions.save.mutateAsync({
        kind: active,
        name: name.trim() || undefined,
        model: model.trim(),
        baseUrl: active === 'custom' ? baseUrl.trim() || undefined : undefined,
        preset: active === 'custom' ? preset : undefined,
        apiKey: apiKey.trim() || undefined,
      });
      const saved = response.profiles.find((item) => item.kind === active);
      if (saved) setSavedSnapshot(snapshot(saved.name, saved.model, saved.baseUrl ?? '', saved.preset ?? 'ollama'));
      setApiKey('');
      setNotice(t('Provider saved.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The provider could not be saved.'));
    }
  };

  const select = async () => {
    setNotice(null);
    try {
      await actions.select.mutateAsync(active);
      setNotice(t('This provider is now active.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The provider could not be selected.'));
    }
  };

  const test = async () => {
    setNotice(null);
    try {
      const response = await actions.test.mutateAsync(active);
      setNotice(response.ok ? response.message ?? t('Connection works.') : response.error?.message ?? t('The connection test failed.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The connection test failed.'));
    }
  };

  const loadModels = async () => {
    setNotice(null);
    try {
      const response = await actions.models.mutateAsync(active);
      setModels(response.models);
      if (response.error) setNotice(response.error.message);
      else if (response.models.length === 0) setNotice(t('No models were returned. The model ID stays editable.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The model catalog could not be loaded.'));
    }
  };

  const remove = async () => {
    setNotice(null);
    try {
      await actions.remove.mutateAsync(active);
      setNotice(t('Provider removed from this computer.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The provider could not be removed.'));
    }
  };

  return (
    <div className="space-y-5">
      <section className="space-y-2">
        <div className="text-sm font-medium">{t('Connect your AI')}</div>
        {profiles.map((item) => (
          <ProviderRow key={item.kind} profile={item} active={active === item.kind} onSelect={() => setActive(item.kind)} />
        ))}
      </section>

      <section className="rounded-xl border border-border-default-secondary p-4">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-medium">{t(providerCopy[active].title)}</h2>
          <Badge tone={statusTone[profile?.status ?? 'not-configured']}>{t(statusLabel(profile?.status ?? 'not-configured'))}</Badge>
          {profile?.selected ? <Badge tone="brand">{t('Selected')}</Badge> : null}
        </div>
        <p className="mt-1 text-xs leading-relaxed text-content-default-secondary">{t(providerCopy[active].description)}</p>

        {active === 'openrouter' ? (
          <div className="mt-3 rounded-lg border border-border-default-secondary p-2.5">
            {auth?.status === 'pending' ? (
              <div className="space-y-1.5">
                <p className="text-sm">{t('Finish signing in in your browser.')}</p>
                {auth.authorizeUrl ? (
                  <div className="flex items-center gap-1">
                    <span className="min-w-0 flex-1 truncate font-mono text-2xs text-content-default-secondary" dir="ltr">{auth.authorizeUrl}</span>
                    <Button variant="ghost" size="sm" onClick={() => void navigator.clipboard?.writeText(auth.authorizeUrl ?? '')}>{t('Copy')}</Button>
                  </div>
                ) : null}
                <Button variant="ghost" size="sm" onClick={() => void cancelAuth()}>{t('Cancel')}</Button>
              </div>
            ) : (
              <div className="flex flex-wrap items-center gap-1.5">
                <Button variant="secondary" size="sm" loading={actions.authStart.isPending} onClick={() => void startAuth()}>{t('Sign in with OpenRouter')}</Button>
                <span className="text-2xs text-content-default-secondary">{t('or connect with a key below')}</span>
              </div>
            )}
          </div>
        ) : null}

        {active === 'codex' ? (
          <div className="mt-3 rounded-lg bg-surface-default-secondary px-3 py-2 text-sm text-content-default-secondary">
            {t('Codex browser sign-in is not available in this build. Use OpenRouter or an OpenAI-compatible endpoint.')}
          </div>
        ) : (
          <div className="mt-3 space-y-3">
            <Labeled label={t('Provider name')}>
              <Input value={name} onChange={(event) => setName(event.target.value)} placeholder={t(providerCopy[active].title)} />
            </Labeled>
            {active === 'custom' ? (
              <>
                <Labeled label={t('Preset')}>
                  <div className="flex flex-wrap gap-1">
                    {([
                      ['ollama', 'Ollama'],
                      ['lmstudio', 'LM Studio'],
                      ['vllm', 'vLLM'],
                      ['custom', 'Custom'],
                    ] as const).map(([value, label]) => (
                      <button key={value} type="button" aria-pressed={preset === value} onClick={() => setPreset(value)} className={cn('rounded-md border px-2 py-1 text-xs', preset === value ? 'border-border-brand-primary bg-surface-brand-secondary' : 'border-border-default-secondary hover:bg-surface-hover')}>
                        {label}
                      </button>
                    ))}
                  </div>
                </Labeled>
                <Labeled label={t('Provider base URL')}>
                  <Input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder="https://gateway.example/v1" dir="ltr" />
                </Labeled>
                <p className="text-2xs text-content-default-secondary">{t('Include the API prefix, such as /v1. We add /chat/completions. Plain http is accepted only for a loopback host.')}</p>
              </>
            ) : null}
            <Labeled label={t('Model ID')}>
              <Input value={model} onChange={(event) => setModel(event.target.value)} placeholder={active === 'openrouter' ? 'anthropic/claude-sonnet-4' : 'model-id'} dir="ltr" />
            </Labeled>
            {active !== 'custom' ? (
              <Labeled label={t('API key')}>
                <div className="flex gap-1">
                  <Input type={showKey ? 'text' : 'password'} value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={profile?.configured ? t('Leave blank to keep the saved key') : 'sk-or-v1-…'} dir="ltr" autoComplete="off" />
                  <Button variant="ghost" size="icon-sm" aria-label={t(showKey ? 'Hide key' : 'Show key')} onClick={() => setShowKey((current) => !current)}>
                    {showKey ? <EyeOff /> : <Eye />}
                  </Button>
                </div>
              </Labeled>
            ) : (
              <Labeled label={t('API key (optional)')}>
                <Input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={t('Not needed for a local server')} dir="ltr" autoComplete="off" />
              </Labeled>
            )}

            <div className="flex flex-wrap items-center gap-1.5">
              <Button variant="primary" size="sm" loading={actions.save.isPending} disabled={!model.trim() || busy} onClick={() => void save()}>{t('Save provider')}</Button>
              <Button variant="secondary" size="sm" disabled={dirty || !profile?.configured || !model.trim() || busy} onClick={() => void test()}>{t('Test connection')}</Button>
              <Button variant="secondary" size="sm" disabled={dirty || !profile?.configured || busy || profile?.selected} onClick={() => void select()}>{t('Use this provider')}</Button>
              <Button variant="ghost" size="sm" loading={actions.models.isPending} disabled={!profile?.configured || dirty || busy} onClick={() => void loadModels()}>
                <RefreshCw /> {t('Load models')}
              </Button>
              <Button variant="ghost" size="sm" className="ms-auto" disabled={!profile?.configured || busy} onClick={() => void remove()}><Trash2 /> {t('Disconnect')}</Button>
            </div>
            {dirty ? <p className="text-2xs text-content-warning-primary">{t('Save your changes before testing the connection.')}</p> : null}
            {notice ? <p className="rounded-md bg-surface-default-secondary px-2 py-1 text-xs text-content-default-secondary">{notice}</p> : null}
            {models.length > 0 ? (
              <div className="max-h-44 overflow-y-auto rounded-lg border border-border-default-secondary">
                {models.map((item) => (
                  <button key={item.id} type="button" onClick={() => setModel(item.id)} className="flex w-full items-center gap-2 border-b border-border-default-secondary px-2 py-1.5 text-start text-xs last:border-b-0 hover:bg-surface-hover">
                    <span className="min-w-0 flex-1"><span className="block truncate">{item.name}</span><span className="block truncate font-mono text-2xs text-content-default-secondary" dir="ltr">{item.id}</span></span>
                    {item.contextWindow ? <span className="text-2xs text-content-default-secondary">{item.contextWindow.toLocaleString()}</span> : null}
                    {!item.tools ? <Badge tone="warning">{t('No tools')}</Badge> : null}
                    {model === item.id ? <Check className="size-3.5 text-content-brand-primary" /> : null}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        )}
      </section>

      <section className="rounded-xl border border-border-default-secondary p-4">
        <div className="flex items-start gap-3">
          <ShieldCheck className="mt-0.5 size-4 text-content-positive-primary" />
          <div className="flex-1">
            <div className="flex items-center gap-2">
              <span className="text-sm font-medium">{t('Privacy')}</span>
            </div>
            <label className="mt-2 flex items-center justify-between gap-4">
              <span>
                <span className="block text-sm">{t('Hide secrets before sending to AI')}</span>
                <span className="block text-2xs leading-relaxed text-content-default-secondary">{t('Hides private keys, passwords, API keys, tokens, card numbers and one-time codes. Names, addresses and ordinary prose are not changed.')}</span>
              </span>
              <Switch checked={settings.hideSecrets} onCheckedChange={(value) => setSettings({ hideSecrets: value })} aria-label={t('Hide secrets before sending to AI')} />
            </label>
            <p className="mt-2 text-2xs leading-relaxed text-content-default-secondary">{t('This is a best-effort filter, not a guarantee. Unsupported secret shapes can still reach the provider.')}</p>
          </div>
        </div>
      </section>

      <ProviderAside profile={profile} />
    </div>
  );
}

function ProviderRow({ profile, active, onSelect }: { profile: ProviderView; active: boolean; onSelect: () => void }) {
  const { t } = useI18n();
  const Icon = providerCopy[profile.kind].icon;
  return (
    <button type="button" onClick={onSelect} className={cn('flex w-full items-start gap-3 rounded-xl border p-3 text-start', active ? 'border-border-brand-primary bg-surface-brand-secondary' : 'border-border-default-secondary hover:bg-surface-hover')}>
      <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-surface-default-secondary text-content-brand-primary"><Icon className="size-4" /></span>
      <span className="min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-2 text-sm font-medium">
          {t(providerCopy[profile.kind].title)}
          <Badge tone={statusTone[profile.status]}>{t(statusLabel(profile.status))}</Badge>
        </span>
        <span className="mt-0.5 block text-xs leading-relaxed text-content-default-secondary">{t(providerCopy[profile.kind].description)}</span>
      </span>
      {profile.selected ? <Check className="mt-1 size-4 shrink-0 text-content-brand-primary" /> : null}
    </button>
  );
}

function ProviderAside({ profile }: { profile?: ProviderView }) {
  const { t } = useI18n();
  const destination = profile?.local
    ? t('Runs on this computer')
    : profile?.host
      ? t('Sends to {host}', { host: profile.host })
      : t('No provider selected');
  return (
    <aside className="rounded-xl bg-surface-default-secondary p-4">
      <div className="flex items-center gap-2 text-sm font-medium"><KeyRound className="size-4" /> {t('What leaves this computer?')}</div>
      <p className="mt-2 text-xs leading-relaxed text-content-default-secondary">{t('Your chat, instructions and the mailbox data the assistant reads go to the selected provider, with secrets hidden unless you turn that off.')}</p>
      <p className="mt-1 text-xs text-content-default-secondary">{destination}</p>
      <p className="mt-2 text-xs leading-relaxed text-content-default-secondary">{t('Start a new chat if you do not want earlier messages sent to a different provider.')}</p>
      <p className="mt-2 text-xs leading-relaxed text-content-default-secondary">{t('Keys and tokens are stored in your operating system keychain and are never included in exports.')}</p>
    </aside>
  );
}

function Labeled({ label, children }: { label: string; children: React.ReactNode }) {
  return <label className="block space-y-1"><span className="block text-xs text-content-default-secondary">{label}</span>{children}</label>;
}

function statusLabel(status: ProviderStatus): string {
  switch (status) {
    case 'connected':
      return 'Authorized';
    case 'pending':
      return 'Awaiting approval';
    case 'signed-out':
      return 'Not connected';
    case 'error':
      return 'Error';
    default:
      return 'Not configured';
  }
}

function snapshot(name: string, model: string, baseUrl: string, preset: string): string {
  return JSON.stringify([name, model, baseUrl, preset]);
}
