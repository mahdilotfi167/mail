import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { SettingsProvider } from '@/app/settings-context';
import type { Folder } from '@/api/types';
import { FolderDialog, type FolderEdit } from '@/components/shell/folder-dialog';
import { Sidebar } from '@/components/shell/sidebar';
import { TooltipProvider } from '@/components/ui/tooltip';
import { I18nProvider } from '@/i18n/i18n';

const { command, useApp } = vi.hoisted(() => ({ command: vi.fn(), useApp: vi.fn() }));
vi.mock('@/api/client', () => ({ mailCommand: command }));
vi.mock('@/app/app-context', () => ({ useApp }));

const folder: Folder = { id: 'opaque/id=', accountId: 'account-a', parentId: 'parent', kind: 'custom', name: '[marked] Folder', unread: 0, total: 0 };

function mount(edit: FolderEdit) {
  const onClose = vi.fn();
  const onResult = vi.fn();
  render(<SettingsProvider><I18nProvider><FolderDialog edit={edit} onClose={onClose} onResult={onResult} /></I18nProvider></SettingsProvider>);
  return { onClose, onResult };
}

describe('folder write confirmation', () => {
  beforeEach(() => { command.mockReset(); });

  it('names the target and defaults to Cancel; cancel never invokes a write', async () => {
    const user = userEvent.setup();
    const { onClose } = mount({ kind: 'delete', folder });
    expect(screen.getByRole('dialog', { name: 'Delete folder' })).toHaveAccessibleDescription(/\[marked\] Folder.*Deleted Items/);
    expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
    await user.keyboard('{Enter}');
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(command).not.toHaveBeenCalled();
  });

  it('sends one exact-ID confirmation, waits for the result, and blocks retry on uncertainty', async () => {
    let finish!: (value: unknown) => void;
    command.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const { onClose, onResult } = mount({ kind: 'delete', folder });
    const confirm = screen.getByRole('button', { name: 'Move to Deleted Items' });
    fireEvent.click(confirm);
    fireEvent.click(confirm);
    expect(command).toHaveBeenCalledExactlyOnceWith('delete_folder', {
      accountId: folder.accountId, folderId: folder.id, confirmedName: folder.name, confirmedParentId: folder.parentId, confirmed: true,
    });
    expect(onClose).not.toHaveBeenCalled();
    expect(onResult).not.toHaveBeenCalled();
    finish({ outcome: 'unconfirmed' });
    expect(await screen.findByRole('alert')).toHaveTextContent('Check the mailbox before trying again.');
    expect(confirm).toBeDisabled();
    fireEvent.click(confirm);
    expect(command).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('does not close as success when Exchange refuses a nonempty folder', async () => {
    command.mockRejectedValue(new Error('Only empty folders without subfolders can be moved to Deleted Items.'));
    const user = userEvent.setup();
    const { onClose, onResult } = mount({ kind: 'delete', folder });
    await user.click(screen.getByRole('button', { name: 'Move to Deleted Items' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Only empty folders');
    expect(onClose).not.toHaveBeenCalled();
    expect(onResult).not.toHaveBeenCalled();
  });

  it('passes the captured parent ID when creating, and reports only the returned outcome', async () => {
    command.mockResolvedValue({ outcome: 'confirmed', folderId: 'new', parentFolderId: folder.id, movedToDeletedItems: false });
    const user = userEvent.setup();
    const { onClose, onResult } = mount({ kind: 'create', parent: folder, accountId: folder.accountId });
    await user.type(screen.getByRole('textbox', { name: 'Folder name' }), '  A & B  ');
    await user.click(screen.getByRole('button', { name: 'Create folder' }));
    expect(command).toHaveBeenCalledExactlyOnceWith('create_folder', { accountId: folder.accountId, parentFolderId: folder.id, name: 'A & B' });
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(onResult).toHaveBeenCalledWith(expect.objectContaining({ outcome: 'confirmed', folderId: 'new' }));
  });

  it('passes the original rename name and does not present an unrefreshed view as success', async () => {
    command.mockResolvedValue({ outcome: 'refresh-needed', folderId: folder.id });
    const user = userEvent.setup();
    const { onClose } = mount({ kind: 'rename', folder });
    const field = screen.getByRole('textbox', { name: 'Folder name' });
    expect(field).toHaveValue(folder.name);
    await user.clear(field);
    await user.type(field, 'Renamed');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(command).toHaveBeenCalledExactlyOnceWith('rename_folder', { accountId: folder.accountId, folderId: folder.id, expectedName: folder.name, name: 'Renamed' });
    expect(await screen.findByRole('alert')).toHaveTextContent('this view could not be refreshed');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('only offers deletion for custom folders and leaves the selected folder after a confirmed move', async () => {
    const inbox: Folder = { ...folder, id: 'opaque-inbox', parentId: 'message-root', name: 'Inbox', kind: 'inbox' };
    const custom = { ...folder, parentId: inbox.parentId };
    const toast = vi.fn();
    const clearSelection = vi.fn();
    useApp.mockReturnValue({ folders: [inbox, custom], accounts: [], activeAccountId: folder.accountId, sync: { status: 'idle', message: 'Up to date' }, toast, clearSelection });
    const queryClient = new QueryClient();
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
    window.history.replaceState(null, '', `#/mail/${encodeURIComponent(custom.id)}`);
    command.mockResolvedValue({ outcome: 'confirmed', folderId: custom.id, parentFolderId: 'trash', movedToDeletedItems: true });
    render(<QueryClientProvider client={queryClient}><SettingsProvider><I18nProvider><TooltipProvider><Sidebar /></TooltipProvider></I18nProvider></SettingsProvider></QueryClientProvider>);
    const tree = screen.getByRole('tree', { name: 'Folders' });
    fireEvent.contextMenu(within(tree).getByRole('treeitem', { name: 'Inbox' }));
    expect(await screen.findByRole('menuitem', { name: 'New subfolder' })).toBeVisible();
    expect(screen.queryByRole('menuitem', { name: 'Delete folder' })).not.toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument());

    fireEvent.contextMenu(within(tree).getByRole('treeitem', { name: custom.name }));
    await userEvent.setup().click(await screen.findByRole('menuitem', { name: 'Delete folder' }));
    expect(command).not.toHaveBeenCalled();
    await userEvent.setup().click(screen.getByRole('button', { name: 'Move to Deleted Items' }));
    await waitFor(() => expect(window.location.hash).toBe('#/mail/opaque-inbox'));
    expect(clearSelection).toHaveBeenCalledTimes(1);
    expect(toast).toHaveBeenCalledWith('Folder moved to Deleted Items.');
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['bootstrap'] });
  });
});
