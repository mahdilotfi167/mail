import { Check, Flag } from 'lucide-react';
import { useState } from 'react';
import { cn } from '@/lib/utils';
import { Tooltip } from '@/components/ui/tooltip';

export function FlagButton({
  flagged,
  complete,
  onChange,
  label,
  className,
}: {
  flagged: boolean;
  complete?: boolean;
  onChange?: (next: boolean) => void;
  label: string;
  className?: string;
}) {
  const [state, setState] = useState<'none' | 'flagged' | 'complete'>(complete ? 'complete' : flagged ? 'flagged' : 'none');
  const tooltip = state === 'complete' ? 'Complete' : state === 'flagged' ? 'Flagged' : label;
  return (
    <Tooltip content={tooltip}>
      <button
        type="button"
        aria-label={label}
        aria-pressed={state !== 'none'}
        onClick={(event) => {
          event.stopPropagation();
          const next = state === 'none' ? 'flagged' : state === 'flagged' ? 'complete' : 'none';
          setState(next);
          onChange?.(next !== 'none');
        }}
        className={cn('inline-flex size-6 items-center justify-center rounded-md', className)}
      >
        {state === 'complete' ? (
          <Check className="size-4 text-content-positive-primary" aria-hidden="true" />
        ) : (
          <Flag
            className={cn('size-4', state === 'flagged' ? 'fill-content-negative-primary text-content-negative-primary' : 'text-content-default-secondary')}
            aria-hidden="true"
          />
        )}
      </button>
    </Tooltip>
  );
}
