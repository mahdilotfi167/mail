import type { ComposerDraft } from '@/api/types';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Composer } from './composer';

export function ComposerDialog({ initial, onClose }: { initial: ComposerDraft; onClose: () => void }) {
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent width={760} className="p-0" onOpenAutoFocus={(event) => event.preventDefault()}>
        <div className="h-[min(680px,calc(100vh-96px))]">
          <Composer initial={initial} onClose={onClose} />
        </div>
      </DialogContent>
    </Dialog>
  );
}
