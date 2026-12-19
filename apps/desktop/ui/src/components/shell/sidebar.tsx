import { useEffect, useMemo, useState } from 'react';
import {
  Archive,
  ChevronDown,
  ChevronRight,
  FilePen,
  Folder,
  FolderInput,
  Inbox,
  MailOpen,
  Pin,
  Plus,
  Send,
  Settings2,
  ShieldAlert,
  Trash2,
  Upload,
} from 'lucide-react';
import { useApp } from '@/app/app-context';
import { useI18n } from '@/i18n/i18n';
import { navigate, parseHash, useRoute } from '@/router';
import { cn } from '@/lib/utils';
import type { Folder as FolderType, FolderKind, FolderWriteResponse, TriageLabel } from '@/api/types';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { IconButton } from '@/components/ui/icon-button';
import { Tooltip } from '@/components/ui/tooltip';
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from '@/components/ui/context-menu';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useMessageActions } from '@/data/hooks';
import { useQueryClient } from '@tanstack/react-query';
import { mailCommand } from '@/api/client';
import { FolderDialog, type FolderEdit } from './folder-dialog';
import { CategoryPicker } from '@/components/mail/category-picker';
import { smartViewMeta } from '@/components/mail/smart-view-pill';
import { categoryClasses } from '@/lib/category-colors';

const folderIcons: Record<FolderKind, typeof Inbox> = {
  inbox: Inbox,
  drafts: FilePen,
  sent: Send,
  archive: Archive,
  deleted: Trash2,
  junk: ShieldAlert,
  outbox: Upload,
  custom: Folder,
};

const order: FolderKind[] = ['inbox', 'drafts', 'sent', 'archive', 'deleted', 'junk', 'outbox'];

