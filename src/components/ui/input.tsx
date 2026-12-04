import type { ComponentProps } from 'react';
import { cn } from '@/lib/utils';

export function Input({ className, type, ...props }: ComponentProps<'input'>) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        'h-10 w-full rounded-[10px] border border-border-default-primary bg-surface-default-primary px-3 text-sm text-content-default-primary transition-colors placeholder:text-content-default-tertiary hover:border-content-default-secondary  disabled:cursor-not-allowed disabled:bg-surface-default-secondary disabled:opacity-70',
        className,
      )}
      {...props}
    />
  );
}

export function Textarea({
  className,
  ...props
}: ComponentProps<'textarea'>) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        'min-h-20 w-full resize-y rounded-[10px] border border-border-default-primary bg-surface-default-primary px-3 py-2.5 text-sm leading-relaxed text-content-default-primary transition-colors placeholder:text-content-default-tertiary hover:border-content-default-secondary  disabled:cursor-not-allowed disabled:bg-surface-default-secondary disabled:opacity-70',
        className,
      )}
      {...props}
    />
  );
}
