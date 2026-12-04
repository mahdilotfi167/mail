import {
  CheckCircle2,
  ExternalLink,
  Mailbox,
  RefreshCw,
  XCircle,
} from 'lucide-react';
import { useState } from 'react';
import { useDemoStore } from '@/demo/store';
import { useI18n } from '@/i18n/i18n';
import { openOwa } from '@/lib/navigation';
import { Button } from '@/components/ui/button';
import { StatusPill } from '@/components/ui/status-pill';

export function OwaCheck() {
  const { state, runOwaCheck } = useDemoStore();
  const { t, relative } = useI18n();
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState(false);
  const { owa } = state;
  const healthy = owa.connected && owa.canary;

  const check = async () => {
    setChecking(true);
    setChecked(false);
    try {
      await runOwaCheck();
      setChecked(true);
    } finally {
      setChecking(false);
    }
  };

  const rows = [
    {
      label: t('OWA tab open'),
      value: owa.tabOpen ? t('Yes') : t('No'),
      ok: owa.tabOpen,
    },
    {
      label: t('Canary found'),
      value: owa.canary ? t('Yes') : t('No'),
      ok: owa.canary,
    },
    {
      label: t('Server version'),
      value: owa.serverVersion,
      mono: true,
    },
    {
      label: t('Request version'),
      value: owa.requestVersion,
      mono: true,
    },
  ];

  return (
    <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary">
      <div className="flex items-start gap-3 border-b border-border-default-secondary p-5">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-surface-positive-secondary text-content-positive-primary">
          <Mailbox className="size-4" aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h3 className="text-[15px] font-bold text-content-default-primary">
              {t('Mailbox connection')}
            </h3>
            <StatusPill
              tone={healthy ? 'positive' : 'warning'}
              label={healthy ? t('Session active') : t('Session expired')}
              className="ms-auto"
            />
          </div>
          <p className="mt-1 text-[11px] leading-relaxed text-content-default-secondary">
            {t(
              'Check that the content script can reach OWA and find the session canary.',
            )}
          </p>
        </div>
      </div>

      <div className="p-5">
        <dl className="overflow-hidden rounded-xl border border-border-default-secondary">
          {rows.map((row, index) => (
            <div
              key={`${row.label}-${index}`}
              className="flex min-h-10 items-center justify-between gap-3 border-b border-border-default-secondary px-3 py-2 last:border-b-0"
            >
              <dt className="text-[11px] text-content-default-secondary">
                {row.label}
              </dt>
              <dd
                className={
                  row.mono
                    ? 'font-mono text-[10.5px] text-content-default-primary'
                    : row.ok === false
                      ? 'inline-flex items-center gap-1 text-[10.5px] text-content-warning-primary'
                      : 'inline-flex items-center gap-1 text-[10.5px] text-content-positive-primary'
                }
              >
                {row.ok === true ? (
                  <CheckCircle2 className="size-3" aria-hidden="true" />
                ) : row.ok === false ? (
                  <XCircle className="size-3" aria-hidden="true" />
                ) : null}
                {row.value}
              </dd>
            </div>
          ))}
        </dl>

        <p className="mt-2 text-[10px] text-content-default-secondary">
          {t('Last checked {time}', { time: relative(owa.lastCheckedAt) })}
        </p>

        {checked ? (
          <p
            role="status"
            className="mt-3 flex items-center gap-1.5 rounded-lg bg-surface-positive-secondary px-3 py-2 text-[11px] text-content-positive-on-secondary"
          >
            <CheckCircle2 className="size-3.5" aria-hidden="true" />
            {t('Mailbox connection looks healthy.')}
          </p>
        ) : null}

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void check()}
            loading={checking}
          >
            {checking ? null : <RefreshCw aria-hidden="true" />}
            {checking ? t('Checking…') : t('Run check')}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={openOwa}
          >
            {t('Open OWA')}
            <ExternalLink aria-hidden="true" />
          </Button>
        </div>
      </div>
    </div>
  );
}
