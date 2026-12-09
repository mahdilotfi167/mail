import { cn } from '@/lib/utils';
import { colorForAddress } from '@/lib/category-colors';
import type { CategoryColor } from '@/api/types';

const bg: Record<CategoryColor, string> = {
  red: 'bg-cat-red-solid',
  orange: 'bg-cat-orange-solid',
  yellow: 'bg-cat-yellow-solid',
  green: 'bg-cat-green-solid',
  teal: 'bg-cat-teal-solid',
  blue: 'bg-cat-blue-solid',
  purple: 'bg-cat-purple-solid',
  pink: 'bg-cat-pink-solid',
  gray: 'bg-cat-gray-solid',
  brown: 'bg-cat-brown-solid',
};

export function initials(name: string): string {
  const parts = name
    .replace(/<[^>]+>/g, '')
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[parts.length - 1]![0] ?? ''}`.toUpperCase();
}

export function Avatar({
  name,
  email = '',
  size = 32,
  color,
  stacked,
  className,
}: {
  name: string;
  email?: string;
  size?: number;
  color?: CategoryColor | string;
  stacked?: boolean;
  className?: string;
}) {
  const palette = (typeof color === 'string' && color in bg ? color : colorForAddress(email || name)) as CategoryColor;
  return (
    <span
      className={cn('relative inline-flex shrink-0 items-center justify-center rounded-full font-medium text-white', bg[palette], className)}
      style={{ width: size, height: size, fontSize: Math.max(10, Math.round(size * 0.36)) }}
      aria-hidden="true"
    >
      {initials(name)}
      {stacked ? (
        <span className="absolute -end-1 -bottom-0.5 flex size-[14px] items-center justify-center rounded-full border border-surface-default-primary bg-surface-default-secondary text-2xs font-bold text-content-default-secondary">
          +
        </span>
      ) : null}
    </span>
  );
}
