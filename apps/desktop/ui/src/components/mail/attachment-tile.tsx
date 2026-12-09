import { useState } from 'react';
import {
  AlertTriangle,
  Archive,
  CalendarDays,
  Download,
  ExternalLink,
  File,
  FileImage,
  FileSpreadsheet,
  FileText,
  MoreHorizontal,
  Sparkles,
} from 'lucide-react';
import type { Attachment } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { cn } from '@/lib/utils';

type BadgeTone = 'red' | 'green' | 'blue' | 'amber' | 'brand' | 'gray';

const TONES: Record<BadgeTone, string> = {
  red: 'bg-cat-red-tint text-cat-red-text',
  green: 'bg-cat-green-tint text-cat-green-text',
  blue: 'bg-cat-blue-tint text-cat-blue-text',
  amber: 'bg-cat-orange-tint text-cat-orange-text',
  brand: 'bg-surface-brand-secondary text-content-brand-primary',
  gray: 'bg-surface-default-secondary text-content-default-secondary',
};

export function attachmentTone(attachment: Attachment): BadgeTone {
  const name = attachment.name.toLowerCase();
  if (attachment.kind === 'calendar' || name.endsWith('.ics')) return 'brand';
  if (attachment.kind === 'archive' || /\.(zip|rar|7z|tar|gz)$/.test(name)) return 'amber';
  if (attachment.kind === 'image') return 'green';
  if (/\.(pdf)$/.test(name)) return 'red';
  if (/\.(xlsx?|csv|ods)$/.test(name)) return 'green';
  if (/\.(docx?|odt|rtf|txt|md|pptx?|odp)$/.test(name)) return 'blue';
  return 'gray';
}

function iconFor(attachment: Attachment) {
  if (attachment.kind === 'image') return FileImage;
  if (attachment.kind === 'calendar') return CalendarDays;
  if (attachment.kind === 'archive') return Archive;
  if (/\.(xlsx?|csv|ods)$/i.test(attachment.name)) return FileSpreadsheet;
  if (/\.(pdf|docx?|txt|md|odt)$/i.test(attachment.name)) return FileText;
  return File;
}

export function middleTruncate(name: string, max = 30): string {
  if (name.length <= max) return name;
  const dot = name.lastIndexOf('.');
  const extension = dot > 0 ? name.slice(dot) : '';
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const keep = Math.max(6, max - extension.length - 1);
  const head = Math.ceil(keep / 2);
  const tail = Math.floor(keep / 2);
  return `${stem.slice(0, head)}…${stem.slice(-tail)}${extension}`;
}

export function AttachmentTile({
  attachment,
  onOpen,
  onSave,
  onAskAi,
  className,
}: {
  attachment: Attachment;
  onOpen?: (attachment: Attachment) => void;
  onSave?: (attachment: Attachment) => void;
  onAskAi?: (attachment: Attachment) => void;
  className?: string;
}) {
  const { t, fileSize } = useI18n();
  const [confirm, setConfirm] = useState(false);
  const Icon = iconFor(attachment);
  const tone = attachmentTone(attachment);

  const attemptOpen = () => {
    if (attachment.dangerous) setConfirm(true);
    else onOpen?.(attachment);
  };

  return (
    <>
      <div
        className={cn(
          'group flex h-14 w-[232px] shrink-0 items-center gap-2.5 rounded-lg border border-border-default-secondary bg-surface-default-primary px-2.5 hover:bg-surface-hover',
          attachment.dangerous && 'border-content-warning-primary/50',
          className,
        )}
      >
        <span className={cn('flex size-9 shrink-0 items-center justify-center rounded-lg', TONES[tone])}>
          <Icon className="size-[18px]" aria-hidden="true" />
        </span>
        <button type="button" onClick={attemptOpen} className="min-w-0 flex-1 text-start" aria-label={attachment.name} title={attachment.name}>
          <span className="flex items-center gap-1">
            {attachment.dangerous ? <AlertTriangle className="size-3 shrink-0 text-content-warning-primary" aria-hidden="true" /> : null}
            <span className="block truncate text-sm font-medium text-content-default-primary">{middleTruncate(attachment.name)}</span>
          </span>
          <span className="block text-2xs text-content-default-secondary">{fileSize(attachment.size)}</span>
        </button>
        <div className="flex shrink-0 items-center opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
          <button type="button" aria-label={t('Save')} onClick={() => onSave?.(attachment)} className="flex size-7 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary">
            <Download className="size-3.5" />
          </button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" aria-label={t('More')} className="flex size-7 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-default-secondary hover:text-content-default-primary">
                <MoreHorizontal className="size-4" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-44">
              <DropdownMenuItem icon={<ExternalLink />} onSelect={attemptOpen}>{t('Open')}</DropdownMenuItem>
              <DropdownMenuItem icon={<Download />} onSelect={() => onSave?.(attachment)}>{t('Save')}</DropdownMenuItem>
              <DropdownMenuItem icon={<Sparkles />} onSelect={() => onAskAi?.(attachment)}>{t('Ask AI')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      <Dialog open={confirm} onOpenChange={setConfirm}>
        <DialogContent width={440}>
          <DialogHeader
            title={t('Open anyway')}
            description={t('This attachment type can run code on your computer. Only open it if you trust the sender.')}
            onClose={() => setConfirm(false)}
            closeLabel={t('Close')}
          />
          <DialogFooter>
            <Button variant="secondary" onClick={() => setConfirm(false)}>{t('Cancel')}</Button>
            <Button variant="destructive" onClick={() => { setConfirm(false); onOpen?.(attachment); }}>{t('Open')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
