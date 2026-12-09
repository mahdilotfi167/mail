import { ContextMenu as ContextMenuPrimitive } from 'radix-ui';
import type { ComponentProps, ReactNode } from 'react';
import { cn } from '@/lib/utils';

export const ContextMenu = ContextMenuPrimitive.Root;
export const ContextMenuTrigger = ContextMenuPrimitive.Trigger;

export function ContextMenuContent({ className, ...props }: ComponentProps<typeof ContextMenuPrimitive.Content>) {
  return (
    <ContextMenuPrimitive.Portal>
      <ContextMenuPrimitive.Content
        className={cn(
          'z-50 min-w-[220px] overflow-hidden rounded-xl border border-border-default-secondary bg-surface-default-primary p-1 text-base text-content-default-primary shadow-popover animate-slide-up',
          className,
        )}
        {...props}
      />
    </ContextMenuPrimitive.Portal>
  );
}

export function ContextMenuItem({
  className,
  icon,
  destructive,
  shortcut,
  children,
  ...props
}: ComponentProps<typeof ContextMenuPrimitive.Item> & { icon?: ReactNode; destructive?: boolean; shortcut?: string }) {
  return (
    <ContextMenuPrimitive.Item
      className={cn(
        'flex h-8 cursor-default select-none items-center gap-2 rounded-md px-2 text-sm outline-none data-[highlighted]:bg-surface-hover data-[disabled]:opacity-40',
        destructive && 'text-content-negative-primary',
        className,
      )}
      {...props}
    >
      <span className="flex size-4 shrink-0 items-center justify-center text-content-default-secondary">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {shortcut ? <span className="ms-auto text-2xs text-content-default-secondary">{shortcut}</span> : null}
    </ContextMenuPrimitive.Item>
  );
}

export function ContextMenuSeparator({ className, ...props }: ComponentProps<typeof ContextMenuPrimitive.Separator>) {
  return <ContextMenuPrimitive.Separator className={cn('-mx-1 my-1 h-px bg-border-default-secondary', className)} {...props} />;
}

export function ContextMenuSub({ ...props }: ComponentProps<typeof ContextMenuPrimitive.Sub>) {
  return <ContextMenuPrimitive.Sub {...props} />;
}
export const ContextMenuSubTrigger = ContextMenuPrimitive.SubTrigger;
export function ContextMenuSubContent({ className, ...props }: ComponentProps<typeof ContextMenuPrimitive.SubContent>) {
  return (
    <ContextMenuPrimitive.Portal>
      <ContextMenuPrimitive.SubContent
        className={cn(
          'z-50 min-w-[200px] rounded-xl border border-border-default-secondary bg-surface-default-primary p-1 text-base shadow-popover animate-slide-up',
          className,
        )}
        {...props}
      />
    </ContextMenuPrimitive.Portal>
  );
}
