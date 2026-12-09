import { Progress as ProgressPrimitive } from 'radix-ui';
import type { ComponentProps } from 'react';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';

export function Progress({
  className,
  value,
  ...props
}: ComponentProps<typeof ProgressPrimitive.Root>) {
  const { dir } = useI18n();
  const hidden = 100 - (value ?? 0);
  return (
    <ProgressPrimitive.Root
      data-slot="progress"
      value={value}
      className={cn(
        'relative h-1.5 w-full overflow-hidden rounded-full bg-surface-default-secondary',
        className,
      )}
      {...props}
    >
      <ProgressPrimitive.Indicator
        data-slot="progress-indicator"
        className="h-full rounded-full bg-surface-brand-primary transition-transform duration-300 ease-out"
        style={{
          transform: `translateX(${dir === 'rtl' ? hidden : -hidden}%)`,
        }}
      />
    </ProgressPrimitive.Root>
  );
}
