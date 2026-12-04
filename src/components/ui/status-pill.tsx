import { cn } from '@/lib/utils';

export type StatusTone =
  | 'neutral'
  | 'positive'
  | 'warning'
  | 'negative'
  | 'brand';

const toneClasses: Record<StatusTone, string> = {
  neutral:
    'border-border-default-secondary bg-surface-default-secondary text-content-default-secondary',
  positive:
    'border-transparent bg-surface-positive-secondary text-content-positive-on-secondary',
  warning:
    'border-transparent bg-surface-warning-secondary text-content-warning-on-secondary',
  negative:
    'border-transparent bg-surface-negative-secondary text-content-negative-on-secondary',
  brand:
    'border-transparent bg-surface-brand-secondary text-content-brand-on-secondary',
};

const dotClasses: Record<StatusTone, string> = {
  neutral: 'bg-content-default-secondary',
  positive: 'bg-content-positive-primary',
  warning: 'bg-content-warning-primary',
  negative: 'bg-content-negative-primary',
  brand: 'bg-content-brand-primary',
};

export interface StatusPillProps {
  tone: StatusTone;
  label: string;
  dot?: boolean;
  className?: string;
  icon?: React.ReactNode;
}

export function StatusPill({
  tone,
  label,
  dot = true,
  className,
  icon,
}: StatusPillProps) {
  return (
    <span
      className={cn(
        'inline-flex h-6 max-w-full items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-medium leading-none',
        toneClasses[tone],
        className,
      )}
    >
      {icon ??
        (dot ? (
          <span
            aria-hidden="true"
            className={cn('size-1.5 shrink-0 rounded-full', dotClasses[tone])}
          />
        ) : null)}
      <span className="truncate">{label}</span>
    </span>
  );
}

export function Dot({ tone, className }: { tone: StatusTone; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn('size-1.5 shrink-0 rounded-full', dotClasses[tone], className)}
    />
  );
}
