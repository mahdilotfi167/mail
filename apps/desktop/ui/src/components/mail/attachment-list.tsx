import { useEffect, useMemo, useState } from 'react';
import { ChevronLeft, ChevronRight, Download, ExternalLink, Sparkles } from 'lucide-react';
import type { Attachment } from '@/api/types';
import {
  getAttachmentBytes,
  openAttachment,
  saveAttachment,
  saveAttachments,
} from '@/api/attachments';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader } from '@/components/ui/dialog';
import { AttachmentTile } from './attachment-tile';
import { cn } from '@/lib/utils';

function objectUrl(blob: Blob): string {
  if (typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') return URL.createObjectURL(blob);
  return 'blob:attachment';
}

/** Attachments for one message: inline images are filtered out by the body. */
export function AttachmentList({
  accountId,
  messageId,
  attachments,
  onAskAi,
  onToast,
}: {
  accountId: string;
  messageId: string;
  attachments: Attachment[];
  onAskAi?: (attachment: Attachment) => void;
  onToast?: (message: string) => void;
}) {
  const { t, number } = useI18n();
  const visible = useMemo(() => attachments.filter((attachment) => !attachment.inline), [attachments]);
  const images = visible.filter((attachment) => attachment.kind === 'image');
  const files = visible.filter((attachment) => attachment.kind !== 'image');
  const [lightbox, setLightbox] = useState<number | null>(null);

  if (!visible.length) return null;

  const save = (attachment: Attachment) => {
    void saveAttachment(accountId, messageId, attachment)
      .then((path) => onToast?.(path ? t('Saved') : t('Cancel')))
      .catch(() => onToast?.(t('Something went wrong.')));
  };
  const open = (attachment: Attachment) => {
    void openAttachment(accountId, messageId, attachment, attachment.dangerous)
      .catch(() => onToast?.(t('Something went wrong.')));
  };
  const saveAll = () => {
    void saveAttachments(accountId, messageId, visible)
      .then((paths) => onToast?.(paths.length ? t('Saved') : t('Cancel')))
      .catch(() => onToast?.(t('Something went wrong.')));
  };

  return (
    <section aria-label={t('Attachments')} className="mt-3" data-mail-attachments="true">
      <div className="mb-1.5 flex items-center gap-2">
        <h3 className="text-xs font-medium text-content-default-secondary">
          {t('Attachments')} <span>({number(visible.length)})</span>
        </h3>
        <div className="ms-auto flex items-center gap-1">
          <Button variant="ghost" size="sm" onClick={saveAll}><Download className="size-3.5" /> {t('Save all')}</Button>
          {onAskAi ? (
            <Button variant="ghost" size="sm" onClick={() => onAskAi(visible[0]!)}>
              <Sparkles className="size-3.5" /> {t('Ask AI about attachments')}
            </Button>
          ) : null}
        </div>
      </div>

      {images.length ? (
        <div className="mb-2 flex flex-wrap gap-1.5">
          {images.map((attachment, index) => (
            <ImageThumb
              key={attachment.id}
              accountId={accountId}
              messageId={messageId}
              attachment={attachment}
              onOpen={() => setLightbox(index)}
            />
          ))}
        </div>
      ) : null}

      {files.length ? (
        <div className="flex flex-wrap gap-2">
          {files.map((attachment) => (
            <AttachmentTile
              key={attachment.id}
              attachment={attachment}
              onOpen={open}
              onSave={save}
              onAskAi={onAskAi}
            />
          ))}
        </div>
      ) : null}

      {lightbox !== null ? (
        <ImageLightbox
          accountId={accountId}
          messageId={messageId}
          images={images}
          index={lightbox}
          onIndex={setLightbox}
          onClose={() => setLightbox(null)}
          onSave={save}
          onOpen={open}
        />
      ) : null}
    </section>
  );
}

function ImageThumb({
  accountId,
  messageId,
  attachment,
  onOpen,
}: {
  accountId: string;
  messageId: string;
  attachment: Attachment;
  onOpen: () => void;
}) {
  const { t } = useI18n();
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    let created: string | null = null;
    void getAttachmentBytes(accountId, messageId, attachment)
      .then((blob) => {
        if (cancelled) return;
        created = objectUrl(blob);
        setSrc(created);
      })
      .catch(() => setFailed(true));
    return () => {
      cancelled = true;
      if (created && created.startsWith('blob:') && typeof URL.revokeObjectURL === 'function') {
        URL.revokeObjectURL(created);
      }
    };
  }, [accountId, messageId, attachment]);

  return (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`${t('Open')} ${attachment.name}`}
      className="group relative size-24 overflow-hidden rounded-lg border border-border-default-secondary bg-surface-default-secondary"
    >
      {src && !failed ? (
        <img src={src} alt={attachment.name} className="size-full object-cover" />
      ) : (
        <span className="flex size-full items-center justify-center text-2xs text-content-default-secondary">
          {failed ? t('Something went wrong.') : attachment.name}
        </span>
      )}
      <span className="absolute inset-x-0 bottom-0 truncate bg-black/55 px-1.5 py-0.5 text-2xs text-white opacity-0 transition-opacity group-hover:opacity-100">
        {attachment.name}
      </span>
    </button>
  );
}

