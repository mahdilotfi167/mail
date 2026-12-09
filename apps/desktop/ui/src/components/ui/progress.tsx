import { cn } from '@/lib/utils';

export function Progress({ value, className }: { value: number; className?: string }) {
  const clamped = Math.max(0, Math.min(100, value));
  return (
    <div role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(clamped)} className={cn('h-1.5 w-full overflow-hidden rounded-full bg-surface-default-secondary', className)}>
      <div className="h-full rounded-full bg-surface-brand-primary transition-[width] duration-200" style={{ width: `${clamped}%` }} />
    </div>
  );
}
