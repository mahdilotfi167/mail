import { forwardRef, type InputHTMLAttributes, type TextareaHTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

type BareProps = {
  /** The field sits inside a container that shows the focus state. */
  bare?: boolean;
};

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & BareProps>(
  ({ className, bare, ...props }, ref) => (
    <input
      ref={ref}
      data-bare={bare ? 'true' : undefined}
      className={cn(
        'h-[var(--control-h)] w-full rounded-lg border border-border-default-primary bg-surface-default-primary px-3 text-base text-content-default-primary placeholder:text-content-default-tertiary disabled:opacity-50',
        className,
      )}
      {...props}
    />
  ),
);
Input.displayName = 'Input';

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaHTMLAttributes<HTMLTextAreaElement> & BareProps>(
  ({ className, bare, ...props }, ref) => (
    <textarea
      ref={ref}
      data-bare={bare ? 'true' : undefined}
      className={cn(
        'w-full resize-none rounded-lg border border-border-default-primary bg-surface-default-primary px-3 py-2 text-base text-content-default-primary placeholder:text-content-default-tertiary disabled:opacity-50',
        className,
      )}
      {...props}
    />
  ),
);
Textarea.displayName = 'Textarea';
