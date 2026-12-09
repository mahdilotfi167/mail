import {
  AlertTriangle,
  Check,
  ChevronDown,
  Search,
  Settings2,
  Wrench,
} from 'lucide-react';
import { useRef, useState } from 'react';
import { PROVIDER_IDS, PROVIDERS, type ModelInfo, type ProviderId } from '@/providers/config';
import { useSettings } from '@/storage/settings-context';
import { providerReadiness } from '@/storage/settings';
import { useI18n } from '@/i18n/i18n';
import { fuzzyIncludes } from '@/lib/normalize';
import { optionKeyHandler } from '@/lib/option-focus';
import { cn } from '@/lib/utils';
import { openOptionsAt } from '@/lib/navigation';
import { ProviderMark } from '@/components/brand/provider-mark';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';

export function ModelPicker({
  providerId,
  modelId,
  onSelectModel,
  onSelectProvider,
  catalog,
  disabled,
}: {
  providerId: ProviderId;
  modelId: string;
  onSelectModel: (modelId: string) => void;
  onSelectProvider: (providerId: ProviderId) => void;
  catalog?: ModelInfo[];
  disabled?: boolean;
}) {
  const { t, compactNumber } = useI18n();
  const { state } = useSettings();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const listRef = useRef<HTMLDivElement>(null);
  const provider = PROVIDERS[providerId];
  const selected = catalog?.find(model => model.id === modelId);
  const filtered = (catalog ?? []).filter(
    (model) =>
      fuzzyIncludes(model.name, query) || fuzzyIncludes(model.id, query),
  ).slice(0, 100);
  const selectedMissing = catalog && Boolean(modelId) && !selected;
  const exactMatch = catalog?.some((model) => model.id === query.trim());
  const otherProviders = PROVIDER_IDS.filter(id => id !== providerId && providerReadiness(state, id).ready);

  return (
    <Popover
      open={open && !disabled}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setQuery('');
      }}
    >
      <PopoverTrigger asChild>
        <button
          type="button"
          disabled={disabled}
          role="combobox"
          aria-expanded={open}
          aria-haspopup="listbox"
          aria-label={t('Change model')}
          className="flex min-w-0 flex-1 items-center gap-2 rounded-xl border border-border-default-secondary bg-surface-default-primary px-2 py-1.5 text-start transition-colors hover:border-border-default-primary hover:bg-surface-default-secondary/60"
        >
          <ProviderMark provider={providerId} size="sm" />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[11.5px] font-bold text-content-default-primary">
              {t(provider.name)}
            </span>
            <span className="flex items-center gap-1 text-[10px] leading-tight text-content-default-secondary">
              <span className="truncate font-mono" dir="ltr">
                {selected?.name ?? (modelId || t('Choose a model'))}
              </span>
              {selected?.tools === false ? (
                <AlertTriangle
                  className="size-2.5 shrink-0 text-content-warning-primary"
                  aria-label={t('No tool calling')}
                />
              ) : null}
            </span>
          </span>
          <ChevronDown
            className="size-3.5 shrink-0 text-content-default-secondary"
            aria-hidden="true"
          />
        </button>
      </PopoverTrigger>

      <PopoverContent align="start" className="w-[min(19rem,calc(100vw-1rem))] p-0">
        <div className="border-b border-border-default-secondary px-3 py-2.5">
          <div className="flex items-center justify-between gap-2">
            <p className="text-[12px] font-bold text-content-default-primary">
              {t('Model')}
            </p>
            <span className="text-[10px] text-content-default-secondary">
              {t(provider.name)}
            </span>
          </div>
          <div className="relative mt-2">
            <Search
              className="pointer-events-none absolute start-2.5 top-1/2 size-3.5 -translate-y-1/2 text-content-default-secondary"
              aria-hidden="true"
            />
            <input
              value={query}
              maxLength={512}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && query.trim() && !exactMatch) {
                  onSelectModel(query.trim()); setOpen(false); return;
                }
                optionKeyHandler(event, listRef.current, () => setOpen(false));
              }}
              placeholder={t('Search models by name or ID…')}
              aria-label={t('Search models by name or ID…')}
              className="h-8 w-full rounded-lg border border-border-default-secondary bg-surface-default-secondary ps-8 pe-2 text-[11px] placeholder:text-content-default-tertiary "
            />
          </div>
        </div>

        <div
          ref={listRef}
          className="thin-scrollbar max-h-64 overflow-y-auto p-1.5"
          role="listbox"
        >
          {selectedMissing ? (
            <div className="mb-1 rounded-lg bg-surface-warning-secondary px-2.5 py-2 text-[10.5px] leading-snug text-content-warning-on-secondary">
              {t('Current selection · not in the loaded catalog')}
            </div>
          ) : null}

          {filtered.map((model) => {
            const active = model.id === modelId;
            return (
              <button
                key={model.id}
                type="button"
                role="option"
                aria-selected={active}
                onClick={() => {
                  onSelectModel(model.id);
                  setOpen(false);
                }}
                onKeyDown={(event) =>
                  optionKeyHandler(event, listRef.current, () => setOpen(false))
                }
                className={cn(
                  'flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-start transition-colors',
                  active
                    ? 'bg-surface-brand-secondary'
                    : 'hover:bg-surface-default-secondary',
                )}
              >
                <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center">
                  {active ? (
                    <Check className="size-3.5 text-content-brand-primary" aria-hidden="true" />
                  ) : null}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center gap-1.5">
                    <span className="truncate text-[11.5px] font-medium text-content-default-primary">
                      {model.name}
                    </span>
                    {model.tools === false ? (
                      <AlertTriangle
                        className="size-3 shrink-0 text-content-warning-primary"
                        aria-label={t('No tool calling')}
                      />
                    ) : null}
                  </span>
                  <span className="block truncate font-mono text-[9.5px] text-content-default-secondary" dir="ltr">
                    {model.id}
                  </span>
                  {model.contextWindow ? <span className="mt-0.5 flex items-center gap-1.5 text-[9.5px] text-content-default-secondary">
                    <Wrench className="size-2.5" aria-hidden="true" />
                    {compactNumber(model.contextWindow)}
                  </span> : null}
                </span>
              </button>
            );
          })}

          {query.trim() && !exactMatch ? (
            <button
              type="button"
              role="option"
              onClick={() => {
                onSelectModel(query.trim());
                setOpen(false);
              }}
              onKeyDown={(event) =>
                optionKeyHandler(event, listRef.current, () => setOpen(false))
              }
              className="flex w-full items-center gap-2 rounded-lg px-2 py-2 text-start text-[11px] hover:bg-surface-default-secondary"
            >
              <span className="rounded border border-border-default-secondary px-1 py-0.5 font-mono text-[9px] text-content-default-secondary">
                ID
              </span>
              <span className="text-content-default-primary" dir="auto">
                {t('Use “{id}”', { id: query.trim() })}
              </span>
            </button>
          ) : null}

          {filtered.length === 0 && !query.trim() ? (
            <p className="px-2 py-4 text-center text-[11px] text-content-default-secondary">
              {catalog?.length ? t('No matching models.') : t('Enter an exact model ID to continue.')}
            </p>
          ) : null}
        </div>

        {otherProviders.length ? (
          <div className="border-t border-border-default-secondary p-1.5">
            <p className="px-2 pt-1 text-[10px] font-medium text-content-default-secondary">{t('Switch provider')}</p>
            {otherProviders.map(id => (
              <button key={id} type="button" className="flex min-h-10 w-full items-center gap-2 rounded-lg px-2 text-start text-[11px] hover:bg-surface-default-secondary"
                onClick={() => { setOpen(false); onSelectProvider(id); }}>
                <ProviderMark provider={id} size="sm" />
                <span className="min-w-0 flex-1 truncate">{t(PROVIDERS[id].name)}</span>
                <bdi className="max-w-[40%] truncate font-mono text-[9px] text-content-default-secondary">{state.profiles[id].model}</bdi>
              </button>
            ))}
          </div>
        ) : null}
        <div className="border-t border-border-default-secondary p-1.5">
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              openOptionsAt(providerId);
            }}
            className="flex h-9 w-full items-center gap-2 rounded-lg px-2 text-start text-[11px] text-content-default-secondary transition-colors hover:bg-surface-default-secondary hover:text-content-default-primary"
          >
            <Settings2 className="size-3.5" aria-hidden="true" />
            {t('Manage providers')}
          </button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
