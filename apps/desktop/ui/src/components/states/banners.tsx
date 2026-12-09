import { AlertCircle, AlertTriangle, CloudOff, RefreshCw, ShieldAlert, X } from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import type { Banner } from '@/api/types';
import { navigate } from '@/router';
import { cn } from '@/lib/utils';

const icons = {
  'sign-in': ShieldAlert,
  connection: AlertCircle,
  certificate: AlertTriangle,
  provider: AlertCircle,
  offline: CloudOff,
  conflict: AlertTriangle,
} as const;

const tones: Record<Banner['kind'], string> = {
  'sign-in': 'bg-surface-negative-secondary text-content-negative-on-secondary',
  connection: 'bg-surface-warning-secondary text-content-warning-on-secondary',
  certificate: 'bg-surface-warning-secondary text-content-warning-on-secondary',
  provider: 'bg-surface-negative-secondary text-content-negative-on-secondary',
  offline: 'bg-surface-warning-secondary text-content-warning-on-secondary',
  conflict: 'bg-surface-negative-secondary text-content-negative-on-secondary',
};

export function BannerStack({ includeProvider = false, includeOffline = true }: { includeProvider?: boolean; includeOffline?: boolean }) {
  const { banners, simulateError, clearBanners, toast } = useApp();
  const { t } = useI18n();
  const visible = banners.filter((banner) => (includeProvider || banner.kind !== 'provider') && (includeOffline || banner.kind !== 'offline'));
  if (visible.length === 0) return null;
  return (
    <div className="flex flex-col">
      {visible.map((banner) => {
        const Icon = icons[banner.kind];
        return (
          <div key={banner.id} className={cn('flex h-10 items-center gap-2 px-4 text-sm', tones[banner.kind])} role="status">
            <Icon className="size-4 shrink-0" aria-hidden="true" />
            <span className="min-w-0 flex-1 truncate">{t(banner.message)}</span>
            {banner.actionLabel ? (
              <Button
                variant="ghost"
                size="sm"
                className="h-7 text-current hover:bg-black/5"
                onClick={() => {
                  if (banner.kind === 'sign-in') void simulateError('connection');
                  else if (banner.kind === 'certificate') navigate('/settings/accounts');
                  else void simulateError(banner.kind === 'provider' ? 'provider' : 'connection');
                  toast(t('Retry'));
                }}
              >
                <RefreshCw className="size-3.5" />
                {t(banner.actionLabel)}
              </Button>
            ) : null}
            <IconButton label={t('Close')} size="sm" className="text-current hover:bg-black/5" onClick={() => void clearBanners()}>
              <X />
            </IconButton>
          </div>
        );
      })}
    </div>
  );
}
