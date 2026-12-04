import { Check, Monitor, Moon, Sun } from 'lucide-react';
import { useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { useTheme } from '@/theme/theme';
import type { ThemeMode } from '@/demo/types';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';
import { cn } from '@/lib/utils';

const OPTIONS: Array<{
  id: ThemeMode;
  label: string;
  icon: typeof Sun;
}> = [
  { id: 'light', label: 'Light', icon: Sun },
  { id: 'dark', label: 'Dark', icon: Moon },
  { id: 'system', label: 'System', icon: Monitor },
];

export function ThemeMenu({ className }: { className?: string }) {
  const { t } = useI18n();
  const { mode, setMode, resolvedTheme } = useTheme();
  const [open, setOpen] = useState(false);
  const TriggerIcon =
    mode === 'system' ? Monitor : resolvedTheme === 'dark' ? Moon : Sun;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={t('Theme')}
          title={t('Theme')}
          className={cn(
            'inline-flex size-8 items-center justify-center rounded-lg text-content-default-secondary transition-colors hover:bg-surface-default-secondary hover:text-content-default-primary',
            className,
          )}
        >
          <TriggerIcon className="size-4" aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-48 p-1.5">
        <p className="px-2 py-1.5 text-[11px] font-medium uppercase tracking-wide text-content-default-secondary">
          {t('Theme')}
        </p>
        {OPTIONS.map((option) => {
          const Icon = option.icon;
          const active = mode === option.id;
          return (
            <button
              key={option.id}
              type="button"
              aria-pressed={active}
              onClick={() => {
                setMode(option.id);
                setOpen(false);
              }}
              className={cn(
                'flex h-10 w-full items-center gap-2.5 rounded-lg px-2.5 text-start text-sm transition-colors hover:bg-surface-default-secondary',
                active
                  ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                  : 'text-content-default-primary',
              )}
            >
              <Icon className="size-4 shrink-0" aria-hidden="true" />
              <span className="flex-1">{t(option.label)}</span>
              {active ? (
                <Check className="size-4 shrink-0" aria-hidden="true" />
              ) : null}
            </button>
          );
        })}
      </PopoverContent>
    </Popover>
  );
}
