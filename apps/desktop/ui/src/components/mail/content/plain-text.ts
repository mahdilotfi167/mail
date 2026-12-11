import { detectDirection } from '@/i18n/direction';
import { MAX_LINKIFY_CHARS } from './limits';

const MAX_EMAIL_LOCAL = 64;
const MAX_EMAIL_DOMAIN = 255;

const ENTITY_PATTERN = /&(nbsp|amp|lt|gt|quot|apos|#39);/g;
const ENTITIES: Record<string, string> = {
  nbsp: ' ',
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  '#39': "'",
};

const BLOCK_TAGS = new Set([
  'address', 'article', 'aside', 'blockquote', 'caption', 'center', 'dd', 'div', 'dl', 'dt',
  'figcaption', 'figure', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hr', 'li',
  'main', 'nav', 'ol', 'p', 'pre', 'section', 'table', 'tbody', 'tfoot', 'thead', 'tr', 'ul',
]);

const SKIP_TEXT_TAGS = new Set([
  'applet', 'audio', 'canvas', 'embed', 'frame', 'frameset', 'head', 'iframe', 'math', 'noframes',
  'noscript', 'object', 'script', 'source', 'style', 'svg', 'template', 'title', 'track', 'video',
  'xml',
]);

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function decodeEntities(value: string): string {
  return value.replace(ENTITY_PATTERN, (_, name: string) => ENTITIES[name] ?? _);
}

interface LinkSegment {
  text: string;
  href?: string;
}

/**
 * Converts plain mail text into the same HTML shape the rich pipeline uses.
 * Kept for callers that need an HTML string; the reader instead builds DOM
 * nodes directly with {@link plainTextToFragment}.
 *
 * Link finding is bounded: past {@link MAX_LINKIFY_CHARS} the text is only
 * escaped and given line breaks, so a long dotted word cannot take quadratic
 * time.
 */
export function textToHtml(text: string): string {
  const normalized = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
  if (!normalized) return '';
  const linkify = normalized.length <= MAX_LINKIFY_CHARS;

  return normalized
    .split(/\n{2,}/)
    .map((paragraph) => {
      const segments: LinkSegment[] = linkify ? linkSegments(paragraph) : [{ text: paragraph }];
      const html = segments
        .map((segment) => (segment.href
          ? `<a href="${escapeHtml(segment.href)}">${escapeHtml(segment.text)}</a>`
          : escapeHtml(segment.text)))
        .join('')
        .replace(/\n/g, '<br>');
      return `<p dir="${detectDirection(paragraph)}">${html}</p>`;
    })
    .join('');
}

/**
 * Builds the plain-text reader body without an HTML string, DOMPurify or
 * escaping pass. Everything is created with text nodes and validated
 * attributes, so work stays linear even for a very long body.
 */
export function plainTextToFragment(text: string): DocumentFragment {
  const fragment = document.createDocumentFragment();
  const normalized = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
  if (!normalized) return fragment;
  const linkify = normalized.length <= MAX_LINKIFY_CHARS;

  for (const paragraph of normalized.split(/\n{2,}/)) {
    const element = document.createElement('p');
    element.setAttribute('dir', detectDirection(paragraph));
    const segments: LinkSegment[] = linkify ? linkSegments(paragraph) : [{ text: paragraph }];
    for (const segment of segments) {
      if (segment.href) {
        const anchor = document.createElement('a');
        anchor.setAttribute('href', segment.href);
        anchor.textContent = segment.text;
        element.appendChild(anchor);
      } else {
        appendTextWithBreaks(element, segment.text);
      }
    }
    fragment.appendChild(element);
  }
  return fragment;
}

function appendTextWithBreaks(parent: Node, text: string): void {
  const parts = text.split('\n');
  for (const [index, part] of parts.entries()) {
    if (index > 0) parent.appendChild(document.createElement('br'));
    if (part) parent.appendChild(document.createTextNode(part));
  }
}

function isWordChar(character: string): boolean {
  return /[A-Za-z0-9_]/.test(character);
}

function isLocalChar(character: string): boolean {
  return /[A-Za-z0-9._%+-]/.test(character);
}

function isDomainChar(character: string): boolean {
  return /[A-Za-z0-9.-]/.test(character);
}

function isUrlStart(text: string, lower: string, index: number): boolean {
  if (index > 0 && isWordChar(text.charAt(index - 1))) return false;
  return lower.startsWith('http://', index)
    || lower.startsWith('https://', index)
    || lower.startsWith('www.', index);
}

function isUrlTerminator(text: string, index: number): boolean {
  const character = text.charAt(index);
  return !character || /\s/.test(character) || '<>"\''.includes(character);
}

function scanUrlEnd(text: string, start: number): number {
  let end = start;
  while (end < text.length && !isUrlTerminator(text, end)) end += 1;
  while (end > start && '.,;:!?)]}'.includes(text.charAt(end - 1))) end -= 1;
  return end;
}

function validEmail(local: string, domain: string): boolean {
  if (!local || local.length > MAX_EMAIL_LOCAL || !domain || domain.length > MAX_EMAIL_DOMAIN) {
    return false;
  }
  if (!/[A-Za-z0-9]/.test(local)) return false;
  if (!domain.includes('.') || domain.startsWith('.') || domain.endsWith('.') || domain.includes('..')) {
    return false;
  }
  return domain
    .split('.')
    .every((label) => /^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?$/.test(label));
}

/**
 * Finds `@` characters and expands left and right with fixed caps. This is
 * linear in the input: each expansion is limited to 64 + 255 characters.
 */
function linkSegments(text: string): LinkSegment[] {
  const lower = text.toLowerCase();
  const length = text.length;
  const segments: LinkSegment[] = [];
  let plainStart = 0;
  let index = 0;

  const pushText = (end: number) => {
    if (end > plainStart) segments.push({ text: text.slice(plainStart, end) });
  };

  while (index < length) {
    if (isUrlStart(text, lower, index)) {
      const end = scanUrlEnd(text, index);
      if (end > index) {
        pushText(index);
        const shown = text.slice(index, end);
        const href = lower.startsWith('www.', index) ? `https://${shown}` : shown;
        segments.push({ text: shown, href });
        plainStart = end;
        index = end;
        continue;
      }
    }

    if (text.charAt(index) === '@') {
      let localStart = index;
      while (localStart > 0 && index - localStart < MAX_EMAIL_LOCAL && isLocalChar(text.charAt(localStart - 1))) {
        localStart -= 1;
      }
      const localTooLong = index - localStart === MAX_EMAIL_LOCAL
        && localStart > 0
        && isLocalChar(text.charAt(localStart - 1));

      let domainEnd = index + 1;
      while (
        domainEnd < length
        && domainEnd - (index + 1) < MAX_EMAIL_DOMAIN
        && isDomainChar(text.charAt(domainEnd))
      ) {
        domainEnd += 1;
      }
      const domainTooLong = domainEnd - (index + 1) === MAX_EMAIL_DOMAIN
        && domainEnd < length
        && isDomainChar(text.charAt(domainEnd));
      while (domainEnd > index + 1 && '.,;:!?)]}'.includes(text.charAt(domainEnd - 1))) {
        domainEnd -= 1;
      }

      if (!localTooLong && !domainTooLong && localStart < index) {
        const local = text.slice(localStart, index);
        const domain = text.slice(index + 1, domainEnd);
        if (validEmail(local, domain)) {
          pushText(localStart);
          const address = `${local}@${domain}`;
          segments.push({ text: address, href: `mailto:${address}` });
          plainStart = domainEnd;
          index = domainEnd;
          continue;
        }
      }
    }

    index += 1;
  }

  pushText(length);
  return segments;
}

function isTagNameChar(character: string): boolean {
  return /[A-Za-z0-9:_-]/.test(character);
}

/**
 * Extracts readable text from oversized HTML without building a DOM.
 *
 * Used only when the native body has no plain-text copy to fall back to. It
 * skips script/style/head-like content and collapses whitespace.
 */
export function htmlToPlainTextFallback(html: string): string {
  const lower = html.toLowerCase();
  const length = html.length;
  let output = '';
  let index = 0;

  while (index < length) {
    const open = html.indexOf('<', index);
    if (open < 0) {
      output += html.slice(index);
      break;
    }
    output += html.slice(index, open);
    index = open;

    if (html.startsWith('<!--', index)) {
      const end = html.indexOf('-->', index + 4);
      if (end < 0) break;
      index = end + 3;
      continue;
    }
    if (html.startsWith('<!', index) || html.startsWith('<?', index)) {
      const end = html.indexOf('>', index + 2);
      if (end < 0) break;
      index = end + 1;
      continue;
    }

    const closing = html.charAt(index + 1) === '/';
    let cursor = index + (closing ? 2 : 1);
    let name = '';
    while (cursor < length) {
      const character = html.charAt(cursor);
      if (!isTagNameChar(character)) break;
      name += character;
      cursor += 1;
    }
    if (!name) {
      output += '<';
      index += 1;
      continue;
    }

    let quote: string | null = null;
    let end = cursor;
    while (end < length) {
      const character = html.charAt(end);
      if (quote) {
        if (character === quote) quote = null;
      } else if (character === '"' || character === "'") {
        quote = character;
      } else if (character === '>') {
        break;
      }
      end += 1;
    }
    if (end >= length) break;

    const tag = name.toLowerCase();
    index = end + 1;

    if (tag === 'br') {
      output += '\n';
      continue;
    }
    if (BLOCK_TAGS.has(tag)) output += '\n';

    if (!closing && SKIP_TEXT_TAGS.has(tag)) {
      const close = lower.indexOf(`</${tag}`, index);
      if (close < 0) break;
      index = close;
    }
  }

  return decodeEntities(output)
    .replace(/[ \t\f\v]+/g, ' ')
    .replace(/\s*\n\s*/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}
