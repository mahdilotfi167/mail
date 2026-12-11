import { useMemo, useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { shortcutKeysForScheme, shortcuts } from '@/lib/shortcuts';
import { Dialog, DialogContent, DialogHeader } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { ShortcutKeys } from '@/components/ui/kbd';

export function ShortcutsDialog() {
  const { t } = useI18n();
  const { shortcutsOpen, setShortcutsOpen } = useApp();
  const { settings } = useSettings();
  const [query, setQuery] = useState('');
  const scheme = settings.shortcutScheme ?? 'standard';
  const filtered = useMemo(
    () =>
      shortcuts.filter((shortcut) => {
        const needle = query.trim().toLowerCase();
        if (!needle) return true;
        return `${t(shortcut.labelKey)} ${shortcutKeysForScheme(shortcut, scheme).join(' ')}`.toLowerCase().includes(needle);
      }),
    [query, scheme, t],
  );
  const groups = [...new Set(filtered.map((shortcut) => shortcut.group))];

  return (
    <Dialog open={shortcutsOpen} onOpenChange={setShortcutsOpen}>
      <DialogContent width={640}>
        <DialogHeader title={t('Keyboard shortcuts')} closeLabel={t('Close')} onClose={() => setShortcutsOpen(false)} />
        <div className="px-6 py-3">
          <Input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t('Search')} />
        </div>
        <div className="max-h-[420px] overflow-y-auto px-6 pb-5">
          {groups.map((group) => (
            <div key={group} className="mb-3">
              <div className="mb-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{t(group)}</div>
              <div className="divide-y divide-border-default-secondary rounded-lg border border-border-default-secondary">
                {filtered.filter((shortcut) => shortcut.group === group).map((shortcut) => (
                  <div key={shortcut.id} className="flex h-9 items-center gap-2 px-3 text-sm">
                    <span className="min-w-0 flex-1 truncate">{t(shortcut.labelKey)}</span>
                    <ShortcutKeys keys={shortcutKeysForScheme(shortcut, scheme)} />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  );
}
