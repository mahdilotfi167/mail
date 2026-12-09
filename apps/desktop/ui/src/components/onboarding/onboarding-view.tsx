import { useEffect, useState } from 'react';
import {
  ArrowLeft,
  Check,
  Cloud,
  HardDrive,
  Loader2,
  LockKeyhole,
  Mail,
  ShieldCheck,
  Sparkles,
  Wifi,
} from 'lucide-react';
import { mailCommand, useMock } from '@/api/client';
import type { Settings, SyncState } from '@/api/types';
import { checkEwsEndpoint, connectExchangeFields, isMailboxAddress } from '@/lib/account-setup';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Checkbox } from '@/components/ui/checkbox';
import { Badge } from '@/components/ui/badge';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { Progress } from '@/components/ui/progress';
import { SegmentedControl } from '@/components/ui/tabs';

const DEMO_ENDPOINT = 'http://127.0.0.1:8080/EWS/Exchange.asmx';

export function OnboardingView({ onDone }: { onDone: () => void }) {
  const { t, number, list } = useI18n();
  const { settings, setSettings } = useSettings();
  const { toast, refresh } = useApp();
  const mockMode = useMock();
  const [step, setStep] = useState<1 | 2 | 3 | 4 | 5>(1);
  const [connectionMode, setConnectionMode] = useState<'exchange' | 'mock'>(() => (mockMode ? 'mock' : 'exchange'));
  const [email, setEmail] = useState('');
  const [server, setServer] = useState('');
  const [username, setUsername] = useState('');
  const [domain, setDomain] = useState('');
  const [discovering, setDiscovering] = useState(false);
  const [discovered, setDiscovered] = useState(false);
  const [discoveryError, setDiscoveryError] = useState(false);
  const [signingIn, setSigningIn] = useState(false);
  const [signInError, setSignInError] = useState<string | null>(null);
  const [productionSync, setProductionSync] = useState<SyncState | null>(null);
  const [mockOpen, setMockOpen] = useState(false);
  const [mockEndpoint, setMockEndpoint] = useState(DEMO_ENDPOINT);
  const [certificateOpen, setCertificateOpen] = useState(false);
  const [syncProgress, setSyncProgress] = useState(0);
  const [aiMode, setAiMode] = useState<Settings['aiMode'] | null>(null);
  const [provider, setProvider] = useState('prov-local');
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (step !== 3 || connectionMode !== 'mock') return;
    const timer = window.setInterval(() => {
      setSyncProgress((current) => {
        if (current >= 1204) {
          window.clearInterval(timer);
          return current;
        }
        return Math.min(1204, current + Math.round(30 + Math.random() * 90));
      });
    }, 240);
    return () => window.clearInterval(timer);
  }, [step, connectionMode]);

  const discover = () => {
    if (!isMailboxAddress(email)) {
      setDiscoveryError(true);
      toast(t('Enter a complete email address.'), { tone: 'negative' });
      return;
    }
    setDiscovering(true);
    setDiscoveryError(false);
    setDiscovered(false);
    setSignInError(null);
    window.setTimeout(async () => {
      try {
        const response = await mailCommand('discover_account', { email: email.trim() });
        setDiscovering(false);
        if (response.ok) {
          const mailbox = response.mailbox ?? email.trim();
          setEmail(mailbox);
          setServer(response.endpoint ?? response.server ?? '');
          setUsername(response.username ?? mailbox);
          setDomain(typeof response.domain === 'string' ? response.domain : '');
          setDiscovered(true);
        } else {
          setDiscoveryError(true);
        }
      } catch {
        setDiscovering(false);
        setDiscoveryError(true);
        toast(t('We couldn’t find your server automatically.'), { tone: 'negative' });
      }
    }, 900);
  };

  const signIn = async () => {
    const endpoint = checkEwsEndpoint(server);
    if (!isMailboxAddress(email)) {
      setSignInError(t('Enter a complete email address.'));
      return;
    }
    if (!endpoint.ok) {
      setSignInError(t(endpoint.reason === 'insecure' ? 'Use an https:// EWS endpoint for production sign-in.' : 'Enter a complete EWS server URL.'));
      return;
    }
    if (!username.trim()) {
      setSignInError(t('Enter the Exchange username.'));
      return;
    }
    setSigningIn(true);
    setSignInError(null);
    try {
      const response = await mailCommand(
        'connect_exchange',
        connectExchangeFields({ mailbox: email, endpoint: endpoint.url, username, domain }),
      );
      setSigningIn(false);
      setConnectionMode('exchange');
      setProductionSync(response.sync);
      if (response.sync.status === 'error') {
        toast(response.sync.message || t('Connected, but sync failed'), { tone: 'negative' });
      } else {
        toast(t('Connected'));
      }
      setStep(3);
      refresh();
    } catch (error) {
      setSigningIn(false);
      const message = error instanceof Error && error.message ? error.message : typeof error === 'string' && error ? error : t('Something went wrong.');
      setSignInError(message);
      toast(message, { tone: 'negative' });
    }
  };

  const canSignIn =
    isMailboxAddress(email) &&
    checkEwsEndpoint(server).ok &&
    username.trim().length > 0 &&
    !signingIn;

  const selectConnectionMode = (mode: 'exchange' | 'mock') => {
    setConnectionMode(mode);
    setSignInError(null);
  };

  const connectMock = async () => {
    try {
      const response = await mailCommand('connect_mock', { endpoint: mockEndpoint });
      setConnectionMode('mock');
      setProductionSync(null);
      setEmail((current) => current || 'demo@example.test');
      setServer(mockEndpoint);
      setDiscovered(true);
      toast(t('Connected'));
      void response;
      setDiscoveryError(false);
      setMockOpen(false);
      setStep(3);
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const complete = async () => {
    try {
      await mailCommand('onboarding_complete', { aiMode: aiMode ?? undefined, provider });
    } catch {
      // Some native runtimes discover onboarding state from bootstrap instead.
      // The local shell may still finish without duplicating runtime state.
    }
    setSettings({ aiMode: aiMode ?? settings.aiMode });
    onDone();
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-surface-default-primary">
      <div className="mx-auto flex min-h-0 w-full max-w-[520px] flex-1 flex-col px-6 py-8">
        <div className="mb-6 flex items-center gap-2">
          <div className="flex size-8 items-center justify-center rounded-lg bg-surface-brand-primary text-content-brand-on-primary"><Mail className="size-4" /></div>
          <span className="text-sm font-medium">{t('Mail Agent')}</span>
          <span className="ms-auto text-xs text-content-default-secondary">{t('Step {current} of {total}', { current: number(step), total: 5 })}</span>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto">
          {step === 1 ? (
            <div className="flex flex-col items-center pt-8 text-center">
              <div className="mb-5 flex size-16 items-center justify-center rounded-full bg-surface-brand-primary text-content-brand-on-primary shadow-sm"><Mail className="size-8" /></div>
              <h1 className="text-2xl font-bold leading-8">{t('Your mail, with an assistant that asks first.')}</h1>
              <p className="mt-2 text-sm leading-relaxed text-content-default-secondary">{t('A complete mail client first. The assistant stays beside it and every write waits for your approval.')}</p>
              <div className="mt-6">
                <SegmentedControl value={settings.language} onChange={(value) => setSettings({ language: value as 'en' | 'fa' })} options={[{ value: 'en', label: t('English') }, { value: 'fa', label: t('Persian') }]} />
              </div>
            </div>
          ) : null}

          {step === 2 ? (
            <div>
              <h1 className="text-xl font-medium">{t('Add your account')}</h1>
              <p className="mt-1 text-sm text-content-default-secondary">{t('Choose how this app should connect.')}</p>
              <div className="mt-3">
                <SegmentedControl
                  label={t('Connection type')}
                  value={connectionMode}
                  onChange={selectConnectionMode}
                  options={[
                    { value: 'exchange', label: t('Production Exchange') },
                    { value: 'mock', label: t('Local mock') },
                  ]}
                />
              </div>

              {connectionMode === 'exchange' ? (
                <div className="mt-4">
                  <div className="space-y-1 text-sm">
                    <span className="text-content-default-secondary">{t('Email address')}</span>
                    <div className="flex gap-1.5">
                      <Input
                        value={email}
                        onChange={(event) => setEmail(event.target.value)}
                        placeholder="you@example.com"
                        type="email"
                        autoComplete="email"
                        dir="ltr"
                        autoFocus
                      />
                      <Button variant="primary" disabled={!email.trim() || discovering} onClick={discover}>
                        {discovering ? <Loader2 className="size-4 animate-spin" /> : null} {t('Continue')}
                      </Button>
                    </div>
                  </div>
                  {discovering ? <div className="mt-2 flex items-center gap-2 text-sm text-content-default-secondary"><Loader2 className="size-4 animate-spin" /> {t('Looking up your mail server…')}</div> : null}
                  <div className="mt-3 flex gap-2 rounded-lg bg-surface-default-secondary px-2.5 py-2 text-xs leading-relaxed text-content-default-secondary">
                    <LockKeyhole className="mt-0.5 size-4 shrink-0 text-content-brand-primary" />
                    <span>{t('Your password is never entered here. The native app asks your operating system for it.')}</span>
                  </div>
                  <p className="mt-2 text-2xs text-content-default-secondary">{t('Connects directly over HTTPS. Uses your system proxy if one is configured.')}</p>
                  {discoveryError ? (
                    <div className="mt-3 rounded-lg bg-surface-warning-secondary px-2.5 py-2 text-sm text-content-warning-on-secondary">{t('We couldn’t find your server automatically.')}</div>
                  ) : null}
                  {(discovered || discoveryError) ? (
                    <div className="mt-4 space-y-3">
                      <label className="block space-y-1 text-sm"><span className="text-content-default-secondary">{t('Server URL')}</span><Input value={server} onChange={(event) => setServer(event.target.value)} autoComplete="url" dir="ltr" /><span className="text-2xs text-content-default-secondary">{t('Usually ends with /EWS/Exchange.asmx')}</span></label>
                      <div>
                        <div className="mb-1 text-sm text-content-default-secondary">{t('Sign-in method')}</div>
                        <div className="rounded-xl border border-border-default-secondary p-3">
                          <div className="flex items-center gap-2 text-sm font-medium"><LockKeyhole className="size-4 text-content-brand-primary" /> {t('NTLM')}</div>
                          <p className="mt-1 text-xs leading-relaxed text-content-default-secondary">{t('Uses your username and the Exchange password stored by your OS keychain.')}</p>
                        </div>
                      </div>
                      <div className="grid grid-cols-2 gap-2">
                        <label className="space-y-1 text-sm"><span className="text-content-default-secondary">{t('Username')}</span><Input value={username} onChange={(event) => setUsername(event.target.value)} placeholder="DOMAIN\\user" autoComplete="username" spellCheck={false} dir="ltr" /></label>
                        <label className="space-y-1 text-sm"><span className="text-content-default-secondary">{t('Domain (optional)')}</span><Input value={domain} onChange={(event) => setDomain(event.target.value)} placeholder="DOMAIN" autoComplete="off" spellCheck={false} dir="ltr" /></label>
                        <p className="col-span-2 text-2xs text-content-default-secondary">{t('Username accepts DOMAIN\\user or user@domain. Leave Domain blank when it is already included.')}</p>
                      </div>
                      {signInError ? <div role="alert" className="rounded-lg bg-surface-negative-secondary px-2.5 py-2 text-sm text-content-negative-on-secondary">{signInError}</div> : null}
                      <button type="button" onClick={() => setCertificateOpen(true)} className="flex items-center gap-1 text-xs text-content-brand-primary"><ShieldCheck className="size-3.5" /> {t('Certificate')}</button>
                    </div>
                  ) : null}
                </div>
              ) : (
                <div className="mt-5 rounded-xl border border-border-default-secondary p-3">
                  <div className="flex items-center gap-2 text-sm font-medium"><Wifi className="size-4 text-content-brand-primary" /> {t('Local demo server')} <Badge tone="ai">{t('Dev')}</Badge></div>
                  <p className="mt-1 text-xs text-content-default-secondary">{t('Connect to a local Exchange mock for a native smoke test.')}</p>
                  <Button variant="secondary" size="sm" className="mt-2" onClick={() => setMockOpen(true)}>{t('Connect demo')}</Button>
                </div>
              )}
            </div>
          ) : null}

          {step === 3 ? (
            connectionMode === 'exchange' && productionSync ? (
              <div className="pt-4">
                <h1 className="text-xl font-medium">{productionSync.status === 'error' ? t('Connected, but sync failed') : t('Mailbox connected')}</h1>
                <p className="mt-1 text-sm text-content-default-secondary">{productionSync.message}</p>
                {productionSync.status === 'error' ? (
                  <div className="mt-4 rounded-lg bg-surface-warning-secondary px-2.5 py-2 text-sm text-content-warning-on-secondary">
                    {t('The account is connected, but Exchange did not finish synchronizing. Retry sync from Settings when the server is reachable.')}
                  </div>
                ) : (
                  <div className="mt-4 flex items-center gap-2 text-sm text-content-positive-primary"><Check className="size-4" /> {t('Your mailbox is ready.')}</div>
                )}
              </div>
            ) : (
              <div className="pt-4">
                <h1 className="text-xl font-medium">{t('Getting your folders…')}</h1>
                <p className="mt-1 text-sm text-content-default-secondary">{t('Getting recent mail… {done} of {total}', { done: number(syncProgress), total: number(1204) })}</p>
                <Progress value={(syncProgress / 1204) * 100} className="mt-4" />
                <div className="mt-4 space-y-1 text-sm text-content-default-secondary">
                  <div className="flex items-center gap-2"><Check className="size-4 text-content-positive-primary" /> {t('Getting your folders…')}</div>
                  <div className="flex items-center gap-2"><Loader2 className="size-4 animate-spin" /> {t('Getting recent mail… {done} of {total}', { done: number(syncProgress), total: number(1204) })}</div>
                </div>
              </div>
            )
          ) : null}

          {step === 4 ? (
            <div>
              <h1 className="text-xl font-medium">{t('Choose how AI works')}</h1>
              <div className="mt-4 grid gap-2">
                <AiCard icon={<HardDrive />} title={t('Local only')} description={t('Uses a model on this computer, such as Ollama or LM Studio. Nothing leaves your machine.')} active={aiMode === 'local'} onClick={() => setAiMode('local')} badge={t('Recommended for private mail')} />
                {mockMode ? (
                  <>
                    <AiCard icon={<Cloud />} title={t('Cloud, with redaction')} description={t('Sends mail to the provider you choose, with addresses and numbers masked.')} active={aiMode === 'cloud-redacted'} onClick={() => setAiMode('cloud-redacted')} />
                    <AiCard icon={<Cloud />} title={t('Cloud')} description={t('Sends the mail the assistant reads to the provider you choose.')} active={aiMode === 'cloud'} onClick={() => setAiMode('cloud')} />
                  </>
                ) : (
                  <p className="rounded-lg bg-surface-default-secondary px-2.5 py-2 text-xs leading-relaxed text-content-default-secondary">{t('Cloud models are not enabled in this build.')}</p>
                )}
              </div>
              <Button variant="link" size="sm" className="mt-3" onClick={() => setAiMode(null)}>{t('Skip, set up AI later')}</Button>
            </div>
          ) : null}

          {step === 5 ? (
            <div>
              <h1 className="text-xl font-medium">{t('Connect a provider')}</h1>
              {mockMode ? (
                <>
                  <p className="mt-1 text-sm text-content-default-secondary">{t('Test connection must pass, or skip for now.')}</p>
                  <div className="mt-4 space-y-2">
                    {settings.providers.map((item) => (
                      <button key={item.id} type="button" onClick={() => setProvider(item.id)} className={cn('flex w-full items-center gap-2 rounded-xl border px-3 py-2 text-start', provider === item.id ? 'border-border-brand-primary bg-surface-brand-secondary' : 'border-border-default-secondary hover:bg-surface-hover')}>
                        {item.kind === 'local' ? <HardDrive className="size-4" /> : <Cloud className="size-4" />}
                        <span className="flex-1 text-sm">{item.name}</span>
                        <span className="text-xs text-content-default-secondary">{item.model}</span>
                        {provider === item.id ? <Check className="size-4 text-content-brand-primary" /> : null}
                      </button>
                    ))}
                  </div>
                  <Button variant="secondary" size="sm" className="mt-3" loading={testing} onClick={() => { setTesting(true); window.setTimeout(() => { setTesting(false); toast(t('Connected')); }, 800); }}>{t('Test connection')}</Button>
                </>
              ) : (
                <p className="mt-4 rounded-lg bg-surface-default-secondary px-2.5 py-2 text-xs leading-relaxed text-content-default-secondary">{t('Provider setup is not available in this build. Configure a local model from Settings when it is ready.')}</p>
              )}
              <div className="mt-8 text-center">
                <div className="mx-auto mb-2 flex size-16 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary"><Sparkles className="size-8" /></div>
                <h2 className="text-lg font-medium">{t('You’re all set.')}</h2>
                <p className="mt-1 text-sm text-content-default-secondary">{t('Try one of these:')}</p>
                <div className="mt-3 flex flex-wrap justify-center gap-1.5">
                  {['Summarize my unread mail', 'What needs my reply?', 'What’s on my calendar today?'].map((suggestion) => (
                    <button key={suggestion} type="button" onClick={complete} className="inline-flex h-7 items-center gap-1 rounded-full border border-border-default-secondary px-2.5 text-xs hover:bg-surface-hover"><Sparkles className="size-3 text-content-ai-primary" /> {t(suggestion)}</button>
                  ))}
                </div>
              </div>
            </div>
          ) : null}
        </div>

        <footer className="mt-6 flex shrink-0 items-center gap-2 border-t border-border-default-secondary pt-4">
          {step > 1 ? <Button variant="ghost" onClick={() => setStep((current) => (current - 1) as 1 | 2 | 3 | 4 | 5)}><ArrowLeft data-mirror-rtl className="size-4" /> {t('Back')}</Button> : null}
          <span className="ms-auto flex items-center gap-2">
            {step === 3 ? (
              connectionMode === 'exchange' && productionSync ? (
                <Button variant="primary" onClick={() => setStep(4)}>{t('Continue')}</Button>
              ) : (
                <Button variant="ghost" onClick={() => setStep(4)}>{t('Continue while syncing')}</Button>
              )
            ) : null}
            {step === 2 && connectionMode === 'exchange' && (discovered || discoveryError) ? <Button variant="primary" loading={signingIn} disabled={!canSignIn} onClick={() => void signIn()}>{t('Sign in')}</Button> : null}
            {step === 1 ? <Button variant="primary" onClick={() => setStep(2)}>{t('Continue')}</Button> : null}
            {step === 4 ? <Button variant="primary" onClick={() => setStep(5)}>{t('Continue')}</Button> : null}
            {step === 5 ? <Button variant="primary" onClick={complete}>{t('Start using Mail Agent')}</Button> : null}
          </span>
        </footer>
      </div>

      <Dialog open={mockOpen} onOpenChange={setMockOpen}>
        <DialogContent width={520}>
          <DialogHeader title={t('Local demo server')} description={t('Connect to a local Exchange mock for a native smoke test.')} onClose={() => setMockOpen(false)} closeLabel={t('Close')} />
          <div className="px-6 py-4">
            <label className="space-y-1 text-sm"><span className="text-content-default-secondary">{t('Server URL')}</span><Input value={mockEndpoint} onChange={(event) => setMockEndpoint(event.target.value)} dir="ltr" /></label>
            <p className="mt-2 text-xs text-content-default-secondary">{t('Run the mock server with --no-auth, then connect. Default endpoint: {endpoint}', { endpoint: DEMO_ENDPOINT })}</p>
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setMockOpen(false)}>{t('Cancel')}</Button>
            <Button variant="primary" onClick={() => void connectMock()}>{t('Connect demo')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={certificateOpen} onOpenChange={setCertificateOpen}>
        <DialogContent width={520}>
          <DialogHeader title={t('Certificate')} description={t('The server presented an untrusted certificate.')} onClose={() => setCertificateOpen(false)} closeLabel={t('Close')} />
          <div className="space-y-1.5 px-6 py-4 text-sm">
            <div className="grid grid-cols-[120px_1fr] gap-1"><span className="text-content-default-secondary">Host</span><span className="font-mono" dir="ltr">mail.bluteam.ir</span></div>
            <div className="grid grid-cols-[120px_1fr] gap-1"><span className="text-content-default-secondary">{t('Issuer')}</span><span>Bluteam Internal CA</span></div>
            <div className="grid grid-cols-[120px_1fr] gap-1"><span className="text-content-default-secondary">{t('Valid from')}</span><span>2026-01-01</span></div>
            <div className="grid grid-cols-[120px_1fr] gap-1"><span className="text-content-default-secondary">{t('Valid to')}</span><span>2027-01-01</span></div>
            <div className="grid grid-cols-[120px_1fr] gap-1"><span className="text-content-default-secondary">{t('Fingerprint (SHA-256)')}</span><span className="break-all font-mono text-xs" dir="ltr">8F:22:9A:74:01:EE:32:BD:90:41:DD:6A:5E:03:9C:12:AB:44:10:2D:8C:92:5F:01:77:3B:BD:22:07:E1:19:44</span></div>
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setCertificateOpen(false)}>{t('Cancel')}</Button>
            <Button variant="primary" onClick={() => { setCertificateOpen(false); toast(t('Trust this certificate for {host}', { host: 'mail.bluteam.ir' })); }}>{t('Trust this certificate for {host}', { host: 'mail.bluteam.ir' })}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function AiCard({ icon, title, description, active, onClick, badge }: { icon: React.ReactNode; title: string; description: string; active: boolean; onClick: () => void; badge?: string }) {
  return (
    <button type="button" onClick={onClick} className={cn('flex items-start gap-3 rounded-xl border p-3 text-start', active ? 'border-border-brand-primary bg-surface-brand-secondary' : 'border-border-default-secondary hover:bg-surface-hover')}>
      <span className="mt-0.5 flex size-8 items-center justify-center rounded-lg bg-surface-default-secondary text-content-brand-primary [&_svg]:size-4">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2 text-sm font-medium">{title}{badge ? <Badge tone="positive">{badge}</Badge> : null}</span>
        <span className="mt-0.5 block text-xs leading-relaxed text-content-default-secondary">{description}</span>
      </span>
      <Checkbox checked={active} aria-hidden="true" />
    </button>
  );
}
