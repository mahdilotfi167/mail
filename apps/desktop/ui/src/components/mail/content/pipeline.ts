/**
 * Ordered DOM passes over an inert fragment. Every pass is pure DOM work, so it
 * can be tested without React or a shadow root.
 */
import { applyDirection } from './direction';
import { adaptColors, classifyMail, type MailDesign } from './colors';
import { purifyMail } from './sanitize';
import { plainTextToFragment, htmlToPlainTextFallback } from './plain-text';
import { scanHtmlShape } from './limits';

export interface PipelineOptions {
  theme: 'light' | 'dark';
  originalColors: boolean;
}

export interface PreparedContent {
  fragment: DocumentFragment;
  design: MailDesign;
  /** Content-IDs referenced by `cid:` images, normalized. */
  cids: string[];
  /** Remote image URLs moved out of `src`. */
  remoteImages: string[];
  /** True when the reader fell back to plain text before drawing the body. */
  simplified: boolean;
}

/**
 * Prepares mail for the shadow root.
 *
 * The native sanitizer already flattened over-limit bodies, but the same limits
 * are checked again here so a bypassed or different input cannot reach
 * DOMPurify. Any failure, including a DOMPurify DOM error, falls back to the
 * plain-text path instead of throwing during render.
 */
export function prepareMail(
  input: { html?: string; text?: string },
  options: PipelineOptions,
): PreparedContent {
  const text = input.text ?? '';
  const html = input.html?.trim() ? input.html : '';

  try {
    if (html && scanHtmlShape(html).overLimit) {
      return preparePlain(text || htmlToPlainTextFallback(html), options, true);
    }
    if (html) return prepareRich(html, options, false);
    return preparePlain(text, options, false);
  } catch {
    try {
      return preparePlain(text || htmlToPlainTextFallback(html), options, true);
    } catch {
      // Last resort: build paragraphs from text nodes only, without DOMPurify.
      return emergencyPlain(text);
    }
  }
}

function preparePlain(text: string, options: PipelineOptions, simplified: boolean): PreparedContent {
  return prepareFragment(plainTextToFragment(text), options, simplified);
}

function prepareRich(html: string, options: PipelineOptions, simplified: boolean): PreparedContent {
  return prepareFragment(purifyMail(html), options, simplified);
}

function prepareFragment(fragment: DocumentFragment, options: PipelineOptions, simplified: boolean): PreparedContent {
  const wrapper = document.createElement('div');
  wrapper.appendChild(fragment);

  normalizeFonts(wrapper);
  applyDirection(wrapper);
  rewriteImages(wrapper);
  annotateLinks(wrapper);
  fitWideContent(wrapper);

  const design = classifyMail(wrapper);
  adaptColors(wrapper, { theme: options.theme, design, original: options.originalColors });

  const cids: string[] = [];
  const remoteImages: string[] = [];
  for (const image of Array.from(wrapper.querySelectorAll<HTMLImageElement>('img[data-cid], img[data-remote-src]'))) {
    const cid = image.getAttribute('data-cid')?.trim().toLowerCase();
    if (cid) cids.push(cid.replace(/^<|>$/g, ''));
    const remote = image.getAttribute('data-remote-src');
    if (remote) remoteImages.push(remote);
  }

  const output = document.createDocumentFragment();
  while (wrapper.firstChild) output.appendChild(wrapper.firstChild);
  return {
    fragment: output,
    design,
    cids: [...new Set(cids)],
    remoteImages: [...new Set(remoteImages)],
    simplified,
  };
}

function emergencyPlain(text: string): PreparedContent {
  const fragment = document.createDocumentFragment();
  for (const paragraph of text.split(/\n{2,}/)) {
    if (!paragraph.trim()) continue;
    const element = document.createElement('p');
    element.textContent = paragraph;
    fragment.appendChild(element);
  }
  return { fragment, design: 'plain', cids: [], remoteImages: [], simplified: true };
}

const MONO_FAMILY = /monospace|consolas|courier|menlo|monaco|source code|jetbrains|lucida console/i;

