import { useMemo, type ComponentProps, type ComponentType } from 'react';
import {
  Block,
  Streamdown,
  defaultComponents,
  type BlockProps,
  type Components,
  type ExtraProps,
  type LinkSafetyModalProps,
} from 'streamdown';
import { openExternalUrl } from '@/api/attachments';
import { useI18n } from '@/i18n/i18n';
import { directionEvidence, useLockedDirection, type Direction } from '@/i18n/direction';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader } from '@/components/ui/dialog';
import type { RefInfo } from '@/api/types';
import { CitationChip, MISSING_REF_LINK_PREFIX, REF_LINK_PREFIX, UnknownCitation, preprocessCitations } from './citation-chip';

type MarkdownNode = NonNullable<ExtraProps['node']>;

function directionText(node: MarkdownNode['children'][number]): string {
  if (node.type === 'text') return node.value;
  if (node.type !== 'element') return '';
  if (['ul', 'ol', 'pre', 'code', 'br'].includes(node.tagName)) return ' ';
  const text = node.children.map(directionText).join('');
  return node.tagName === 'p' ? `${text} ` : text;
}

function itemDirection(node?: MarkdownNode): Direction | undefined {
  if (!node) return;
  const evidence = directionEvidence(directionText(node));
  return evidence.letterCount ? evidence.direction : undefined;
}

function listItemDirection(node?: MarkdownNode): Direction | undefined {
  if (!node) return;
  const { direction, firstStrong } = directionEvidence(directionText(node));
  // A Persian opening stays RTL even when a long Latin name follows. A Latin
  // label followed by mostly Persian prose is still RTL.
  return firstStrong === 'rtl' ? 'rtl' : firstStrong ? direction : undefined;
}

function dominantDirection(
  nodes: MarkdownNode[],
  directionOf = itemDirection,
): Direction | undefined {
  let first: Direction | undefined;
  let balance = 0;
  for (const node of nodes) {
    const direction = directionOf(node);
    if (!direction) continue;
    first ??= direction;
    balance += direction === 'rtl' ? 1 : -1;
  }
  return balance === 0 ? first : balance > 0 ? 'rtl' : 'ltr';
}

function childElements(node: ExtraProps['node'], tagName: string): MarkdownNode[] {
  return (node?.children ?? []).filter(
    (child): child is MarkdownNode => child.type === 'element' && child.tagName === tagName,
  );
}

function listDirection(node: ExtraProps['node']): Direction | undefined {
  // Each direct item gets one vote; nested lists do not steer the parent's markers.
  return dominantDirection(childElements(node, 'li'), listItemDirection);
}

function tableDirection(node: ExtraProps['node']): Direction {
  // Headers set the column order before the body streams in. The body decides
  // only when the headers have no direction, such as numeric column labels.
  const cells = (section: string, cell: string) =>
    childElements(node, section)
      .flatMap((group) => childElements(group, 'tr'))
      .flatMap((row) => childElements(row, cell));
  return dominantDirection(cells('thead', 'th')) ?? dominantDirection(cells('tbody', 'td')) ?? 'ltr';
}

function cellDirection(node?: MarkdownNode): Direction | undefined {
  // Follow the opening text of the cell so a long Latin name does not flip a
  // Persian title. The table's column order stays independent.
  return node ? (directionEvidence(directionText(node)).firstStrong ?? undefined) : undefined;
}

const { th: TableHeaderCell, td: TableCell } = defaultComponents;

