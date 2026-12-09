import { PROVIDER_IDS, PROVIDERS, type ProviderId } from '@/providers/config';
import { useI18n } from '@/i18n/i18n';
import { ProviderMark } from '@/components/brand/provider-mark';
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
} from '@/components/ui/select';

export function ProviderSelect({
  value,
  onChange,
  disabled,
}: {
  value: ProviderId;
  onChange: (id: ProviderId) => void;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  const selected = PROVIDERS[value];

  return (
    <div>
      <p className="mb-2 text-[11px] font-bold uppercase tracking-[0.08em] text-content-default-secondary">
        {t('Provider')}
      </p>
      <Select
        value={value}
        onValueChange={(next) => onChange(next as ProviderId)}
        disabled={disabled}
      >
        <SelectTrigger
          aria-label={t('Provider')}
          className="h-auto min-h-16 w-full rounded-xl px-3.5 py-3 text-start"
        >
          <span className="flex min-w-0 flex-1 items-center gap-3">
            <ProviderMark provider={value} />
            <span className="min-w-0 flex-1">
              <span className="block text-[14px] font-bold text-content-default-primary">
                {t(selected.name)}
              </span>
              <span className="mt-0.5 block text-[11.5px] leading-snug text-content-default-secondary">
                {t(selected.description)}
              </span>
            </span>
          </span>
        </SelectTrigger>
        <SelectContent className="w-[min(34rem,calc(100vw-2rem))] p-1.5">
          <SelectGroup>
            <SelectLabel>{t('Connect your AI')}</SelectLabel>
            {PROVIDER_IDS.map((id) => {
              const provider = PROVIDERS[id];
              return (
                <SelectItem
                  key={id}
                  value={id}
                  textValue={t(provider.name)}
                  className="min-h-[4.25rem] items-start py-2.5"
                >
                  <span className="flex min-w-0 items-start gap-3">
                    <ProviderMark provider={id} size="sm" className="mt-0.5" />
                    <span className="min-w-0 flex-1">
                      <span className="block text-[13px] font-bold text-content-default-primary">
                        {t(provider.name)}
                      </span>
                      <span className="mt-0.5 block text-[11px] leading-snug text-content-default-secondary">
                        {t(provider.description)}
                      </span>
                      <span className="mt-1 block text-[10px] font-medium text-content-default-secondary">
                        {t(provider.detail)}
                      </span>
                    </span>
                  </span>
                </SelectItem>
              );
            })}
          </SelectGroup>
        </SelectContent>
      </Select>
      <p className="mt-2 text-[10.5px] leading-relaxed text-content-default-secondary">
        {t(
          'Switching the provider saves only the selection. Each provider keeps its own key, model, and session.',
        )}
      </p>
    </div>
  );
}