/** Drops sender fonts and clamps sizes so mail matches the app's type scale. */
export function normalizeFonts(root: ParentNode): void {
  for (const element of Array.from(root.querySelectorAll<HTMLElement>('[style]'))) {
    const family = element.style.fontFamily;
    if (family) {
      if (MONO_FAMILY.test(family)) element.style.fontFamily = 'var(--font-mono)';
      else element.style.removeProperty('font-family');
    }

    const size = convertToPx(element.style.fontSize);
    if (size !== null) {
      const clamped = Math.max(12, Math.min(22, Math.round(size)));
      element.style.fontSize = `calc(${clamped}px * var(--mail-zoom, 1))`;
    }

    const lineHeight = element.style.lineHeight;
    if (lineHeight) {
      const numeric = Number.parseFloat(lineHeight);
      if (Number.isFinite(numeric) && !lineHeight.includes('px') && numeric < 1.2) {
        element.style.removeProperty('line-height');
      } else if (lineHeight.endsWith('px') && numeric < 16) {
        element.style.removeProperty('line-height');
      }
    }

    if (!element.getAttribute('style')?.trim()) element.removeAttribute('style');
  }
}

function convertToPx(value: string): number | null {
  const match = /^(-?\d+(?:\.\d+)?)(px|pt|em|rem)?$/.exec(value.trim().toLowerCase());
  if (!match) return null;
  const number = Number(match[1]);
  if (!Number.isFinite(number)) return null;
  switch (match[2]) {
    case 'pt':
      return number * (4 / 3);
    case 'em':
    case 'rem':
      return number * 15;
    default:
      return number;
  }
}

/** Marks inline and remote images for the async loader. */
export function rewriteImages(root: ParentNode): void {
  for (const image of Array.from(root.querySelectorAll<HTMLImageElement>('img'))) {
    const cid = image.getAttribute('data-cid');
    if (cid) {
      image.setAttribute('data-cid', cid.trim().replace(/^<|>$/g, ''));
      image.setAttribute('data-mail-image', 'cid');
      image.removeAttribute('src');
      continue;
    }
    const remote = image.getAttribute('data-remote-src');
    if (remote) {
      image.setAttribute('data-mail-image', 'remote');
      image.removeAttribute('src');
      if (!image.getAttribute('width')) image.setAttribute('width', '160');
      if (!image.getAttribute('height')) image.setAttribute('height', '120');
      continue;
    }
    if (!image.getAttribute('src')?.startsWith('data:image/')) {
      image.remove();
    } else {
      image.setAttribute('data-mail-image', 'inline');
    }
  }
}

/** Adds domain metadata and a deception flag to external links. */
export function annotateLinks(root: ParentNode): void {
  for (const anchor of Array.from(root.querySelectorAll<HTMLAnchorElement>('a[href]'))) {
    const href = anchor.getAttribute('href')?.trim() ?? '';
    const lower = href.toLowerCase();
    if (lower.startsWith('mailto:') || lower.startsWith('tel:')) {
      anchor.setAttribute('data-mail-link', 'internal');
      continue;
    }
    let url: URL;
    try {
      url = new URL(href);
    } catch {
      anchor.removeAttribute('href');
      continue;
    }
    if (url.protocol !== 'http:' && url.protocol !== 'https:') {
      anchor.removeAttribute('href');
      continue;
    }
    const host = normalizeHost(url.host);
    anchor.setAttribute('data-mail-link', 'external');
    anchor.setAttribute('data-mail-domain', host);
    anchor.setAttribute('title', `${url.host}${url.pathname === '/' ? '' : url.pathname}`);

    const shown = extractShownHost(anchor.textContent ?? '');
    if (shown && shown !== host) {
      anchor.setAttribute('data-mail-deceptive', shown);
    }
  }
}

function normalizeHost(host: string): string {
  return host.toLowerCase().replace(/^www\./, '');
}

function extractShownHost(text: string): string | null {
  const match = /(?:https?:\/\/|www\.)([^\s/<>"']+)/i.exec(text);
  if (!match) return null;
  return normalizeHost((match[1] ?? '').replace(/[.,;:!?)]+$/, ''));
}

/** Wraps tables so wide layouts scroll instead of widening the page. */
export function fitWideContent(root: ParentNode): void {
  for (const table of Array.from(root.querySelectorAll('table'))) {
    if (table.parentElement?.classList.contains('mail-table-scroll')) continue;
    const wrapper = document.createElement('div');
    wrapper.className = 'mail-table-scroll';
    wrapper.setAttribute('data-mail-table', 'true');
    table.replaceWith(wrapper);
    wrapper.appendChild(table);
  }
  for (const image of Array.from(root.querySelectorAll<HTMLImageElement>('img'))) {
    image.style.removeProperty('position');
  }
}
