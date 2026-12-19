import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Minus, Plus, Search, Settings2, Sparkles } from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { CategoryDef } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { categoryClasses, nextCategoryColor } from '@/lib/category-colors';
import {
  categorySelectionCount,
  categorySelectionState,
  foldCategoryName,
  type CategorySummary,
} from '@/lib/category-names';
import { cn } from '@/lib/utils';
import { navigate } from '@/router';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Input } from '@/components/ui/input';

export function CategoryPicker({
  accountId,
  ids,
  summaries = [],
  open,
  onOpenChange,
  trigger,
  align = 'start',
  initialCreate = false,
}: {
  accountId: string;
  ids: string[];
  summaries?: CategorySummary[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  trigger?: ReactNode;
  align?: 'start' | 'center' | 'end';
  initialCreate?: boolean;
}) {
  const { t } = useI18n();
  const { toast } = useApp();
  const client = useQueryClient();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const categoriesQuery = useQuery({
    queryKey: ['categories', accountId],
    queryFn: () => mailCommand('list_categories', { accountId }),
    enabled: open,
    staleTime: 5_000,
  });
  const categories = categoriesQuery.data?.categories ?? [];

  useEffect(() => {
    if (open) {
      setQuery('');
      setActive(initialCreate ? 0 : 0);
      window.setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open, initialCreate]);

  const filtered = useMemo(() => {
    const needle = foldCategoryName(query);
    if (!needle) return categories;
    return categories.filter((category) => foldCategoryName(category.name).includes(needle) || foldCategoryName(category.description).includes(needle));
  }, [categories, query]);

  const exactMatch = useMemo(
    () => categories.some((category) => foldCategoryName(category.name) === foldCategoryName(query)),
    [categories, query],
  );
  const showCreate = query.trim().length > 0 && !exactMatch;
  const rowCount = filtered.length + (showCreate ? 1 : 0);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: ['categories', accountId] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['conversation'] });
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
  };

  const stateFor = (category: CategoryDef): 'all' | 'mixed' | 'none' =>
    categorySelectionState(category.name, ids, summaries);

  const toggle = async (category: CategoryDef) => {
    if (ids.length === 0) return;
    const state = stateFor(category);
    const remove = state === 'all';
    try {
      await mailCommand('categorize_messages', {
        accountId,
        ids,
        ...(remove ? { remove: [category.name] } : { add: [category.name] }),
        source: 'user',
      });
      refresh();
      toast(remove ? t('Removed {name}', { name: category.name }) : t('Categorized'), {
        actionLabel: t('Undo'),
        action: () => {
          void mailCommand('categorize_messages', {
            accountId,
            ids,
            ...(remove ? { add: [category.name] } : { remove: [category.name] }),
            source: 'user',
          }).then(refresh);
        },
      });
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const create = async () => {
    const name = query.trim();
    if (!name) return;
    try {
      const response = await mailCommand('save_category', {
        accountId,
        name,
        color: nextCategoryColor(categories.map((category) => category.color)),
        description: '',
        aiEnabled: true,
      });
      if (ids.length > 0) {
        try {
          await mailCommand('categorize_messages', { accountId, ids, add: [response.category.name], source: 'user' });
        } catch (error) {
          toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
        }
      }
      if (response.category.source === 'local') {
        toast(t('Colors are saved on this computer only. Outlook won’t show them.'));
      }
      setQuery('');
      refresh();
      if (ids.length === 0) {
        inputRef.current?.focus();
      }
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const runActive = () => {
    if (showCreate && active >= filtered.length) {
      void create();
      return;
    }
    const category = filtered[active];
    if (category) void toggle(category);
  };

  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      {trigger ? (
        <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      ) : (
        <PopoverTrigger asChild>
          <span className="sr-only" tabIndex={-1} aria-hidden="true" />
        </PopoverTrigger>
      )}
      <PopoverContent
        align={align}
        className="w-[280px] overflow-hidden p-0"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          inputRef.current?.focus();
        }}
        aria-label={ids.length === 1 ? t('Categorize 1 conversation') : t('Categorize {count} conversations', { count: ids.length })}
      >
        <div className="border-b border-border-default-secondary p-2">
          <div className="relative">
            <Search className="pointer-events-none absolute start-2.5 top-1/2 size-3.5 -translate-y-1/2 text-content-default-secondary" />
            <Input
              ref={inputRef}
              value={query}
              onChange={(event) => {
                setQuery(event.target.value);
                setActive(0);
              }}
              onKeyDown={(event) => {
                if (event.key === 'ArrowDown') {
                  event.preventDefault();
                  setActive((current) => Math.min(Math.max(0, rowCount - 1), current + 1));
                } else if (event.key === 'ArrowUp') {
                  event.preventDefault();
                  setActive((current) => Math.max(0, current - 1));
                } else if (event.key === 'Enter' || event.key === ' ') {
                  event.preventDefault();
                  runActive();
                } else if (event.key === 'Escape') {
                  event.preventDefault();
                  onOpenChange(false);
                }
              }}
              placeholder={t('Find or create…')}
              aria-label={t('Find or create a category')}
              className="h-9 ps-8 text-sm"
            />
          </div>
        </div>
        <div role="listbox" aria-label={t('Categories')} className="max-h-[320px] overflow-y-auto p-1">
          {filtered.map((category, index) => {
            const state = stateFor(category);
            const selected = state === 'all';
            const mixed = state === 'mixed';
            return (
              <button
                key={category.name}
                type="button"
                role="option"
                aria-selected={selected}
                aria-checked={mixed ? 'mixed' : selected}
                tabIndex={-1}
                onMouseEnter={() => setActive(index)}
                onClick={() => void toggle(category)}
                className={cn(
                  'flex w-full items-center gap-2 rounded-md px-2 text-start text-sm outline-none',
                  'h-8 data-[compact=true]:h-7',
                  active === index && 'bg-surface-hover',
                )}
                style={{ height: 'var(--category-row-h, 32px)' }}
              >
                <span
                  className={cn(
                    'flex size-4 shrink-0 items-center justify-center rounded border',
                    selected || mixed ? 'border-border-brand-primary bg-surface-brand-primary text-content-brand-on-primary' : 'border-border-default-primary',
                  )}
                  aria-hidden="true"
                >
                  {selected ? <Check className="size-3" /> : mixed ? <Minus className="size-3" /> : null}
                </span>
                <span className={cn('size-1.5 shrink-0 rounded-full', categoryClasses[category.color].solid)} aria-hidden="true" />
                <bdi className="min-w-0 flex-1 truncate" dir="auto">{category.name}</bdi>
                {mixed ? (
                  <span className="shrink-0 text-2xs text-content-default-secondary">
                    {t('on {selected} of {total}', {
                      selected: categorySelectionCount(category.name, ids, summaries),
                      total: ids.length,
                    })}
                  </span>
                ) : null}
              </button>
            );
          })}
          {showCreate ? (
            <button
              type="button"
              role="option"
              aria-selected={false}
              tabIndex={-1}
              onMouseEnter={() => setActive(filtered.length)}
              onClick={() => void create()}
              className={cn(
                'flex h-8 w-full items-center gap-2 rounded-md px-2 text-start text-sm text-content-brand-primary outline-none',
                active === filtered.length && 'bg-surface-hover',
              )}
            >
              <Plus className="size-4 shrink-0" aria-hidden="true" />
              <span className="min-w-0 flex-1 truncate">
                {t('Create “{name}”', { name: query.trim() })}
              </span>
            </button>
          ) : null}
          {categoriesQuery.isLoading ? (
            <div className="flex h-8 items-center gap-2 px-2 text-xs text-content-default-secondary">
              <Sparkles className="size-3.5 animate-pulse" /> {t('Loading')}
            </div>
          ) : null}
        </div>
        <div className="border-t border-border-default-secondary p-1">
          <button
            type="button"
            onClick={() => {
              onOpenChange(false);
              navigate('/settings/categories');
            }}
            className="flex h-8 w-full items-center gap-2 rounded-md px-2 text-start text-sm text-content-default-primary hover:bg-surface-hover"
          >
            <Settings2 className="size-4 text-content-default-secondary" aria-hidden="true" />
            {t('Manage categories')}
          </button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
