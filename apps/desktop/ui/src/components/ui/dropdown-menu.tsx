import { DropdownMenu as DropdownPrimitive } from 'radix-ui';
import type { ComponentProps, ReactNode } from 'react';
import { Check } from 'lucide-react';
import { cn } from '@/lib/utils';

export const DropdownMenu = DropdownPrimitive.Root;
export const DropdownMenuTrigger = DropdownPrimitive.Trigger;
export const DropdownMenuSub = DropdownPrimitive.Sub;
export const DropdownMenuRadioGroup = DropdownPrimitive.RadioGroup;

const contentClass =
  'z-50 min-w-[200px] overflow-hidden rounded-xl border border-border-default-secondary bg-surface-default-primary p-1 text-base text-content-default-primary shadow-popover animate-slide-up';

export function DropdownMenuContent({
  className,
  align = 'start',
  sideOffset = 6,
  ...props
}: ComponentProps<typeof DropdownPrimitive.Content>) {
  return (
    <DropdownPrimitive.Portal>
      <DropdownPrimitive.Content align={align} sideOffset={sideOffset} className={cn(contentClass, className)} {...props} />
    </DropdownPrimitive.Portal>
  );
}

export function DropdownMenuItem({
  className,
  destructive,
  icon,
  shortcut,
  children,
  ...props
}: ComponentProps<typeof DropdownPrimitive.Item> & {
  destructive?: boolean;
  icon?: ReactNode;
  shortcut?: ReactNode;
}) {
  return (
    <DropdownPrimitive.Item
      className={cn(
        'flex h-8 cursor-default select-none items-center gap-2 rounded-md px-2 text-sm outline-none transition-colors data-[highlighted]:bg-surface-hover data-[disabled]:opacity-40',
        destructive && 'text-content-negative-primary',
        className,
      )}
      {...props}
    >
      <span className={cn('flex size-4 shrink-0 items-center justify-center text-content-default-secondary', destructive && 'text-content-negative-primary')}>
        {icon}
      </span>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {shortcut ? <span className="ms-auto text-2xs text-content-default-secondary">{shortcut}</span> : null}
    </DropdownPrimitive.Item>
  );
}

export function DropdownMenuCheckboxItem({
  className,
  checked,
  children,
  ...props
}: ComponentProps<typeof DropdownPrimitive.CheckboxItem>) {
  return (
    <DropdownPrimitive.CheckboxItem
      className={cn(
        'flex h-8 cursor-default select-none items-center gap-2 rounded-md ps-7 pe-2 text-sm outline-none data-[highlighted]:bg-surface-hover',
        className,
      )}
      checked={checked}
      {...props}
    >
      <span className="absolute start-1.5 flex size-4 items-center justify-center">
        <DropdownPrimitive.ItemIndicator>
          <Check className="size-4" />
        </DropdownPrimitive.ItemIndicator>
      </span>
      {children}
    </DropdownPrimitive.CheckboxItem>
  );
}

export function DropdownMenuRadioItem({
  className,
  children,
  ...props
}: ComponentProps<typeof DropdownPrimitive.RadioItem>) {
  return (
    <DropdownPrimitive.RadioItem
      className={cn(
        'flex h-8 cursor-default select-none items-center gap-2 rounded-md ps-7 pe-2 text-sm outline-none data-[highlighted]:bg-surface-hover',
        className,
      )}
      {...props}
    >
      <span className="absolute start-2 flex size-3 items-center justify-center rounded-full border border-border-default-primary">
        <DropdownPrimitive.ItemIndicator>
          <span className="size-1.5 rounded-full bg-surface-brand-primary" />
        </DropdownPrimitive.ItemIndicator>
      </span>
      {children}
    </DropdownPrimitive.RadioItem>
  );
}

export function DropdownMenuSeparator({ className, ...props }: ComponentProps<typeof DropdownPrimitive.Separator>) {
  return <DropdownPrimitive.Separator className={cn('-mx-1 my-1 h-px bg-border-default-secondary', className)} {...props} />;
}

export function DropdownMenuLabel({ className, ...props }: ComponentProps<typeof DropdownPrimitive.Label>) {
  return <DropdownPrimitive.Label className={cn('px-2 py-1.5 text-2xs font-medium uppercase tracking-wide text-content-default-secondary', className)} {...props} />;
}

export function DropdownMenuSubTrigger({
  className,
  children,
  icon,
  ...props
}: ComponentProps<typeof DropdownPrimitive.SubTrigger> & { icon?: ReactNode }) {
  return (
    <DropdownPrimitive.SubTrigger
      className={cn(
        'flex h-8 cursor-default select-none items-center gap-2 rounded-md px-2 text-sm outline-none data-[highlighted]:bg-surface-hover data-[state=open]:bg-surface-hover',
        className,
      )}
      {...props}
    >
      <span className="flex size-4 items-center justify-center text-content-default-secondary">{icon}</span>
      <span className="flex-1">{children}</span>
      <span className="text-content-default-secondary">›</span>
    </DropdownPrimitive.SubTrigger>
  );
}

export function DropdownMenuSubContent({ className, ...props }: ComponentProps<typeof DropdownPrimitive.SubContent>) {
  return (
    <DropdownPrimitive.Portal>
      <DropdownPrimitive.SubContent className={cn(contentClass, className)} {...props} />
    </DropdownPrimitive.Portal>
  );
}
