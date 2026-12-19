import { useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { MoreHorizontal, Trash2 } from 'lucide-react';
import { mailCommand } from '@/api/client';
import type { InboxRuleSummary } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useInboxRules } from '@/data/hooks';
import { useI18n } from '@/i18n/i18n';
import { navigate } from '@/router';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Switch } from '@/components/ui/switch';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';

export function RulesSection() {
  const { t, number } = useI18n();
  const { activeAccountId, toast, setAgentOpen } = useApp();
  const client = useQueryClient();
  const rulesQuery = useInboxRules(activeAccountId);
  const rules = rulesQuery.data?.rules ?? [];
  const [deleting, setDeleting] = useState<InboxRuleSummary | null>(null);
  const [savedId, setSavedId] = useState<string | null>(null);

  useEffect(() => {
    if (!savedId) return;
    const timer = window.setTimeout(() => setSavedId(null), 1500);
    return () => window.clearTimeout(timer);
  }, [savedId]);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: ['inbox-rules', activeAccountId] });
  };

  const setEnabled = async (rule: InboxRuleSummary, enabled: boolean) => {
    try {
      const result = await mailCommand('set_inbox_rule_enabled', { accountId: activeAccountId, id: rule.id, enabled });
      refresh();
      setSavedId(rule.id);
      if (result.needsReconcile) refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const confirmDelete = async () => {
    if (!deleting) return;
    const rule = deleting;
    setDeleting(null);
    try {
      const result = await mailCommand('delete_inbox_rule', { accountId: activeAccountId, id: rule.id });
      toast(t('Deleted rule “{name}”', { name: rule.displayName }));
      refresh();
      if (result.needsReconcile) refresh();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  return (
    <div className="space-y-4">
      <p className="text-sm text-content-default-secondary">
        {t('Rules run in Outlook on incoming mail. Each new rule always asks for your approval.')}
      </p>
      {rules.length === 0 ? (
        <div className="rounded-xl border border-border-default-secondary p-4 text-sm text-content-default-secondary">
          {t('No rules yet. Rules you add in Outlook also appear here.')}
        </div>
      ) : (
        <div className="overflow-hidden rounded-xl border border-border-default-secondary">
          {rules.map((rule, index) => (
            <div
              key={rule.id}
              className={`flex items-start gap-3 p-3 ${index > 0 ? 'border-t border-border-default-secondary' : ''}`}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate text-sm font-medium" dir="auto">{rule.displayName}</span>
                  {savedId === rule.id ? <span className="text-2xs text-content-positive-primary">{t('Saved')}</span> : null}
                </div>
                {rule.conditionsSummary ? (
                  <div className="mt-0.5 text-xs text-content-default-secondary" dir="auto">{rule.conditionsSummary}</div>
                ) : null}
                {rule.actionsSummary ? (
                  <div className="text-xs text-content-default-secondary" dir="auto">{rule.actionsSummary}</div>
                ) : null}
              </div>
              <Switch
                aria-label={t('Enabled for {name}', { name: rule.displayName })}
                checked={rule.enabled}
                onCheckedChange={(checked) => void setEnabled(rule, checked)}
              />
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <IconButton label={t('More')} size="sm"><MoreHorizontal /></IconButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem icon={<Trash2 />} destructive onSelect={() => setDeleting(rule)}>
                    {t('Delete')}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          ))}
        </div>
      )}
      <div className="flex items-center gap-2">
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            setAgentOpen(true);
            navigate('/agent');
          }}
        >
          {t('Ask the assistant to create a rule')}
        </Button>
      </div>

      <Dialog open={Boolean(deleting)} onOpenChange={(open) => { if (!open) setDeleting(null); }}>
        <DialogContent width={420}>
          <DialogHeader title={t('Delete rule')} onClose={() => setDeleting(null)} closeLabel={t('Close')} />
          <div className="px-6 py-4 text-sm">
            {deleting
              ? t('Delete the rule “{name}”? Mail it already moved stays where it is.', { name: deleting.displayName })
              : null}
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setDeleting(null)}>{t('Cancel')}</Button>
            <Button variant="destructive" onClick={() => void confirmDelete()}>{t('Delete rule')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <p className="text-2xs text-content-default-secondary">{t('Rules created by the assistant are named “Mail Agent · …”.')}</p>
    </div>
  );
}
