import {
  CheckCircle2,
  Database,
  MessageSquare,
  ShieldCheck,
  Trash2,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { clearHistory, countThreads, watchHistory } from '@/storage/threads';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '@/components/ui/dialog';

export function DataPrivacy() {
  const { t, number } = useI18n();
  const [count, setCount] = useState<number>();
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [cleared, setCleared] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [error, setError] = useState(false);

  useEffect(() => {
    let active = true;
    let request = 0;
    const update = () => {
      const current = ++request;
      void countThreads().then(value => {
        if (active && current === request) setCount(value);
      }).catch(() => { if (active) setError(true); });
    };
    const unsubscribe = watchHistory(update);
    update();
    return () => { active = false; unsubscribe(); };
  }, []);

  const clear = async () => {
    setClearing(true);
    setError(false);
    try {
      await clearHistory();
      setCount(0);
      setCleared(true);
    } catch { setError(true); }
    finally { setConfirmOpen(false); setClearing(false); }
  };

  return (
    <div className="grid gap-4 md:grid-cols-2">
      <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary p-5">
        <div className="flex items-center gap-2.5">
          <span className="flex size-8 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
            <ShieldCheck className="size-4" aria-hidden="true" />
          </span>
          <h3 className="text-[14px] font-bold text-content-default-primary">
            {t('What the assistant sends')}
          </h3>
        </div>
        <p className="mt-3 text-[11.5px] leading-relaxed text-content-default-secondary">
          {t(
            'Only chat requests and connection tests send prompts to your provider.',
          )}
        </p>
        <div className="mt-4 rounded-lg bg-surface-default-secondary/60 p-3">
          <p className="text-[10.5px] leading-relaxed text-content-default-secondary">
            {t(
              'Your chat, assistant instructions, and mailbox data the assistant reads go to your selected AI provider. Tool results are saved in local chat history. Your Outlook session stays in the browser.',
            )}
          </p>
        </div>
      </div>

      <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary p-5">
        <div className="flex items-center gap-2.5">
          <span className="flex size-8 items-center justify-center rounded-full bg-surface-default-secondary text-content-default-secondary">
            <Database className="size-4" aria-hidden="true" />
          </span>
          <h3 className="text-[14px] font-bold text-content-default-primary">
            {t('Stored on this device')}
          </h3>
        </div>
        <p className="mt-3 text-[11.5px] leading-relaxed text-content-default-secondary">
          {t(
            'API keys and OAuth sessions are stored in Chrome local storage. They are not encrypted at rest and are excluded from any export.',
          )}
        </p>
        <p className="mt-2 text-[10.5px] leading-relaxed text-content-default-secondary">
          {t(
            'Chat history is stored locally in this extension. Clearing it does not remove your provider credentials.',
          )}
        </p>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-border-default-secondary pt-3">
          <span className="inline-flex items-center gap-1.5 text-[10.5px] text-content-default-secondary">
            <MessageSquare className="size-3.5" aria-hidden="true" />
            {count === undefined ? (error ? '—' : t('Loading…')) : count === 0
              ? t('No conversations stored.')
              : t('{count} conversations stored.', {
                  count: number(count),
                })}
          </span>
          <Button
            type="button"
            variant="destructive"
            size="sm"
            onClick={() => { setCleared(false); setConfirmOpen(true); }}
            disabled={!count || clearing}
          >
            <Trash2 aria-hidden="true" />
            {t('Clear chat history')}
          </Button>
        </div>

        {cleared ? (
          <p
            role="status"
            className="mt-3 inline-flex items-center gap-1.5 text-[10.5px] font-medium text-content-positive-primary"
          >
            <CheckCircle2 className="size-3.5" aria-hidden="true" />
            {t('Chat history cleared.')}
          </p>
        ) : null}
        {error ? <p role="alert" className="mt-3 text-xs text-content-negative-primary">{t('Could not save or load local data. Try again.')}</p> : null}
      </div>

      <Dialog open={confirmOpen} onOpenChange={setConfirmOpen}>
        <DialogContent className="max-w-sm">
          <DialogTitle>{t('Clear history?')}</DialogTitle>
          <DialogDescription>
            {t(
              'This removes all local conversations from this device. Provider credentials are not affected.',
            )}
          </DialogDescription>
          <div className="mt-5 flex flex-row-reverse items-center gap-2">
            <Button type="button" variant="destructive" onClick={clear} loading={clearing}>
              {t('Clear history')}
            </Button>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setConfirmOpen(false)}
            >
              {t('Cancel')}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}
