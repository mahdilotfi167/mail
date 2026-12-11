import { Cloud, HardDrive, Sparkles } from 'lucide-react';
import type { ProviderView } from '@/api/types';
import { useSettings } from '@/app/settings-context';
import { navigate } from '@/router';
import { useI18n } from '@/i18n/i18n';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { cn } from '@/lib/utils';

/** Provider destination, without implying a privacy mode. */
export function ProviderChip({
  provider,
  className,
  compact,
}: {
  provider?: ProviderView;
  className?: string;
  compact?: boolean;
}) {
  const { settings } = useSettings();
  const { t } = useI18n();
  const local = provider?.local ?? false;
  const name = provider?.configured ? provider.name : t('Not connected');
  const model = provider?.model;
  const label = compact ? name : model ? `${name} · ${model}` : name;
  const destination = local
    ? t('Runs on this computer')
    : provider?.host
      ? t('Sends to {host}', { host: provider.host })
      : t('No provider selected');
  const storage = settings.hideSecrets
    ? t('Secrets and passwords are hidden by a best-effort filter. Other data is sent unchanged.')
    : t('Secret hiding is off. Mail content and chat text are sent unchanged.');

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button type="button" className={cn('inline-flex max-w-full items-center', className)} aria-label={`${t('AI provider')}: ${label}`}>
          <Badge tone="neutral" icon={local ? <HardDrive className="size-3" aria-hidden="true" /> : <Cloud className="size-3" aria-hidden="true" />} className="max-w-full cursor-default">
            {compact ? null : <span className="truncate">{label}</span>}
          </Badge>
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-80">
        <div className="flex items-center gap-2">
          <span className="flex size-7 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
            <Sparkles className="size-4" />
          </span>
          <span className="text-sm font-medium">{t('What leaves this computer?')}</span>
        </div>
        <p className="mt-2 text-sm leading-relaxed text-content-default-secondary">
          {t('Your chat, instructions and the mailbox data the assistant reads go to {provider}.', { provider: name })}
        </p>
        <p className="mt-1 text-xs text-content-default-secondary" dir="ltr">
          {destination}
        </p>
        <p className="mt-2 text-xs leading-relaxed text-content-default-secondary">{storage}</p>
        <Button variant="link" size="sm" className="mt-2" onClick={() => navigate('/settings/ai')}>
          {t('Go to AI settings')}
        </Button>
      </PopoverContent>
    </Popover>
  );
}
