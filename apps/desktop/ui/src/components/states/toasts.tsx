import { CheckCircle2, X } from 'lucide-react';
import { useApp } from '@/app/app-context';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { cn } from '@/lib/utils';

export function Toasts() {
  const { toasts, dismissToast } = useApp();
  return (
    <div className="pointer-events-none fixed bottom-4 end-4 z-[70] flex w-[360px] max-w-[calc(100vw-32px)] flex-col gap-2" aria-live="polite">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className={cn(
            'pointer-events-auto flex min-h-11 items-center gap-2 rounded-xl border border-border-default-secondary bg-surface-default-primary px-3 py-2 shadow-popover animate-slide-up',
            toast.tone === 'negative' && 'border-content-negative-primary/40',
          )}
          role="status"
        >
          {toast.tone !== 'negative' ? <CheckCircle2 className="size-4 shrink-0 text-content-positive-primary" aria-hidden="true" /> : null}
          <span className="min-w-0 flex-1 text-sm text-content-default-primary">{toast.message}</span>
          {toast.actionLabel ? (
            <Button variant="link" size="sm" className="text-content-brand-primary" onClick={() => { toast.action?.(); dismissToast(toast.id); }}>
              {toast.actionLabel}
            </Button>
          ) : null}
          <IconButton label="Close" size="sm" onClick={() => dismissToast(toast.id)}>
            <X />
          </IconButton>
        </div>
      ))}
    </div>
  );
}
