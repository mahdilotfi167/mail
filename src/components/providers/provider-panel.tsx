import {
  AlertTriangle,
  ArrowRight,
  ArrowUpRight,
  Check,
  CheckCircle2,
  Copy,
  Eye,
  EyeOff,
  FlaskConical,
  Info,
  KeyRound,
  Loader2,
  LogOut,
  ShieldCheck,
} from 'lucide-react';
import {
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { providerReadiness, useDemoStore } from '@/demo/store';
import {
  PROVIDERS,
  findModel,
} from '@/demo/mock-data';
import type { ProviderId } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { copyText } from '@/lib/clipboard';
import { openExternal } from '@/lib/navigation';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { ProviderMark } from '@/components/brand/provider-mark';
import { StatusPill } from '@/components/ui/status-pill';
import { Separator } from '@/components/ui/separator';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  ModelCombobox,
} from './model-combobox';

type NoticeTone = 'positive' | 'negative' | 'info' | 'warning';

interface Notice {
  tone: NoticeTone;
  title: string;
}

interface FormState {
  model: string;
  apiKey: string;
  baseURL: string;
}

function formFromProfile(profile: {
  model: string;
  apiKey: string;
  baseURL: string;
}): FormState {
  return {
    model: profile.model,
    apiKey: profile.apiKey,
    baseURL: profile.baseURL,
  };
}

function isLoopback(hostname: string) {
  return (
    hostname === 'localhost' ||
    hostname === '127.0.0.1' ||
    hostname === '[::1]' ||
    hostname === '::1'
  );
}

function validBaseUrl(value: string): boolean {
  try {
    const url = new URL(value);
    if (url.protocol === 'https:') return true;
    if (url.protocol === 'http:' && isLoopback(url.hostname)) return true;
    return false;
  } catch {
    return false;
  }
}