const COMPONENTS: Components = {
  p: ({ children, node: _node, ...props }) => (
    <p {...props} className="my-2 text-start leading-[1.65] first:mt-0 last:mb-0">
      {children}
    </p>
  ),
  ul: ({ children, node, ...props }) => (
    <ul
      {...props}
      dir={listDirection(node)}
      className="my-2 list-outside list-disc space-y-1 ps-6 text-start marker:text-content-default-secondary"
    >
      {children}
    </ul>
  ),
  ol: ({ children, node, ...props }) => (
    <ol
      {...props}
      dir={listDirection(node)}
      className="my-2 list-outside list-decimal space-y-1 ps-8 text-start marker:text-content-default-secondary"
    >
      {children}
    </ol>
  ),
  li: ({ children, dir, node, ...props }) => (
    <li {...props} className="ps-0.5 leading-[1.6]">
      {/* The marker stays on the list's start side, whatever the item's text is. */}
      <div dir={node ? listItemDirection(node) : dir} className="text-start">
        {children}
      </div>
    </li>
  ),
  h1: ({ children, node: _node, ...props }) => (
    <h1 {...props} className="mb-2 mt-4 text-start text-xl font-bold leading-snug">
      {children}
    </h1>
  ),
  h2: ({ children, node: _node, ...props }) => (
    <h2 {...props} className="mb-2 mt-4 text-start text-lg font-bold leading-snug">
      {children}
    </h2>
  ),
  h3: ({ children, node: _node, ...props }) => (
    <h3 {...props} className="mb-1.5 mt-3 text-start text-base font-bold leading-snug">
      {children}
    </h3>
  ),
  blockquote: ({ children, node: _node, ...props }) => (
    <blockquote
      {...props}
      className="my-3 border-s-[3px] border-border-default-primary ps-3.5 text-content-default-secondary"
    >
      {children}
    </blockquote>
  ),
  pre: ({ children, node: _node, ...props }) => (
    <pre
      {...props}
      dir="ltr"
      className="my-3 overflow-x-auto rounded-xl border border-border-default-secondary bg-surface-default-secondary p-3 text-start font-mono text-sm leading-relaxed"
    >
      {children}
    </pre>
  ),
  inlineCode: ({ children, node: _node, ...props }) => (
    <code
      {...props}
      dir="ltr"
      className="rounded border border-border-default-secondary bg-surface-default-secondary px-1.5 py-0.5 font-mono"
    >
      {children}
    </code>
  ),
  table: ({ children, node, ...props }) => {
    const dir = tableDirection(node);
    return (
      <div dir={dir} className="my-3 w-full overflow-x-auto rounded-xl border border-border-default-secondary">
        <table {...props} dir={dir} className="w-full border-collapse text-sm">
          {children}
        </table>
      </div>
    );
  },
  th: ({ node, ...props }) => <TableHeaderCell {...props} dir={cellDirection(node)} />,
  td: ({ node, ...props }) => <TableCell {...props} dir={cellDirection(node)} />,
};

function DirectionalBlock(props: BlockProps) {
  const direction = useLockedDirection(props.content, props.isIncomplete);
  const codeBlock = /^\s*(?:```|~~~)/.test(props.content);
  return <Block {...props} dir={codeBlock ? 'ltr' : props.isIncomplete ? direction : props.dir} />;
}

function LinkSafetyDialog({ isOpen, onClose, url }: LinkSafetyModalProps) {
  const { t } = useI18n();
  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogContent width={400}>
        <DialogHeader
          title={t('Open external link?')}
          description={t('This link opens in your browser, outside the app.')}
          closeLabel={t('Close')}
          onClose={onClose}
        />
        <div className="px-6 py-4">
          <div
            dir="ltr"
            className="max-h-24 overflow-y-auto break-all rounded-lg border border-border-default-secondary bg-surface-default-secondary px-3 py-2 text-start font-mono text-2xs leading-relaxed text-content-default-secondary"
          >
            {url}
          </div>
          <div className="mt-4 flex items-center justify-end gap-2">
            <Button type="button" variant="ghost" onClick={onClose}>
              {t('Stay here')}
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => {
                // The native validator allows only http and https links.
                void openExternalUrl(url);
                onClose();
              }}
            >
              {t('Open link')}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

export function Markdown({
  children,
  streaming = false,
  className,
  refs,
}: {
  children: string;
  streaming?: boolean;
  className?: string;
  refs?: Record<string, RefInfo>;
}) {
  const { t } = useI18n();
  const { text } = useMemo(() => preprocessCitations(children, refs, streaming), [children, refs, streaming]);

  // Every link asks first. The dialog opens it through the app, never through
  // the webview, so the native validator decides what is allowed.
  const linkSafety = useMemo(
    () => ({
      enabled: true,
      renderModal: (props: LinkSafetyModalProps) => <LinkSafetyDialog {...props} />,
    }),
    [],
  );

  const components = useMemo<Components>(() => {
    const DefaultAnchor = defaultComponents.a as ComponentType<ComponentProps<'a'>>;
    return {
      ...COMPONENTS,
      a: ({ href, children: linkChildren, node: _node, ...props }: ComponentProps<'a'> & ExtraProps) => {
        if (href?.startsWith(REF_LINK_PREFIX)) {
          const refId = decodeURIComponent(href.slice(REF_LINK_PREFIX.length));
          const info = refs?.[refId];
          if (info) return <CitationChip refId={refId} info={info} />;
          return <UnknownCitation refId={refId} />;
        }
        if (href?.startsWith(MISSING_REF_LINK_PREFIX)) {
          const refId = decodeURIComponent(href.slice(MISSING_REF_LINK_PREFIX.length));
          return <UnknownCitation refId={refId} />;
        }
        return <DefaultAnchor href={href} {...props}>{linkChildren}</DefaultAnchor>;
      },
    };
  }, [refs]);

  return (
    <Streamdown
      mode={streaming ? 'streaming' : 'static'}
      dir="auto"
      BlockComponent={DirectionalBlock}
      skipHtml
      disallowedElements={['img']}
      controls={false}
      lineNumbers={false}
      components={components}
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
      {text}
    </Streamdown>
  );
}
