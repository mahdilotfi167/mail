import { useEffect, useState, type FormEvent } from 'react';
import { useI18n } from '@/i18n/i18n';
import { errorKey, ERRORS } from '@/providers/network';
import { forgetExchangeServer, saveExchangeServer } from '@/storage/settings';
import { useSettings, withProviderLock } from '@/storage/settings-context';
import { exchangePermission, normalizeExchangeURL } from '@/owa/server-config';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Card } from '@/components/ui/card';
import { MailboxStatus } from '@/components/app/mailbox-status';

export function ExchangeSettings() {
  const { t } = useI18n();
  const { state: { exchange }, providerBusy } = useSettings();
  const [value, setValue] = useState(exchange?.origin ?? '');
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error?: boolean }>();
  useEffect(() => { setValue(exchange?.origin ?? ''); }, [exchange?.origin]);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (busy || providerBusy) return;
    setNotice(undefined);
    let origin: string;
    try { origin = normalizeExchangeURL(value); }
    catch { setNotice({ text: 'Enter a valid HTTP or HTTPS URL without embedded credentials.', error: true }); return; }
    setBusy(true);
    try {
      // Start from the submit gesture. Chrome may show a host permission prompt.
      const allowed = await chrome.permissions.request({ origins: [exchangePermission(origin)] });
      if (!allowed) { setNotice({ text: 'Chrome site access was not granted. The server was not changed.', error: true }); return; }
      const ran = await withProviderLock(async () => {
        const released = await saveExchangeServer(origin);
        setValue(origin);
        setNotice({ text: released ? 'Exchange server saved. Open Outlook and check the connection.' : 'Exchange server saved. Review Chrome site access for the previous server.' });
      });
      if (!ran) setNotice({ text: 'Wait for the current AI request to finish.', error: true });
    } catch (error) { setNotice({ text: errorKey(error, 'storage'), error: true }); }
    finally { setBusy(false); }
  };

  const forget = async () => {
    setBusy(true);
    try {
      const ran = await withProviderLock(async () => {
        const released = await forgetExchangeServer();
        setValue('');
        setNotice({ text: released ? 'Exchange server removed.' : 'Exchange server removed. Review its remaining access in Chrome.' });
      });
      if (!ran) setNotice({ text: 'Wait for the current AI request to finish.', error: true });
    } catch { setNotice({ text: ERRORS.storage, error: true }); }
    finally { setBusy(false); }
  };

  return <Card className="max-w-[600px] space-y-4 p-5">
    <form onSubmit={save} className="space-y-3" noValidate>
      <label htmlFor="exchange-url" className="block text-sm font-medium">{t('Exchange server URL')} <span className="text-content-default-secondary">{t('(required)')}</span></label>
      <Input id="exchange-url" type="url" dir="ltr" value={value} onChange={event => { setValue(event.target.value); setNotice(undefined); }}
        required aria-invalid={notice?.error || undefined} autoComplete="off" spellCheck={false} disabled={busy || providerBusy} placeholder="https://mail.example.com" />
      <div className="flex flex-wrap gap-2">
        <Button type="submit" variant="primary" disabled={busy || providerBusy || !value.trim() || (value.trim() === exchange?.origin && exchange.hostAccess)}>{t('Save Exchange server')}</Button>
        {exchange ? <Button type="button" variant="ghost" disabled={busy || providerBusy} onClick={() => void forget()}>{t('Remove server')}</Button> : null}
      </div>
      {notice ? <p role={notice.error ? 'alert' : 'status'} className={`text-xs ${notice.error ? 'text-content-negative-primary' : 'text-content-default-secondary'}`}>{t(notice.text)}</p> : null}
    </form>
    <div className="space-y-2 border-t border-border-default-secondary pt-3">
      {exchange ? <p className="break-all font-mono text-xs" dir="ltr">{exchange.origin}</p> : null}
      <MailboxStatus server={exchange} />
    </div>
  </Card>;
}
