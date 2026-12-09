import { useMemo, useRef } from 'react';
import type { MailBody } from '@/api/types';
import { detectDirection } from '@/i18n/direction';
import { cn } from '@/lib/utils';

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Defense in depth for browser mock bodies. The native core sanitizes HTML
 * before IPC; the frame still runs without scripts, forms, popups or
 * same-origin so a sanitizer bug cannot reach the app.
 */
function sanitizeHtml(html: string, allowRemoteImages: boolean): string {
  let output = html
    .replace(/<script[\s\S]*?<\/script>/gi, '')
    .replace(/<(iframe|object|embed|form|input|button|textarea|select|link|meta)[\s\S]*?>/gi, '')
    .replace(/\son\w+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
    .replace(/javascript:/gi, '');
  if (!allowRemoteImages) {
    output = output.replace(/<img\b[^>]*>/gi, '<span class="remote-image" role="img" aria-label="Hidden image">Image hidden</span>');
  }
  return output;
}

function paperVars(): { text: string; secondary: string; border: string } {
  if (typeof document === 'undefined') return { text: '#253035', secondary: '#587381', border: '#e4eaec' };
  const probe = document.createElement('div');
  probe.className = 'theme-paper';
  probe.style.position = 'absolute';
  probe.style.visibility = 'hidden';
  document.body.appendChild(probe);
  const computed = getComputedStyle(probe);
  const values = {
    text: computed.getPropertyValue('--content-default-primary').trim(),
    secondary: computed.getPropertyValue('--content-default-secondary').trim(),
    border: computed.getPropertyValue('--border-default-secondary').trim(),
  };
  probe.remove();
  return values;
}

function frameCss(mode: MailBody['mode'], allowRemoteImages: boolean): string {
  if (typeof document === 'undefined') return '';
  const root = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => root.getPropertyValue(name).trim() || fallback;
  const font = root.getPropertyValue('--font-content').trim() || 'sans-serif';
  const paper = paperVars();
  const dark = document.documentElement.classList.contains('dark');
  const adaptive = mode !== 'paper';
  const text = adaptive ? token('--content-default-primary', '#253035') : paper.text;
  const secondary = adaptive ? token('--content-default-secondary', '#587381') : paper.secondary;
  const link = adaptive ? token('--content-brand-primary', '#2569c8') : '#2569c8';
  const quoteBg = adaptive ? token('--surface-default-secondary', '#f2f5f6') : '#f2f5f6';
  const border = adaptive ? token('--border-default-secondary', '#e4eaec') : paper.border;
  const pageBg = mode === 'paper' ? token('--surface-reader-paper', '#ffffff') : 'transparent';
  return `
    :root { color-scheme: ${adaptive && dark ? 'dark' : 'light'}; }
    * { box-sizing: border-box; }
    html, body { margin: 0; padding: 0; background: ${pageBg}; }
    body {
      font-family: ${font};
      font-size: 15px;
      line-height: 1.6;
      color: ${text};
      overflow-wrap: anywhere;
      word-break: break-word;
      padding: ${mode === 'paper' ? '24px' : '4px 2px 12px'};
    }
    p, ul, ol, blockquote, table, h1, h2, h3, h4 { margin: 0 0 12px; }
    h1 { font-size: 22px; line-height: 1.3; font-weight: 700; }
    h2 { font-size: 19px; line-height: 1.3; font-weight: 700; }
    h3 { font-size: 16px; line-height: 1.35; font-weight: 700; }
    a { color: ${link}; text-decoration: underline; text-underline-offset: 2px; }
    a[href^="http"]::after { content: " ↗"; font-size: 0.8em; }
    blockquote {
      margin-inline: 0;
      padding: 8px 12px;
      border-inline-start: 3px solid ${border};
      background: ${quoteBg};
      border-radius: 6px;
      color: ${secondary};
    }
    details.quote { margin-top: 16px; }
    details.quote summary { cursor: pointer; color: ${secondary}; font-size: 12px; margin-bottom: 8px; }
    table { border-collapse: collapse; width: 100%; max-width: 100%; display: block; overflow-x: auto; }
    th, td { border: 1px solid ${border}; padding: 6px 8px; text-align: start; }
    th { background: ${quoteBg}; font-weight: 600; }
    img { max-width: 100%; height: auto; border-radius: 8px; }
    .remote-image {
      display: inline-flex; min-width: 140px; min-height: 60px; align-items: center; justify-content: center;
      border: 1px dashed ${border}; border-radius: 8px; color: ${secondary}; font-size: 12px;
    }
    .muted { color: ${secondary}; font-size: 12px; }
    .paper { background: ${pageBg}; color: ${text}; }
    .paper table { margin-top: 12px; }
    .signature { color: ${secondary}; }
  `;
}

export function MailBodyFrame({
  body,
  allowRemoteImages = false,
  zoom = 1,
  className,
  title = 'Message body',
}: {
  body: MailBody;
  allowRemoteImages?: boolean;
  zoom?: number;
  className?: string;
  title?: string;
}) {
  const ref = useRef<HTMLIFrameElement>(null);
  const srcDoc = useMemo(() => {
    const css = frameCss(body.mode, allowRemoteImages);
    const csp = `default-src 'none'; img-src ${allowRemoteImages ? 'https: data:' : 'data:'}; style-src 'unsafe-inline'; font-src 'none'; media-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'`;
    let content = '';
    if (body.mode === 'text' || (!body.html && body.text)) {
      const text = body.text ?? '';
      const [visible, ...quotedParts] = text.split(/\n(?=>)/);
      const quoted = quotedParts.join('\n');
      const paragraphs = (visible ?? '')
        .split(/\n{2,}/)
        .map((paragraph) => {
          const direction = detectDirection(paragraph);
          return `<p dir="${direction}">${escapeHtml(paragraph).replace(/\n/g, '<br>')}</p>`;
        })
        .join('');
      const quote = quoted
        ? `<details class="quote"><summary>Show quoted text</summary><blockquote dir="${detectDirection(quoted)}">${escapeHtml(quoted).replace(/\n/g, '<br>')}</blockquote></details>`
        : '';
      content = `${paragraphs}${quote}`;
    } else {
      content = sanitizeHtml(body.html ?? '', allowRemoteImages);
    }
    return `<!doctype html><html lang="en" dir="auto"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><style>${css}</style></head><body>${content}</body></html>`;
  }, [body, allowRemoteImages]);

  const height = useMemo(() => {
    if (body.mode === 'paper') return 620;
    if (body.html) return 520;
    const length = body.text?.length ?? 0;
    return Math.min(720, Math.max(240, Math.round((length / 80) * 26 + 100)));
  }, [body]);

  return (
    <iframe
      ref={ref}
      title={title}
      sandbox=""
      referrerPolicy="no-referrer"
      srcDoc={srcDoc}
      className={cn('w-full border-0 bg-transparent', className)}
      style={{ height, zoom }}
    />
  );
}
