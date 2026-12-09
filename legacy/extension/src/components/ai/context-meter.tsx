import { useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover';
import { Progress } from '@/components/ui/progress';

export function ContextMeter({
  usedTokens,
  contextWindow,
  modelName,
  totalTokens,
  reportedCost,
}: {
  usedTokens: number;
  contextWindow?: number;
  modelName: string;
  totalTokens?: number;
  reportedCost?: number;
}) {
  const { t, percent, compactNumber, number } = useI18n();
  const [open, setOpen] = useState(false);
  const percentValue = contextWindow ? Math.min(100, Math.round((usedTokens / contextWindow) * 100)) : undefined;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          className="inline-flex h-8 items-center gap-1.5 rounded-full border border-border-default-secondary px-2 text-[10.5px] font-medium text-content-default-secondary transition-colors hover:border-border-default-primary hover:text-content-default-primary"
          aria-label={t('Context')}
        >
          {percentValue !== undefined ? <span
            aria-hidden="true"
            className="flex size-3.5 items-center justify-center rounded-full"
            style={{
              background: `conic-gradient(var(--content-brand-primary) ${percentValue * 3.6}deg, var(--border-default-secondary) 0)`,
            }}
          >
            <span className="size-1.5 rounded-full bg-surface-default-primary" />
          </span> : null}
          <span>{t('Context')}</span>
          <span className="font-mono text-[9.5px] text-content-default-secondary">
            {percentValue === undefined ? compactNumber(usedTokens) : percent(percentValue)}
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-72 p-4">
        <div className="flex items-center justify-between gap-2">
          <p className="text-sm font-bold text-content-default-primary">
            {t('Context')}
          </p>
          <span className="font-mono text-[11px] text-content-default-secondary">
            {percentValue === undefined ? '' : percent(percentValue)}
          </span>
        </div>
        <p className="mt-1 truncate text-[11px] text-content-default-secondary" dir="ltr">
          {modelName}
        </p>
        {percentValue !== undefined ? <Progress value={percentValue} className="mt-3" /> : null}
        <div className="mt-2 flex items-center justify-between gap-2 text-[11px] text-content-default-secondary">
          <span>{t('About {count} tokens', { count: compactNumber(usedTokens) })}</span>
          <span>{contextWindow ? compactNumber(contextWindow) : t('Model limit unknown')}</span>
        </div>
        <p className="mt-3 border-t border-border-default-secondary pt-3 text-[11px] leading-relaxed text-content-default-secondary">
          {t('Context is estimated. Usage and cost are shown only when the provider reports them.')}
        </p>
        {totalTokens !== undefined ? <p className="mt-2 text-[11px]">{t('Reported tokens in this thread: {count}', { count: number(totalTokens) })}</p> : null}
        {reportedCost !== undefined ? <p className="mt-1 text-[11px]">{t('Reported cost in this thread: {cost}', { cost: number(reportedCost, { style: 'currency', currency: 'USD', maximumFractionDigits: 8 }) })}</p> : null}
      </PopoverContent>
    </Popover>
  );
}