export function ProviderPanel({ providerId }: { providerId: ProviderId }) {
  const { state, selectedProfile, saveProvider, disconnectProvider, startCodexAuth, completeCodexAuth, cancelCodexAuth, failCodexAuth, setProviderAccess, markCatalogLoaded } = useDemoStore();
  const { t, time } = useI18n();
  const provider = PROVIDERS[providerId];
  const readiness = providerReadiness(state, providerId);
  const [form, setForm] = useState<FormState>(() => formFromProfile(selectedProfile));
  const [notice, setNotice] = useState<Notice | null>(null);
  const [showKey, setShowKey] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [oauthBusy, setOauthBusy] = useState(false);
  const [checkingAuth, setCheckingAuth] = useState(false);
  const [codeCopied, setCodeCopied] = useState(false);
  const [disconnectOpen, setDisconnectOpen] = useState(false);
  const pendingCardRef = useRef<HTMLDivElement>(null);
  const timers = useRef<number[]>([]);

  const pending = providerId === 'codex' && selectedProfile.codex.phase === 'pending';

  useEffect(() => {
    if (!pending) return;
    const card = pendingCardRef.current;
    if (!card) return;
    card.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    card.focus({ preventScroll: true });
  }, [pending]);

  useEffect(() => {
    setForm(formFromProfile(selectedProfile));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [providerId, selectedProfile.savedAt, selectedProfile.codex.phase]);

  useEffect(() => {
    setNotice(null);
    setShowKey(false);
  }, [providerId]);

  useEffect(
    () => () => {
      for (const timer of timers.current) window.clearTimeout(timer);
    },
    [],
  );

  useEffect(() => {
    if (
      providerId !== 'codex' ||
      selectedProfile.codex.phase !== 'pending' ||
      !selectedProfile.codex.expiresAt
    ) {
      return;
    }
    const remaining = selectedProfile.codex.expiresAt - Date.now();
    if (remaining <= 0) {
      failCodexAuth('Authorization code expired. Start again.');
      return;
    }
    const timer = window.setTimeout(() => {
      failCodexAuth('Authorization code expired. Start again.');
    }, remaining);
    return () => window.clearTimeout(timer);
  }, [
    providerId,
    selectedProfile.codex.phase,
    selectedProfile.codex.expiresAt,
    failCodexAuth,
  ]);

  const schedule = (callback: () => void, delay: number) => {
    const timer = window.setTimeout(callback, delay);
    timers.current.push(timer);
    return timer;
  };

  const isDirty =
    form.model !== selectedProfile.model ||
    form.apiKey !== selectedProfile.apiKey ||
    form.baseURL !== selectedProfile.baseURL;

  const saved = selectedProfile.saved;
  const codexPhase = selectedProfile.codex.phase;

  const loadDisabledReason = useMemo(() => {
    if (providerId === 'codex' && codexPhase !== 'connected') {
      return t("Authorize with OpenAI to load your subscription's models.");
    }
    if (providerId === 'custom' && !validBaseUrl(form.baseURL)) {
      return t('Enter and save a base URL before loading models.');
    }
    return undefined;
  }, [codexPhase, form.baseURL, providerId, t]);

  const validate = (): string | null => {
    if (!form.model.trim()) {
      return t('Enter a model ID to continue.');
    }
    if (providerId === 'openrouter' && !form.apiKey.trim()) {
      return t('Enter an API key to continue.');
    }
    if (providerId === 'custom') {
      if (!form.baseURL.trim()) return t('Enter a base URL to continue.');
      if (!validBaseUrl(form.baseURL)) {
        return t('Use HTTPS for remote endpoints. Loopback HTTP is allowed for local models.');
      }
    }
    return null;
  };

  const clearNotice = () => setNotice(null);

  const save = () => {
    const error = validate();
    if (error) {
      setNotice({ tone: 'negative', title: error });
      return;
    }
    setSaving(true);
    setNotice(null);
    schedule(() => {
      if (providerId !== 'codex') setProviderAccess(providerId, true);
      saveProvider(providerId, {
        model: form.model.trim(),
        apiKey: form.apiKey.trim(),
        baseURL: form.baseURL.trim(),
      });
      setSaving(false);
      setNotice({
        tone: 'positive',
        title: t('Provider settings saved.'),
      });
    }, 650);
  };

  const authorizeCodex = () => {
    clearNotice();
    startCodexAuth();
  };

  const checkCodex = () => {
    setCheckingAuth(true);
    schedule(() => {
      completeCodexAuth();
      setCheckingAuth(false);
    }, 1150);
  };

  const cancelCodex = () => {
    cancelCodexAuth();
    setNotice({ tone: 'info', title: t('Authorization was cancelled.') });
  };

  const copyCode = async () => {
    const code = selectedProfile.codex.userCode;
    if (!code) return;
    if (await copyText(code)) {
      setCodeCopied(true);
      schedule(() => setCodeCopied(false), 1600);
    }
  };

  const signInOpenRouter = () => {
    setOauthBusy(true);
    setNotice(null);
    schedule(() => {
      const key = 'sk-or-v1-oauth-9b3d7a1c4e2f8a6b';
      setForm((current) => ({ ...current, apiKey: key }));
      setProviderAccess('openrouter', true);
      setOauthBusy(false);
      setNotice({
        tone: 'positive',
        title: t('Signed in with OpenRouter. Review your model and save.'),
      });
    }, 1150);
  };

  const testConnection = () => {
    if (!saved || isDirty || testing) return;
    const model = findModel(providerId, selectedProfile.model);
    if (model?.tools === false) {
      setNotice({
        tone: 'negative',
        title: t('This model cannot call tools. The agent may not work correctly.'),
      });
      return;
    }
    setTesting(true);
    setNotice({ tone: 'info', title: t('Testing the model and tool calling…') });
    schedule(() => {
      setTesting(false);
      setNotice({
        tone: 'positive',
        title: t(
          "Connection works. The model answered and called a test tool. You're ready to chat.",
        ),
      });
    }, 1650);
  };

  const disconnect = () => {
    disconnectProvider(providerId);
    setDisconnectOpen(false);
    setNotice({
      tone: 'info',
      title: t('Provider disconnected. Chat history is untouched.'),
    });
  };

  const statusLabel = t(readiness.labelKey);
  const statusIcon =
    readiness.tone === 'positive' ? (
      <CheckCircle2 className="size-3" aria-hidden="true" />
    ) : readiness.tone === 'warning' ? (
      <Loader2 className="size-3 animate-spin" aria-hidden="true" />
    ) : readiness.tone === 'negative' ? (
      <AlertTriangle className="size-3" aria-hidden="true" />
    ) : undefined;

  const primaryLabel =
    providerId === 'codex'
      ? codexPhase === 'connected'
        ? t('Save settings')
        : t('Authorize with OpenAI')
      : t('Save provider');

  const primaryAction =
    providerId === 'codex'
      ? codexPhase === 'connected'
        ? save
        : authorizeCodex
      : save;

  const showDisconnect =
    !pending &&
    (providerId === 'codex' ? codexPhase === 'connected' : saved);

  return (
    <>
      <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary">
        <div className="flex items-start gap-3 border-b border-border-default-secondary p-5">
          <ProviderMark provider={providerId} size="lg" />
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-[17px] font-bold leading-tight text-content-default-primary">
                {t(provider.name)}
              </h2>
              {providerId === 'codex' ? (
                <span className="inline-flex items-center gap-1 rounded-full border border-border-default-secondary px-2 py-0.5 text-[10px] font-medium text-content-default-secondary">
                  <FlaskConical className="size-3" aria-hidden="true" />
                  {t('Experimental')}
                </span>
              ) : null}
            </div>
            <p className="mt-1 text-[12px] leading-relaxed text-content-default-secondary">
              {providerId === 'codex'
                ? t(
                    "Approve access on OpenAI's website. We use the Codex device-code sign-in flow.",
                  )
                : providerId === 'openrouter'
                  ? t('Use your OpenRouter key and the exact model ID from its catalog.')
                  : t(
                      'Connect any provider that supports OpenAI-compatible Chat Completions.',
                    )}
            </p>
          </div>
          <StatusPill
            tone={readiness.tone}
            label={statusLabel}
            icon={statusIcon}
            className="mt-0.5"
          />
        </div>

        <div className="space-y-5 p-5">
          {providerId === 'codex' ? (
            <>
              {codexPhase === 'connected' ? (
                <div className="rounded-xl border border-transparent bg-surface-positive-secondary p-3.5">
                  <div className="flex items-start gap-2.5">
                    <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-default-primary text-content-positive-primary">
                      <ShieldCheck className="size-4" aria-hidden="true" />
                    </span>
                    <div className="min-w-0">
                      <p className="text-[12.5px] font-bold text-content-positive-on-secondary">
                        {t('Authorized with OpenAI')}
                      </p>
                      <p className="mt-0.5 text-[11.5px] leading-relaxed text-content-positive-on-secondary">
                        {selectedProfile.codex.email ?? t('Your ChatGPT account')}
                        {selectedProfile.codex.plan
                          ? ` · ${t('Plan: {plan}', { plan: selectedProfile.codex.plan })}`
                          : ''}
                      </p>
                      <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-positive-on-secondary">
                        {t(
                          'Your session refreshes automatically when needed. Model access and usage limits follow your ChatGPT account.',
                        )}
                      </p>
                    </div>
                  </div>
                </div>
              ) : codexPhase === 'pending' ? (
                <div
                  ref={pendingCardRef}
                  tabIndex={-1}
                  role="group"
                  aria-label={t('Finish signing in with OpenAI')}
                  className="rounded-xl border border-border-brand-primary/50 bg-surface-brand-secondary p-4"
                >
                  <div className="flex items-start gap-2.5">
                    <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-default-primary text-content-brand-primary">
                      <KeyRound className="size-4" aria-hidden="true" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <h3 className="text-[13px] font-bold text-content-brand-on-secondary">
                        {t('Finish signing in with OpenAI')}
                      </h3>
                      <p className="mt-1 text-[11.5px] leading-relaxed text-content-brand-on-secondary">
                        {t(
                          "Copy this one-time code, open OpenAI's authorization page, and approve your account.",
                        )}
                      </p>
                    </div>
                  </div>

                  <div className="mt-3 flex flex-col gap-2 sm:flex-row">
                    <div className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-xl border border-border-default-secondary bg-surface-default-primary px-3 py-2.5">
                      <code
                        dir="ltr"
                        className="font-mono text-[20px] font-bold tracking-[0.14em] text-content-default-primary"
                      >
                        {selectedProfile.codex.userCode ?? '••••-••••'}
                      </code>
                      <button
                        type="button"
                        onClick={() => void copyCode()}
                        className="inline-flex h-7 shrink-0 items-center gap-1 rounded-md px-2 text-[10.5px] font-medium text-content-brand-primary hover:bg-surface-brand-secondary"
                      >
                        {codeCopied ? (
                          <Check className="size-3.5" aria-hidden="true" />
                        ) : (
                          <Copy className="size-3.5" aria-hidden="true" />
                        )}
                        {codeCopied ? t('Code copied') : t('Copy code')}
                      </button>
                    </div>
                    <Button
                      type="button"
                      variant="primary"
                      onClick={() =>
                        openExternal(
                          selectedProfile.codex.verificationUrl ??
                            'https://auth.openai.com/codex/device',
                        )
                      }
                    >
                      {t('Open OpenAI authorization')}
                      <ArrowUpRight data-mirror-rtl aria-hidden="true" />
                    </Button>
                  </div>

                  <p className="mt-2.5 text-[10.5px] leading-relaxed text-content-brand-on-secondary">
                    {t(
                      'Code expires at {time}. You can close this page; approval checks continue in the background.',
                      {
                        time: selectedProfile.codex.expiresAt
                          ? time(selectedProfile.codex.expiresAt)
                          : '—',
                      },
                    )}
                  </p>

                  <div className="mt-3 flex flex-wrap items-center gap-1">
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={checkCodex}
                      loading={checkingAuth}
                    >
                      {checkingAuth ? t('Waiting for approval…') : t('Check authorization')}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      onClick={cancelCodex}
                      disabled={checkingAuth}
                    >
                      {t('Cancel authorization')}
                    </Button>
                  </div>
                </div>
              ) : codexPhase === 'error' ? (
                <div className="flex items-start gap-2.5 rounded-xl bg-surface-negative-secondary p-3.5 text-content-negative-on-secondary">
                  <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                  <div>
                    <p className="text-[12.5px] font-bold">
                      {t('Authorization failed')}
                    </p>
                    <p className="mt-0.5 text-[11.5px] leading-relaxed">
                      {t(
                        selectedProfile.codex.error ??
                          'Something went wrong. Try again.',
                      )}
                    </p>
                  </div>
                </div>
              ) : (
                <div className="flex items-start gap-2.5 rounded-xl border border-border-default-secondary bg-surface-default-secondary/60 p-3">
                  <Info className="mt-0.5 size-4 shrink-0 text-content-default-secondary" aria-hidden="true" />
                  <p className="text-[11px] leading-relaxed text-content-default-secondary">
                    {t(
                      'Unofficial OpenAI endpoint. It may change or stop working.',
                    )}
                  </p>
                </div>
              )}
            </>
          ) : null}

          {providerId === 'openrouter' ? (
            <>
              <Button
                type="button"
                variant="outline"
                className="w-full justify-start"
                onClick={signInOpenRouter}
                loading={oauthBusy}
                disabled={pending}
              >
                <span className="flex size-6 items-center justify-center rounded-full bg-surface-brand-secondary">
                  <ProviderMark provider="openrouter" size="xs" />
                </span>
                {oauthBusy ? t('Working…') : t('Sign in with OpenRouter')}
                {oauthBusy ? null : (
                  <ArrowUpRight className="ms-auto" data-mirror-rtl aria-hidden="true" />
                )}
              </Button>
              <div className="flex items-center gap-3">
                <Separator className="flex-1" />
                <span className="text-[10px] text-content-default-secondary">
                  {t('or connect with a key')}
                </span>
                <Separator className="flex-1" />
              </div>
            </>
          ) : null}

          {providerId === 'custom' ? (
            <div>
              <label
                htmlFor={`base-url-${providerId}`}
                className="mb-2 block text-sm font-medium text-content-default-primary"
              >
                {t('Provider base URL')}
              </label>
              <input
                id={`base-url-${providerId}`}
                value={form.baseURL}
                onChange={(event) =>
                  setForm((current) => ({ ...current, baseURL: event.target.value }))
                }
                placeholder="https://api.example.com/v1"
                dir="ltr"
                autoComplete="off"
                spellCheck={false}
                className="h-10 w-full rounded-[10px] border border-border-default-primary bg-surface-default-primary px-3 font-mono text-[12px] text-content-default-primary placeholder:text-content-default-tertiary "
              />
              <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
                {t(
                  'Include the API prefix, such as /v1. We add /chat/completions.',
                )}
              </p>
            </div>
          ) : null}

          {providerId !== 'codex' ? (
            <div>
              <label
                htmlFor={`api-key-${providerId}`}
                className="mb-2 block text-sm font-medium text-content-default-primary"
              >
                {providerId === 'custom' ? t('API key (optional)') : t('API key')}
              </label>
              <div className="relative">
                <input
                  id={`api-key-${providerId}`}
                  type={showKey ? 'text' : 'password'}
                  value={form.apiKey}
                  onChange={(event) =>
                    setForm((current) => ({ ...current, apiKey: event.target.value }))
                  }
                  autoComplete="off"
                  spellCheck={false}
                  dir="ltr"
                  placeholder={providerId === 'custom' ? t('Optional') : 'sk-or-v1-…'}
                  className="h-10 w-full rounded-[10px] border border-border-default-primary bg-surface-default-primary pe-16 ps-3 font-mono text-[12px] text-content-default-primary placeholder:text-content-default-tertiary "
                />
                <button
                  type="button"
                  onClick={() => setShowKey((current) => !current)}
                  className="absolute end-1 top-1 flex h-8 items-center gap-1 rounded-md px-2 text-[10.5px] font-medium text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary"
                  aria-label={showKey ? t('Hide') : t('Show')}
                >
                  {showKey ? (
                    <EyeOff className="size-3.5" aria-hidden="true" />
                  ) : (
                    <Eye className="size-3.5" aria-hidden="true" />
                  )}
                  {showKey ? t('Hide') : t('Show')}
                </button>
              </div>
              <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
                {t(
                  'Stored locally in this extension, never included in exports.',
                )}
              </p>
            </div>
          ) : null}

          <ModelCombobox
            key={providerId}
            providerId={providerId}
            value={form.model}
            onChange={(model) =>
              setForm((current) => ({ ...current, model }))
            }
            loaded={selectedProfile.catalogLoaded}
            hostAccess={selectedProfile.hostAccess}
            onLoaded={() => markCatalogLoaded(providerId)}
            onRequestAccess={() => setProviderAccess(providerId, true)}
            disabled={pending || saving}
            loadDisabledReason={loadDisabledReason}
          />

          <div className="flex flex-col gap-3 border-t border-border-default-secondary pt-4 sm:flex-row sm:items-start">
            <Button
              type="button"
              variant="primary"
              size="lg"
              className="sm:min-w-40"
              onClick={primaryAction}
              loading={saving}
              disabled={pending || checkingAuth || oauthBusy || testing}
            >
              {saving ? t('Saving…') : primaryLabel}
              {saving ? null : (
                <ArrowRight data-mirror-rtl aria-hidden="true" />
              )}
            </Button>
            <div className="min-w-0">
              <Button
                type="button"
                variant="outline"
                size="lg"
                onClick={testConnection}
                loading={testing}
                disabled={!saved || isDirty || pending || saving || oauthBusy}
              >
                {t('Test connection')}
              </Button>
              <p className="mt-1.5 text-[10px] leading-relaxed text-content-default-secondary">
                {!saved || isDirty
                  ? t('Save your changes before testing the connection.')
                  : t('Runs one tiny generation and a tool-call probe.')}
              </p>
            </div>
          </div>

          {notice ? <NoticeBanner notice={notice} /> : null}

          {showDisconnect ? (
            <>
              <Separator />
              <button
                type="button"
                onClick={() => setDisconnectOpen(true)}
                className="inline-flex items-center gap-1.5 rounded-md px-1 py-1 text-[11px] font-medium text-content-negative-primary hover:underline"
              >
                <LogOut className="size-3.5" aria-hidden="true" />
                {providerId === 'codex'
                  ? t('Disconnect OpenAI account')
                  : t('Disconnect provider')}
              </button>
            </>
          ) : null}
        </div>
      </div>

      <Dialog open={disconnectOpen} onOpenChange={setDisconnectOpen}>
        <DialogContent className="max-w-sm">
          <DialogTitle>{t('Disconnect provider?')}</DialogTitle>
          <DialogDescription>
            {t(
              'This removes the stored credentials from this extension and revokes provider site access. Chat history is untouched.',
            )}
          </DialogDescription>
          <div className="mt-5 flex flex-row-reverse items-center gap-2">
            <Button type="button" variant="destructive" onClick={disconnect}>
              {t('Disconnect provider')}
            </Button>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setDisconnectOpen(false)}
            >
              {t('Cancel')}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}

function NoticeBanner({ notice }: { notice: Notice }) {
  const tone = notice.tone;
  const Icon =
    tone === 'positive'
      ? CheckCircle2
      : tone === 'negative'
        ? AlertTriangle
        : tone === 'warning'
          ? AlertTriangle
          : Info;
  return (
    <div
      role={tone === 'negative' ? 'alert' : 'status'}
      className={cn(
        'flex items-start gap-2 rounded-lg px-3 py-2.5 text-[11.5px] leading-relaxed',
        tone === 'positive' &&
          'bg-surface-positive-secondary text-content-positive-on-secondary',
        tone === 'negative' &&
          'bg-surface-negative-secondary text-content-negative-on-secondary',
        tone === 'warning' &&
          'bg-surface-warning-secondary text-content-warning-on-secondary',
        tone === 'info' && 'bg-surface-default-secondary text-content-default-secondary',
      )}
    >
      <Icon className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>{notice.title}</span>
    </div>
  );
}
