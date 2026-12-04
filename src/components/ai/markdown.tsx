import { ExternalLink } from 'lucide-react';
import { useMemo } from 'react';
import {
  Streamdown,
  type Components,
  type LinkSafetyModalProps,
} from 'streamdown';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '@/components/ui/dialog';

const MARKDOWN_COMPONENTS: Components = {
  p: ({ children, ...props }) => (
    <p
      {...props}
      className="my-2 text-start leading-[1.65] first:mt-0 last:mb-0"
    >
      {children}
    </p>
  ),
  ul: ({ children, ...props }) => (
    <ul
      {...props}
      className="my-2 ms-5 list-disc space-y-1 ps-1 text-start marker:text-content-default-secondary"
    >
      {children}
    </ul>
  ),
  ol: ({ children, ...props }) => (
    <ol
      {...props}
      className="my-2 ms-5 list-decimal space-y-1 ps-1 text-start marker:text-content-default-secondary"
    >
      {children}
    </ol>
  ),
  li: ({ children, ...props }) => (
    <li {...props} className="ps-0.5 leading-[1.6]">
      {children}
    </li>
  ),
  h1: ({ children, ...props }) => (
    <h1 {...props} className="mt-4 mb-2 text-start text-xl font-bold leading-snug">
      {children}
    </h1>
  ),
  h2: ({ children, ...props }) => (
    <h2 {...props} className="mt-4 mb-2 text-start text-lg font-bold leading-snug">
      {children}
    </h2>
  ),
  h3: ({ children, ...props }) => (
    <h3 {...props} className="mt-3 mb-1.5 text-start text-base font-bold leading-snug">
      {children}
    </h3>
  ),
  blockquote: ({ children, ...props }) => (
    <blockquote
      {...props}
      className="my-3 border-s-[3px] border-border-default-primary ps-3.5 text-content-default-secondary"
    >
      {children}
    </blockquote>
  ),
  pre: ({ children, ...props }) => (
    <pre
      {...props}
      dir="ltr"
      className="my-3 overflow-x-auto rounded-xl border border-border-default-secondary bg-surface-default-secondary p-3 text-start font-mono text-[13px] leading-relaxed"
    >
      {children}
    </pre>
  ),
  inlineCode: ({ children, ...props }) => (
    <code
      {...props}
      dir="ltr"
      className="rounded border border-border-default-secondary bg-surface-default-secondary px-1.5 py-0.5 font-mono text-[0.85em]"
    >
      {children}
    </code>
  ),
  table: ({ children, ...props }) => (
    <div className="my-3 w-full overflow-x-auto rounded-xl border border-border-default-secondary">
      <table {...props} className="w-full border-collapse text-[13px]">
        {children}
      </table>
    </div>
  ),
};

function LinkSafetyDialog({
  isOpen,
  onClose,
  onConfirm,
  url,
}: LinkSafetyModalProps) {
  const { t, dir } = useI18n();
  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogContent showClose={false} className="max-w-sm">
        <div className="flex size-10 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
          <ExternalLink className="size-5" aria-hidden="true" />
        </div>
        <DialogTitle className="mt-4">
          {t('Open external link?')}
        </DialogTitle>
        <DialogDescription>
          {t('You are about to leave the extension and open this link in a new tab.')}
        </DialogDescription>
        <div
          dir="ltr"
          className="mt-3 max-h-24 overflow-y-auto rounded-lg border border-border-default-secondary bg-surface-default-secondary px-3 py-2 text-start font-mono text-[11px] leading-relaxed text-content-default-secondary"
        >
          {url}
        </div>
        <div className="mt-5 flex flex-row-reverse items-center gap-2">
          <Button
            type="button"
            variant="primary"
            onClick={() => {
              onConfirm();
              onClose();
            }}
          >
            {t('Open link')}
          </Button>
          <Button type="button" variant="ghost" onClick={onClose}>
            {t('Stay here')}
          </Button>
        </div>
        <span className="sr-only" dir={dir}>
          {t('Link safety')}
        </span>
      </DialogContent>
    </Dialog>
  );
}

export function Markdown({
  children,
  streaming = false,
  className,
}: {
  children: string;
  streaming?: boolean;
  className?: string;
}) {
  const { t } = useI18n();

  const linkSafety = useMemo(
    () => ({
      enabled: true,
      renderModal: (props: LinkSafetyModalProps) => (
        <LinkSafetyDialog {...props} />
      ),
    }),
    [],
  );

  return (
    <>
      <Streamdown
        mode={streaming ? 'streaming' : 'static'}
        dir="auto"
        skipHtml
        disallowedElements={['img']}
        controls={false}
        lineNumbers={false}
        components={MARKDOWN_COMPONENTS}
        linkSafety={linkSafety}
        className={`agent-markdown ${className ?? ''}`}
        translations={{
          copied: t('Copied'),
          copyCode: t('Copy'),
          copyLink: t('Copy'),
          externalLinkWarning: t('Open external link?'),
          openExternalLink: t('Open link'),
          openLink: t('Open link'),
          close: t('Close'),
        }}
        data-streaming={streaming ? 'true' : 'false'}
      >
        {children}
      </Streamdown>
    </>
  );
}
