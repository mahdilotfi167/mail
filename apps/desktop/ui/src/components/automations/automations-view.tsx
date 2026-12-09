import { useState } from 'react';
import { ChevronDown, Play, Plus, ShieldCheck, Workflow } from 'lucide-react';
import type { Automation } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { useAutomations } from '@/data/hooks';
import { mailCommand } from '@/api/client';
import { useQueryClient } from '@tanstack/react-query';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Switch } from '@/components/ui/switch';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { Textarea } from '@/components/ui/input';
import { EmptyState } from '@/components/states/empty-state';

export function AutomationsView() {
  const { t } = useI18n();
  const { toast } = useApp();
  const query = useAutomations();
  const client = useQueryClient();
  const [createOpen, setCreateOpen] = useState(false);
  const [describe, setDescribe] = useState('When an invoice arrives from finance, categorize it as Finance and add a task.');
  const [step, setStep] = useState<'describe' | 'review'>('describe');
  const automations = query.data?.automations ?? [];

  const toggle = async (automation: Automation, enabled: boolean) => {
    await mailCommand('set_automation_enabled', { id: automation.id, enabled });
    await client.invalidateQueries({ queryKey: ['automations'] });
    toast(enabled ? t('Enabled') : t('Disabled'));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-surface-default-primary">
      <header className="flex h-14 shrink-0 items-center gap-2 border-b border-border-default-secondary px-6">
        <Workflow className="size-5 text-content-brand-primary" />
        <h1 className="text-lg font-medium">{t('Automations')}</h1>
        <Button variant="primary" size="sm" className="ms-auto" onClick={() => { setCreateOpen(true); setStep('describe'); }}><Plus className="size-4" /> {t('New automation')}</Button>
      </header>
      <div className="mx-auto min-h-0 w-full max-w-[820px] flex-1 overflow-y-auto px-6 py-4">
        {automations.length === 0 ? <EmptyState icon={<Workflow />} title={t('Automate routine mail tasks.')} action={{ label: t('New automation'), onClick: () => setCreateOpen(true) }} /> : null}
        <div className="space-y-3">
          {automations.map((automation) => (
            <article key={automation.id} className="rounded-xl border border-border-default-secondary bg-surface-default-primary p-4">
              <div className="flex items-start gap-3">
                <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface-brand-secondary text-content-brand-primary"><Workflow className="size-5" /></span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <h2 className="text-base font-medium">{automation.name}</h2>
                    {automation.lastStatus === 'error' ? <Badge tone="negative">{t('Try again')}</Badge> : null}
                    <Switch checked={automation.enabled} onCheckedChange={(value) => void toggle(automation, Boolean(value))} aria-label={automation.name} className="ms-auto" />
                  </div>
                  <p className="mt-0.5 text-sm text-content-default-secondary">{automation.trigger}</p>
                  <div className="mt-2 flex flex-wrap gap-1">
                    {automation.actions.map((action) => <Badge key={action} tone="neutral">{t(action)}</Badge>)}
                  </div>
                  <div className="mt-2 flex items-start gap-1.5 rounded-lg bg-surface-default-secondary px-2 py-1.5 text-xs text-content-default-secondary">
                    <ShieldCheck className="mt-0.5 size-3.5 shrink-0" />
                    {automation.policy}
                  </div>
                  <div className="mt-2 flex items-center gap-2 text-2xs text-content-default-secondary">
                    <span>{t('Last run')}: {automation.lastRunAt ? new Date(automation.lastRunAt).toLocaleString() : t('Never run')}</span>
                    {automation.lastStatus === 'error' ? <Badge tone="negative">{t('Details')}</Badge> : null}
                    <Button variant="link" size="sm" className="ms-auto" onClick={() => toast(t('Run history'))}>{t('Run history')}</Button>
                  </div>
                </div>
              </div>
            </article>
          ))}
        </div>
      </div>

      <Dialog open={createOpen} onOpenChange={setCreateOpen}>
        <DialogContent width={640}>
          <DialogHeader title={t('New automation')} description={step === 'describe' ? t('Describe it') : t('Proposed automation')} onClose={() => setCreateOpen(false)} closeLabel={t('Close')} />
          <div className="max-h-[60vh] overflow-y-auto px-6 py-4">
            {step === 'describe' ? (
              <Textarea value={describe} onChange={(event) => setDescribe(event.target.value)} rows={5} placeholder={t('Describe it')} />
            ) : (
              <div className="space-y-3">
                <div className="rounded-xl border border-border-default-secondary">
                  <div className="border-b border-border-default-secondary px-3 py-2 text-xs font-medium">{t('Trigger')}</div>
                  <div className="px-3 py-2 text-sm">{t('When mail arrives from finance@…')}</div>
                  <div className="border-y border-border-default-secondary px-3 py-2 text-xs font-medium">{t('Actions')}</div>
                  <div className="flex gap-1 px-3 py-2"><Badge tone="neutral">{t('Categorize')}</Badge><Badge tone="neutral">{t('Add task')}</Badge></div>
                </div>
                <div className="rounded-xl border border-border-default-secondary p-3">
                  <div className="mb-2 flex items-center gap-1 text-sm font-medium"><ShieldCheck className="size-4" /> {t('Permissions')}</div>
                  <ul className="space-y-1 text-sm text-content-default-secondary">
                    <li>{t('Can categorize and add tasks, up to 20 per run, Inbox only')}</li>
                    <li className="text-content-warning-primary">{t('Always asks you')}: {t('Send')}, {t('Delete')}</li>
                  </ul>
                </div>
                <div className="rounded-xl border border-border-default-secondary p-3">
                  <div className="mb-2 flex items-center gap-1 text-sm font-medium"><Play className="size-4" /> {t('Dry run')}</div>
                  <table className="w-full text-xs">
                    <thead><tr className="text-start text-content-default-secondary"><th className="text-start font-medium">{t('Message')}</th><th className="text-start font-medium">{t('Actions')}</th></tr></thead>
                    <tbody>
                      <tr><td className="py-1">Invoice 20418 — payment overdue</td><td>{t('Categorize')} → {t('Finance')}</td></tr>
                      <tr><td className="py-1">Invoice 20391</td><td>{t('Categorize')} → {t('Finance')}</td></tr>
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setCreateOpen(false)}>{t('Cancel')}</Button>
            {step === 'describe' ? (
              <Button variant="primary" onClick={() => setStep('review')}>{t('Continue')}</Button>
            ) : (
              <Button variant="primary" onClick={() => { setCreateOpen(false); toast(t('Save automation')); }}>{t('Save automation')}</Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
