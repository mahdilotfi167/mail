import type { ReactNode } from 'react';
import { Check, Sparkles, X } from 'lucide-react';
import { cn } from '@/lib/utils';
import type { CategoryColor } from '@/api/types';
import { categoryClasses } from '@/lib/category-colors';
import { useI18n } from '@/i18n/i18n';

type Tone = 'neutral' | 'brand' | 'positive' | 'negative' | 'warning' | 'special' | 'ai';

const toneClass: Record<Tone, string> = {
  neutral: 'bg-surface-default-secondary text-content-default-secondary',
  brand: 'bg-surface-brand-secondary text-content-brand-on-secondary',
  positive: 'bg-surface-positive-secondary text-content-positive-on-secondary',
  negative: 'bg-surface-negative-secondary text-content-negative-on-secondary',
  warning: 'bg-surface-warning-secondary text-content-warning-on-secondary',
  special: 'bg-surface-special-secondary text-content-special-primary',
  ai: 'bg-surface-ai-secondary text-content-ai-primary border border-border-ai',
};

export function Badge({
  tone = 'neutral',
  children,
  className,
  dot,
  title,
  icon,
}: {
  tone?: Tone;
  children: ReactNode;
  className?: string;
  dot?: boolean;
  title?: string;
  icon?: ReactNode;
}) {
  return (
    <span
      title={title}
      className={cn(
        'inline-flex h-[18px] shrink-0 items-center gap-1 whitespace-nowrap rounded-full px-1.5 text-2xs font-medium',
        toneClass[tone],
        className,
      )}
    >
      {dot ? <span className="size-1.5 rounded-full bg-current" aria-hidden="true" /> : null}
      {icon}
      {children}
    </span>
  );
}

export function CategoryChip({
  name,
  color,
  variant = 'applied',
  className,
  onAccept,
  onDismiss,
  title,
}: {
  name: string;
  color: CategoryColor;
  variant?: 'applied' | 'suggested' | 'uncatalogued';
  className?: string;
  onAccept?: () => void;
  onDismiss?: () => void;
  title?: string;
}) {
  const { t } = useI18n();
  if (variant === 'suggested') {
    return (
      <span
        className={cn(
          'inline-flex h-6 shrink-0 items-center gap-1 rounded-full border border-dashed border-border-ai bg-transparent px-2 text-2xs font-medium text-content-ai-primary',
          className,
        )}
      >
        <Sparkles className="size-2.5 shrink-0" aria-hidden="true" />
        <bdi className="truncate">{name}</bdi>
        {onAccept ? (
          <button
            type="button"
            aria-label={t('Accept {name}', { name })}
            onClick={onAccept}
            className="ms-0.5 flex size-6 shrink-0 items-center justify-center rounded-full hover:bg-surface-ai-secondary"
          >
            <Check className="size-3" />
          </button>
        ) : null}
        {onDismiss ? (
          <button
            type="button"
            aria-label={t('Dismiss {name}', { name })}
            onClick={onDismiss}
            className="flex size-6 shrink-0 items-center justify-center rounded-full hover:bg-surface-ai-secondary"
          >
            <X className="size-3" />
          </button>
        ) : null}
      </span>
    );
  }
  if (variant === 'uncatalogued') {
    return (
      <span
        title={title ?? t('Not in your category list')}
        className={cn(
          'inline-flex h-5 shrink-0 items-center gap-1.5 rounded-full border border-dotted border-border-default-primary bg-surface-default-secondary px-2 text-2xs font-medium text-content-default-secondary',
          className,
        )}
      >
        <bdi className="truncate">{name}</bdi>
      </span>
    );
  }
  return (
    <span
      title={title}
      className={cn(
        'inline-flex h-5 shrink-0 items-center gap-1.5 rounded-full px-2 text-2xs font-medium',
        categoryClasses[color].tint,
        categoryClasses[color].text,
        className,
      )}
    >
      <span className={cn('size-1.5 rounded-full', categoryClasses[color].solid)} aria-hidden="true" />
      <bdi className="truncate">{name}</bdi>
    </span>
  );
}
