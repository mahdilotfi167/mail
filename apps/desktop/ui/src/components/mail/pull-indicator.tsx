import { cn } from '@/lib/utils';
import type { PullToRefresh } from '@/lib/use-pull-to-refresh';

/** Height the indicator rests at while a refresh is running. */
export const PULL_HOLD_HEIGHT = 44;

const SPRING = 'height 380ms cubic-bezier(0.34, 1.45, 0.64, 1)';

/**
 * Three dots above the list. They appear one by one as the list is pulled,
 * change colour once letting go will refresh, and bounce while syncing.
 * The height follows the gesture directly and springs back on release.
 */
export function PullIndicator({ state, label }: { state: PullToRefresh; label: string }) {
  const height = state.refreshing ? PULL_HOLD_HEIGHT : state.pull;
  const visible = height > 0.5;

  return (
    <div
      role="status"
      aria-live="polite"
      aria-hidden={!visible}
      data-testid="pull-to-refresh"
      data-state={state.refreshing ? 'refreshing' : state.armed ? 'armed' : state.pull > 0 ? 'pulling' : 'idle'}
      className={cn(
        'flex shrink-0 items-center justify-center overflow-hidden transition-colors',
        state.refreshing || state.armed ? 'text-content-brand-primary' : 'text-content-default-secondary',
      )}
      style={{ height, transition: state.dragging ? 'none' : SPRING }}
    >
      <span className="sr-only">{visible ? label : ''}</span>
      <span className="flex items-center gap-1.5" aria-hidden="true">
        {[0, 1, 2].map((index) => {
          const reveal = state.refreshing ? 1 : Math.min(Math.max(state.progress * 3 - index, 0), 1);
          return (
            <span
              key={index}
              data-dot
              className={cn('block size-1.5 rounded-full bg-current', state.refreshing && 'pull-dot-bounce')}
              style={{
                opacity: 0.25 + reveal * 0.75,
                transform: state.refreshing ? undefined : `scale(${0.4 + reveal * 0.6})`,
                animationDelay: state.refreshing ? `${index * 160}ms` : undefined,
              }}
            />
          );
        })}
      </span>
    </div>
  );
}
