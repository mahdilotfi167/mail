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

  const move = useCallback(
    (event: PointerEvent) => {
      const rtl = document.documentElement.dir === 'rtl';
      const delta = (event.clientX - start.current.x) * (rtl ? -1 : 1) * (invert ? -1 : 1);
      onChange(Math.min(max, Math.max(min, start.current.value + delta)));
    },
    [invert, max, min, onChange],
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
        const rtl = document.documentElement.dir === 'rtl';
        if (event.key === 'ArrowLeft') {
          event.preventDefault();
          onChange(Math.max(min, value + (rtl ? 16 : -16)));
        } else if (event.key === 'ArrowRight') {
          event.preventDefault();
          onChange(Math.min(max, value + (rtl ? -16 : 16)));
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
