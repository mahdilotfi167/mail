import {
  AlertTriangle,
  CheckCircle2,
  Info,
  X,
} from 'lucide-react';
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { cn } from '@/lib/utils';
import { useI18n } from '@/i18n/i18n';

export type ToastTone = 'positive' | 'negative' | 'info';

export interface ToastInput {
  title: string;
  description?: string;
  tone?: ToastTone;
  duration?: number;
}

interface ToastItem extends ToastInput {
  id: number;
}

interface ToastContextValue {
  toast: (input: ToastInput) => void;
  dismiss: (id: number) => void;
}

const ToastContext = createContext<ToastContextValue | null>(null);

let nextToastId = 1;

export function ToastProvider({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const timers = useRef(new Map<number, number>());

  const dismiss = useCallback((id: number) => {
    setToasts((current) => current.filter((item) => item.id !== id));
    const timer = timers.current.get(id);
    if (timer) {
      window.clearTimeout(timer);
      timers.current.delete(id);
    }
  }, []);

  const toast = useCallback(
    (input: ToastInput) => {
      const id = nextToastId++;
      setToasts((current) => [...current.slice(-2), { ...input, id }]);
      const timer = window.setTimeout(
        () => dismiss(id),
        input.duration ?? 4200,
      );
      timers.current.set(id, timer);
    },
    [dismiss],
  );

  useEffect(() => {
    const currentTimers = timers.current;
    return () => {
      for (const timer of currentTimers.values()) {
        window.clearTimeout(timer);
      }
    };
  }, []);

  const value = useMemo(() => ({ toast, dismiss }), [toast, dismiss]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div
        className="pointer-events-none fixed inset-x-0 bottom-4 z-[100] flex flex-col items-center gap-2 px-4"
        data-slot="toast-region"
        aria-live="polite"
        aria-atomic="false"
      >
        {toasts.map((item) => {
          const tone = item.tone ?? 'info';
          const Icon =
            tone === 'positive'
              ? CheckCircle2
              : tone === 'negative'
                ? AlertTriangle
                : Info;
          return (
            <div
              key={item.id}
              data-slot="toast"
              className={cn(
                'pointer-events-auto flex w-full max-w-sm items-start gap-3 rounded-xl border bg-surface-default-primary p-3 text-content-default-primary',
                tone === 'positive' && 'border-content-positive-primary',
                tone === 'negative' && 'border-content-negative-primary',
                tone === 'info' && 'border-border-default-primary',
              )}
              role={tone === 'negative' ? 'alert' : 'status'}
            >
              <Icon
                className={cn(
                  'mt-0.5 size-4 shrink-0',
                  tone === 'positive' && 'text-content-positive-primary',
                  tone === 'negative' && 'text-content-negative-primary',
                  tone === 'info' && 'text-content-brand-primary',
                )}
                aria-hidden="true"
              />
              <div className="min-w-0 flex-1">
                <p className="text-[13px] font-medium leading-snug">{item.title}</p>
                {item.description ? (
                  <p className="mt-0.5 text-xs leading-relaxed text-content-default-secondary">
                    {item.description}
                  </p>
                ) : null}
              </div>
              <button
                type="button"
                onClick={() => dismiss(item.id)}
                className="-me-1 -mt-1 inline-flex size-6 shrink-0 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary"
                aria-label={t('Close')}
              >
                <X className="size-3.5" aria-hidden="true" />
              </button>
            </div>
          );
        })}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast(): ToastContextValue {
  const context = useContext(ToastContext);
  if (!context) {
    throw new Error('useToast must be used inside ToastProvider.');
  }
  return context;
}