export function Sidebar({ onClose }: { onClose?: () => void }) {
  const { t, number } = useI18n();
  const route = useRoute();
  const {
    folders,
    accounts,
    activeAccountId,
    setActiveAccountId,
    sidebarWidth,
    sync,
    toast,
    clearSelection,
    categories: rawCategories,
    triageStatus,
    smartViewCounts: rawSmartViewCounts,
  } = useApp();
  const categories = rawCategories ?? [];
  const smartViewCounts = rawSmartViewCounts ?? {};
  const [showMoreViews, setShowMoreViews] = useState(false);
  const [categoryCreateOpen, setCategoryCreateOpen] = useState(false);
  const activeSmartView: TriageLabel | undefined = route.name === 'mail' ? route.smartView : undefined;
  const activeCategory: string | undefined = route.name === 'mail' ? route.category : undefined;
  const storedResults = Object.values(smartViewCounts).some((count) => (count ?? 0) > 0);
  const primaryViews: TriageLabel[] = ['needs-reply', 'waiting-reply', 'needs-action', 'fyi'];
  const moreViews: TriageLabel[] = ['newsletter', 'notification'];
  const [pinned, setPinned] = useState<Set<string>>(() => new Set(folders.filter((folder) => folder.pinned).map((folder) => folder.id)));
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(['f-projects']));
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const [folderEdit, setFolderEdit] = useState<FolderEdit | null>(null);
  const actions = useMessageActions();
  const client = useQueryClient();

  useEffect(() => {
    setPinned((current) => {
      const next = new Set(current);
      for (const folder of folders) if (folder.pinned) next.add(folder.id);
      return next;
    });
  }, [folders]);

  const account = accounts.find((item) => item.id === activeAccountId) ?? accounts[0];
  const accountFolders = useMemo(
    () => folders.filter((folder) => folder.accountId === activeAccountId),
    [folders, activeAccountId],
  );
  const folderIds = new Set(accountFolders.map((folder) => folder.id));
  const customRoots = accountFolders.filter((folder) => folder.kind === 'custom' && (!folder.parentId || !folderIds.has(folder.parentId)));
  const activeFolderId = route.name === 'mail' ? route.folderId : '';

  const openFolder = (folderId: string) => {
    clearSelection();
    navigate(`/mail/${encodeURIComponent(folderId)}`);
    onClose?.();
  };

  const reconcileFolder = (edit: FolderEdit, result: FolderWriteResponse) => {
    if (result.outcome === 'confirmed') {
      if (edit.kind === 'create') {
        setExpanded((current) => new Set(current).add(result.parentFolderId));
        toast(t('Folder created.'));
      } else if (edit.kind === 'rename') {
        toast(t('Folder renamed.'));
      } else if (result.movedToDeletedItems) {
        const current = parseHash(window.location.hash);
        if (current.name === 'mail' && current.folderId === edit.folder.id) {
          const inbox = accountFolders.find((folder) => folder.kind === 'inbox');
          openFolder(inbox?.id ?? 'f-inbox');
        }
        toast(t('Folder moved to Deleted Items.'));
      }
    }
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['search'] });
  };

  const moveMessages = async (folder: FolderType, messageIds: string[]) => {
    if (messageIds.length === 0) return;
    try {
      await actions.move.mutateAsync({ accountId: activeAccountId, ids: messageIds, folderId: folder.id });
      toast(t('Moved to {folder}', { folder: t(folder.name) }), {
        actionLabel: t('Undo'),
        action: () => {
          void client.invalidateQueries({ queryKey: ['conversations'] });
        },
      });
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    }
  };

  const handleDrop = (event: React.DragEvent, folder: FolderType) => {
    event.preventDefault();
    setDropTarget(null);
    const raw = event.dataTransfer.getData('application/x-mailagent-message-ids');
    if (!raw) return;
    try {
      const ids = JSON.parse(raw) as string[];
      void moveMessages(folder, ids);
    } catch {
      /* ignore */
    }
  };

  const markAllRead = async () => {
    const response = await mailCommand('list_conversations', { accountId: activeAccountId, folderId: activeFolderId, limit: 100 });
    await actions.markRead.mutateAsync({ accountId: activeAccountId, ids: response.items.map((item) => item.id), read: true });
    toast(t('Marked all as read'));
  };

  const renderFolder = (folder: FolderType, depth = 0, writableBranch = true, showChildren = true) => {
    const Icon = folderIcons[folder.kind];
    const children = showChildren ? accountFolders.filter((item) => item.parentId === folder.id && item.kind === 'custom') : [];
    const isExpanded = expanded.has(folder.id);
    const active = activeFolderId === folder.id;
    const editable = writableBranch && folder.kind === 'custom';
    const canCreate = editable || folder.kind === 'inbox';
    const row = (
      <div
        key={folder.id}
        role="treeitem"
        aria-selected={active}
        aria-expanded={children.length > 0 ? isExpanded : undefined}
        tabIndex={active ? 0 : -1}
        onClick={() => openFolder(folder.id)}
        onKeyDown={(event) => {
          if (event.key === 'Enter' || event.key === ' ') openFolder(folder.id);
          if (event.key === 'ArrowRight' && children.length) setExpanded((current) => new Set(current).add(folder.id));
          if (event.key === 'ArrowLeft' && children.length) {
            setExpanded((current) => {
              const next = new Set(current);
              next.delete(folder.id);
              return next;
            });
          }
        }}
        onDragOver={(event) => {
          if (event.dataTransfer.types.includes('application/x-mailagent-message-ids')) {
            event.preventDefault();
            setDropTarget(folder.id);
          }
        }}
        onDragLeave={() => setDropTarget((current) => (current === folder.id ? null : current))}
        onDrop={(event) => handleDrop(event, folder)}
        className={cn(
          'group/folder relative flex cursor-default select-none items-center gap-2 rounded-md pe-2 text-sm text-content-default-primary',
          active ? 'bg-surface-selected font-medium text-content-brand-on-secondary' : 'hover:bg-surface-sidebar-hover',
          dropTarget === folder.id && 'ring-1 ring-border-brand-primary',
        )}
        style={{
          height: 'var(--folder-row-h)',
          paddingInlineStart: 8 + depth * 14,
        }}
      >
        {active ? <span className="absolute inset-y-1 start-0 w-[3px] rounded-full bg-border-brand-primary" aria-hidden="true" /> : null}
        {children.length > 0 ? (
          <button
            type="button"
            className="flex size-4 items-center justify-center text-content-default-secondary"
            aria-label={isExpanded ? t('Collapse all') : t('Expand all')}
            onClick={(event) => {
              event.stopPropagation();
              setExpanded((current) => {
                const next = new Set(current);
                if (next.has(folder.id)) next.delete(folder.id);
                else next.add(folder.id);
                return next;
              });
            }}
          >
            {isExpanded ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" data-mirror-rtl />}
          </button>
        ) : (
          <span className="size-4" aria-hidden="true" />
        )}
        <Icon className="size-4 shrink-0 text-content-default-secondary" aria-hidden="true" />
        <span className="min-w-0 flex-1 truncate" dir="auto">{folder.kind === 'custom' ? folder.name : t(folder.name)}</span>
        {folder.kind === 'drafts' && folder.total > 0 ? (
          <span className="text-2xs font-medium text-content-default-secondary tabular">{number(folder.total)}</span>
        ) : folder.unread > 0 && folder.kind !== 'junk' ? (
          <span className="text-2xs font-bold text-content-brand-primary tabular">{number(folder.unread)}</span>
        ) : null}
        {pinned.has(folder.id) ? <Pin className="size-3 text-content-default-secondary opacity-60" aria-label={t('Pin to Favorites')} /> : null}
      </div>
    );
    return (
      <div key={folder.id}>
        <ContextMenu>
          <ContextMenuTrigger asChild>{row}</ContextMenuTrigger>
          <ContextMenuContent>
            {canCreate ? <ContextMenuItem icon={<Plus />} onSelect={() => setFolderEdit({ kind: 'create', accountId: folder.accountId, parent: folder })}>{t('New subfolder')}</ContextMenuItem> : null}
            {editable ? <ContextMenuItem icon={<FilePen />} onSelect={() => setFolderEdit({ kind: 'rename', folder })}>{t('Rename')}</ContextMenuItem> : null}
            {editable ? <ContextMenuItem icon={<Trash2 />} destructive onSelect={() => setFolderEdit({ kind: 'delete', folder })}>{t('Delete folder')}</ContextMenuItem> : null}
            <ContextMenuItem icon={<FolderInput />} onSelect={() => toast(t('Move to…'))}>{t('Move to…')}</ContextMenuItem>
            <ContextMenuItem icon={<MailOpen />} onSelect={() => void markAllRead()}>{t('Mark all as read')}</ContextMenuItem>
            <ContextMenuItem
              icon={<Pin />}
              onSelect={() => setPinned((current) => {
                const next = new Set(current);
                if (next.has(folder.id)) next.delete(folder.id);
                else next.add(folder.id);
                return next;
              })}
            >
              {pinned.has(folder.id) ? t('Remove') : t('Pin to Favorites')}
            </ContextMenuItem>
            {folder.kind === 'deleted' || folder.kind === 'junk' ? (
              <>
                <ContextMenuSeparator />
                <ContextMenuItem destructive onSelect={() => toast(t('Empty'))}>{t('Empty')}</ContextMenuItem>
              </>
            ) : null}
          </ContextMenuContent>
        </ContextMenu>
        {isExpanded && children.length > 0
          ? [...children]
              .sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))
              .map((child) => renderFolder(child, depth + 1, canCreate))
          : null}
      </div>
    );
  };

  const favorites = [...accountFolders.filter((folder) => pinned.has(folder.id) && folder.kind !== 'custom')].sort(
    (a, b) => order.indexOf(a.kind) - order.indexOf(b.kind),
  );
  const distinguished = [...accountFolders].filter((folder) => folder.kind !== 'custom').sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind));

  return (
    <aside
      aria-label={t('Folders')}
      className="flex h-full min-h-0 shrink-0 flex-col border-e border-border-default-secondary bg-surface-sidebar"
      style={{ width: sidebarWidth }}
    >
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button className="flex h-12 w-full items-center gap-2 border-b border-border-default-secondary px-3 text-start hover:bg-surface-sidebar-hover">
            {account ? <Avatar name={account.displayName} email={account.email} color={account.color} size={30} /> : null}
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium text-content-default-primary">{account?.displayName}</span>
              <span className="block truncate text-2xs text-content-default-secondary" dir="ltr">{account?.email}</span>
            </span>
            <ChevronDown className="size-4 text-content-default-secondary" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-64">
          <DropdownMenuLabel>{t('Accounts')}</DropdownMenuLabel>
          {accounts.map((item) => (
            <DropdownMenuItem key={item.id} onSelect={() => setActiveAccountId(item.id)}>
              <span className="flex items-center gap-2">
                <Avatar name={item.displayName} email={item.email} color={item.color} size={22} />
                <span className="truncate">{item.email}</span>
                {item.unread > 0 ? <Badge tone="brand">{item.unread}</Badge> : null}
              </span>
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => navigate('/settings/accounts')}>{t('Account settings')}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      <div className="min-h-0 flex-1 overflow-y-auto px-2 py-2">
        <SectionLabel>{t('Favorites')}</SectionLabel>
        <div role="tree" aria-label={t('Favorites')}>
          {accounts.length > 1 ? (
            <div
              role="treeitem"
              aria-selected={activeFolderId === 'f-unified'}
              tabIndex={-1}
              onClick={() => openFolder('f-unified')}
              className={cn(
                'flex cursor-default select-none items-center gap-2 rounded-md pe-2 text-sm hover:bg-surface-sidebar-hover',
                activeFolderId === 'f-unified' && 'bg-surface-selected font-medium text-content-brand-on-secondary',
              )}
              style={{ height: 'var(--folder-row-h)', paddingInlineStart: 8 }}
            >
              <span className="size-4" />
              <Inbox className="size-4 text-content-default-secondary" aria-hidden="true" />
              <span className="flex-1 truncate">{t('Unified Inbox')}</span>
            </div>
          ) : null}
          {favorites.map((folder) => renderFolder(folder, 0, true, false))}
        </div>

        <div className="mt-4 flex items-center justify-between">
          <SectionLabel>{t('Folders')}</SectionLabel>
          {account && account.id === activeAccountId ? (
            <IconButton label={t('New folder')} onClick={() => setFolderEdit({ kind: 'create', accountId: account.id })}><Plus /></IconButton>
          ) : null}
        </div>
        <div role="tree" aria-label={t('Folders')}>
          {distinguished.map((folder) => renderFolder(folder))}
          {customRoots.sort((a, b) => a.name.localeCompare(b.name)).map((folder) => renderFolder(folder))}
        </div>

        <div className="mt-4 flex items-center justify-between">
          <SectionLabel>{t('Categories')}</SectionLabel>
          <div className="flex items-center">
            <CategoryPicker
              accountId={activeAccountId}
              ids={[]}
              open={categoryCreateOpen}
              onOpenChange={setCategoryCreateOpen}
              initialCreate
              trigger={
                <IconButton label={t('New category')} onClick={() => setCategoryCreateOpen(true)}>
                  <Plus />
                </IconButton>
              }
            />
            <IconButton label={t('Manage categories')} onClick={() => navigate('/settings/categories')}>
              <Settings2 />
            </IconButton>
          </div>
        </div>
        {categories.length === 0 ? (
          <button
            type="button"
            onClick={() => setCategoryCreateOpen(true)}
            className="block w-full rounded-md px-3 py-1 text-start text-xs text-content-default-secondary hover:bg-surface-sidebar-hover"
          >
            {t('No categories yet · Create one')}
          </button>
        ) : (
          <div className="flex flex-wrap gap-1.5 px-2 py-1">
            {categories.map((category) => {
              const active = activeCategory === category.name;
              return (
                <button
                  key={category.name}
                  type="button"
                  aria-pressed={active}
                  onClick={() => {
                    onClose?.();
                    if (active) navigate('/mail/f-inbox');
                    else navigate(`/mail/category/${encodeURIComponent(category.name)}`);
                  }}
                  className={cn(
                    'inline-flex h-5 items-center gap-1.5 rounded-full px-2 text-2xs font-medium',
                    categoryClasses[category.color].tint,
                    categoryClasses[category.color].text,
                    active && 'ring-2 ring-border-brand-primary',
                  )}
                >
                  <span className={cn('size-1.5 rounded-full', categoryClasses[category.color].solid)} aria-hidden="true" />
                  <bdi className="truncate">{category.name}</bdi>
                </button>
              );
            })}
          </div>
        )}

        {triageStatus?.state === 'off' && !storedResults ? (
          <>
            <SectionLabel className="mt-4">{t('Smart views')}</SectionLabel>
            <button
              type="button"
              onClick={() => navigate('/settings/agent')}
              className="block w-full rounded-md px-3 py-1.5 text-start text-xs text-content-default-secondary hover:bg-surface-sidebar-hover"
            >
              {t('Set up AI triage')}
            </button>
          </>
        ) : (
          <>
            <div className="mt-4 flex items-center justify-between">
              <SectionLabel>{t('Smart views')}</SectionLabel>
              {triageStatus?.state === 'on' && (triageStatus.queued > 0 || triageStatus.running) && !triageStatus.paused ? (
                <span className="px-2 text-2xs text-content-default-secondary">
                  {t('Triaging… {count} left', { count: triageStatus.queued })}
                </span>
              ) : null}
            </div>
            {triageStatus?.state === 'off' && storedResults ? (
              <button
                type="button"
                onClick={() => navigate('/settings/agent')}
                className="mx-2 mb-1 block rounded-md px-1 py-0.5 text-start text-2xs text-content-default-secondary hover:bg-surface-sidebar-hover"
              >
                {t('Triage is off · Choose a model')}
              </button>
            ) : null}
            {triageStatus?.state === 'unavailable' ? (
              <button
                type="button"
                onClick={() => navigate('/settings/agent')}
                className="mx-2 mb-1 block rounded-md px-1 py-0.5 text-start text-2xs text-content-negative-primary hover:bg-surface-sidebar-hover"
              >
                {t('Triage model unavailable')}
              </button>
            ) : null}
            {triageStatus?.paused && triageStatus.capReachedUntil ? (
              <div className="mx-2 mb-1 px-1 text-2xs text-content-warning-primary">{t('Paused: daily limit reached')}</div>
            ) : triageStatus?.paused ? (
              <div className="mx-2 mb-1 px-1 text-2xs text-content-default-secondary">{t('Triage is paused')}</div>
            ) : null}
            <div role="tree" aria-label={t('Smart views')}>
              {[...primaryViews, ...(showMoreViews ? moreViews : [])].map((view) => {
                const meta = smartViewMeta[view];
                const Icon = meta.icon;
                const active = activeSmartView === view;
                const count = smartViewCounts[view] ?? 0;
                const showCount = view === 'needs-reply' || view === 'needs-action' || view === 'waiting-reply';
                return (
                  <button
                    key={view}
                    type="button"
                    onClick={() => {
                      onClose?.();
                      navigate(`/mail/smart/${view}`);
                    }}
                    className={cn(
                      'relative flex w-full items-center gap-2 rounded-md px-2 text-sm text-content-default-primary',
                      active ? 'bg-surface-selected font-medium text-content-brand-on-secondary' : 'hover:bg-surface-sidebar-hover',
                      'h-[var(--folder-row-h)]',
                    )}
                  >
                    {active ? <span className="absolute inset-y-1 start-0 w-[3px] rounded-full bg-border-brand-primary" aria-hidden="true" /> : null}
                    <span className="flex size-4 shrink-0 items-center justify-center rounded-full bg-surface-ai-secondary text-content-ai-primary">
                      <Icon className="size-3" aria-hidden="true" />
                    </span>
                    <span className="min-w-0 flex-1 truncate">{t(meta.label)}</span>
                    {showCount ? (
                      <span
                        className={cn(
                          'text-2xs tabular',
                          view === 'waiting-reply'
                            ? 'text-content-default-secondary'
                            : 'font-bold text-content-brand-primary',
                        )}
                      >
                        {number(count)}
                      </span>
                    ) : null}
                  </button>
                );
              })}
            </div>
            <button
              type="button"
              onClick={() => setShowMoreViews((value) => !value)}
              className="mt-0.5 flex h-7 w-full items-center gap-2 rounded-md px-2 text-xs text-content-default-secondary hover:bg-surface-sidebar-hover"
              aria-expanded={showMoreViews}
            >
              <ChevronDown className={cn('size-3.5 transition-transform', !showMoreViews && '-rotate-90 rtl:rotate-90')} aria-hidden="true" />
              {showMoreViews ? t('Show fewer') : t('More')}
            </button>
          </>
        )}
      </div>

      <SyncLine sync={sync} />
      {folderEdit ? <FolderDialog edit={folderEdit} onClose={() => setFolderEdit(null)} onResult={(result) => reconcileFolder(folderEdit, result)} /> : null}
    </aside>
  );
}

function SectionLabel({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div className={cn('px-2 pb-1 pt-1 text-2xs font-medium uppercase tracking-wide text-content-default-secondary', className)}>
      {children}
    </div>
  );
}

function SyncLine({ sync }: { sync: ReturnType<typeof useApp>['sync'] }) {
  const { t, number, time } = useI18n();
  const [open, setOpen] = useState(false);
  const icon = sync.status === 'idle' ? '✓' : sync.status === 'syncing' ? '⟳' : sync.status === 'offline' ? '○' : sync.status === 'paused' ? 'Ⅱ' : '!';
  const tone =
    sync.status === 'idle' ? 'text-content-positive-primary' : sync.status === 'error' ? 'text-content-negative-primary' : 'text-content-default-secondary';
  const message =
    sync.status === 'syncing' && sync.progress
      ? t('Syncing… {done} of {total}', { done: number(sync.progress.done), total: number(sync.progress.total) })
      : sync.status === 'offline'
        ? t('Offline · last synced {time}', { time: time(sync.lastSyncedAt ?? Date.now()) })
        : t(sync.message);

  return (
    <div className="relative border-t border-border-default-secondary">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((current) => !current)}
        className="flex h-7 w-full items-center gap-2 px-3 text-start text-xs hover:bg-surface-sidebar-hover"
      >
        <span className={cn('font-mono', tone)} aria-hidden="true">{icon}</span>
        <span className="min-w-0 flex-1 truncate text-content-default-secondary">{message}</span>
      </button>
      {open ? (
        <div className="absolute bottom-8 start-2 end-2 z-30 rounded-xl border border-border-default-secondary bg-surface-default-primary p-1 shadow-popover">
          <button type="button" onClick={() => void mailCommand('sync_action', { action: 'now' }).then(() => setOpen(false))} className="flex h-8 w-full items-center rounded-md px-2 text-sm hover:bg-surface-hover">{t('Sync now')}</button>
          <button type="button" onClick={() => void mailCommand('sync_action', { action: sync.status === 'paused' ? 'resume' : 'pause' }).then(() => setOpen(false))} className="flex h-8 w-full items-center rounded-md px-2 text-sm hover:bg-surface-hover">{t(sync.status === 'paused' ? 'Resume sync' : 'Pause sync')}</button>
          <button type="button" onClick={() => navigate('/settings/advanced')} className="flex h-8 w-full items-center rounded-md px-2 text-sm hover:bg-surface-hover">{t('Details')}</button>
        </div>
      ) : null}
    </div>
  );
}
