import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';

export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon: ReactNode;
  title?: string;
  description?: string;
  action?: { label: string; onClick: () => void };
  className?: string;
}) {
  return (
    <div className={cn('mx-auto flex max-w-[360px] flex-col items-center justify-center gap-2 px-6 py-10 text-center', className)}>
      <div className="mb-1 flex size-12 items-center justify-center rounded-full bg-surface-default-secondary text-content-default-secondary" aria-hidden="true">
        {icon}
      </div>
      {title ? <h2 className="text-lg font-medium text-content-default-primary">{title}</h2> : null}
      {description ? <p className="text-sm leading-relaxed text-content-default-secondary">{description}</p> : null}
      {action ? (
        <Button variant="secondary" size="sm" className="mt-2" onClick={action.onClick}>
          {action.label}
        </Button>
      ) : null}
    </div>
  );
}
