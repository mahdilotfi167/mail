import {
  CalendarDays,
  ListChecks,
  Mail,
  Settings,
  Sparkles,
  Users,
  Workflow,
} from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { useRoute, navigate } from '@/router';
import { cn } from '@/lib/utils';
import { Tooltip } from '@/components/ui/tooltip';
import { Avatar } from '@/components/ui/avatar';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Check, Plus, UserRound } from 'lucide-react';
import { Badge } from '@/components/ui/badge';

const items = [
  { id: 'mail', icon: Mail, path: '/mail/f-inbox', label: 'Mail' },
  { id: 'calendar', icon: CalendarDays, path: '/calendar/week', label: 'Calendar' },
  { id: 'people', icon: Users, path: '/people', label: 'People' },
  { id: 'tasks', icon: ListChecks, path: '/tasks', label: 'Tasks' },
  { id: 'agent', icon: Sparkles, path: '/agent', label: 'Agent' },
  { id: 'automations', icon: Workflow, path: '/automations', label: 'Automations' },
] as const;

const viewForPath: Record<string, string> = {
  mail: 'mail',
  calendar: 'calendar',
  people: 'people',
  tasks: 'tasks',
  agent: 'agent',
  automations: 'automations',
  settings: 'settings',
  onboarding: 'mail',
  gallery: 'mail',
  composer: 'mail',
};

export function Rail() {
  const { t } = useI18n();
  const route = useRoute();
  const { accounts, activeAccountId, setActiveAccountId, pendingApproval, setShowOnboarding } = useApp();
  const activeView = viewForPath[route.name] ?? 'mail';
  const account = accounts.find((item) => item.id === activeAccountId) ?? accounts[0];
  const unread = accounts.reduce((total, item) => total + item.unread, 0);

  return (
    <nav aria-label={t('Mail Agent')} className="flex w-14 shrink-0 flex-col items-center gap-1 border-e border-border-default-secondary bg-surface-sidebar py-2">
      <div className="mb-2 flex size-10 items-center justify-center rounded-xl bg-surface-brand-primary text-content-brand-on-primary shadow-sm">
        <Mail className="size-5" aria-hidden="true" />
      </div>
      {items.map((item) => {
        const active = activeView === item.id;
        const Icon = item.icon;
        return (
          <Tooltip key={item.id} content={t(item.label)} side="right">
            <button
              type="button"
              aria-label={t(item.label)}
              aria-current={active ? 'page' : undefined}
              onClick={() => {
                if (item.id === 'mail') navigate('/mail/f-inbox');
                else if (item.id === 'calendar') navigate('/calendar/week');
                else navigate(item.path);
              }}
              className={cn(
                'relative flex size-10 items-center justify-center rounded-lg text-content-default-secondary transition-colors',
                active ? 'bg-surface-selected text-content-brand-on-secondary' : 'hover:bg-surface-sidebar-hover hover:text-content-default-primary',
              )}
            >
              {active ? <span className="absolute inset-y-2 start-0 w-[3px] rounded-full bg-border-brand-primary" aria-hidden="true" /> : null}
              <Icon className="size-[18px]" aria-hidden="true" />
              {item.id === 'agent' && pendingApproval ? (
                <span className="absolute end-1 top-1 size-2 rounded-full border border-surface-sidebar bg-content-negative-primary" aria-label={t('Approval needed')} />
              ) : null}
            </button>
          </Tooltip>
        );
      })}
      <div className="flex-1" />
      <Tooltip content={`${t('Settings')} (⌘,)`} side="right">
        <button
          type="button"
          aria-label={t('Settings')}
          onClick={() => navigate('/settings/appearance')}
          className={cn(
            'relative flex size-10 items-center justify-center rounded-lg text-content-default-secondary transition-colors hover:bg-surface-sidebar-hover hover:text-content-default-primary',
            activeView === 'settings' && 'bg-surface-selected text-content-brand-on-secondary',
          )}
        >
          {activeView === 'settings' ? <span className="absolute inset-y-2 start-0 w-[3px] rounded-full bg-border-brand-primary" aria-hidden="true" /> : null}
          <Settings className="size-[18px]" aria-hidden="true" />
        </button>
      </Tooltip>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={t('Switch account')}
            className="relative mt-1 flex size-10 items-center justify-center rounded-lg hover:bg-surface-sidebar-hover"
          >
            {account ? <Avatar name={account.displayName} email={account.email} color={account.color} size={30} /> : <UserRound className="size-5" />}
            {unread > 0 ? (
              <span className="absolute -end-0.5 -top-0.5 flex min-w-4 items-center justify-center rounded-full border border-surface-sidebar bg-surface-brand-primary px-1 text-2xs font-bold leading-4 text-content-brand-on-primary">
                {unread > 99 ? '99+' : unread}
              </span>
            ) : null}
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="right" align="end" className="w-72">
          <DropdownMenuLabel>{t('Accounts')}</DropdownMenuLabel>
          {accounts.map((item) => (
            <DropdownMenuItem
              key={item.id}
              icon={activeAccountId === item.id ? <Check className="size-4" /> : undefined}
              onSelect={() => setActiveAccountId(item.id)}
            >
              <span className="flex min-w-0 items-center gap-2">
                <Avatar name={item.displayName} email={item.email} color={item.color} size={24} />
                <span className="min-w-0">
                  <span className="block truncate text-sm">{item.displayName}</span>
                  <span className="block truncate text-2xs text-content-default-secondary">{item.email}</span>
                </span>
                {item.unread > 0 ? <Badge tone="brand" className="ms-auto">{item.unread}</Badge> : null}
              </span>
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem icon={<Plus />} onSelect={() => void setShowOnboarding(true)}>
            {t('Add account')}
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => navigate('/settings/accounts')}>{t('Account settings')}</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => navigate('/onboarding')}>{t('Run onboarding')}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </nav>
  );
}
