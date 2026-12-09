import { Dialog as DialogPrimitive } from 'radix-ui';
import type { ComponentProps, ReactNode } from 'react';
import { X } from 'lucide-react';
import { cn } from '@/lib/utils';
import { IconButton } from './icon-button';

export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogClose = DialogPrimitive.Close;

export function DialogContent({
  className,
  children,
  width = 560,
  ...props
}: ComponentProps<typeof DialogPrimitive.Content> & { width?: number }) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-overlay animate-fade-in" />
      <DialogPrimitive.Content
        style={{ width, maxWidth: 'calc(100vw - 48px)' }}
        className={cn(
          'fixed inset-0 z-50 m-auto h-fit max-h-[calc(100vh-48px)] overflow-hidden rounded-3xl border border-border-default-secondary bg-surface-default-primary text-content-default-primary shadow-dialog animate-slide-up',
          className,
        )}
        {...props}
      >
        {children}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  );
}

export function DialogHeader({
  title,
  description,
  closeLabel = 'Close',
  onClose,
  children,
}: {
  title: ReactNode;
  description?: ReactNode;
  closeLabel?: string;
  onClose?: () => void;
  children?: ReactNode;
}) {
  return (
    <div className="flex items-start gap-3 border-b border-border-default-secondary px-6 py-4">
      <div className="min-w-0 flex-1">
        <DialogPrimitive.Title className="text-lg font-medium text-content-default-primary">{title}</DialogPrimitive.Title>
        {description ? (
          <DialogPrimitive.Description className="mt-1 text-sm text-content-default-secondary">{description}</DialogPrimitive.Description>
        ) : (
          <DialogPrimitive.Description className="sr-only">{title}</DialogPrimitive.Description>
        )}
        {children}
      </div>
      {onClose ? (
        <DialogPrimitive.Close asChild>
          <IconButton label={closeLabel} onClick={onClose}>
            <X />
          </IconButton>
        </DialogPrimitive.Close>
      ) : null}
    </div>
  );
}

export function DialogFooter({ className, ...props }: ComponentProps<'div'>) {
  return (
    <div
      className={cn('flex items-center justify-between gap-3 border-t border-border-default-secondary px-6 py-3', className)}
      {...props}
    />
  );
}
