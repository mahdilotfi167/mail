import { useEffect, useMemo, useRef, useState } from 'react';
import type { Attachment, MailContent as MailContentValue } from '@/api/types';
import {
  getAttachmentBytes,
  loadRemoteImages,
  openExternalUrl,
} from '@/api/attachments';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';
import mailCss from './mail-content.css?inline';
import { prepareMail, type PreparedContent } from './pipeline';

export interface MailContentProps {
  accountId: string;
  messageId: string;
  content: MailContentValue;
  attachments: Attachment[];
  allowRemoteImages?: boolean;
  zoom?: number;
  originalColors?: boolean;
  theme: 'light' | 'dark';
  paper?: boolean;
  className?: string;
  onMailto?: (href: string) => void;
  onRequestRemoteImages?: () => void;
  onSelectionAsk?: (text: string) => void;
}

interface LinkTarget {
  href: string;
  host: string;
  shownHost?: string;
  text: string;
  anchor: HTMLAnchorElement;
}

interface ConfirmState extends LinkTarget {
  x: number;
  y: number;
}

interface MenuState extends LinkTarget {
  x: number;
  y: number;
}

function normalizeCid(value: string): string {
  return value.trim().replace(/^<|>$/g, '').toLowerCase();
}

function blobUrl(blob: Blob): string {
  if (typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') {
    return URL.createObjectURL(blob);
  }
  return 'blob:mail-content';
}

function findLink(event: Event): HTMLAnchorElement | null {
  const path = typeof event.composedPath === 'function' ? event.composedPath() : [];
  for (const node of path) {
    if (node instanceof HTMLAnchorElement) return node;
  }
  const target = event.target;
  return target instanceof Element ? target.closest('a[href]') : null;
}

/**
 * Renders sanitized mail into a Shadow DOM so the app's fonts, tokens,
 * selection, find-in-page and link handling all work on one surface.
 */
