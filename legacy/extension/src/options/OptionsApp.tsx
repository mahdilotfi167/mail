import { useEffect, useState } from 'react';
import { useSettings } from '@/storage/settings-context';
import { selectProvider } from '@/storage/settings';
import type { ProviderId } from '@/providers/config';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';
import { BrandMark } from '@/components/brand/brand-mark';
import { LanguageMenu } from '@/components/app/language-menu';
import { ThemeMenu } from '@/components/app/theme-menu';
import { AgentSettings } from '@/components/options/agent-settings';
import { DataPrivacy } from '@/components/options/data-privacy';
import { OverviewCards } from '@/components/options/overview-cards';
import { ExchangeSettings } from '@/components/options/exchange-settings';
import { ProviderAside } from '@/components/providers/provider-aside';
import { ProviderPanel } from '@/components/providers/provider-panel';
import { ProviderSelect } from '@/components/providers/provider-select';

const SECTIONS = ['overview', 'exchange', 'providers', 'agent', 'privacy'] as const;
type SectionId = (typeof SECTIONS)[number];

const NAV: Array<{ id: SectionId; label: string }> = [
  { id: 'overview', label: 'Overview' },
  { id: 'exchange', label: 'Exchange' },
  { id: 'providers', label: 'Providers' },
  { id: 'agent', label: 'Agent' },
  { id: 'privacy', label: 'Data & privacy' },
];

function isProviderId(value: string | null | undefined): value is ProviderId {
  return value === 'codex' || value === 'openrouter' || value === 'custom';
}

function scrollToSection(id: SectionId, behavior: ScrollBehavior = 'auto') {
  document.getElementById(id)?.scrollIntoView({
    behavior,
    block: 'start',
  });
}

