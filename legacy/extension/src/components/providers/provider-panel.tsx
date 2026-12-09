import {
  AlertTriangle,
  ArrowRight,
  ArrowUpRight,
  Check,
  CheckCircle2,
  Copy,
  Eye,
  EyeOff,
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
import { useSettings, withProviderLock } from '@/storage/settings-context';
import { containsProviderAccess, disconnectProvider, providerReadiness, saveCatalog, saveProfile, type ProviderForm } from '@/storage/settings';
import { CODEX_VERIFICATION_URL, normalizeBaseURL, PROVIDERS, type ProviderId } from '@/providers/config';
import { codexCommand } from '@/providers/codex/client';
import { errorKey, ProviderError, requestProviderAccess, type ProviderErrorCode } from '@/providers/network';
import { authorizeOpenRouter } from '@/providers/openrouter';
import { listModels, testConnection as probeConnection } from '@/providers/registry';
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

const formFromProfile = ({ model, baseURL }: Pick<ProviderForm, 'model' | 'baseURL'>): ProviderForm => ({ model, baseURL, apiKey: '' });

function validBaseUrl(value: string): boolean {
  try {
    normalizeBaseURL(value);
    return true;
  } catch {
    return false;
  }
}

export function ProviderPanel({ providerId }: { providerId: ProviderId }) {
  const { state, providerBusy } = useSettings();
  const selectedProfile = state.profiles[providerId];
  const { codex } = state;
  const { t, time } = useI18n();
  const provider = PROVIDERS[providerId];
  const readiness = providerReadiness(state, providerId);
  const [form, setForm] = useState<ProviderForm>(() => formFromProfile(selectedProfile));
  const [notice, setNotice] = useState<Notice | null>(null);
  const [showKey, setShowKey] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [oauthBusy, setOauthBusy] = useState(false);
  const [checkingAuth, setCheckingAuth] = useState(false);
  const [codeCopied, setCodeCopied] = useState(false);
  const [disconnectOpen, setDisconnectOpen] = useState(false);
  const pendingCardRef = useRef<HTMLDivElement>(null);
  const copyTimer = useRef<number>(undefined);
  const testAbort = useRef<AbortController>(undefined);

  const pending = providerId === 'codex' && codex.phase === 'pending';

  useEffect(() => {
    if (!pending) return;
    const card = pendingCardRef.current;
    if (!card) return;
    card.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    card.focus({ preventScroll: true });
  }, [pending]);

  useEffect(() => {
    setForm(formFromProfile(selectedProfile));
  }, [providerId, selectedProfile.savedAt, selectedProfile.baseURL, selectedProfile.model]);

  useEffect(() => {
    setNotice(null);
    setShowKey(false);
  }, [providerId]);

  useEffect(
    () => () => {
      window.clearTimeout(copyTimer.current);
      testAbort.current?.abort();
    },
    [],
  );

  useEffect(() => {
    if (!pending || codex.phase !== 'pending') return;
    const poll = () => { void codexCommand({ action: 'poll' }).catch(() => undefined); };
    const interval = window.setInterval(poll, codex.intervalMs);
    const expiry = window.setTimeout(poll, Math.max(0, codex.expiresAt - Date.now()));
    poll();
    return () => { window.clearInterval(interval); window.clearTimeout(expiry); };
  }, [pending, codex]);

  const isDirty =
    form.model !== selectedProfile.model ||
    Boolean(form.apiKey || form.clearKey) ||
    form.baseURL !== selectedProfile.baseURL;

  const saved = selectedProfile.saved && (providerId !== 'codex' || codex.phase === 'connected');
  const codexPhase = codex.phase;
  const formLocked = pending || saving || testing || oauthBusy || providerBusy;
  const formBase = providerId === 'custom' && validBaseUrl(form.baseURL) ? normalizeBaseURL(form.baseURL) : '';
  const catalogMatches = providerId !== 'custom' || formBase === selectedProfile.baseURL;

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
    if (providerId === 'openrouter' && !form.apiKey.trim() && !selectedProfile.hasKey) {
      return t('Enter an API key to continue.');
    }
    if (providerId === 'custom') {
      if (!form.baseURL.trim()) return t('Enter a base URL to continue.');
      if (!validBaseUrl(form.baseURL)) {
        return t('Use HTTPS remotely or loopback HTTP locally. Do not include credentials, a query, or a fragment in the URL.');
      }
    }
    return null;
  };

  const fail = (error: unknown, fallback: ProviderErrorCode) => setNotice({ tone: 'negative', title: t(errorKey(error, fallback)) });

  const withAccess = async (fn: () => Promise<void>, fallback: ProviderErrorCode) => {
    setNotice(null);
    try {
      // Start the optional host request synchronously in the click handler.
      if (!await requestProviderAccess(providerId, formBase)) throw new ProviderError('permission');
      if (!await withProviderLock(fn)) {
        setNotice({ tone: 'warning', title: t('Wait for the current AI request to finish.') });
      }
    } catch (error) { fail(error, fallback); }
  };

  const save = async () => {
    const error = validate();
    if (error) {
      setNotice({ tone: 'negative', title: error });
      return;
    }
    setSaving(true);
    await withAccess(async () => {
      await saveProfile(providerId, form);
      setForm(formFromProfile({ ...form, model: form.model.trim(), baseURL: formBase }));
      setNotice({
        tone: 'positive',
        title: t('Provider settings saved.'),
      });
    }, 'storage');
    setSaving(false);
  };

  const authorizeCodex = async () => {
    setSaving(true);
    await withAccess(async () => {
      if (form.model.trim()) await saveProfile('codex', form);
      await codexCommand({ action: 'start' });
    }, 'codexDevice');
    setSaving(false);
  };

  const checkCodex = async () => {
    setCheckingAuth(true);
    setNotice(null);
    try { await codexCommand({ action: 'poll' }); }
    catch (error) { fail(error, 'network'); }
    finally { setCheckingAuth(false); }
  };

  const cancelCodex = async () => {
    try {
      await codexCommand({ action: 'cancel' });
      setNotice({ tone: 'info', title: t('Authorization was cancelled.') });
    } catch (error) { fail(error, 'storage'); }
  };

  const copyCode = async () => {
    const code = codex.phase === 'pending' && codex.userCode;
    if (!code) return;
    if (await copyText(code)) {
      setCodeCopied(true);
      window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCodeCopied(false), 1600);
    }
  };

  const signInOpenRouter = async () => {
    setOauthBusy(true);
    await withAccess(async () => {
      const key = await authorizeOpenRouter();
      setForm((current) => ({ ...current, apiKey: key }));
      setNotice({
        tone: 'positive',
        title: t('Signed in with OpenRouter. Review your model and save.'),
      });
    }, 'oauth');
    setOauthBusy(false);
  };

  const testConnection = async () => {
    if (!saved || isDirty || formLocked) return;
    setTesting(true);
    setNotice({ tone: 'info', title: t('Testing the model and tool calling…') });
    const controller = new AbortController();
    testAbort.current = controller;
    try {
      const ran = await withProviderLock(async () => {
        await probeConnection(providerId, controller.signal);
        setNotice({ tone: 'positive', title: t("Connection works. The model answered and called a test tool. You're ready to chat.") });
      });
      if (!ran) setNotice({ tone: 'warning', title: t('Wait for the current AI request to finish.') });
    } catch (error) {
      if (!controller.signal.aborted) fail(error, providerId === 'codex' ? 'codexBackend' : 'response');
    } finally {
      testAbort.current = undefined;
      setTesting(false);
    }
  };

  const disconnect = async () => {
    setDisconnectOpen(false);
    try {
      const ran = await withProviderLock(async () => {
        const revoked = await disconnectProvider(providerId);
        setNotice({ tone: revoked ? 'info' : 'warning', title: revoked
          ? t('Provider disconnected. Chat history is untouched.')
          : t('Provider disconnected. Chat history is untouched. Review Chrome’s extension site access to remove the remaining permission.') });
      });
      if (!ran) setNotice({ tone: 'warning', title: t('Wait for the current AI request to finish.') });
    } catch (error) { fail(error, 'storage'); }
  };

  const discover = async (explicit: boolean, signal: AbortSignal) => {
    const useSaved = !form.apiKey && !form.clearKey && catalogMatches;
    const request = explicit ? requestProviderAccess(providerId, formBase) : containsProviderAccess(providerId, formBase);
    if (!await request) {
      if (!explicit) return;
      throw new ProviderError('permission');
    }
    signal.throwIfAborted();
    const models = await listModels(providerId, form, signal);
    signal.throwIfAborted();
    if (useSaved && (selectedProfile.saved || providerId !== 'custom')) await saveCatalog(providerId, formBase, models);
    return models;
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
    (providerId === 'codex' ? codexPhase === 'connected' || selectedProfile.saved || selectedProfile.hostAccess : saved || selectedProfile.hostAccess);

  return (
    <>
      <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary">
        <div className="flex items-start gap-3 border-b border-border-default-secondary p-5">
          <ProviderMark provider={providerId} size="lg" />
          <div className="min-w-0 flex-1">
            <h2 className="text-[17px] font-bold leading-tight text-content-default-primary">
              {t(provider.name)}
            </h2>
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
                         {codex.email ?? t('Your ChatGPT account')}
                         {codex.plan
                           ? ` · ${t('Plan: {plan}', { plan: codex.plan })}`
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
                         {codex.userCode}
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
                       onClick={() => openExternal(CODEX_VERIFICATION_URL)}
                    >
                      {t('Open OpenAI authorization')}
                      <ArrowUpRight data-mirror-rtl aria-hidden="true" />
                    </Button>
                  </div>

                  <p className="mt-2.5 text-[10.5px] leading-relaxed text-content-brand-on-secondary">
                    {t(
                      'Code expires at {time}. You can close this page; approval checks continue in the background.',
                      {
                         time: time(codex.expiresAt),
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
                         codex.error ??
                          'Something went wrong. Try again.',
                      )}
                    </p>
                  </div>
                </div>
              ) : null}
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
                 disabled={formLocked}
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
                 disabled={formLocked}
                 maxLength={2048}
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
                  disabled={formLocked}
                  maxLength={8192}
                  onChange={(event) =>
                    setForm((current) => ({ ...current, apiKey: event.target.value, clearKey: false }))
                  }
                  autoComplete="off"
                  spellCheck={false}
                  dir="ltr"
                  placeholder={selectedProfile.hasKey && !form.clearKey && catalogMatches ? t('Saved key · leave blank to keep it') : providerId === 'custom' ? t('Optional') : 'sk-or-v1-…'}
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
              {providerId === 'custom' && selectedProfile.hasKey && catalogMatches ? (
                <Button type="button" size="sm" variant="ghost" disabled={formLocked} onClick={() => setForm(current => ({ ...current, apiKey: '', clearKey: !current.clearKey }))}>
                  {form.clearKey ? t('Keep saved API key') : t('Remove saved API key')}
                </Button>
              ) : null}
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
            catalog={catalogMatches && !form.apiKey && !form.clearKey ? selectedProfile.catalog : undefined}
            hostAccess={catalogMatches && selectedProfile.hostAccess}
            onLoad={discover}
            source={[form.baseURL, form.apiKey, form.clearKey, selectedProfile.savedAt, codexPhase].join('\0')}
            canAutoLoad={catalogMatches && selectedProfile.hostAccess && !form.apiKey && !form.clearKey && (providerId === 'codex' || selectedProfile.saved)}
            disabled={formLocked}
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
              disabled={formLocked || checkingAuth}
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
                disabled={!saved || !selectedProfile.model || !selectedProfile.hostAccess || isDirty || formLocked}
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
                 disabled={formLocked}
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
