import { useCallback, useEffect, useRef, useState } from 'react';
import { cn } from '@/lib/utils';

export function Splitter({
  value,
  onChange,
  min,
  max,
  defaultValue,
  label,
  invert = false,
  className,
}: {
  value: number;
  onChange: (value: number) => void;
  min: number;
  max: number;
  defaultValue?: number;
  label: string;
  invert?: boolean;
  className?: string;
}) {
  const [dragging, setDragging] = useState(false);
  const start = useRef({ x: 0, value });
  // The limit can change while the handle is held, as when the window resizes.
  const limits = useRef({ min, max });
  limits.current = { min, max };

  const move = useCallback(
    (event: PointerEvent) => {
      const rtl = document.documentElement.dir === 'rtl';
      const delta = (event.clientX - start.current.x) * (rtl ? -1 : 1) * (invert ? -1 : 1);
      onChange(Math.min(limits.current.max, Math.max(limits.current.min, start.current.value + delta)));
    },
    [invert, onChange],
  );

  const stop = useCallback(() => setDragging(false), []);

  useEffect(() => {
    if (!dragging) return;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop, { once: true });
    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
    return () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      document.body.style.cursor = '';
      document.body.style.userSelect = '';
    };
  }, [dragging, move, stop]);

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(event) => {
        start.current = { x: event.clientX, value };
        setDragging(true);
      }}
      onDoubleClick={() => defaultValue && onChange(defaultValue)}
      onKeyDown={(event) => {
        // Arrow keys move the handle in the direction they point. A handle that
        // sizes the panel on its far side widens that panel when it moves toward
        // the near side, so `invert` flips the sign, as it does for dragging.
        const rtl = document.documentElement.dir === 'rtl';
        const step = event.key === 'ArrowLeft' ? -16 : event.key === 'ArrowRight' ? 16 : 0;
        if (step !== 0) {
          event.preventDefault();
          const delta = step * (rtl ? -1 : 1) * (invert ? -1 : 1);
          onChange(Math.min(max, Math.max(min, value + delta)));
        } else if (event.key === 'Home' && defaultValue) {
          onChange(defaultValue);
        }
      }}
      className={cn(
        'group relative z-10 w-px shrink-0 cursor-col-resize bg-border-default-secondary outline-none',
        className,
      )}
    >
      <span className="absolute inset-y-0 -start-1 -end-1" aria-hidden="true" />
      <span
        className={cn(
          'absolute inset-y-0 -start-[1px] w-0.5 bg-border-brand-primary opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100',
          dragging && 'opacity-100',
        )}
        aria-hidden="true"
      />
    </div>
  );
}
