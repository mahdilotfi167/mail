import { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  KeyRound,
  Laptop,
  ListChecks,
  Monitor,
  Moon,
  ShieldCheck,
  Sun,
  Trash2,
} from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { navigate, useRoute } from '@/router';
import { useActivity, useBootstrap } from '@/data/hooks';
import { sendTestNotification } from '@/api/native';
import { mailCommand } from '@/api/client';
import { shortcutKeysForScheme, shortcuts } from '@/lib/shortcuts';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input, Textarea } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { ShortcutKeys } from '@/components/ui/kbd';
import { ProvidersSection } from '@/components/settings/providers/providers-section';
import { CategoriesSection } from '@/components/settings/categories-section';
import { RulesSection } from '@/components/settings/rules-section';
import { TriageSettingsCard } from '@/components/settings/triage-settings-card';
import type { Settings } from '@/api/types';

const sections = [
  { id: 'accounts', label: 'Accounts' },
  { id: 'appearance', label: 'Appearance' },
  { id: 'mail', label: 'Mail' },
  { id: 'categories', label: 'Categories' },
  { id: 'rules', label: 'Rules' },
  { id: 'sync', label: 'Sync' },
  { id: 'notifications', label: 'Notifications' },
  { id: 'ai', label: 'AI' },
  { id: 'agent', label: 'Agent' },
  { id: 'policies', label: 'Policies & automations' },
  { id: 'privacy', label: 'Privacy & activity' },
  { id: 'mcp', label: 'Integrations (MCP)' },
  { id: 'keyboard', label: 'Keyboard' },
  { id: 'advanced', label: 'Advanced' },
  { id: 'about', label: 'About' },
];

