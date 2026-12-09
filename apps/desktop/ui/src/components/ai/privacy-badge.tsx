import { Cloud, HardDrive, Sparkles } from 'lucide-react';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { Badge } from '@/components/ui/badge';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Button } from '@/components/ui/button';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';

export function PrivacyBadge({ provider, className, compact }: { provider?: string; className?: string; compact?: boolean }) {
  const { settings } = useSettings();
  const { t } = useI18n();
  const mode = settings.aiMode;
  const label =
    mode === 'local' ? t('Local only') : mode === 'cloud-redacted' ? `${provider ?? t('Cloud')} · ${t('redacted')}` : provider ?? t('Cloud');
  const tone = mode === 'local' ? 'positive' : mode === 'cloud-redacted' ? 'neutral' : 'warning';
  const Icon = mode === 'local' ? HardDrive : Cloud;
  const explanation =
    mode === 'local'
      ? t('Local mode sends nothing off this device.')
      : mode === 'cloud-redacted'
        ? t('Redacted mode masks addresses and numbers before sending.')
        : t('Cloud mode sends the mail the assistant reads to your provider.');

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button type="button" className={cn('inline-flex items-center', className)} aria-label={`${t('Privacy')}: ${label}`}>
          <Badge tone={tone} icon={<Icon className="size-3" aria-hidden="true" />} className="cursor-default">
            {compact ? null : label}
          </Badge>
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-80">
        <div className="flex items-center gap-2">
          <span className="flex size-7 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
            <Sparkles className="size-4" />
          </span>
          <span className="text-sm font-medium">{t('What is sent?')}</span>
        </div>
        <p className="mt-2 text-sm leading-relaxed text-content-default-secondary">{explanation}</p>
        <Button variant="link" size="sm" className="mt-2" onClick={() => navigate('/settings/ai')}>
          {t('Go to AI settings')}
        </Button>
      </PopoverContent>
    </Popover>
  );
}
