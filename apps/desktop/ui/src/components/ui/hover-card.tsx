import { HoverCard as HoverPrimitive } from 'radix-ui';
import type { ComponentProps } from 'react';
import { cn } from '@/lib/utils';

export const HoverCard = HoverPrimitive.Root;
export const HoverCardTrigger = HoverPrimitive.Trigger;

export function HoverCardContent({ className, align = 'start', sideOffset = 8, ...props }: ComponentProps<typeof HoverPrimitive.Content>) {
  return (
    <HoverPrimitive.Portal>
      <HoverPrimitive.Content
        align={align}
        sideOffset={sideOffset}
        className={cn(
          'z-50 w-80 rounded-xl border border-border-default-secondary bg-surface-default-primary p-3 text-base text-content-default-primary shadow-popover animate-fade-in',
          className,
        )}
        {...props}
      />
    </HoverPrimitive.Portal>
  );
}
