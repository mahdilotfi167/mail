import { useEffect, useRef, useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { openOptionsAt, openOwa } from '@/lib/navigation';
import type { ExchangeServer } from '@/owa/server-config';
import { connect } from '@/owa/bridge';
import { failures, MailboxError } from '@/owa/protocol';
import { Button } from '@/components/ui/button';
import { StatusPill } from '@/components/ui/status-pill';

export function MailboxStatus({ compact = false, server }: { compact?: boolean; server?: ExchangeServer & { hostAccess: boolean } }) {
  const { t } = useI18n();
  const [status, setStatus] = useState<{ ok: boolean; message: string; version?: string; mock?: boolean }>();
  const [checking, setChecking] = useState(false);
  const generation = useRef(0);
  const check = () => {
    const id = ++generation.current;
    setChecking(true);
    void connect(server).then(result => {
      if (id === generation.current) setStatus({ ok: true, message: result.mock ? 'Connected to mock Outlook' : 'Connected to Outlook', version: result.version, mock: result.mock });
    }, error => {
      if (id === generation.current) setStatus({ ok: false, message: error instanceof MailboxError
        ? error.code === 'stale' ? 'The Outlook connection changed during the check. Check the connection again.' : error.message
        : failures.network });
    }).finally(() => { if (id === generation.current) setChecking(false); });
  };
  useEffect(() => {
    setStatus(undefined);
    setChecking(false);
    if (compact && server?.hostAccess) check();
    return () => { generation.current++; };
  }, [compact, server?.revision, server?.hostAccess]);

  if (!server?.hostAccess) return <div className="flex flex-wrap items-center gap-1" role="status">
    <StatusPill tone="warning" label={t(server ? 'Site access required' : 'Exchange setup required')} />
    {compact ? <Button size="sm" variant="ghost" onClick={() => openOptionsAt('exchange')}>{t('Set up Exchange')}</Button> : null}
  </div>;

  return <div className="flex flex-wrap items-center gap-1" role="status">
    {compact ? <span className="max-w-full break-all px-1 font-mono text-[10px] text-content-default-secondary" dir="ltr">{new URL(server.origin).host}</span> : null}
    {status ? <StatusPill tone={status.ok ? 'positive' : 'warning'} label={t(status.message)} /> : null}
    {!compact && status?.version && !status.mock ? <span className="mx-1 text-xs">{t('Exchange build {version}', { version: status.version })}</span> : null}
    <Button size="sm" variant="ghost" disabled={checking} onClick={check}>{checking ? t('Checking Outlook…') : t('Check Outlook connection')}</Button>
    <Button size="sm" variant="ghost" onClick={() => openOwa(server.origin)}>{t('Open Outlook')}</Button>
  </div>;
}
