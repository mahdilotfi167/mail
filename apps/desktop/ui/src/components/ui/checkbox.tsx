import { Checkbox as CheckboxPrimitive } from 'radix-ui';
import { Check } from 'lucide-react';
import type { ComponentProps } from 'react';
import { cn } from '@/lib/utils';

export function Checkbox({ className, ...props }: ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      className={cn(
        'group flex size-4 shrink-0 items-center justify-center rounded border border-border-default-primary bg-surface-default-primary transition-colors data-[state=checked]:border-surface-brand-primary data-[state=checked]:bg-surface-brand-primary data-[state=indeterminate]:border-surface-brand-primary data-[state=indeterminate]:bg-surface-brand-primary',
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator className="text-content-brand-on-primary">
        <Check className="size-3" strokeWidth={3} />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}
