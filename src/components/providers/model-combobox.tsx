import {
  AlertTriangle,
  Check,
  ChevronDown,
  Download,
  Loader2,
  RefreshCw,
  Search,
  Wrench,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { MODELS, findModel } from '@/demo/mock-data';
import type { ProviderId } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { fuzzyIncludes } from '@/lib/normalize';
import { optionKeyHandler } from '@/lib/option-focus';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';

export function ModelCombobox({
  providerId,
  value,
  onChange,
  loaded,
  hostAccess,
  onLoaded,
  onRequestAccess,
  disabled,
  loadDisabledReason,
}: {
  providerId: ProviderId;
  value: string;
  onChange: (id: string) => void;
  loaded: boolean;
  hostAccess: boolean;
  onLoaded: () => void;
  onRequestAccess: () => void;
  disabled?: boolean;
  loadDisabledReason?: string;
}) {
  const { t, compactNumber } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);
  const loadTimer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (loadTimer.current !== null) window.clearTimeout(loadTimer.current);
    },
    [],
  );
  const catalog = MODELS[providerId];
  const selected = findModel(providerId, value);
  const selectedMissing = Boolean(value) && !selected;
  const filtered = useMemo(
    () =>
      (loaded ? catalog : [])
        .filter(
          (model) =>
            fuzzyIncludes(model.name, query) || fuzzyIncludes(model.id, query),
        )
        .slice(0, 100),
    [catalog, loaded, query],
  );
  const exactMatch = loaded && catalog.some((model) => model.id === query.trim());
  const canLoad = !loadDisabledReason;

  const loadModels = () => {
    if (loading || !canLoad) return;
    setLoading(true);
    if (!hostAccess) onRequestAccess();
    loadTimer.current = window.setTimeout(() => {
      onLoaded();
      setLoading(false);
      setQuery('');
      setOpen(true);
    }, 850);
  };

  const helper = loading
    ? t('Loading models…')
    : loadDisabledReason
      ? loadDisabledReason
      : loaded
        ? t('{count} models loaded.', {
            count: compactNumber(catalog.length),
          })
        : hostAccess
          ? t('Load models to browse the catalog. Loading never saves your draft credentials.')
          : t(
              'Load models to allow provider site access. Your settings are not saved by this action.',
            );

  return (
    <div>
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-sm font-medium text-content-default-primary">
          {t('Model')}
        </span>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          className="h-7 px-2 text-[10.5px]"
          onClick={loadModels}
          disabled={disabled || loading || !canLoad}
        >
          {loading ? (
            <Loader2 className="animate-spin" aria-hidden="true" />
          ) : loaded ? (
            <RefreshCw aria-hidden="true" />
          ) : (
            <Download aria-hidden="true" />
          )}
          {loading
            ? t('Loading models…')
            : loaded
              ? t('Refresh models')
              : t('Load models')}
        </Button>
      </div>

      <Popover
        open={open}
        onOpenChange={(next) => {
          if (disabled) return;
          setOpen(next);
          if (!next) setQuery('');
        }}
      >
        <PopoverTrigger asChild>
          <button
            type="button"
            role="combobox"
            aria-expanded={open}
            aria-label={t('Model')}
            disabled={disabled}
            className="flex min-h-10 w-full items-center gap-2 rounded-[10px] border border-border-default-primary bg-surface-default-primary px-3 py-2 text-start text-sm transition-colors hover:border-content-default-secondary disabled:cursor-not-allowed disabled:bg-surface-default-secondary disabled:opacity-70"
          >
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[12.5px] font-medium text-content-default-primary">
                {selected?.name ?? value ?? t('Choose a model')}
              </span>
              {value ? (
                <span className="block truncate font-mono text-[10px] text-content-default-secondary" dir="ltr">
                  {value}
                </span>
              ) : null}
            </span>
            {selected?.tools === false ? (
              <AlertTriangle
                className="size-3.5 shrink-0 text-content-warning-primary"
                aria-label={t('No tool calling')}
              />
            ) : null}
            <ChevronDown
              className="size-4 shrink-0 text-content-default-secondary"
              aria-hidden="true"
            />
          </button>
        </PopoverTrigger>

        <PopoverContent align="start" className="w-[min(28rem,calc(100vw-2rem))] p-0">
          <div className="border-b border-border-default-secondary p-2">
            <div className="relative">
              <Search
                className="pointer-events-none absolute start-2.5 top-1/2 size-3.5 -translate-y-1/2 text-content-default-secondary"
                aria-hidden="true"
              />
              <input
                autoFocus
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter' && !exactMatch && query.trim()) {
                    onChange(query.trim());
                    setOpen(false);
                    return;
                  }
                  optionKeyHandler(event, listRef.current, () => setOpen(false));
                }}
                placeholder={t('Search models by name or ID…')}
                aria-label={t('Search models by name or ID…')}
                className="h-9 w-full rounded-lg border border-border-default-secondary bg-surface-default-secondary ps-8 pe-2 text-[12px] placeholder:text-content-default-tertiary "
              />
            </div>
          </div>

          <div
            ref={listRef}
            className="thin-scrollbar max-h-72 overflow-y-auto p-1.5"
            role="listbox"
          >
            {selectedMissing ? (
              <button
                type="button"
                onClick={() => setOpen(false)}
                className="mb-1 flex w-full items-start gap-2 rounded-lg bg-surface-warning-secondary px-2.5 py-2 text-start"
              >
                <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-content-warning-primary" aria-hidden="true" />
                <span className="min-w-0">
                  <span className="block text-[10px] font-medium text-content-warning-on-secondary">
                    {t('Current selection · not in the loaded catalog')}
                  </span>
                  <span className="mt-0.5 block truncate font-mono text-[10px] text-content-warning-on-secondary" dir="ltr">
                    {value}
                  </span>
                </span>
              </button>
            ) : null}

            {filtered.map((model) => {
              const active = model.id === value;
              return (
                <button
                  key={model.id}
                  type="button"
                  role="option"
                  aria-selected={active}
                  onClick={() => {
                    onChange(model.id);
                    setOpen(false);
                  }}
                  onKeyDown={(event) =>
                    optionKeyHandler(event, listRef.current, () => setOpen(false))
                  }
                  className={cn(
                    'flex w-full items-start gap-2 rounded-lg px-2 py-2 text-start transition-colors',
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
                      <span className="truncate text-[12px] font-medium text-content-default-primary">
                        {model.name}
                      </span>
                      {!model.tools ? (
                        <AlertTriangle
                          className="size-3 shrink-0 text-content-warning-primary"
                          aria-label={t('No tool calling')}
                        />
                      ) : null}
                    </span>
                    <span className="block truncate font-mono text-[10px] text-content-default-secondary" dir="ltr">
                      {model.id}
                    </span>
                    <span className="mt-0.5 block text-[10px] leading-snug text-content-default-secondary">
                      {model.description}
                    </span>
                    <span className="mt-0.5 flex items-center gap-2 text-[9.5px] text-content-default-secondary">
                      <span className="inline-flex items-center gap-1">
                        <Wrench className="size-2.5" aria-hidden="true" />
                        {model.tools ? t('Tools') : t('No tool calling')}
                      </span>
                      <span>{compactNumber(model.contextWindow)}</span>
                    </span>
                  </span>
                </button>
              );
            })}

            {query.trim() && !exactMatch ? (
              <button
                type="button"
                role="option"
                onClick={() => {
                  onChange(query.trim());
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

            {!loaded ? (
              <div className="px-3 py-4 text-center">
                <p className="text-[11px] leading-relaxed text-content-default-secondary">
                  {t('Load models to browse the catalog. Loading never saves your draft credentials.')}
                </p>
                <Button
                  type="button"
                  size="sm"
                  variant="soft"
                  className="mt-2"
                  onClick={loadModels}
                  loading={loading}
                  disabled={!canLoad}
                >
                  {t('Load models')}
                </Button>
              </div>
            ) : null}

            {loaded && filtered.length === 0 ? (
              <p className="px-2 py-4 text-center text-[11px] text-content-default-secondary">
                {t('No matching models.')}
              </p>
            ) : null}

            {!query && filtered.length > 8 ? (
              <p className="px-2 py-2 text-center text-[10px] text-content-default-secondary">
                {t('Keep typing to narrow the list.')}
              </p>
            ) : null}
          </div>
        </PopoverContent>
      </Popover>

      <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
        {helper}
      </p>
      {selected?.tools === false ? (
        <p className="mt-1.5 flex items-start gap-1.5 text-[10.5px] leading-relaxed text-content-warning-primary">
          <AlertTriangle className="mt-0.5 size-3 shrink-0" aria-hidden="true" />
          {t(
            'This model does not support tool calling. The agent needs tools to manage mail.',
          )}
        </p>
      ) : null}
    </div>
  );
}