export function SettingsView() {
  const { t, number, time } = useI18n();
  const route = useRoute();
  const { settings, setSettings } = useSettings();
  const { accounts, toast, sync } = useApp();
  const bootstrap = useBootstrap();
  const [savedPulse, setSavedPulse] = useState(false);
  const [keyboardQuery, setKeyboardQuery] = useState('');
  const active = route.name === 'settings' ? route.section ?? 'appearance' : 'appearance';
  const scheme = settings.shortcutScheme ?? 'standard';
  const keyboardShortcuts = useMemo(() => {
    const needle = keyboardQuery.trim().toLowerCase();
    if (!needle) return shortcuts;
    return shortcuts.filter((shortcut) =>
      `${t(shortcut.labelKey)} ${shortcutKeysForScheme(shortcut, scheme).join(' ')}`.toLowerCase().includes(needle),
    );
  }, [keyboardQuery, scheme, t]);
  const keyboardGroups = useMemo(
    () => [...new Set(keyboardShortcuts.map((shortcut) => shortcut.group))],
    [keyboardShortcuts],
  );

  useEffect(() => {
    if (!savedPulse) return;
    const timer = window.setTimeout(() => setSavedPulse(false), 1500);
    return () => window.clearTimeout(timer);
  }, [savedPulse]);

  const update = (patch: Partial<Settings>) => {
    setSettings(patch);
    setSavedPulse(true);
  };

  return (
    <div className="flex min-h-0 flex-1">
      <aside className="flex w-[220px] shrink-0 flex-col border-e border-border-default-secondary bg-surface-sidebar py-3" aria-label={t('Settings')}>
        <div className="px-3 pb-2 text-xs font-medium uppercase tracking-wide text-content-default-secondary">{t('Settings')}</div>
        <nav className="min-h-0 flex-1 overflow-y-auto px-2">
          {sections.map((section) => (
            <button
              key={section.id}
              type="button"
              onClick={() => navigate(`/settings/${section.id}`)}
              className={cn('relative flex h-8 w-full items-center rounded-md px-2 text-start text-sm', active === section.id ? 'bg-surface-selected font-medium text-content-brand-on-secondary' : 'text-content-default-primary hover:bg-surface-sidebar-hover')}
            >
              {active === section.id ? <span className="absolute inset-y-1 start-0 w-[3px] rounded-full bg-border-brand-primary" /> : null}
              {t(section.label)}
            </button>
          ))}
        </nav>
        <div className="px-3 pt-2 text-2xs text-content-default-secondary">{t('Version')} 0.1.0 · {savedPulse ? t('Saved') : ''}</div>
      </aside>

      <div className="min-h-0 flex-1 overflow-y-auto bg-surface-default-primary">
        <div className="mx-auto w-full max-w-[720px] px-8 py-6">
          <div className="mb-5 flex items-center gap-2">
            <h1 className="text-xl font-medium">{t(sections.find((section) => section.id === active)?.label ?? 'Settings')}</h1>
            {savedPulse ? <Badge tone="positive">{t('Saved')}</Badge> : null}
          </div>

          {active === 'accounts' ? (
            <div className="space-y-3">
              {accounts.map((account) => (
                <section key={account.id} className="rounded-xl border border-border-default-secondary p-4">
                  <div className="flex items-start gap-3">
                    <Avatar name={account.displayName} email={account.email} color={account.color} size={40} />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2"><h2 className="font-medium">{account.displayName}</h2><Badge tone={account.status === 'ok' ? 'positive' : 'negative'}>{t(account.status === 'ok' ? 'Connected' : 'Not configured')}</Badge></div>
                      <div className="text-2xs text-content-default-secondary" dir="ltr">{account.email}</div>
                      <dl className="mt-2 grid grid-cols-[120px_1fr] gap-1 text-xs">
                        <dt className="text-content-default-secondary">{t('Server')}</dt><dd className="truncate font-mono" dir="ltr">{account.server}</dd>
                        <dt className="text-content-default-secondary">{t('Sign-in method')}</dt><dd>{account.signInMethod}</dd>
                        <dt className="text-content-default-secondary">{t('Sync window')}</dt><dd>90 days</dd>
                        <dt className="text-content-default-secondary">{t('Signature')}</dt><dd>{account.displayName}</dd>
                      </dl>
                    </div>
                  </div>
                  <div className="mt-3 flex gap-1.5">
                    <Button variant="secondary" size="sm" onClick={() => toast(t('Remove local data'))}>{t('Remove local data')}</Button>
                    <Button variant="destructive" size="sm" onClick={() => toast(t('Remove account'))}>{t('Remove account')}</Button>
                  </div>
                </section>
              ))}
              <Button variant="primary" onClick={() => navigate('/onboarding')}>{t('Add account')}</Button>
            </div>
          ) : null}

          {active === 'appearance' ? (
            <div className="space-y-5">
              <Field label={t('Theme')}>
                <Segmented value={settings.theme} onChange={(value) => update({ theme: value as Settings['theme'] })} options={[
                  { value: 'light', label: t('Light'), icon: <Sun className="size-3.5" /> },
                  { value: 'dark', label: t('Dark'), icon: <Moon className="size-3.5" /> },
                  { value: 'system', label: t('System'), icon: <Monitor className="size-3.5" /> },
                ]} />
              </Field>
              <Field label={t('Language')}>
                <Segmented value={settings.language} onChange={(value) => update({ language: value as Settings['language'] })} options={[{ value: 'en', label: t('English') }, { value: 'fa', label: t('Persian') }]} />
              </Field>
              <Field label={t('Calendar')}>
                <Select value={settings.calendar} onChange={(value) => update({ calendar: value as Settings['calendar'] })} options={[{ value: 'auto', label: t('Auto') }, { value: 'jalali', label: 'Jalali' }, { value: 'gregorian', label: 'Gregorian' }]} />
              </Field>
              <Field label={t('Digits')}>
                <Select value={settings.digits} onChange={(value) => update({ digits: value as Settings['digits'] })} options={[{ value: 'auto', label: t('Auto') }, { value: 'persian', label: t('Persian') }, { value: 'latin', label: t('English') }]} />
              </Field>
              <Field label={t('Density')}>
                <Segmented value={settings.density} onChange={(value) => update({ density: value as Settings['density'] })} options={[{ value: 'comfortable', label: t('Comfortable') }, { value: 'compact', label: t('Compact') }]} />
              </Field>
              <Field label={t('Reading pane')}>
                <Select value={settings.readingPane} onChange={(value) => update({ readingPane: value as Settings['readingPane'] })} options={[{ value: 'right', label: t('Right') }, { value: 'bottom', label: t('Bottom') }, { value: 'off', label: t('Off') }]} />
              </Field>
              <Toggle label={t('Conversation view')} checked={settings.conversationView} onChange={(value) => update({ conversationView: value })} />
              <Field label={t('Mail appearance')}>
                <Segmented
                  value={settings.richMailInDark ? 'original' : 'theme'}
                  onChange={(value) => update({ richMailInDark: value === 'original' })}
                  options={[{ value: 'theme', label: t('Match app theme (recommended)') }, { value: 'original', label: t('Original') }]}
                />
              </Field>
            </div>
          ) : null}

          {active === 'mail' ? (
            <div className="space-y-5">
              <Field label={t('Mark as read')}>
                <Select value={settings.markRead} onChange={(value) => update({ markRead: value as Settings['markRead'] })} options={[{ value: 'immediate', label: t('Immediately') }, { value: 'after', label: t('After {seconds} seconds', { seconds: 2 }) }, { value: 'never', label: t('Never') }]} />
              </Field>
              <Toggle label={t('Warn before sending outside the organization')} checked={settings.warnExternal} onChange={(value) => update({ warnExternal: value })} />
              <Field label={t('Undo send delay')}>
                <Input type="number" min={0} max={30} value={settings.undoSeconds} onChange={(event) => update({ undoSeconds: Number(event.target.value) })} className="w-24" />
              </Field>
              <Field label={t('Default reply')}>
                <Select value="reply" onChange={() => undefined} options={[{ value: 'reply', label: t('Reply') }, { value: 'reply-all', label: t('Reply all') }]} />
              </Field>
              <Toggle label={t('Open new messages in a separate window')} checked onChange={() => undefined} />
              <Field label={t('Remote content')}>
                <div className="flex flex-wrap gap-1">{['sara@bluteam.ir', 'newsletter@pragmatic.example'].map((email) => <Badge key={email} tone="neutral">{email}</Badge>)}</div>
              </Field>
            </div>
          ) : null}

          {active === 'categories' ? <CategoriesSection /> : null}

          {active === 'rules' ? <RulesSection /> : null}

          {active === 'sync' ? (
            <div className="space-y-5">
              <Field label={t('Status')}>
                <div className="text-sm text-content-default-secondary">
                  {sync.message}
                  {sync.stream?.state === 'connected'
                    ? ` · ${t('Live (streaming)')}`
                    : sync.stream?.state === 'connecting'
                      ? ` · ${t('Connecting…')}`
                      : sync.stream?.state === 'unavailable'
                        ? ` · ${t('Checking every 30 s')}`
                        : ''}
                </div>
              </Field>
              <Field label={t('Last synced')}>
                <div className="text-sm text-content-default-secondary">{sync.lastSyncedAt ? time(sync.lastSyncedAt) : '—'}</div>
              </Field>
              <div className="flex flex-wrap gap-2">
                <Button variant="secondary" size="sm" onClick={() => void mailCommand('sync_action', { action: 'now' })}>{t('Sync now')}</Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void mailCommand('sync_action', { action: sync.status === 'paused' ? 'resume' : 'pause' })}
                >
                  {t(sync.status === 'paused' ? 'Resume sync' : 'Pause sync')}
                </Button>
              </div>
              {sync.stream?.state === 'unavailable' && sync.stream.reason ? (
                <Field label={t('Diagnostics')}>
                  <div className="text-sm text-content-default-secondary">{sync.stream.reason}</div>
                </Field>
              ) : null}
            </div>
          ) : null}

          {active === 'notifications' ? (
            <div className="space-y-5">
              <Toggle label={t('Notifications')} checked={settings.notifications} onChange={(value) => update({ notifications: value })} />
              <Toggle label={t('Preview')} checked={settings.notificationPreview} onChange={(value) => update({ notificationPreview: value })} />
              <Toggle label={t('Sounds')} checked={false} onChange={() => undefined} />
              <Toggle label={t('Do not disturb')} checked={false} onChange={() => undefined} />
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void sendTestNotification().then(
                  () => toast(t('Notification sent')),
                  () => toast(t('Notifications are unavailable')),
                )}
              >
                {t('Send a test notification')}
              </Button>
            </div>
          ) : null}

          {active === 'ai' ? <ProvidersSection /> : null}

          {active === 'agent' ? (
            <div className="space-y-5">
              <TriageSettingsCard />
              <Field label={t('Global instructions')}><Textarea value={settings.agentInstructions} onChange={(event) => update({ agentInstructions: event.target.value })} rows={3} /></Field>
              <Toggle label={t('Summaries')} checked onChange={() => undefined} />
              <Field label={t('Memory')}>
                <div className="space-y-1">
                  {['Prefers short replies', 'Signs mail as Mina', 'Works in Asia/Tehran'].map((memory) => <div key={memory} className="flex items-center gap-2 rounded-md border border-border-default-secondary px-2 py-1 text-sm">{memory}<Button variant="ghost" size="sm" className="ms-auto">{t('Edit')}</Button></div>)}
                </div>
              </Field>
              <Field label={t('Skills')}><div className="flex gap-1"><Badge tone="neutral">Summarize</Badge><Badge tone="neutral">Compose</Badge><Badge tone="neutral">Search</Badge></div></Field>
            </div>
          ) : null}

          {active === 'policies' ? (
            <div className="space-y-4">
              <p className="text-sm text-content-default-secondary">{t('Policies')}</p>
              <Button variant="secondary" onClick={() => navigate('/automations')}><ListChecks className="size-4" /> {t('Automations')}</Button>
            </div>
          ) : null}

          {active === 'privacy' ? <PrivacyActivity /> : null}

          {active === 'mcp' ? (
            <div className="space-y-3">
              <div className="rounded-xl border border-border-default-secondary">
                <div className="grid grid-cols-[1fr_1fr_120px] border-b border-border-default-secondary px-3 py-2 text-2xs font-medium text-content-default-secondary"><span>{t('MCP servers')}</span><span>{t('Tools allowlist')}</span><span>{t('Can send data out')}</span></div>
                <div className="grid grid-cols-[1fr_1fr_120px] items-center px-3 py-2 text-sm"><span className="flex items-center gap-1"><KeyRound className="size-3.5" /> notes</span><span>read, search</span><Badge tone="warning" className="w-fit">{t('On')}</Badge></div>
              </div>
              <p className="text-sm text-content-default-secondary">{t('The MCP server we expose is off by default.')}</p>
            </div>
          ) : null}

          {active === 'keyboard' ? (
            <div className="space-y-4">
              <Field label={t('Shortcut scheme')}>
                <Select
                  value={scheme}
                  onChange={(value) => update({ shortcutScheme: value as Settings['shortcutScheme'], ...(value === 'outlook' ? { singleKeyShortcuts: false } : {}) })}
                  options={[{ value: 'standard', label: 'Standard' }, { value: 'outlook', label: 'Outlook-like' }]}
                />
              </Field>
              <Toggle
                label={t('Single-key shortcuts')}
                description={t('Letters and numbers run actions without a modifier.')}
                checked={settings.singleKeyShortcuts !== false && scheme !== 'outlook'}
                onChange={(value) => update({ singleKeyShortcuts: value })}
              />
              <Input
                value={keyboardQuery}
                onChange={(event) => setKeyboardQuery(event.target.value)}
                placeholder={t('Search shortcuts')}
                aria-label={t('Search shortcuts')}
              />
              <div className="space-y-4">
                {keyboardGroups.map((group) => (
                  <section key={group}>
                    <div className="mb-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary">{t(group)}</div>
                    <div className="divide-y divide-border-default-secondary rounded-xl border border-border-default-secondary">
                      {keyboardShortcuts.filter((shortcut) => shortcut.group === group).map((shortcut) => (
                        <div key={shortcut.id} className="flex min-h-9 items-center gap-2 px-3 py-1.5 text-sm">
                          <span className="flex-1">{t(shortcut.labelKey)}</span>
                          <ShortcutKeys keys={shortcutKeysForScheme(shortcut, scheme)} />
                        </div>
                      ))}
                    </div>
                  </section>
                ))}
                {keyboardGroups.length === 0 ? <div className="text-sm text-content-default-secondary">{t('No results.')}</div> : null}
              </div>
            </div>
          ) : null}

          {active === 'advanced' ? (
            <div className="space-y-4">
              <Field label={t('Logs')}><Button variant="secondary" size="sm">{t('Open folder')}</Button></Field>
              <Field label={t('Diagnostics')}><div className="text-sm text-content-default-secondary">{sync.status} · {number(accounts.length)} · {sync.lastSyncedAt ? time(sync.lastSyncedAt) : '—'}</div></Field>
              <Field label={t('Enterprise policies')}><div className="text-sm text-content-default-secondary">{t('None')}</div></Field>
              <Button variant="destructive" onClick={() => toast(t('Reset app'))}>{t('Reset app')}</Button>
            </div>
          ) : null}

          {active === 'about' ? (
            <div className="space-y-3 text-sm">
              <div className="flex items-center gap-3 rounded-xl border border-border-default-secondary p-4">
                <Laptop className="size-8 text-content-brand-primary" />
                <div><div className="font-medium">Mail Agent 0.1.0</div><div className="text-content-default-secondary">{t('Update channel')}: stable · Tauri 2</div></div>
              </div>
              <Button variant="secondary" onClick={() => toast(t('Check for updates'))}>{t('Check for updates')}</Button>
              <div className="text-content-default-secondary">{t('Licenses')}: MIT, Inter, Vazirmatn, JetBrains Mono, Lucide</div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function PrivacyActivity() {
  const { t, date, number } = useI18n();
  const activity = useActivity();
  const [filter, setFilter] = useState<'all' | 'approved' | 'policy' | 'denied' | 'failed'>('all');
  const entries = (activity.data?.entries ?? []).filter((entry) => filter === 'all' || entry.decision === filter);
  return (
    <div className="space-y-4">
      <section className="rounded-xl border border-border-default-secondary p-3">
        <div className="flex items-center gap-2"><ShieldCheck className="size-4 text-content-positive-primary" /><h2 className="text-sm font-medium">{t('Data shared with providers')}</h2></div>
        <p className="mt-1 text-sm text-content-default-secondary">{t('Mail and chat text go to the selected AI provider. Secrets are hidden by a best-effort filter when that switch is on.')}</p>
        <div className="mt-2 flex items-center gap-2 text-sm">{t('Local data size')}: {number(438)} MB <span className="text-content-default-secondary">· {t('Cache window')}: 90 days</span></div>
        <div className="mt-2 flex gap-1"><Button variant="secondary" size="sm">{t('Remove all local data')}</Button><Button variant="ghost" size="sm">{t('Crash reports')}</Button></div>
      </section>
      <section>
        <div className="mb-2 flex items-center gap-2">
          <Activity className="size-4" />
          <h2 className="text-sm font-medium">{t('Activity log')}</h2>
          <Select value={filter} onChange={(value) => setFilter(value as typeof filter)} options={[{ value: 'all', label: t('All') }, { value: 'approved', label: t('Approved by you') }, { value: 'policy', label: t('Policy') }, { value: 'denied', label: t('Denied by you') }, { value: 'failed', label: t('Failed') }]} className="ms-auto w-40" />
        </div>
        <div className="overflow-hidden rounded-xl border border-border-default-secondary">
          <table className="w-full text-start text-xs">
            <thead className="bg-surface-default-secondary text-content-default-secondary">
              <tr>{['Time', 'Source', 'Action', 'Target', 'Decision', 'Result'].map((heading) => <th key={heading} className="px-2 py-1.5 text-start font-medium">{t(heading)}</th>)}</tr>
            </thead>
            <tbody className="divide-y divide-border-default-secondary">
              {entries.map((entry) => (
                <tr key={entry.id} className="hover:bg-surface-hover">
                  <td className="whitespace-nowrap px-2 py-1.5 text-content-default-secondary">{date(entry.at, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}</td>
                  <td className="max-w-[140px] truncate px-2 py-1.5">{entry.source}</td>
                  <td className="px-2 py-1.5">{entry.action}</td>
                  <td className="max-w-[160px] truncate px-2 py-1.5">{entry.target}</td>
                  <td className="px-2 py-1.5"><Badge tone={entry.decision === 'approved' ? 'positive' : entry.decision === 'denied' ? 'negative' : entry.decision === 'failed' ? 'warning' : 'neutral'}>{t(entry.decision === 'approved' ? 'Approved by you' : entry.decision === 'denied' ? 'Denied by you' : entry.decision === 'failed' ? 'Failed' : 'Policy')}</Badge></td>
                  <td className="max-w-[160px] truncate px-2 py-1.5 text-content-default-secondary">{entry.result}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="mt-2 flex justify-end gap-1"><Button variant="ghost" size="sm">CSV</Button><Button variant="ghost" size="sm">JSON</Button></div>
      </section>
    </div>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return <div className="grid grid-cols-[220px_1fr] items-start gap-4"><span className="pt-1 text-sm text-content-default-primary">{label}</span><div>{children}</div></div>;
}

function Toggle({ label, description, checked, onChange }: { label: string; description?: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <div className="flex items-center gap-4"><div className="flex-1"><div className="text-sm">{label}</div>{description ? <div className="text-2xs text-content-default-secondary">{description}</div> : null}</div><Switch checked={checked} onCheckedChange={onChange} aria-label={label} /></div>;
}

function Segmented<T extends string>({ value, onChange, options }: { value: T; onChange: (value: T) => void; options: { value: T; label: string; icon?: React.ReactNode }[] }) {
  return (
    <div className="inline-flex rounded-lg border border-border-default-secondary bg-surface-default-primary p-0.5">
      {options.map((option) => (
        <button key={option.value} type="button" aria-pressed={value === option.value} onClick={() => onChange(option.value)} className={cn('inline-flex h-7 items-center gap-1 rounded-md px-2.5 text-sm', value === option.value ? 'bg-surface-selected font-medium text-content-brand-on-secondary' : 'text-content-default-secondary hover:bg-surface-hover')}>
          {option.icon}{option.label}
        </button>
      ))}
    </div>
  );
}

function Select({ value, onChange, options, className }: { value: string; onChange: (value: string) => void; options: { value: string; label: string }[]; className?: string }) {
  return (
    <select value={value} onChange={(event) => onChange(event.target.value)} className={cn('h-[var(--control-h)] rounded-lg border border-border-default-primary bg-surface-default-primary px-2 text-sm', className)}>
      {options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
    </select>
  );
}