export function MailContent({
  accountId,
  messageId,
  content,
  attachments,
  allowRemoteImages = false,
  zoom = 1,
  originalColors = false,
  theme,
  paper = false,
  className,
  onMailto,
  onRequestRemoteImages,
  onSelectionAsk,
}: MailContentProps) {
  const { t } = useI18n();
  const hostRef = useRef<HTMLDivElement>(null);
  const shadowRef = useRef<ShadowRoot | null>(null);
  const propsRef = useRef({ onMailto, onRequestRemoteImages, onSelectionAsk });
  const [status, setStatus] = useState<LinkTarget | null>(null);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [copied, setCopied] = useState(false);
  const [selection, setSelection] = useState<{ text: string; x: number; y: number } | null>(null);

  propsRef.current = { onMailto, onRequestRemoteImages, onSelectionAsk };

  const prepared = useMemo<PreparedContent>(
    () => prepareMail({ html: content.html, text: content.text }, { theme, originalColors }),
    [content.html, content.text, theme, originalColors],
  );
  const simplified = content.simplified === true || prepared.simplified;

  // One shadow root per host; React never renders inside it.
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    if (!host.shadowRoot) {
      shadowRef.current = host.attachShadow({ mode: 'open' });
    } else {
      shadowRef.current = host.shadowRoot;
    }
  }, []);

  // Rebuild the content whenever the prepared fragment changes.
  useEffect(() => {
    const root = shadowRef.current;
    if (!root) return;
    root.replaceChildren();
    const style = document.createElement('style');
    style.textContent = mailCss;
    root.appendChild(style);

    const wrapper = document.createElement('div');
    wrapper.className = 'mail-root';
    wrapper.setAttribute('data-mail-design', prepared.design);
    if (paper) wrapper.setAttribute('data-mail-paper', 'true');
    wrapper.setAttribute('dir', 'auto');
    // Effects run twice under StrictMode; clone so the memoized fragment can
    // be reused instead of being consumed by the first append.
    wrapper.appendChild(prepared.fragment.cloneNode(true));
    root.appendChild(wrapper);
  }, [prepared, paper]);

  useEffect(() => {
    const host = hostRef.current;
    if (host) {
      host.style.fontSize = `${15 * zoom}px`;
      host.style.setProperty('--mail-zoom', String(zoom));
    }
  }, [zoom]);

  // Resolve `cid:` images (and allowed remote images) to blob URLs.
  useEffect(() => {
    const root = shadowRef.current;
    if (!root) return;
    let cancelled = false;
    const created: string[] = [];

    const byCid = new Map<string, Attachment>();
    for (const attachment of attachments) {
      if (attachment.contentId) byCid.set(normalizeCid(attachment.contentId), attachment);
    }

    for (const image of Array.from(root.querySelectorAll<HTMLImageElement>('img[data-mail-image="cid"]'))) {
      const cid = normalizeCid(image.getAttribute('data-cid') ?? '');
      const attachment = byCid.get(cid);
      if (!attachment) {
        image.remove();
        continue;
      }
      void getAttachmentBytes(accountId, messageId, attachment)
        .then((blob) => {
          if (cancelled) return;
          const url = blobUrl(blob);
          created.push(url);
          image.src = url;
        })
        .catch(() => image.remove());
    }

    const remoteImages = Array.from(root.querySelectorAll<HTMLImageElement>('img[data-mail-image="remote"]'));
    if (allowRemoteImages && remoteImages.length) {
      const urls = [...new Set(remoteImages.map((image) => image.getAttribute('data-remote-src') ?? '').filter(Boolean))];
      void loadRemoteImages(messageId, urls)
        .then((results) => {
          if (cancelled) return;
          const byUrl = new Map(results.map((result) => [result.url, result.dataUrl]));
          for (const image of remoteImages) {
            const url = image.getAttribute('data-remote-src') ?? '';
            const dataUrl = byUrl.get(url);
            if (dataUrl) image.src = dataUrl;
          }
        })
        .catch(() => { /* keep placeholders */ });
    }

    return () => {
      cancelled = true;
      for (const url of created) {
        if (url.startsWith('blob:') && typeof URL.revokeObjectURL === 'function') {
          URL.revokeObjectURL(url);
        }
      }
    };
  }, [prepared, attachments, allowRemoteImages, accountId, messageId]);

  // Link activation, hover status and context menu, delegated on the shadow.
  useEffect(() => {
    const root = shadowRef.current;
    if (!root) return;

    const describe = (anchor: HTMLAnchorElement): LinkTarget => ({
      anchor,
      href: anchor.getAttribute('href') ?? '',
      host: anchor.getAttribute('data-mail-domain') ?? '',
      shownHost: anchor.getAttribute('data-mail-deceptive') ?? undefined,
      text: anchor.textContent ?? '',
    });

    const activate = (event: Event) => {
      const anchor = findLink(event);
      if (!anchor) return;
      event.preventDefault();
      const href = anchor.getAttribute('href');
      if (!href) return;
      const lower = href.toLowerCase();
      if (lower.startsWith('mailto:')) {
        propsRef.current.onMailto?.(href);
        return;
      }
      if (lower.startsWith('tel:')) return;
      const target = describe(anchor);
      if (target.shownHost) {
        const mouse = event as MouseEvent;
        setConfirm({
          ...target,
          x: Number.isFinite(mouse.clientX) ? mouse.clientX : 24,
          y: Number.isFinite(mouse.clientY) ? mouse.clientY : 24,
        });
        return;
      }
      void openExternalUrl(href);
    };

    const onClick = (event: Event) => activate(event);
    const onAuxClick = (event: MouseEvent) => {
      if (event.button === 1) activate(event);
    };
    const onOver = (event: Event) => {
      const anchor = findLink(event);
      if (!anchor) return;
      setStatus(describe(anchor));
    };
    const onOut = (event: Event) => {
      const related = (event as MouseEvent).relatedTarget;
      if (related instanceof Node && root.host.contains(related)) return;
      setStatus(null);
    };
    const onContext = (event: MouseEvent) => {
      const anchor = findLink(event);
      if (!anchor) return;
      event.preventDefault();
      setMenu({ ...describe(anchor), x: event.clientX, y: event.clientY });
    };

    const onMouseDown = () => setSelection(null);
    const onSelection = () => {
      const current = window.getSelection();
      const text = current?.toString().trim() ?? '';
      if (!text || !propsRef.current.onSelectionAsk) {
        setSelection(null);
        return;
      }
      if (current?.anchorNode && current.anchorNode.getRootNode() !== root) {
        setSelection(null);
        return;
      }
      const range = current && current.rangeCount ? current.getRangeAt(0) : null;
      if (!range) {
        setSelection(null);
        return;
      }
      const rect = typeof range.getBoundingClientRect === 'function'
        ? range.getBoundingClientRect()
        : null;
      const host = hostRef.current?.getBoundingClientRect();
      setSelection({
        text,
        x: rect ? rect.left + rect.width / 2 : (host?.left ?? 0) + (host?.width ?? 0) / 2,
        y: rect ? rect.top - 8 : (host?.top ?? 0) + 40,
      });
    };

    root.addEventListener('click', onClick);
    root.addEventListener('auxclick', onAuxClick as EventListener);
    root.addEventListener('mouseover', onOver);
    root.addEventListener('mouseout', onOut);
    root.addEventListener('contextmenu', onContext as EventListener);
    root.addEventListener('mousedown', onMouseDown);
    root.addEventListener('mouseup', onSelection);
    root.addEventListener('keyup', onSelection);
    return () => {
      root.removeEventListener('click', onClick);
      root.removeEventListener('auxclick', onAuxClick as EventListener);
      root.removeEventListener('mouseover', onOver);
      root.removeEventListener('mouseout', onOut);
      root.removeEventListener('contextmenu', onContext as EventListener);
      root.removeEventListener('mousedown', onMouseDown);
      root.removeEventListener('mouseup', onSelection);
      root.removeEventListener('keyup', onSelection);
    };
  }, []);

  const copy = async (value: string) => {
    try {
      await navigator.clipboard?.writeText(value);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      /* ignore */
    }
    setMenu(null);
  };

  return (
    <div className={cn('relative min-w-0', className)} data-mail-simplified={simplified ? 'true' : undefined}>
      {simplified ? (
        <p
          className="mb-2 rounded-md border border-border-default-secondary bg-surface-default-secondary px-2.5 py-1.5 text-2xs text-content-default-secondary"
          role="status"
        >
          {t('This message was too complex to show with its formatting. Showing plain text.')}
        </p>
      ) : null}
      <div ref={hostRef} className="min-w-0" aria-label={t('Message content')} />
      {status ? (
        <div
          className="pointer-events-none fixed bottom-3 start-3 z-30 max-w-[420px] truncate rounded-md border border-border-default-secondary bg-surface-default-primary px-2.5 py-1.5 text-2xs text-content-default-secondary shadow-popover"
          dir="ltr"
          role="status"
        >
          <bdi>{status.host ? <><b className="font-bold">{status.host}</b> — {status.href}</> : status.href}</bdi>
        </div>
      ) : null}
      {confirm ? (
        <div
          role="alertdialog"
          aria-label={t('Open link')}
          className="fixed z-40 w-[340px] rounded-lg border border-border-default-secondary bg-surface-default-primary p-3 text-sm shadow-popover"
          style={{ left: Math.max(12, confirm.x), top: Math.max(12, confirm.y) }}
        >
          <p className="mb-2 text-content-default-primary">
            {t('This link goes to {real}, not {shown}.', {
              real: confirm.host,
              shown: confirm.shownHost ?? '',
            })}
          </p>
          <code className="mb-2 block max-h-16 overflow-auto break-all rounded bg-surface-default-secondary p-1.5 text-2xs" dir="ltr">
            {confirm.href}
          </code>
          <div className="flex justify-end gap-1">
            <button type="button" className="rounded-md px-2.5 py-1 text-content-default-secondary hover:bg-surface-hover" onClick={() => setConfirm(null)}>
              {t('Cancel')}
            </button>
            <button
              type="button"
              className="rounded-md bg-surface-brand-primary px-2.5 py-1 text-content-brand-on-primary"
              onClick={() => {
                void openExternalUrl(confirm.href);
                setConfirm(null);
              }}
            >
              {t('Open anyway')}
            </button>
          </div>
        </div>
      ) : null}
      {menu ? (
        <div
          role="menu"
          className="fixed z-40 w-48 rounded-lg border border-border-default-secondary bg-surface-default-primary p-1 text-sm shadow-popover"
          style={{ left: Math.max(12, menu.x), top: Math.max(12, menu.y) }}
        >
          <button
            type="button"
            role="menuitem"
            className="block w-full rounded px-2 py-1.5 text-start hover:bg-surface-hover"
            onClick={() => {
              if (menu.href.toLowerCase().startsWith('mailto:')) propsRef.current.onMailto?.(menu.href);
              else void openExternalUrl(menu.href);
              setMenu(null);
            }}
          >
            {t('Open')}
          </button>
          <button type="button" role="menuitem" className="block w-full rounded px-2 py-1.5 text-start hover:bg-surface-hover" onClick={() => void copy(menu.href)}>
            {t('Copy link address')}
          </button>
          <button type="button" role="menuitem" className="block w-full rounded px-2 py-1.5 text-start hover:bg-surface-hover" onClick={() => void copy(menu.text)}>
            {t('Copy text')}
          </button>
        </div>
      ) : null}
      {selection ? (
        <button
          type="button"
          className="fixed z-30 -translate-x-1/2 -translate-y-full rounded-full border border-border-ai bg-surface-ai-secondary px-2.5 py-1 text-2xs font-medium text-content-ai-primary shadow-popover"
          style={{ left: selection.x, top: selection.y }}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => {
            propsRef.current.onSelectionAsk?.(selection.text);
            setSelection(null);
          }}
        >
          {t('Ask AI about selection')}
        </button>
      ) : null}
      {copied ? (
        <div className="fixed bottom-3 end-3 z-30 rounded-md bg-surface-default-primary px-2 py-1 text-2xs text-content-default-secondary shadow-popover">
          {t('Copied')}
        </div>
      ) : null}
    </div>
  );
}
