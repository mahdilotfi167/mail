import { Check, Globe2 } from 'lucide-react';
import { useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import type { Language } from '@/i18n/format';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';
import { cn } from '@/lib/utils';

const LANGUAGES: Array<{
  id: Language;
  label: string;
  lang: string;
  dir: 'ltr' | 'rtl';
}> = [
  { id: 'en', label: 'English', lang: 'en', dir: 'ltr' },
  { id: 'fa', label: 'فارسی', lang: 'fa', dir: 'rtl' },
];

export function LanguageMenu({ className }: { className?: string }) {
  const { t, language, setLanguage } = useI18n();
  const [open, setOpen] = useState(false);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={t('Interface language')}
          title={t('Interface language')}
          className={cn(
            'inline-flex size-8 items-center justify-center rounded-lg text-content-default-secondary transition-colors hover:bg-surface-default-secondary hover:text-content-default-primary',
            className,
          )}
        >
          <Globe2 className="size-4" aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-56 p-1.5">
        <p className="px-2 py-1.5 text-[11px] font-medium uppercase tracking-wide text-content-default-secondary">
          {t('Interface language')}
        </p>
        <div role="group" className="flex flex-col">
          {LANGUAGES.map((item) => {
            const active = language === item.id;
            return (
              <button
                key={item.id}
                type="button"
                lang={item.lang}
                dir={item.dir}
                aria-pressed={active}
                onClick={() => {
                  setLanguage(item.id);
                  setOpen(false);
                }}
                className={cn(
                  'flex h-10 items-center justify-between gap-2 rounded-lg px-2.5 text-start text-sm transition-colors hover:bg-surface-default-secondary',
                  active
                    ? 'bg-surface-brand-secondary text-content-brand-on-secondary'
                    : 'text-content-default-primary',
                )}
              >
                <bdi>{item.label}</bdi>
                {active ? (
                  <Check className="size-4 shrink-0" aria-hidden="true" />
                ) : null}
              </button>
            );
          })}
        </div>
      </PopoverContent>
    </Popover>
  );
}
