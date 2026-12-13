import {
  forwardRef,
  useState,
  type ChangeEvent,
  type InputHTMLAttributes,
  type TextareaHTMLAttributes,
} from 'react';
import { useInputDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';

type BareProps = {
  /** The field sits inside a container that shows the focus state. */
  bare?: boolean;
};

// Free text gets a direction from what is typed. Passwords, numbers, dates and
// addresses are not prose, so they keep the interface direction.
const TEXT_TYPES = new Set(['text', 'search']);

/**
 * The text a field holds, whether it is controlled or not, so its direction can
 * follow what the user types. A field that sets `dir` itself is left alone.
 */
function useFieldText<E extends HTMLInputElement | HTMLTextAreaElement>(
  value: unknown,
  defaultValue: unknown,
  onChange: ((event: ChangeEvent<E>) => void) | undefined,
) {
  const [typed, setTyped] = useState(typeof defaultValue === 'string' ? defaultValue : '');
  const text = typeof value === 'string' ? value : typed;
  const handle = (event: ChangeEvent<E>) => {
    setTyped(event.target.value);
    onChange?.(event);
  };
  return { text, handle };
}

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & BareProps>(
  ({ className, bare, dir, type, value, defaultValue, onChange, ...props }, ref) => {
    const { text, handle } = useFieldText(value, defaultValue, onChange);
    const automatic = useInputDirection(text);
    const follows = dir === undefined && TEXT_TYPES.has(type ?? 'text');
    return (
      <input
        ref={ref}
        type={type}
        value={value}
        defaultValue={defaultValue}
        onChange={handle}
        dir={follows ? automatic : dir}
        data-bare={bare ? 'true' : undefined}
        className={cn(
          'h-[var(--control-h)] w-full rounded-lg border border-border-default-primary bg-surface-default-primary px-3 text-base text-content-default-primary placeholder:text-content-default-tertiary disabled:opacity-50',
          className,
        )}
        {...props}
      />
    );
  },
);
Input.displayName = 'Input';

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaHTMLAttributes<HTMLTextAreaElement> & BareProps>(
  ({ className, bare, dir, value, defaultValue, onChange, ...props }, ref) => {
    const { text, handle } = useFieldText(value, defaultValue, onChange);
    const automatic = useInputDirection(text);
    return (
      <textarea
        ref={ref}
        value={value}
        defaultValue={defaultValue}
        onChange={handle}
        dir={dir ?? automatic}
        data-bare={bare ? 'true' : undefined}
        className={cn(
          'w-full resize-none rounded-lg border border-border-default-primary bg-surface-default-primary px-3 py-2 text-base text-content-default-primary placeholder:text-content-default-tertiary disabled:opacity-50',
          className,
        )}
        {...props}
      />
    );
  },
);
Textarea.displayName = 'Textarea';
