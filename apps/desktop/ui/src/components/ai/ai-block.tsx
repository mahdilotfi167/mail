import { Copy, RefreshCw, Sparkles, ThumbsDown, ThumbsUp, AlertCircle, MoreHorizontal } from 'lucide-react';
import type { ReactNode } from 'react';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Skeleton } from '@/components/ui/misc';
import { cn } from '@/lib/utils';

export function AiBlock({
  label,
  model,
  children,
  onCopy,
  onRegenerate,
  loading,
  className,
  footer = true,
  actions,
}: {
  label: string;
  model?: string;
  children: ReactNode;
  onCopy?: () => void;
  onRegenerate?: () => void;
  loading?: boolean;
  className?: string;
  footer?: boolean;
  actions?: ReactNode;
}) {
  const { t } = useI18n();
  return (
    <section className={cn('rounded-xl border border-border-ai bg-surface-ai-secondary p-3', className)}>
      <header className="mb-2 flex items-center gap-1.5">
        <Sparkles className="size-3.5 text-content-ai-primary" aria-hidden="true" />
        <span className="text-xs font-medium text-content-ai-primary">{t(label)}</span>
        {model ? <span className="ms-auto truncate text-2xs text-content-default-secondary">{model}</span> : null}
        <div className={cn('flex items-center gap-0.5', !model && 'ms-auto')}>
          {actions}
          {onCopy ? (
            <IconButton label={t('Copy')} size="sm" onClick={onCopy}>
              <Copy />
            </IconButton>
          ) : null}
          {onRegenerate ? (
            <IconButton label={t('Regenerate')} size="sm" onClick={onRegenerate}>
              <RefreshCw />
            </IconButton>
          ) : null}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label={t('More')} size="sm">
                <MoreHorizontal />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem icon={<ThumbsUp />}>{t('Helpful')}</DropdownMenuItem>
              <DropdownMenuItem icon={<ThumbsDown />}>{t('Not helpful')}</DropdownMenuItem>
              <DropdownMenuItem icon={<AlertCircle />}>{t('Report a problem')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>
      {loading ? (
        <div className="space-y-1.5 py-1">
          <Skeleton className="h-3.5 w-11/12" />
          <Skeleton className="h-3.5 w-10/12" />
          <Skeleton className="h-3.5 w-8/12" />
        </div>
      ) : (
        <div className="text-sm leading-relaxed text-content-default-primary">{children}</div>
      )}
      {footer ? (
        <p className="mt-2 text-2xs text-content-default-secondary">{t('AI can make mistakes. Check important details.')}</p>
      ) : null}
    </section>
  );
}
