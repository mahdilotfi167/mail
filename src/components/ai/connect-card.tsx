import { ArrowUpRight, ShieldCheck } from 'lucide-react';
import { PROVIDER_IDS, PROVIDERS } from '@/demo/mock-data';
import { useI18n } from '@/i18n/i18n';
import { openOptionsAt } from '@/lib/navigation';
import { ProviderMark } from '@/components/brand/provider-mark';
import { SparkleDisc } from '@/components/brand/brand-mark';

export function ConnectCard() {
  const { t } = useI18n();

  return (
    <div className="flex h-full flex-col items-center justify-center overflow-y-auto px-4 py-8">
      <SparkleDisc />
      <h2 className="mt-5 max-w-xs text-balance text-center text-lg font-bold leading-snug text-content-default-primary">
        {t('Set up your AI to chat')}
      </h2>
      <p className="mt-2 max-w-sm text-center text-[12.5px] leading-relaxed text-content-default-secondary">
        {t(
          'Choose a provider so the assistant can read your mailbox. Setup takes about a minute.',
        )}
      </p>

      <div className="mt-6 w-full max-w-sm space-y-2">
        {PROVIDER_IDS.map((id) => {
          const provider = PROVIDERS[id];
          return (
            <button
              key={id}
              type="button"
              onClick={() => openOptionsAt(id)}
              className="flex w-full items-center gap-3 rounded-xl border border-border-default-secondary bg-surface-default-primary px-3 py-3 text-start transition-colors hover:border-border-default-primary hover:bg-surface-default-secondary"
            >
              <ProviderMark provider={id} />
              <span className="min-w-0 flex-1">
                <span className="block text-[13px] font-bold text-content-default-primary">
                  {t(provider.name)}
                  {id === 'codex' ? (
                    <span className="ms-1.5 rounded-full border border-border-default-secondary px-1.5 py-0.5 align-middle text-[9px] font-medium text-content-default-secondary">
                      {t('Experimental')}
                    </span>
                  ) : null}
                </span>
                <span className="mt-0.5 block text-[10.5px] leading-snug text-content-default-secondary">
                  {t(provider.description)}
                </span>
              </span>
              <ArrowUpRight
                className="size-4 shrink-0 text-content-default-secondary"
                data-mirror-rtl
                aria-hidden="true"
              />
            </button>
          );
        })}
      </div>

      <div className="mt-5 flex items-center gap-1.5 text-[10.5px] text-content-default-secondary">
        <ShieldCheck className="size-3.5" aria-hidden="true" />
        {t('Your mailbox session stays in your browser.')}
      </div>
    </div>
  );
}
