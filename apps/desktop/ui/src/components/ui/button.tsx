import { cva, type VariantProps } from 'class-variance-authority';
import { Loader2 } from 'lucide-react';
import { Slot } from 'radix-ui';
import type { ButtonHTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export const buttonVariants = cva(
  'inline-flex shrink-0 select-none items-center justify-center gap-2 whitespace-nowrap rounded-lg font-medium transition-[background-color,border-color,color,box-shadow] duration-150 disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        primary:
          'bg-surface-brand-primary text-content-brand-on-primary hover:bg-[color-mix(in_oklab,var(--surface-brand-primary)_90%,var(--content-default-primary))]',
        secondary:
          'bg-surface-default-secondary text-content-default-primary hover:bg-[color-mix(in_oklab,var(--surface-default-secondary)_86%,var(--content-default-primary))]',
        outline:
          'border border-border-default-primary bg-surface-default-primary text-content-default-primary hover:bg-surface-default-secondary',
        ghost:
          'text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary',
        soft: 'bg-surface-brand-secondary text-content-brand-on-secondary hover:bg-[color-mix(in_oklab,var(--surface-brand-secondary)_86%,var(--content-brand-primary))]',
        destructive:
          'bg-surface-negative-secondary text-content-negative-on-secondary hover:bg-[color-mix(in_oklab,var(--surface-negative-secondary)_86%,var(--content-negative-primary))]',
        link: 'h-auto rounded-none p-0 text-content-brand-primary underline-offset-4 hover:underline',
      },
      size: {
        sm: 'h-8 px-2.5 text-xs [&_svg]:size-4',
        default: 'h-[var(--control-h)] px-3 text-base [&_svg]:size-[18px]',
        lg: 'h-10 px-4 text-base [&_svg]:size-[18px]',
        icon: 'size-[var(--icon-btn)] [&_svg]:size-[18px]',
        'icon-sm': 'size-7 rounded-md [&_svg]:size-4',
        'icon-lg': 'size-10 [&_svg]:size-5',
      },
    },
    defaultVariants: { variant: 'secondary', size: 'default' },
  },
);

export interface ButtonProps
  extends ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
  loading?: boolean;
}

export function Button({
  className,
  variant,
  size,
  asChild = false,
  loading = false,
  disabled,
  children,
  ...props
}: ButtonProps) {
  const Component = asChild ? Slot.Root : 'button';
  return (
    <Component
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      {...props}
    >
      {loading ? <Loader2 className="animate-spin" aria-hidden="true" /> : null}
      {children}
    </Component>
  );
}
