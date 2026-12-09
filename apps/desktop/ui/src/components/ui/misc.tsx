import { cn } from '@/lib/utils';

export function Skeleton({ className, style }: { className?: string; style?: React.CSSProperties }) {
  return <div className={cn('skeleton rounded-md', className)} style={style} aria-hidden="true" />;
}

export function Separator({ className, vertical }: { className?: string; vertical?: boolean }) {
  return <div className={cn(vertical ? 'h-full w-px' : 'h-px w-full', 'bg-border-default-secondary', className)} role="separator" />;
}
