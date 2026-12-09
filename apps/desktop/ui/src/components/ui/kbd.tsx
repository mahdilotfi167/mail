import { cn } from '@/lib/utils';
import { formatShortcut } from '@/lib/shortcuts';

export function Kbd({ children, className }: { children: string; className?: string }) {
  return (
    <kbd
      className={cn(
        'inline-flex h-5 min-w-5 items-center justify-center rounded border border-border-default-secondary bg-surface-default-secondary px-1 font-mono text-2xs text-content-default-secondary',
        className,
      )}
    >
      {children}
    </kbd>
  );
}

export function ShortcutKeys({ keys, className }: { keys: string[]; className?: string }) {
  return (
    <span className={cn('inline-flex items-center gap-1', className)}>
      {keys.map((key) => (
        <Kbd key={key}>{formatShortcut(key)}</Kbd>
      ))}
    </span>
  );
}
