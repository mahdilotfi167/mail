import {
  ArrowRight,
  CheckCircle2,
  Mailbox,
  RefreshCw,
  Settings2,
  Sparkles,
} from 'lucide-react';
import { useState } from 'react';
import { providerReadiness, useDemoStore } from '@/demo/store';
import { PROVIDERS, findModel } from '@/demo/mock-data';
import { useI18n } from '@/i18n/i18n';
import { ProviderMark } from '@/components/brand/provider-mark';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { StatusPill } from '@/components/ui/status-pill';

export function OverviewCards({ onManage }: { onManage: () => void }) {
  const { state, runOwaCheck } = useDemoStore();
  const { t, relative } = useI18n();
  const [checking, setChecking] = useState(false);
  const provider = PROVIDERS[state.selectedProvider];
  const readiness = providerReadiness(state, state.selectedProvider);
  const model = findModel(
    state.selectedProvider,
    state.profiles[state.selectedProvider].model,
  );
  const { owa } = state;
  const healthy = owa.connected && owa.canary;

  const check = async () => {
    setChecking(true);
    try {
      await runOwaCheck();
    } finally {
      setChecking(false);
    }
  };

  return (
    <section id="overview" className="scroll-mt-28 md:scroll-mt-24">
      <div className="grid gap-4 md:grid-cols-2">
        <Card className="flex flex-col p-5">
          <div className="flex items-center gap-2.5">
            <span className="flex size-8 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
              <Sparkles className="size-4" aria-hidden="true" />
            </span>
            <p className="text-[11px] font-bold uppercase tracking-[0.08em] text-content-default-secondary">
              {t('AI provider')}
            </p>
            <StatusPill
              tone={readiness.tone}
              label={t(readiness.labelKey)}
              className="ms-auto"
            />
          </div>

          <div className="mt-4 flex items-center gap-3">
            <ProviderMark provider={state.selectedProvider} />
            <div className="min-w-0 flex-1">
              <p className="truncate text-[14px] font-bold text-content-default-primary">
                {t(provider.name)}
              </p>
              <p
                className="truncate font-mono text-[10.5px] text-content-default-secondary"
                dir="ltr"
              >
                {model?.name ?? state.profiles[state.selectedProvider].model ?? '—'}
              </p>
            </div>
          </div>

          <div className="mt-4 flex items-center justify-between gap-2 border-t border-border-default-secondary pt-3">
            <p className="text-[10.5px] text-content-default-secondary">
              {state.selectedProvider === 'codex'
                ? t('OpenAI authorization')
                : t('Keys stay in this browser')}
            </p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="h-8 px-2 text-[11px] text-content-brand-primary"
              onClick={onManage}
            >
              <Settings2 aria-hidden="true" />
              {t('Manage')}
            </Button>
          </div>
        </Card>

        <Card className="flex flex-col p-5">
          <div className="flex items-center gap-2.5">
            <span className="flex size-8 items-center justify-center rounded-full bg-surface-positive-secondary text-content-positive-primary">
              <Mailbox className="size-4" aria-hidden="true" />
            </span>
            <p className="text-[11px] font-bold uppercase tracking-[0.08em] text-content-default-secondary">
              {t('Mailbox connection')}
            </p>
            <StatusPill
              tone={healthy ? 'positive' : 'warning'}
              label={healthy ? t('Session active') : t('Session expired')}
              className="ms-auto"
            />
          </div>

          <div className="mt-4 flex items-center gap-2">
            <CheckCircle2
              className={
                healthy
                  ? 'size-4 text-content-positive-primary'
                  : 'size-4 text-content-warning-primary'
              }
              aria-hidden="true"
            />
            <p className="text-[14px] font-bold text-content-default-primary">
              {t('Connected to {host}', { host: 'email.bluteam.ir' })}
            </p>
          </div>
          <p className="mt-1 text-[10.5px] text-content-default-secondary">
            {t('Server version {version}', { version: owa.serverVersion })} ·{' '}
            {t('Last checked {time}', { time: relative(owa.lastCheckedAt) })}
          </p>

          <div className="mt-4 flex items-center justify-between gap-2 border-t border-border-default-secondary pt-3">
            <p className="text-[10.5px] text-content-default-secondary">
              {healthy
                ? t('Mailbox session is active.')
                : t('Sign in to OWA to reconnect.')}
            </p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="h-8 px-2 text-[11px] text-content-brand-primary"
              onClick={() => void check()}
              loading={checking}
            >
              {checking ? null : <RefreshCw aria-hidden="true" />}
              {t('Check connection')}
              <ArrowRight data-mirror-rtl aria-hidden="true" />
            </Button>
          </div>
        </Card>
      </div>
    </section>
  );
}
