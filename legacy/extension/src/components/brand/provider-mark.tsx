import { PlugZap, Route, Sparkles } from 'lucide-react';
import type { ProviderId } from '@/providers/config';
import { cn } from '@/lib/utils';

const toneClass: Record<ProviderId, string> = {
  codex:
    'bg-surface-special-secondary text-content-special-primary',
  openrouter:
    'bg-surface-brand-secondary text-content-brand-primary',
  custom:
    'bg-surface-positive-secondary text-content-positive-primary',
};

const icons = {
  codex: Sparkles,
  openrouter: Route,
  custom: PlugZap,
} as const;

export function ProviderMark({
  provider,
  size = 'md',
  className,
}: {
  provider: ProviderId;
  size?: 'xs' | 'sm' | 'md' | 'lg';
  className?: string;
}) {
  const Icon = icons[provider];
  return (
    <div
      aria-hidden="true"
      className={cn(
        'flex shrink-0 items-center justify-center rounded-full',
        toneClass[provider],
        size === 'xs' && 'size-6 [&_svg]:size-3.5',
        size === 'sm' && 'size-8 [&_svg]:size-4',
        size === 'md' && 'size-10 [&_svg]:size-[18px]',
        size === 'lg' && 'size-12 [&_svg]:size-5',
        className,
      )}
    >
      <Icon strokeWidth={2} />
    </div>
  );
}
