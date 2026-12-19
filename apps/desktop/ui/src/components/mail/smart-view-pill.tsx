import {
  Bell,
  CheckCheck,
  Clock,
  Info,
  ListChecks,
  Newspaper,
  Reply,
  Sparkles,
} from 'lucide-react';
import type { TriageLabel } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';
import { Tooltip } from '@/components/ui/tooltip';

export interface SmartViewMeta {
  icon: typeof Reply;
  label: string;
  persian: string;
}

export const smartViewMeta: Record<TriageLabel, SmartViewMeta> = {
  'needs-reply': { icon: Reply, label: 'Needs reply', persian: 'نیازمند پاسخ' },
  'waiting-reply': { icon: Clock, label: 'Waiting reply', persian: 'در انتظار پاسخ' },
  'needs-action': { icon: ListChecks, label: 'Needs action', persian: 'نیازمند اقدام' },
  fyi: { icon: Info, label: 'FYI', persian: 'برای اطلاع' },
  newsletter: { icon: Newspaper, label: 'Newsletter', persian: 'خبرنامه' },
  notification: { icon: Bell, label: 'Notification', persian: 'اعلان' },
  done: { icon: CheckCheck, label: 'Done', persian: 'انجام‌شده' },
  vip: { icon: Sparkles, label: 'VIP', persian: 'وی‌آی‌پی' },
};

export function isQuietView(view: TriageLabel): boolean {
  return view === 'fyi' || view === 'newsletter' || view === 'notification' || view === 'done';
}

export function isFocusedView(view: TriageLabel | undefined): boolean {
  return view === 'needs-reply' || view === 'waiting-reply' || view === 'needs-action' || view === 'vip';
}

export function smartViewLabel(view: TriageLabel, t: (key: string, values?: Record<string, string | number>) => string): string {
  const meta = smartViewMeta[view];
  return t(meta.label);
}

export function SmartViewPill({
  view,
  reason,
  overdue = false,
  waitingDays,
  showAllLabels = false,
  className,
  compact = false,
}: {
  view: TriageLabel;
  reason?: string;
  overdue?: boolean;
  waitingDays?: number;
  showAllLabels?: boolean;
  className?: string;
  compact?: boolean;
}) {
  const { t, number } = useI18n();
  const meta = smartViewMeta[view];
  const Icon = meta.icon;
  const label = overdue && waitingDays
    ? t('Waiting · {days} d', { days: number(waitingDays) })
    : t(meta.label);
  const description = reason ? t('AI · {reason}', { reason }) : label;
  if (isQuietView(view) && !showAllLabels) {
    return (
      <Tooltip content={description}>
        <span
          role="img"
          aria-label={label}
          aria-description={description}
          className={cn('inline-flex size-3.5 shrink-0 items-center justify-center text-content-default-secondary', className)}
        >
          <Icon className="size-3.5" aria-hidden="true" />
        </span>
      </Tooltip>
    );
  }
  const tone = overdue
    ? 'bg-surface-warning-secondary text-content-warning-on-secondary'
    : 'bg-surface-ai-secondary text-content-ai-primary';
  return (
    <Tooltip content={description}>
      <span
        role="img"
        aria-label={label}
        aria-description={description}
        className={cn(
          'inline-flex h-4 shrink-0 items-center gap-1 whitespace-nowrap rounded-full px-1.5 text-2xs font-medium',
          !overdue && 'border border-border-ai',
          tone,
          compact && 'h-3.5 px-1',
          className,
        )}
      >
        <Icon className="size-2.5 shrink-0" aria-hidden="true" />
        {!compact || showAllLabels ? <bdi>{label}</bdi> : null}
      </span>
    </Tooltip>
  );
}
