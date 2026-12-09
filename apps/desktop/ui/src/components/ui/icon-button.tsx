import type { ButtonHTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  active?: boolean;
  tone?: 'default' | 'brand' | 'negative' | 'positive';
  size?: 'default' | 'sm' | 'xs' | 'lg';
}

/** 32×32 comfortable / 28×28 compact square control; icon size follows density. */
export function IconButton({
  label,
  active,
  tone = 'default',
  size = 'default',
  className,
  children,
  ...props
}: IconButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={active}
      className={cn(
        'inline-flex shrink-0 items-center justify-center rounded-lg transition-colors duration-120 disabled:pointer-events-none disabled:opacity-40',
        size === 'default' && 'size-[var(--icon-btn)] [&_svg]:size-[18px]',
        size === 'sm' && 'size-7 [&_svg]:size-4',
        size === 'xs' && 'size-6 [&_svg]:size-3.5',
        size === 'lg' && 'size-10 [&_svg]:size-5',
        tone === 'default' && 'text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary',
        tone === 'brand' && 'text-content-brand-primary hover:bg-surface-brand-secondary',
        tone === 'negative' && 'text-content-negative-primary hover:bg-surface-negative-secondary',
        tone === 'positive' && 'text-content-positive-primary hover:bg-surface-positive-secondary',
        active && 'bg-surface-selected text-content-brand-on-secondary',
        className,
      )}
      {...props}
    >
      {children}
    </button>
  );
}
