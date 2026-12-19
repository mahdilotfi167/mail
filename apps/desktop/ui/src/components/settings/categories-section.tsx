import { useEffect, useMemo, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  Check,
  Lock,
  MoreHorizontal,
  Plus,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { CategoryColor, CategoryDef, TriageCategory, TriageResult } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useCategories } from '@/data/hooks';
import { useI18n } from '@/i18n/i18n';
import { categoryClasses, categoryColors, nextCategoryColor } from '@/lib/category-colors';
import { validateCategoryNameInput } from '@/lib/category-names';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Input, Textarea } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { Badge } from '@/components/ui/badge';
import { Tooltip } from '@/components/ui/tooltip';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

function colorLabelKey(color: CategoryColor): string {
  return color.charAt(0).toUpperCase() + color.slice(1);
}

export function CategoriesSection() {
  const { t, number } = useI18n();
  const { activeAccountId, toast } = useApp();
  const client = useQueryClient();
  const categoriesQuery = useCategories(activeAccountId);
  const categories = categoriesQuery.data?.categories ?? [];
  const uncatalogued = categoriesQuery.data?.uncatalogued ?? [];
  const source = categoriesQuery.data?.source ?? 'exchange';
  const [savedPulse, setSavedPulse] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState('');
  const [newError, setNewError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<CategoryDef | null>(null);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [suggestions, setSuggestions] = useState<{ conversationId: string; subject: string; category: TriageCategory }[]>([]);
  const [selectedSuggestions, setSelectedSuggestions] = useState<Set<string>>(new Set());
  const [reviewLoading, setReviewLoading] = useState(false);
  const newInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!savedPulse) return;
    const timer = window.setTimeout(() => setSavedPulse(null), 1500);
    return () => window.clearTimeout(timer);
  }, [savedPulse]);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: ['categories', activeAccountId] });
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['conversation'] });
  };

  useEffect(() => {
    if (creating) window.setTimeout(() => newInputRef.current?.focus(), 20);
  }, [creating]);

  const save = async (
    input: { name: string; color: CategoryColor; description?: string; aiEnabled?: boolean },
    pulse = true,
  ) => {
    try {
      const response = await mailCommand('save_category', {
        accountId: activeAccountId,
        name: input.name,
        color: input.color,
        description: input.description,
        aiEnabled: input.aiEnabled,
      });
      if (pulse) setSavedPulse(input.name);
      if (response.category.source === 'local') {
        toast(t('Colors are saved on this computer only. Outlook won’t show them.'));
      }
      refresh();
      return response.category;
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
      return null;
    }
  };

  const validateNew = (name: string): string | null => {
    const error = validateCategoryNameInput(
      name,
      categories.map((category) => category.name),
    );
    return error ? t(error) : null;
  };

  const createInline = async () => {
    const error = validateNew(newName);
    if (error) {
      setNewError(error);
      return;
    }
    const created = await save({
      name: newName.trim(),
      color: nextCategoryColor(categories.map((category) => category.color)),
      description: '',
      aiEnabled: true,
    });
    if (created) {
      setCreating(false);
      setNewName('');
      setNewError(null);
    }
  };

  const addUncatalogued = async (name: string) => {
    const created = await save({
      name,
      color: nextCategoryColor(categories.map((category) => category.color)),
      description: '',
      aiEnabled: true,
    });
    if (created) {
      void client.invalidateQueries({ queryKey: ['categories', activeAccountId] });
    }
  };

  const confirmDelete = async () => {
    if (!deleting) return;
    const name = deleting.name;
    setDeleting(null);
    try {
      await mailCommand('delete_category', { accountId: activeAccountId, name });
      toast(t('Deleted category “{name}”', { name }));
      refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const openReview = async () => {
    setReviewOpen(true);
    setReviewLoading(true);
    setSuggestions([]);
    setSelectedSuggestions(new Set());
    try {
      const list = await mailCommand('list_conversations', {
        accountId: activeAccountId,
        folderId: 'f-inbox',
        limit: 30,
      });
      const results: { conversationId: string; subject: string; category: TriageCategory }[] = [];
      for (const summary of list.items.slice(0, 20)) {
        try {
          const conversation = await mailCommand('get_conversation', {
            accountId: activeAccountId,
            conversationId: summary.id,
          });
          const triage = conversation.triage as TriageResult | undefined;
          for (const category of triage?.categories ?? []) {
            if (category.state === 'suggested') {
              results.push({ conversationId: summary.id, subject: summary.subject, category });
            }
          }
        } catch {
          /* ignore one conversation */
        }
      }
      setSuggestions(results);
    } finally {
      setReviewLoading(false);
    }
  };

  const decideSelected = async (decision: 'accept' | 'dismiss') => {
    const chosen = suggestions.filter((entry) => selectedSuggestions.has(`${entry.conversationId}:${entry.category.name}`));
    if (chosen.length === 0) return;
    for (const entry of chosen) {
      try {
        await mailCommand('triage_category', {
          conversationId: entry.conversationId,
          name: entry.category.name,
          decision,
        });
      } catch {
        /* ignore one failure */
      }
    }
    setSuggestions((current) =>
      current.filter((entry) => !selectedSuggestions.has(`${entry.conversationId}:${entry.category.name}`)),
    );
    setSelectedSuggestions(new Set());
    refresh();
  };

  const dismissAll = async () => {
    for (const entry of suggestions) {
      try {
        await mailCommand('triage_category', {
          conversationId: entry.conversationId,
          name: entry.category.name,
          decision: 'dismiss',
        });
      } catch {
        /* ignore one failure */
      }
    }
    setSuggestions([]);
    setSelectedSuggestions(new Set());
    refresh();
  };

  const suggestionCount = suggestions.length;

  return (
    <div className="space-y-4">
      <div className="flex items-start gap-3">
        <p className="min-w-0 flex-1 text-sm text-content-default-secondary">
          {t('Use categories to group mail. Outlook shows the same names and colors.')}
        </p>
        <Button variant="primary" size="sm" onClick={() => { setCreating(true); setNewError(null); }}>
          <Plus className="size-4" /> {t('New category')}
        </Button>
      </div>

      {source === 'local' ? (
        <div className="rounded-lg bg-surface-warning-secondary px-3 py-2 text-sm text-content-warning-on-secondary">
          {t("Colors are saved on this computer only. Outlook won't show them.")}
        </div>
      ) : null}

      <div className="overflow-hidden rounded-xl border border-border-default-secondary">
        {creating ? (
          <div className="border-b border-border-default-secondary p-3">
            <div className="flex items-start gap-2">
              <span className={cn('mt-2 size-2.5 shrink-0 rounded-full', categoryClasses[nextCategoryColor(categories.map((category) => category.color))].solid)} />
              <div className="min-w-0 flex-1">
                <Input
                  ref={newInputRef}
                  value={newName}
                  onChange={(event) => { setNewName(event.target.value); setNewError(null); }}
                  onKeyDown={(event) => {
                    if (event.key === 'Enter') {
                      event.preventDefault();
                      void createInline();
                    } else if (event.key === 'Escape') {
                      event.preventDefault();
                      setCreating(false);
                      setNewName('');
                      setNewError(null);
                    }
                  }}
                  placeholder={t('Category name')}
                  aria-label={t('Category name')}
                  aria-invalid={Boolean(newError)}
                  className="h-9 text-sm"
                />
                {newError ? <p className="mt-1 text-xs text-content-negative-primary">{newError}</p> : null}
              </div>
              <Button size="sm" variant="primary" onClick={() => void createInline()}>{t('Save')}</Button>
              <Button size="sm" variant="ghost" onClick={() => { setCreating(false); setNewName(''); setNewError(null); }}>{t('Cancel')}</Button>
            </div>
          </div>
        ) : null}

        {categories.map((category, index) => (
          <CategoryRow
            key={category.name}
            category={category}
            first={index === 0 && !creating}
            saved={savedPulse === category.name}
            onSave={(patch) => save({ name: category.name, color: patch.color ?? category.color, description: patch.description ?? category.description, aiEnabled: patch.aiEnabled ?? category.aiEnabled })}
            onDelete={() => setDeleting(category)}
            onShow={() => navigate(`/mail/category/${encodeURIComponent(category.name)}`)}
          />
        ))}
        {categories.length === 0 && !creating ? (
          <div className="p-4 text-sm text-content-default-secondary">{t('No categories yet · Create one')}</div>
        ) : null}
      </div>

      {uncatalogued.length > 0 ? (
        <section className="space-y-2">
          <h2 className="text-sm font-medium">{t('Not in your list')}</h2>
          <div className="space-y-1">
            {uncatalogued.map((entry) => (
              <div key={entry.name} className="flex items-center gap-2 rounded-lg border border-border-default-secondary px-3 py-2 text-sm">
                <bdi className="min-w-0 flex-1 truncate">{t('“{name}” on {count} messages', { name: entry.name, count: number(entry.count) })}</bdi>
                <Button size="sm" variant="outline" onClick={() => void addUncatalogued(entry.name)}>
                  {t('Add to my categories')}
                </Button>
              </div>
            ))}
          </div>
        </section>
      ) : null}

      <div className="flex items-center gap-2 text-sm">
        <button
          type="button"
          onClick={() => void openReview()}
          className="inline-flex items-center gap-1.5 text-content-brand-primary hover:underline"
        >
          <Sparkles className="size-3.5" />
          {suggestionCount > 0
            ? t('{count} AI suggestions are waiting · Review', { count: number(suggestionCount) })
            : t('Review AI suggestions')}
        </button>
      </div>

      <Dialog open={Boolean(deleting)} onOpenChange={(open) => { if (!open) setDeleting(null); }}>
        <DialogContent width={420}>
          <DialogHeader title={t('Delete category')} onClose={() => setDeleting(null)} closeLabel={t('Close')} />
          <div className="px-6 py-4 text-sm text-content-default-primary">
            {deleting ? t('Delete “{name}”? It\'s removed from your list. {count} messages keep the label until you remove it.', { name: deleting.name, count: number(deleting.count) }) : null}
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setDeleting(null)}>{t('Cancel')}</Button>
            <Button variant="destructive" onClick={() => void confirmDelete()}>{t('Delete category')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={reviewOpen} onOpenChange={setReviewOpen}>
        <DialogContent width={520}>
          <DialogHeader title={t('Review AI suggestions')} onClose={() => setReviewOpen(false)} closeLabel={t('Close')} />
          <div className="max-h-[360px] space-y-1 overflow-y-auto px-6 py-4">
            {reviewLoading ? (
              <p className="text-sm text-content-default-secondary">{t('Loading')}</p>
            ) : suggestions.length === 0 ? (
              <p className="text-sm text-content-default-secondary">{t('No suggestions are waiting.')}</p>
            ) : (
              suggestions.map((entry) => {
                const key = `${entry.conversationId}:${entry.category.name}`;
                return (
                  <label key={key} className="flex items-center gap-2 rounded-md px-1 py-1.5 text-sm hover:bg-surface-hover">
                    <Checkbox
                      checked={selectedSuggestions.has(key)}
                      onCheckedChange={(checked) => {
                        setSelectedSuggestions((current) => {
                          const next = new Set(current);
                          if (checked) next.add(key);
                          else next.delete(key);
                          return next;
                        });
                      }}
                    />
                    <span className="min-w-0 flex-1 truncate">{entry.subject}</span>
                    <Badge tone="ai">{entry.category.name}</Badge>
                  </label>
                );
              })
            )}
          </div>
          <DialogFooter>
            <Button variant="ghost" disabled={suggestions.length === 0} onClick={() => void dismissAll()}>
              {t('Dismiss all')}
            </Button>
            <Button variant="primary" disabled={selectedSuggestions.size === 0} onClick={() => void decideSelected('accept')}>
              {t('Accept selected')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function CategoryRow({
  category,
  first,
  saved,
  onSave,
  onDelete,
  onShow,
}: {
  category: CategoryDef;
  first?: boolean;
  saved?: boolean;
  onSave: (patch: { color?: CategoryColor; description?: string; aiEnabled?: boolean }) => Promise<CategoryDef | null>;
  onDelete: () => void;
  onShow: () => void;
}) {
  const { t, number } = useI18n();
  const [description, setDescription] = useState(category.description);
  const [aiEnabled, setAiEnabled] = useState(category.aiEnabled);
  const [savedLocal, setSavedLocal] = useState(false);
  const [colorOpen, setColorOpen] = useState(false);

  useEffect(() => {
    setDescription(category.description);
    setAiEnabled(category.aiEnabled);
  }, [category.description, category.aiEnabled]);

  useEffect(() => {
    if (!savedLocal) return;
    const timer = window.setTimeout(() => setSavedLocal(false), 1500);
    return () => window.clearTimeout(timer);
  }, [savedLocal]);

  const saveDescription = async () => {
    if (description === category.description) return;
    const result = await onSave({ description });
    if (result) setSavedLocal(true);
  };

  return (
    <div className={cn('flex flex-col gap-2 p-3', !first && 'border-t border-border-default-secondary')}>
      <div className="flex items-start gap-2">
        <DropdownMenu open={colorOpen} onOpenChange={setColorOpen}>
          <DropdownMenuTrigger asChild>
            <button
              type="button"
              aria-label={t('Color for {name}', { name: category.name })}
              className="mt-1 flex size-7 shrink-0 items-center justify-center rounded-full hover:bg-surface-hover"
            >
              <span className={cn('size-3 rounded-full', categoryClasses[category.color].solid)} aria-hidden="true" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="w-44">
            {categoryColors.map((color) => (
              <DropdownMenuItem
                key={color}
                onSelect={() => {
                  setColorOpen(false);
                  void onSave({ color }).then((result) => { if (result) setSavedLocal(true); });
                }}
              >
                <span className={cn('size-2.5 rounded-full', categoryClasses[color].solid)} aria-hidden="true" />
                <span>{t(colorLabelKey(color))}</span>
                {category.color === color ? <Check className="ms-auto size-3.5" /> : null}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5">
            <bdi className="truncate text-sm font-medium" dir="auto">{category.name}</bdi>
            <Tooltip content={t("Renaming isn't supported yet")}>
              <span tabIndex={0} aria-label={t("Renaming isn't supported yet")} className="text-content-default-secondary">
                <Lock className="size-3.5" aria-hidden="true" />
              </span>
            </Tooltip>
            {saved || savedLocal ? <span className="text-2xs text-content-positive-primary">{t('Saved')}</span> : null}
          </div>
          <Textarea
            value={description}
            onChange={(event) => setDescription(event.target.value)}
            onBlur={() => void saveDescription()}
            rows={Math.min(3, Math.max(1, Math.ceil((description.length + 1) / 60)))}
            maxLength={300}
            placeholder={t('e.g. Invoices and payment reminders from vendors')}
            aria-label={t('Hint for AI')}
            dir="auto"
            className="mt-1 min-h-8 px-2 py-1 text-sm"
          />
          {description.length >= 250 ? (
            <div className="mt-0.5 text-end text-2xs text-content-default-secondary tabular">
              {number(description.length)}/300
            </div>
          ) : null}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Tooltip content={t('AI may suggest this')}>
            <span className="flex items-center gap-1.5">
              <span className="sr-only">{t('AI may suggest this')}</span>
              <Switch
                aria-label={t('AI may suggest this')}
                checked={aiEnabled}
                onCheckedChange={(checked) => {
                  setAiEnabled(checked);
                  void onSave({ aiEnabled: checked }).then((result) => { if (result) setSavedLocal(true); });
                }}
              />
            </span>
          </Tooltip>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label={t('More')} size="sm"><MoreHorizontal /></IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onSelect={onShow}>{t('Show messages')}</DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem icon={<Trash2 />} destructive onSelect={onDelete}>{t('Delete')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      <div className="ps-9 text-2xs text-content-default-secondary">
        {t('{count} messages', { count: number(category.count) })}
        <span className="ms-2">· {category.source === 'local' ? t('Saved on this computer') : t('Synced with Outlook')}</span>
      </div>
    </div>
  );
}
