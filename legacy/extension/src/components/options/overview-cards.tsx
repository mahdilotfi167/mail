import {
  Mailbox,
  Settings2,
  Sparkles,
} from 'lucide-react';
import { useSettings } from '@/storage/settings-context';
import { providerReadiness } from '@/storage/settings';
import { PROVIDERS } from '@/providers/config';
import { useI18n } from '@/i18n/i18n';
import { ProviderMark } from '@/components/brand/provider-mark';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { StatusPill } from '@/components/ui/status-pill';

export function OverviewCards({ onManage, onExchange }: { onManage: () => void; onExchange: () => void }) {
  const { state } = useSettings();
  const { t } = useI18n();
  const provider = PROVIDERS[state.selectedProvider];
  const readiness = providerReadiness(state, state.selectedProvider);
  const profile = state.profiles[state.selectedProvider];
  const model = profile.catalog?.find(item => item.id === profile.model);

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
                {model?.name ?? (profile.model || '—')}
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
          </div>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
            <StatusPill tone={state.exchange?.hostAccess ? 'positive' : 'warning'} label={t(state.exchange?.hostAccess ? 'Configured' : state.exchange ? 'Site access required' : 'Exchange setup required')} />
            <Button type="button" variant="ghost" size="sm" onClick={onExchange}>{t(state.exchange ? 'Manage Exchange' : 'Set up Exchange')}</Button>
          </div>
        </Card>
      </div>
    </section>
  );
}
