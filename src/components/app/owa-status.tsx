import { CheckCircle2, ExternalLink, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { useDemoStore } from '@/demo/store';
import { useI18n } from '@/i18n/i18n';
import { openOwa } from '@/lib/navigation';
import { Button } from '@/components/ui/button';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';
import { Dot } from '@/components/ui/status-pill';

export function OwaStatusBadge() {
  const { state, runOwaCheck } = useDemoStore();
  const { t, relative } = useI18n();
  const [open, setOpen] = useState(false);
  const [checking, setChecking] = useState(false);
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
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={healthy ? t('OWA connected') : t('Session expired')}
          title={healthy ? t('OWA connected') : t('Session expired')}
          className="inline-flex h-6 items-center gap-1 rounded-full px-1.5 transition-colors hover:bg-surface-default-secondary"
        >
          <span
            className={
              healthy
                ? 'flex size-3.5 items-center justify-center rounded-full bg-surface-positive-secondary'
                : 'flex size-3.5 items-center justify-center rounded-full bg-surface-warning-secondary'
            }
          >
            <Dot tone={healthy ? 'positive' : 'warning'} />
          </span>
          <span className="text-[9px] font-bold uppercase tracking-[0.04em] text-content-default-secondary">
            OWA
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-72 p-4">
        <div className="flex items-start gap-2.5">
          <span
            className={
              healthy
                ? 'flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-positive-secondary text-content-positive-primary'
                : 'flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-warning-secondary text-content-warning-primary'
            }
          >
            <CheckCircle2 className="size-4" aria-hidden="true" />
          </span>
          <div className="min-w-0 flex-1">
            <p className="text-[13px] font-bold text-content-default-primary">
              {healthy ? t('OWA connected') : t('Session expired')}
            </p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-content-default-secondary">
              {healthy
                ? t('Mailbox session is active.')
                : t('Sign in to OWA to reconnect.')}
            </p>
          </div>
        </div>

        <dl className="mt-3 space-y-1 border-t border-border-default-secondary pt-2.5 text-[10.5px]">
          <div className="flex items-center justify-between gap-2">
            <dt className="text-content-default-secondary">{t('Server version')}</dt>
            <dd className="font-mono text-content-default-primary">
              {owa.serverVersion}
            </dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-content-default-secondary">{t('Canary found')}</dt>
            <dd className="text-content-positive-primary">
              {owa.canary ? t('Yes') : t('No')}
            </dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-content-default-secondary">{t('Request version')}</dt>
            <dd className="font-mono text-content-default-primary">
              {owa.requestVersion}
            </dd>
          </div>
        </dl>
        <p className="mt-2 text-[10px] text-content-default-secondary">
          {t('Last checked {time}', { time: relative(owa.lastCheckedAt) })}
        </p>

        <div className="mt-3 flex items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="flex-1"
            onClick={() => void check()}
            loading={checking}
          >
            {checking ? null : <RefreshCw aria-hidden="true" />}
            {t('Check connection')}
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={openOwa}>
            {t('Open OWA')}
            <ExternalLink aria-hidden="true" />
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
