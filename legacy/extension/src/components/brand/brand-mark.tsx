import { Mail, Sparkles } from 'lucide-react';
import { cn } from '@/lib/utils';

export function BrandMark({
  className,
  size = 28,
}: {
  className?: string;
  size?: number;
}) {
  return (
    <img
      src="/icons/mark.svg"
      width={size}
      height={size}
      alt=""
      aria-hidden="true"
      className={cn('shrink-0 rounded-[8px]', className)}
    />
  );
}

export function IconDisc({
  children,
  className,
  size = 'md',
}: {
  children: React.ReactNode;
  className?: string;
  size?: 'sm' | 'md' | 'lg';
}) {
  return (
    <div
      className={cn(
        'flex shrink-0 items-center justify-center rounded-full bg-surface-brand-primary text-content-brand-on-primary',
        size === 'sm' && 'size-8 [&_svg]:size-4',
        size === 'md' && 'size-10 [&_svg]:size-[18px]',
        size === 'lg' && 'size-16 [&_svg]:size-7',
        className,
      )}
    >
      {children}
    </div>
  );
}

export function AssistantAvatar({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        'flex size-7 shrink-0 items-center justify-center rounded-full bg-surface-brand-primary text-content-brand-on-primary',
        className,
      )}
    >
      <Mail className="size-3.5" strokeWidth={2.2} />
    </div>
  );
}

export function SparkleDisc({
  className,
  size = 'lg',
}: {
  className?: string;
  size?: 'sm' | 'md' | 'lg';
}) {
  return (
    <IconDisc size={size} className={cn('relative', className)}>
      <Mail aria-hidden="true" />
      <span className="absolute end-0 top-0 flex size-5 items-center justify-center rounded-full border-2 border-surface-default-primary bg-surface-brand-secondary text-content-brand-primary">
        <Sparkles className="size-2.5" aria-hidden="true" />
      </span>
    </IconDisc>
  );
}
