import { useRef, useState } from 'react';
import { mailCommand } from '@/api/client';
import type { Folder, FolderWriteResponse } from '@/api/types';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { useI18n } from '@/i18n/i18n';

export type FolderEdit =
  | { kind: 'create'; accountId: string; parent?: Folder }
  | { kind: 'rename'; folder: Folder }
  | { kind: 'delete'; folder: Folder };

export function FolderDialog({ edit, onClose, onResult }: {
  edit: FolderEdit;
  onClose: () => void;
  onResult: (result: FolderWriteResponse) => void;
}) {
  const { t, bdi } = useI18n();
  const initialName = edit.kind === 'rename' ? edit.folder.name : '';
  const [name, setName] = useState(initialName);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [settled, setSettled] = useState(false);
  const submitting = useRef(false);
  const footer = useRef<HTMLDivElement>(null);
  const deleting = edit.kind === 'delete';
  const title = edit.kind === 'rename' ? t('Rename folder') : deleting ? t('Delete folder') : edit.parent ? t('New subfolder') : t('New folder');
  const folderName = edit.kind === 'create' ? edit.parent?.name : edit.folder.name;
  const description = deleting
    ? t('Move {folder} to Deleted Items? Only an empty folder without subfolders can be moved.', { folder: bdi(folderName ?? '') })
    : folderName ? t('Folder: {folder}', { folder: bdi(folderName) }) : undefined;

  const submit = async () => {
    if (submitting.current || settled) return;
    submitting.current = true;
    setBusy(true);
    setError('');
    try {
      let result: FolderWriteResponse;
      if (edit.kind === 'create') {
        result = await mailCommand('create_folder', { accountId: edit.accountId, parentFolderId: edit.parent?.id, name: name.trim() });
      } else if (edit.kind === 'rename') {
        result = await mailCommand('rename_folder', { accountId: edit.folder.accountId, folderId: edit.folder.id, expectedName: edit.folder.name, name: name.trim() });
      } else {
        result = await mailCommand('delete_folder', {
          accountId: edit.folder.accountId, folderId: edit.folder.id, confirmedName: edit.folder.name,
          confirmedParentId: edit.folder.parentId, confirmed: true,
        });
      }
      if (result.outcome === 'unconfirmed' || result.outcome === 'refresh-needed') {
        setSettled(true);
        setError(result.outcome === 'unconfirmed'
          ? 'Exchange may have applied the folder change. Check the mailbox before trying again.'
          : 'Exchange confirmed the change, but this view could not be refreshed. Sync and check the folder.');
      } else {
        onClose();
      }
      onResult(result);
    } catch (reason) {
      // Expected refusals don't retry. Prevent resubmitting this snapshot even
      // if the renderer lost the IPC response rather than receiving a refusal.
      setSettled(true);
      setError(reason instanceof Error ? reason.message : 'Something went wrong.');
    } finally {
      setBusy(false);
      submitting.current = false;
    }
  };

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !submitting.current) onClose(); }}>
      <DialogContent width={460} onOpenAutoFocus={(event) => {
        if (deleting) {
          event.preventDefault();
          footer.current?.querySelector('button')?.focus();
        }
      }}>
        <DialogHeader title={title} description={description} />
        <form onSubmit={(event) => { event.preventDefault(); if (!deleting) void submit(); }}>
          {!deleting ? (
            <label className="flex flex-col gap-2 px-6 py-4 text-sm">
              {t('Folder name')}
              <input
                className="w-full rounded-lg border border-border-default-primary bg-surface-default-primary px-2 py-1"
                value={name}
                onChange={(event) => setName(event.target.value)}
                disabled={busy || settled}
                required
                dir="auto"
              />
            </label>
          ) : null}
          {error ? <p className="px-6 py-3 text-sm text-content-negative-primary" role="alert">{t(error)}</p> : null}
          <div ref={footer}>
            <DialogFooter>
              <Button type="button" variant="ghost" onClick={onClose} disabled={busy}>{t(settled ? 'Close' : 'Cancel')}</Button>
              {deleting ? (
                <Button type="button" variant="destructive" loading={busy} disabled={settled} onClick={() => void submit()}>{t('Move to Deleted Items')}</Button>
              ) : (
                <Button type="submit" variant="primary" loading={busy} disabled={settled || !name.trim() || name.trim() === initialName}>{t(edit.kind === 'create' ? 'Create folder' : 'Save')}</Button>
              )}
            </DialogFooter>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