export function OptionsApp() {
  const { state, loaded, failed, providerBusy } = useSettings();
  const { t } = useI18n();
  const [activeSection, setActiveSection] = useState<SectionId>('overview');
  const [switchError, setSwitchError] = useState(false);
  const selectedProvider = state.selectedProvider;
  const pending = state.codex.phase === 'pending';

  useEffect(() => {
    const storedTarget = localStorage.getItem('owaagent:options-target');
    const hash = window.location.hash;
    const match = hash.match(/^#providers\/([a-z-]+)/);
    const target = match?.[1] ?? (hash ? undefined : storedTarget);
    if (!loaded) return;
    if (isProviderId(target)) void selectProvider(target).catch(() => setSwitchError(true));
    const section = (match?.[1] ? 'providers' : hash.replace('#', '').split('/')[0]) as
      | SectionId
      | '';
    const destination = SECTIONS.includes(section as SectionId)
      ? (section as SectionId)
      : isProviderId(target)
        ? 'providers'
        : null;
    if (destination) {
      setActiveSection(destination);
      const jump = () => {
        const hash = window.location.hash;
        if (hash && !hash.startsWith(`#${destination}`)) return;
        scrollToSection(destination);
        setActiveSection(destination);
      };
      window.setTimeout(jump, 80);
      if (document.fonts?.ready) {
        void document.fonts.ready.then(() => {
          window.setTimeout(jump, 60);
        });
      }
    }
    localStorage.removeItem('owaagent:options-target');
  }, [loaded]);

  const navigate = (id: SectionId) => {
    setActiveSection(id);
    window.history.replaceState(null, '', `#${id}`);
    scrollToSection(id);
  };

  const changeProvider = async (id: ProviderId) => {
    setSwitchError(false);
    try {
      if (await selectProvider(id)) window.history.replaceState(null, '', `#providers/${id}`);
      else setSwitchError(true);
    } catch { setSwitchError(true); }
  };

  useEffect(() => {
    const onScroll = () => {
      const offset = window.scrollY + Math.min(window.innerHeight * 0.35, 340);
      let current: SectionId = 'overview';
      for (const id of SECTIONS) {
        const element = document.getElementById(id);
        if (element && element.offsetTop <= offset) current = id;
      }
      setActiveSection(current);
    };
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    return () => {
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('resize', onScroll);
    };
  }, []);

  return (
    <div className="min-h-dvh bg-surface-default-primary text-content-default-primary">
      <header className="sticky top-0 z-30 border-b border-border-default-secondary bg-surface-default-primary/95 backdrop-blur supports-[backdrop-filter]:bg-surface-default-primary/80">
        <div className="mx-auto flex h-16 max-w-6xl items-center gap-3 px-4 sm:px-6">
          <BrandMark size={30} />
          <div className="min-w-0">
            <p className="truncate text-[14px] font-bold leading-tight">
              {t('AI Mail Agent')}
            </p>
            <p className="text-[10px] leading-tight text-content-default-secondary">
              {t('Settings')}
            </p>
          </div>

          <nav
            className="ms-6 hidden items-center gap-0.5 rounded-full border border-border-default-secondary bg-surface-default-primary p-0.5 md:flex"
            aria-label={t('Settings')}
          >
            {NAV.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => navigate(item.id)}
                aria-current={activeSection === item.id ? 'page' : undefined}
                className={cn(
                  'h-8 rounded-full px-3 text-[11.5px] font-medium transition-colors',
                  activeSection === item.id
                    ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                    : 'text-content-default-secondary hover:text-content-default-primary',
                )}
              >
                {t(item.label)}
              </button>
            ))}
          </nav>

          <div className="ms-auto flex items-center gap-0.5">
            <LanguageMenu />
            <ThemeMenu />
          </div>
        </div>

        <div className="border-t border-border-default-secondary md:hidden">
          <nav
            className="no-scrollbar mx-auto flex max-w-6xl items-center gap-0.5 overflow-x-auto px-4 py-2"
            aria-label={t('Settings')}
          >
            {NAV.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => navigate(item.id)}
                aria-current={activeSection === item.id ? 'page' : undefined}
                className={cn(
                  'h-8 shrink-0 rounded-full px-3 text-[11px] font-medium transition-colors',
                  activeSection === item.id
                    ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                    : 'text-content-default-secondary hover:text-content-default-primary',
                )}
              >
                {t(item.label)}
              </button>
            ))}
          </nav>
        </div>
      </header>

      <main className="mx-auto max-w-6xl px-4 pb-16 pt-8 sm:px-6">
        <div className="max-w-2xl">
          <p className="text-[10px] font-bold uppercase tracking-[0.12em] text-content-brand-primary">
            {t('AI Mail Agent')}
          </p>
          <h1 className="mt-1.5 text-[26px] font-bold leading-tight tracking-tight text-content-default-primary">
            {t('Settings')}
          </h1>
          <p className="mt-2 max-w-xl text-pretty text-[13px] leading-relaxed text-content-default-secondary">
            {t(
              'Connect your AI, tune the assistant, and review what leaves your browser.',
            )}
          </p>
        </div>

        <div className="mt-7 space-y-12">
          <OverviewCards onManage={() => navigate('providers')} onExchange={() => navigate('exchange')} />

          <section id="exchange" className="scroll-mt-28 md:scroll-mt-24">
            <SectionHeading eyebrow={t('Exchange')} title={t('Connect your mailbox')}
              description={t('An Exchange server is required. The extension uses the Outlook tab and its existing signed-in session.')}/>
            {loaded ? <ExchangeSettings /> : null}
          </section>

          <section id="providers" className="scroll-mt-28 md:scroll-mt-24">
            <SectionHeading
              eyebrow={t('Providers')}
              title={t('Your AI, your choice.')}
              description={t(
                'Choose one provider for the assistant. Each provider keeps its own credentials, model, and session.',
              )}
            />
            <div className="grid gap-6 min-[1100px]:grid-cols-[minmax(0,600px)_minmax(260px,1fr)]">
              <div className="min-w-0 space-y-4">
                <ProviderSelect
                  value={selectedProvider}
                  onChange={changeProvider}
                  disabled={!loaded || pending || providerBusy}
                />
                {loaded ? <ProviderPanel
                  key={selectedProvider}
                  providerId={selectedProvider}
                /> : <p role={failed ? 'alert' : 'status'}>{failed ? t('Could not save or load local data. Try again.') : t('Loading…')}</p>}
                {switchError ? <p role="alert" className="text-xs text-content-negative-primary">{t('Could not switch providers. Try again when the current request has finished.')}</p> : null}
                {pending ? (
                  <p className="rounded-lg bg-surface-warning-secondary px-3 py-2 text-[10.5px] leading-relaxed text-content-warning-on-secondary">
                    {t(
                      'The provider selector is disabled while OpenAI authorization is pending.',
                    )}
                  </p>
                ) : null}
              </div>
              <ProviderAside providerId={selectedProvider} />
            </div>
          </section>

          <section id="agent" className="scroll-mt-28 md:scroll-mt-24">
            <SectionHeading
              eyebrow={t('Agent')}
              title={t('How the assistant works')}
              description={t(
                'Set a global voice and choose how dates and numbers look.',
              )}
            />
            {loaded ? <div className="max-w-[600px]"><AgentSettings /></div> : null}
          </section>

          <section id="privacy" className="scroll-mt-28 md:scroll-mt-24">
            <SectionHeading
              eyebrow={t('Data & privacy')}
              title={t('Your data, in clear terms')}
              description={t(
                'Review what is sent to providers and what stays on this device.',
              )}
            />
            <DataPrivacy />
          </section>
        </div>

        <footer className="mt-14 flex flex-wrap items-center justify-between gap-3 border-t border-border-default-secondary pt-5 text-[10.5px] text-content-default-secondary">
          <span>{t('Version {version} · Private build', { version: '0.1.0' })}</span>
        </footer>
      </main>
    </div>
  );
}

function SectionHeading({
  eyebrow,
  title,
  description,
}: {
  eyebrow: string;
  title: string;
  description: string;
}) {
  return (
    <div className="mb-5 flex items-start gap-3">
      <span
        className="mt-1.5 h-7 w-1 shrink-0 rounded-full bg-surface-brand-primary"
        aria-hidden="true"
      />
      <div>
        <p className="text-[10px] font-bold uppercase tracking-[0.1em] text-content-default-secondary">
          {eyebrow}
        </p>
        <h2 className="mt-0.5 text-[20px] font-bold leading-snug tracking-tight text-content-default-primary">
          {title}
        </h2>
        <p className="mt-1.5 max-w-2xl text-pretty text-[12px] leading-relaxed text-content-default-secondary">
          {description}
        </p>
      </div>
    </div>
  );
}
