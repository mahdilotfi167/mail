import type { ReactNode } from 'react';
import { cn } from '@/lib/utils';
import type { CategoryColor } from '@/api/types';
import { categoryClasses } from '@/lib/category-colors';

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
  className,
}: {
  name: string;
  color: CategoryColor;
  className?: string;
}) {
  return (
    <span
      className={cn(
        'inline-flex h-5 shrink-0 items-center gap-1.5 rounded-full px-2 text-2xs font-medium',
        categoryClasses[color].tint,
        categoryClasses[color].text,
        className,
      )}
    >
      <span className={cn('size-1.5 rounded-full', categoryClasses[color].solid)} aria-hidden="true" />
      {name}
    </span>
  );
}
