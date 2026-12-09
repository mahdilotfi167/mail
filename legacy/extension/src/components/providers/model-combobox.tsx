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
import type { ModelInfo, ProviderId } from '@/providers/config';
import { errorKey } from '@/providers/network';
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
  catalog: cached,
  hostAccess,
  onLoad,
  source,
  canAutoLoad,
  disabled,
  loadDisabledReason,
}: {
  providerId: ProviderId;
  value: string;
  onChange: (id: string) => void;
  catalog?: ModelInfo[];
  hostAccess: boolean;
  onLoad: (explicit: boolean, signal: AbortSignal) => Promise<ModelInfo[] | undefined>;
  source: string;
  canAutoLoad: boolean;
  disabled?: boolean;
  loadDisabledReason?: string;
}) {
  const { t, compactNumber } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(false);
  const [discovery, setDiscovery] = useState<{ source: string; models?: ModelInfo[]; error?: string }>();
  const listRef = useRef<HTMLDivElement>(null);
  const request = useRef<AbortController>(undefined);
  const loader = useRef(onLoad);
  loader.current = onLoad;
  const hasCache = cached !== undefined;
  const result = discovery?.source === source ? discovery : undefined;
  const catalog = result?.models ?? cached ?? [];
  const loaded = Boolean(result?.models || cached);
  const selected = catalog.find(model => model.id === value);
  const canLoad = !loadDisabledReason;

  const selectedMissing = loaded && Boolean(value) && !selected;
  const matches = useMemo(() => catalog.filter(model =>
    fuzzyIncludes(model.name, query) || fuzzyIncludes(model.id, query)), [catalog, query]);
  const filtered = matches.slice(0, 100);
  const exactMatch = loaded && catalog.some((model) => model.id === query.trim());

  const loadModels = (explicit: boolean) => {
    if (request.current || !canLoad) return;
    const controller = new AbortController();
    request.current = controller;
    setLoading(true);
    void loader.current(explicit, controller.signal).then(models => {
      if (controller.signal.aborted || !models) return;
      setDiscovery({ source, models });
      if (explicit) { setQuery(''); setOpen(true); }
    }, error => {
      if (controller.signal.aborted) return;
      setDiscovery(previous => ({ source, models: previous?.source === source ? previous.models : undefined, error: errorKey(error, providerId === 'codex' ? 'codexBackend' : 'catalog') }));
    }).finally(() => {
      if (request.current === controller) {
        request.current = undefined;
        setLoading(false);
      }
    });
  };

  const loadRef = useRef(loadModels);
  loadRef.current = loadModels;
  useEffect(() => {
    setLoading(false);
    return () => { request.current?.abort(); request.current = undefined; };
  }, [source]);
  useEffect(() => {
    // Permission changes from an explicit load must not cancel that request.
    if (canAutoLoad && canLoad && !hasCache && !disabled) loadRef.current(false);
  }, [source, canAutoLoad, canLoad, hasCache, disabled]);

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
          onClick={() => loadModels(true)}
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
            : result?.error ? t('Retry models') : loaded
              ? t('Refresh models')
              : t('Load models')}
        </Button>
      </div>

      <Popover
        open={open && !disabled}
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
                {selected?.name ?? (value || t('Choose a model'))}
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
                 maxLength={512}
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
                      {model.tools === false ? (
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
                      {model.tools !== undefined ? <span className="inline-flex items-center gap-1">
                        <Wrench className="size-2.5" aria-hidden="true" />
                        {model.tools ? t('Tools') : t('No tool calling')}
                      </span> : null}
                      {model.contextWindow ? <span>{compactNumber(model.contextWindow)}</span> : null}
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
                  onClick={() => loadModels(true)}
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

            {matches.length > 100 ? (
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
      {result?.error && !loading ? <p role="alert" className="mt-1 text-[11px] text-content-negative-primary">{t(result.error)}</p> : null}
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