function ImageLightbox({
  accountId,
  messageId,
  images,
  index,
  onIndex,
  onClose,
  onSave,
  onOpen,
}: {
  accountId: string;
  messageId: string;
  images: Attachment[];
  index: number;
  onIndex: (index: number) => void;
  onClose: () => void;
  onSave: (attachment: Attachment) => void;
  onOpen: (attachment: Attachment) => void;
}) {
  const { t } = useI18n();
  const attachment = images[index];
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    if (!attachment) return;
    let cancelled = false;
    let created: string | null = null;
    setSrc(null);
    void getAttachmentBytes(accountId, messageId, attachment)
      .then((blob) => {
        if (cancelled) return;
        created = objectUrl(blob);
        setSrc(created);
      })
      .catch(() => setSrc(null));
    return () => {
      cancelled = true;
      if (created && created.startsWith('blob:') && typeof URL.revokeObjectURL === 'function') {
        URL.revokeObjectURL(created);
      }
    };
  }, [accountId, messageId, attachment]);

  if (!attachment) return null;

  return (
    <Dialog open onOpenChange={(open) => { if (!open) onClose(); }}>
      <DialogContent width={880}>
        <DialogHeader title={attachment.name} onClose={onClose} closeLabel={t('Close')} />
        <div className="relative flex max-h-[70vh] items-center justify-center overflow-hidden rounded-lg bg-surface-default-secondary">
          <img src={src ?? undefined} alt={attachment.name} className="max-h-[70vh] max-w-full object-contain" />
          {images.length > 1 ? (
            <>
              <button type="button" aria-label={t('Previous')} className="absolute start-2 flex size-8 items-center justify-center rounded-full bg-surface-default-primary/90 text-content-default-primary shadow-popover" onClick={() => onIndex((index - 1 + images.length) % images.length)}>
                <ChevronLeft data-mirror-rtl />
              </button>
              <button type="button" aria-label={t('Next')} className="absolute end-2 flex size-8 items-center justify-center rounded-full bg-surface-default-primary/90 text-content-default-primary shadow-popover" onClick={() => onIndex((index + 1) % images.length)}>
                <ChevronRight data-mirror-rtl />
              </button>
            </>
          ) : null}
        </div>
        <div className={cn('mt-3 flex items-center justify-between gap-2')}>
          <span className="text-2xs text-content-default-secondary">{index + 1} / {images.length}</span>
          <div className="flex gap-1">
            <Button variant="secondary" size="sm" onClick={() => onSave(attachment)}><Download className="size-3.5" /> {t('Save')}</Button>
            <Button variant="secondary" size="sm" onClick={() => onOpen(attachment)}><ExternalLink className="size-3.5" /> {t('Open')}</Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
