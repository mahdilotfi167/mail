import { useEffect, useMemo, useRef, useState } from 'react';
import { Check, ChevronDown, Cloud, Eye, EyeOff, HardDrive, KeyRound, RefreshCw, ShieldCheck, Trash2 } from 'lucide-react';
import type { ModelSummary, ProviderAuthView, ProviderKind, ProviderStatus, ProviderView } from '@/api/types';
import { mailCommand } from '@/api/client';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { useProviderActions, useProviderList } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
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

const LOCAL_DEFAULT_PRESETS = ['ollama', 'lmstudio', 'vllm'];
const CATALOG_DEBOUNCE_MS = 500;

type Catalog =
  | { state: 'idle' }
  | { state: 'loading' }
  | { state: 'ready'; models: ModelSummary[] }
  | { state: 'error'; message: string };

export function ProvidersSection() {
  const { t } = useI18n();
  const { settings, setSettings } = useSettings();
  const providers = useProviderList();
  const actions = useProviderActions();
  const profiles = useMemo(() => providers.data?.profiles ?? [], [providers.data?.profiles]);
  const initial = profiles.find((item) => item.selected) ?? profiles.find((item) => item.configured);
  const [active, setActive] = useState<ProviderKind>(initial?.kind ?? 'openrouter');
  const picked = useRef(false);
  const profile = profiles.find((item) => item.kind === active);

  // The list loads after first render. Follow the selected provider until the
  // user opens a different one.
  useEffect(() => {
    if (!picked.current && initial) setActive(initial.kind);
  }, [initial?.kind]);
  const [model, setModel] = useState('');
  const [baseUrl, setBaseUrl] = useState('');
  const [preset, setPreset] = useState('ollama');
  const [apiKey, setApiKey] = useState('');
  const [showKey, setShowKey] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [catalog, setCatalog] = useState<Catalog>({ state: 'idle' });
  const [auth, setAuth] = useState<ProviderAuthView | null>(null);
  const catalogRequest = useRef(0);
  const pending = auth?.kind === active && auth.status === 'pending';
  const codexConnected = active === 'codex' && profile?.status === 'connected';
  // A saved provider has a model; OpenRouter can hold a key before that.
  const saved = !!profile?.model;
  const savedBaseUrl = profile?.baseUrl ?? '';
  const savedPreset = profile?.preset ?? (profile?.baseUrl ? 'custom' : 'ollama');

  useEffect(() => {
    setNotice(null);
    setApiKey('');
    setCatalog({ state: 'idle' });
    catalogRequest.current += 1;
  }, [active]);

  useEffect(() => {
    if (!profile) return;
    setModel(profile.model);
    setBaseUrl(profile.baseUrl ?? '');
    setPreset(profile.preset ?? (profile.baseUrl ? 'custom' : 'ollama'));
  }, [profile?.kind, profile?.model, profile?.baseUrl, profile?.preset]);

  const pollAuth = async (kind: ProviderKind) => mailCommand('provider_auth_status', { kind });

  useEffect(() => {
    if (!pending) return;
    let stopped = false;
    let timer: number;
    const poll = () => {
      void pollAuth(active).then(
        (view) => {
          if (stopped) return;
          setAuth(view);
          if (view.status === 'connected') {
            setNotice(t(active === 'codex' ? 'Codex authorized. Choose a model to finish.' : 'OpenRouter authorized. Choose a model to finish.'));
            void providers.refetch();
          } else if (view.status === 'error') {
            setNotice(view.error ? t(view.error) : t('Sign-in failed.'));
          } else if (view.status === 'signed-out') {
            setNotice(t('Sign-in was cancelled.'));
          } else {
            timer = window.setTimeout(poll, 1200);
          }
        },
        () => {
          if (!stopped) timer = window.setTimeout(poll, 1200);
        },
      );
    };
    timer = window.setTimeout(poll, 1200);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [active, pending, providers.refetch, t]);

  const canLoadModels =
    active === 'codex'
      ? codexConnected
      : active === 'openrouter'
        ? !!profile?.configured || apiKey.trim().length > 0
        : baseUrl.trim().length > 0 || (preset !== 'custom' && LOCAL_DEFAULT_PRESETS.includes(preset));

  const loadModels = async () => {
    const request = ++catalogRequest.current;
    setCatalog({ state: 'loading' });
    try {
      const response = await actions.models.mutateAsync({
        kind: active,
        baseUrl: active === 'custom' ? baseUrl.trim() || undefined : undefined,
        preset: active === 'custom' ? preset : undefined,
        apiKey: active === 'codex' ? undefined : apiKey.trim() || undefined,
      });
      if (request !== catalogRequest.current) return;
      if (response.error) setCatalog({ state: 'error', message: response.error.message });
      else if (response.models.length === 0) setCatalog({ state: 'error', message: t('No models were returned.') });
      else setCatalog({ state: 'ready', models: response.models });
    } catch (error) {
      if (request !== catalogRequest.current) return;
      setCatalog({ state: 'error', message: error instanceof Error ? error.message : t('The model catalog could not be loaded.') });
    }
  };

  // Models load on their own once the provider can be reached. Typing a key or
  // address waits briefly so a half-typed value is not sent.
  useEffect(() => {
    if (!canLoadModels) {
      catalogRequest.current += 1;
      setCatalog({ state: 'idle' });
      return;
    }
    const timer = window.setTimeout(() => void loadModels(), CATALOG_DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [active, canLoadModels, baseUrl, preset, apiKey]);

  const startAuth = async (device = false) => {
    setNotice(null);
    try {
      const view = await actions.authStart.mutateAsync({ kind: active, device });
      setAuth(view);
    } catch (error) {
      setNotice(t(error instanceof Error ? error.message : 'Sign-in failed.'));
    }
  };

  const cancelAuth = async () => {
    try {
      const view = await actions.authCancel.mutateAsync(active);
      setAuth(view);
      setNotice(null);
    } catch {
      setAuth(null);
    }
  };

  const models = catalog.state === 'ready' ? catalog.models : [];
  const connectionDirty =
    saved && (baseUrl !== savedBaseUrl || (active === 'custom' && preset !== savedPreset) || apiKey.trim().length > 0);
  const busy = actions.save.isPending || actions.select.isPending || actions.test.isPending;

  const save = async (nextModel = model) => {
    setNotice(null);
    try {
      await actions.save.mutateAsync({
        kind: active,
        model: nextModel.trim(),
        contextWindow: models.find((item) => item.id === nextModel.trim())?.contextWindow,
        baseUrl: active === 'custom' ? baseUrl.trim() || undefined : undefined,
        preset: active === 'custom' ? preset : undefined,
        apiKey: active === 'codex' ? undefined : apiKey.trim() || undefined,
      });
      setApiKey('');
      setNotice(t('Provider saved.'));
    } catch (error) {
      setModel(profile?.model ?? '');
      setNotice(error instanceof Error ? error.message : t('The provider could not be saved.'));
    }
  };

  // A saved provider applies a new model at once. An unsaved one waits for Save.
  const chooseModel = (value: string) => {
    setModel(value);
    if (saved && !connectionDirty && value !== profile?.model) void save(value);
  };

  // Clicking a provider that is ready makes it the active one.
  const chooseProvider = async (item: ProviderView) => {
    picked.current = true;
    setActive(item.kind);
    if (!item.selected && item.model && item.status === 'connected') {
      try {
        await actions.select.mutateAsync(item.kind);
      } catch (error) {
        setNotice(error instanceof Error ? error.message : t('The provider could not be selected.'));
      }
    }
  };

  const test = async () => {
    setNotice(null);
    try {
      const response = await actions.test.mutateAsync(active);
      setNotice(response.ok ? t(response.message ?? 'Connection works.') : response.error?.message ?? t('The connection test failed.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The connection test failed.'));
    }
  };

  const remove = async () => {
    setNotice(null);
    try {
      await actions.remove.mutateAsync(active);
      setAuth(null);
      setNotice(t('Provider removed from this computer.'));
    } catch (error) {
      setNotice(error instanceof Error ? error.message : t('The provider could not be removed.'));
    }
  };

  // Servers without a catalog still need a way to name their model.
  const manualModel = active === 'custom' && catalog.state === 'error';
  const showFields = active !== 'codex' || codexConnected;

  return (
    <div className="space-y-5">
      <section className="space-y-2">
        <div className="text-sm font-medium">{t('Connect your AI')}</div>
        {profiles.map((item) => (
          <ProviderRow key={item.kind} profile={item} active={active === item.kind} onSelect={() => void chooseProvider(item)} />
        ))}
      </section>

      <section className="rounded-xl border border-border-default-secondary p-4">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-medium">{t(providerCopy[active].title)}</h2>
          <Badge tone={statusTone[pending ? 'pending' : profile?.status ?? 'not-configured']}>{t(statusLabel(pending ? 'pending' : profile?.status ?? 'not-configured'))}</Badge>
          {profile?.selected ? <Badge tone="brand">{t('Selected')}</Badge> : null}
        </div>
        <p className="mt-1 text-xs leading-relaxed text-content-default-secondary">{t(providerCopy[active].description)}</p>

        {active === 'openrouter' || active === 'codex' ? (
          <div className="mt-3 rounded-lg border border-border-default-secondary p-2.5">
            {pending ? (
              <div className="space-y-1.5">
                <p className="text-sm">{t(auth.userCode ? 'Enter this one-time code on the OpenAI authorization page.' : auth.authorizeUrl ? 'Finish signing in in your browser.' : 'Requesting an OpenAI device code…')}</p>
                {auth.userCode ? (
                  <>
                    <p className="text-xs text-content-default-secondary">{t('If browser sign-in is unavailable, use a device code. Device-code login must be enabled in ChatGPT or your workspace.')}</p>
                    <div className="flex items-center gap-1">
                      <code dir="ltr">{auth.userCode}</code>
                      <Button variant="ghost" size="sm" onClick={() => void navigator.clipboard?.writeText(auth.userCode ?? '')}>{t('Copy code')}</Button>
                    </div>
                  </>
                ) : null}
                {auth.authorizeUrl ? (
                  <div className="flex items-center gap-1">
                    <span className="min-w-0 flex-1 truncate font-mono text-2xs text-content-default-secondary" dir="ltr">{auth.authorizeUrl}</span>
                    <Button variant="ghost" size="sm" onClick={() => void navigator.clipboard?.writeText(auth.authorizeUrl ?? '')}>{t('Copy')}</Button>
                    <Button variant="secondary" size="sm" onClick={() => void mailCommand('provider_auth_open', { kind: active }).catch(() => setNotice(t('Could not open the sign-in page. Copy the URL to open it manually.')))}>{t(active === 'codex' ? 'Open OpenAI authorization' : 'Open in browser')}</Button>
                  </div>
                ) : null}
                {active === 'codex' && !auth.userCode && auth.authorizeUrl ? <Button variant="ghost" size="sm" loading={actions.authStart.isPending} onClick={() => void startAuth(true)}>{t('Use a device code instead')}</Button> : null}
                <Button variant="ghost" size="sm" disabled={actions.authStart.isPending || actions.authCancel.isPending} onClick={() => void cancelAuth()}>{t('Cancel')}</Button>
              </div>
            ) : (
              <div className="flex flex-wrap items-center gap-1.5">
                {codexConnected ? <p className="text-sm">{[profile.email, profile.plan].filter(Boolean).join(' · ') || t('Authorized')}</p> : (
                  <Button variant="secondary" size="sm" loading={actions.authStart.isPending} onClick={() => void startAuth()}>{t(active === 'codex' ? 'Authorize with OpenAI' : 'Sign in with OpenRouter')}</Button>
                )}
                {active === 'openrouter' ? <span className="text-2xs text-content-default-secondary">{t('or connect with a key below')}</span> : null}
              </div>
            )}
          </div>
        ) : null}

        {showFields ? (
          <div className="mt-3 space-y-3">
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
            {active === 'openrouter' ? (
              <Labeled label={t('API key')}>
                <div className="flex gap-1">
                  <Input type={showKey ? 'text' : 'password'} value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={profile?.configured ? t('Leave blank to keep the saved key') : 'sk-or-v1-…'} dir="ltr" autoComplete="off" />
                  <Button variant="ghost" size="icon-sm" aria-label={t(showKey ? 'Hide key' : 'Show key')} onClick={() => setShowKey((current) => !current)}>
                    {showKey ? <EyeOff /> : <Eye />}
                  </Button>
                </div>
              </Labeled>
            ) : active === 'custom' ? (
              <Labeled label={t('API key (optional)')}>
                <Input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={saved ? t('Leave blank to keep the saved key') : t('Not needed for a local server')} dir="ltr" autoComplete="off" />
              </Labeled>
            ) : null}

            <div className="space-y-1">
              <span className="block text-xs text-content-default-secondary">{t('Model')}</span>
              <div className="flex items-center gap-1">
                {manualModel ? (
                  <Input aria-label={t('Model')} value={model} onChange={(event) => setModel(event.target.value)} onBlur={() => chooseModel(model.trim())} placeholder="model-id" dir="ltr" />
                ) : (
                  <ModelPicker models={models} value={model} loading={catalog.state !== 'ready' && canLoadModels} disabled={catalog.state !== 'ready' || busy} onChange={chooseModel} />
                )}
                <Button variant="ghost" size="icon-sm" aria-label={t('Refresh models')} disabled={!canLoadModels || catalog.state === 'loading'} onClick={() => void loadModels()}>
                  <RefreshCw className={catalog.state === 'loading' ? 'animate-spin' : undefined} />
                </Button>
              </div>
              {catalog.state === 'error' ? (
                <p className="text-2xs text-content-warning-primary">
                  {manualModel ? t('This server did not list its models. Type the model ID.') : catalog.message}
                </p>
              ) : null}
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              {!saved || connectionDirty ? (
                <Button variant="primary" size="sm" loading={actions.save.isPending} disabled={!model.trim() || busy} onClick={() => void save()}>{t('Save provider')}</Button>
              ) : null}
              <Button variant="secondary" size="sm" loading={actions.test.isPending} disabled={!saved || connectionDirty || busy} onClick={() => void test()}>{t('Test connection')}</Button>
              <Button variant="ghost" size="sm" className="ms-auto" disabled={(!profile?.configured && !codexConnected) || busy} onClick={() => void remove()}><Trash2 /> {t('Disconnect')}</Button>
            </div>
            {connectionDirty ? <p className="text-2xs text-content-warning-primary">{t('Save your changes before testing the connection.')}</p> : null}
          </div>
        ) : null}
        {active === 'codex' && !codexConnected && profile?.configured && !pending ? (
          <Button variant="ghost" size="sm" onClick={() => void remove()}><Trash2 /> {t('Disconnect')}</Button>
        ) : null}
        {notice || profile?.error ? <p role="status" className="mt-2 rounded-md bg-surface-default-secondary px-2 py-1 text-xs text-content-default-secondary">{notice ?? t(profile?.error ?? '')}</p> : null}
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

function ModelPicker({
  models,
  value,
  loading,
  disabled,
  onChange,
}: {
  models: ModelSummary[];
  value: string;
  loading: boolean;
  disabled: boolean;
  onChange: (id: string) => void;
}) {
  const { t, number } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const needle = query.trim().toLowerCase();
  const shown = needle ? models.filter((item) => `${item.name} ${item.id}`.toLowerCase().includes(needle)) : models;
  const current = models.find((item) => item.id === value);
  const label = current?.name ?? (value || (loading ? t('Loading models…') : t('Choose a model')));

  return (
    <Popover open={open} onOpenChange={(next) => { setOpen(next); if (!next) setQuery(''); }}>
      <PopoverTrigger asChild>
        <button
          type="button"
          role="combobox"
          aria-label={t('Model')}
          aria-expanded={open}
          aria-haspopup="listbox"
          disabled={disabled}
          className="flex h-[var(--control-h)] min-w-0 flex-1 items-center gap-2 rounded-lg border border-border-default-primary bg-surface-default-primary px-3 text-start text-base disabled:opacity-50"
        >
          <span className={cn('min-w-0 flex-1 truncate', !value && 'text-content-default-tertiary')} dir="auto">{label}</span>
          <ChevronDown className="size-4 shrink-0 text-content-default-secondary" aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-[var(--radix-popover-trigger-width)] min-w-64 p-1.5">
        <Input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t('Search models')} aria-label={t('Search models')} dir="ltr" autoComplete="off" className="mb-1 h-8 text-sm" />
        <div role="listbox" aria-label={t('Model')} className="max-h-60 overflow-y-auto">
          {shown.length === 0 ? <p className="px-2 py-3 text-center text-xs text-content-default-secondary">{t(models.length === 0 ? 'No models yet.' : 'No models match.')}</p> : null}
          {shown.map((item) => (
            <button
              key={item.id}
              type="button"
              role="option"
              aria-selected={item.id === value}
              onClick={() => { onChange(item.id); setOpen(false); }}
              className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-start text-xs hover:bg-surface-hover"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate">{item.name}</span>
                {item.name !== item.id ? <span className="block truncate font-mono text-2xs text-content-default-secondary" dir="ltr">{item.id}</span> : null}
              </span>
              {item.contextWindow ? <span className="text-2xs text-content-default-secondary">{number(item.contextWindow)}</span> : null}
              {!item.tools ? <Badge tone="warning">{t('No tools')}</Badge> : null}
              {item.id === value ? <Check className="size-3.5 text-content-brand-primary" aria-hidden="true" /> : null}
            </button>
          ))}
        </div>
      </PopoverContent>
    </Popover>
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
