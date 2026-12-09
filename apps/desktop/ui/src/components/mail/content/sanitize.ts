/**
 * Webview-side defense in depth for mail HTML.
 *
 * The native core already sanitized the fragment. This pass repeats the same
 * allowlist with DOMPurify, then re-checks style declarations and image
 * sources. A native bug therefore cannot reach the live DOM unfiltered.
 */
import DOMPurify from 'dompurify';

/** Tags the native sanitizer allows, mirrored here. */
const ALLOWED_TAGS = [
  'a', 'abbr', 'address', 'article', 'aside', 'b', 'bdi', 'bdo', 'blockquote', 'br', 'caption',
  'center', 'cite', 'code', 'col', 'colgroup', 'dd', 'del', 'div', 'dl', 'dt', 'em', 'figcaption',
  'figure', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hr', 'i', 'img', 'ins',
  'kbd', 'li', 'main', 'mark', 'nav', 'ol', 'p', 'pre', 'q', 's', 'samp', 'section', 'small',
  'span', 'strike', 'strong', 'sub', 'sup', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead',
  'time', 'tr', 'tt', 'u', 'ul', 'var', 'wbr',
];

const ALLOWED_ATTR = [
  'dir', 'lang', 'title', 'href', 'hreflang', 'cite', 'datetime', 'colspan', 'rowspan', 'scope',
  'abbr', 'start', 'reversed', 'type', 'value', 'summary', 'span', 'src', 'alt', 'width',
  'height', 'data-cid', 'data-remote-src', 'style',
];

const ALLOWED_STYLE_PROPERTIES = new Set([
  'background-color',
  'border', 'border-bottom', 'border-bottom-color', 'border-bottom-style', 'border-bottom-width',
  'border-collapse', 'border-color', 'border-left', 'border-left-color', 'border-left-style',
  'border-left-width', 'border-radius', 'border-right', 'border-right-color',
  'border-right-style', 'border-right-width', 'border-spacing', 'border-style',
  'border-top', 'border-top-color', 'border-top-style', 'border-top-width', 'border-width',
  'color', 'direction', 'font-family', 'font-size', 'font-style', 'font-weight',
  'letter-spacing', 'line-height', 'list-style-type', 'margin', 'margin-bottom', 'margin-left',
  'margin-right', 'margin-top', 'max-width', 'overflow-wrap', 'padding', 'padding-bottom',
  'padding-left', 'padding-right', 'padding-top', 'text-align', 'text-decoration',
  'text-decoration-color', 'text-decoration-line', 'text-decoration-style', 'vertical-align',
  'white-space', 'width', 'word-break',
]);

const BLOCKED_STYLE_TOKENS = [
  'url(', 'expression', 'javascript:', 'vbscript:', '@import', 'var(', 'position', 'z-index',
  'transform', 'filter', 'behavior', '-webkit', '-moz', 'content:', 'animation', 'transition',
  'cursor', 'pointer-events', 'clip', 'mask', 'opacity',
];

/** Sanitizes mail HTML into an inert fragment. */
export function purifyMail(html: string): DocumentFragment {
  const fragment = DOMPurify.sanitize(html, {
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    ALLOW_DATA_ATTR: false,
    KEEP_CONTENT: true,
    RETURN_DOM_FRAGMENT: true,
    FORBID_TAGS: ['style', 'script', 'iframe', 'object', 'embed', 'form', 'input', 'button', 'svg', 'math', 'link', 'meta', 'base', 'template', 'noscript', 'video', 'audio', 'picture', 'source'],
    FORBID_ATTR: ['onerror', 'onload', 'onclick', 'onmouseover', 'class', 'id', 'bgcolor', 'background'],
  }) as DocumentFragment;

  const root = document.createElement('div');
  root.appendChild(fragment);
  for (const element of Array.from(root.querySelectorAll('*'))) {
    sanitizeElement(element);
  }
  const output = document.createDocumentFragment();
  while (root.firstChild) output.appendChild(root.firstChild);
  return output;
}

function sanitizeElement(element: Element) {
  const style = element.getAttribute('style');
  if (style !== null) {
    const cleaned = sanitizeStyle(style);
    if (cleaned) element.setAttribute('style', cleaned);
    else element.removeAttribute('style');
  }

  if (element.tagName === 'IMG') {
    const raw = element.getAttribute('src')?.trim() ?? '';
    if (raw.toLowerCase().startsWith('cid:')) {
      element.setAttribute('data-cid', raw.slice(4).trim().replace(/^<|>$/g, ''));
      element.removeAttribute('src');
    } else if (/^https?:/i.test(raw)) {
      element.setAttribute('data-remote-src', raw);
      element.removeAttribute('src');
    } else if (raw.toLowerCase().startsWith('data:image/')) {
      if (raw.length > 2 * 1024 * 1024 || /\s/.test(raw)) element.removeAttribute('src');
    } else if (raw) {
      element.removeAttribute('src');
    }
    for (const name of ['data-cid', 'data-remote-src']) {
      const value = element.getAttribute(name);
      if (value === null) continue;
      const trimmed = value.trim();
      if (!trimmed || trimmed.length > 2048 || /[\u0000-\u001f]/.test(trimmed)) {
        element.removeAttribute(name);
        continue;
      }
      if (name === 'data-remote-src') {
        const lower = trimmed.toLowerCase();
        if (!lower.startsWith('http://') && !lower.startsWith('https://')) {
          element.removeAttribute(name);
        }
      }
    }
  }

  if (element.tagName === 'A') {
    const href = element.getAttribute('href')?.trim() ?? '';
    const lower = href.toLowerCase();
    if (!href || href.startsWith('//') || /[\u0000-\u001f]/.test(href)) {
      element.removeAttribute('href');
    } else if (!/^(https?:|mailto:|tel:)/.test(lower)) {
      element.removeAttribute('href');
    }
  }
}

/** Validates a style attribute declaration by declaration. */
export function sanitizeStyle(style: string): string | null {
  const declarations: string[] = [];
  for (const declaration of style.split(';')) {
    const separator = declaration.indexOf(':');
    if (separator < 0) continue;
    const property = declaration.slice(0, separator).trim().toLowerCase();
    const value = declaration.slice(separator + 1).trim();
    if (!ALLOWED_STYLE_PROPERTIES.has(property) || !value) continue;
    const lower = value.toLowerCase();
    if (BLOCKED_STYLE_TOKENS.some((token) => lower.includes(token))) continue;
    if (/[<>{}@!\\]/.test(value)) continue;
    if (!validStyleValue(property, value)) continue;
    declarations.push(`${property}: ${value}`);
  }
  return declarations.length ? declarations.join('; ') : null;
}

function validStyleValue(property: string, value: string): boolean {
  const lower = value.toLowerCase();
  const length = (min: number, max: number, percentMax = 100) => {
    const match = /^(-?\d+(?:\.\d+)?)(px|%|em|rem|pt)?$/.exec(lower);
    if (!match) return lower === '0';
    const number = Number(match[1]);
    if (!Number.isFinite(number)) return false;
    const unit = match[2] ?? '';
    const limit = unit === '%' ? percentMax : max;
    return number >= min && number <= limit;
  };

  switch (property) {
    case 'color':
    case 'background-color':
    case 'border-color':
    case 'border-top-color':
    case 'border-right-color':
    case 'border-bottom-color':
    case 'border-left-color':
    case 'text-decoration-color':
      return validColor(value);
    case 'font-size':
      return length(8, 48);
    case 'font-family':
      return value.length <= 200 && !lower.includes('(');
    case 'font-weight':
      return /^(normal|bold|bolder|lighter|[1-9]00)$/.test(lower);
    case 'font-style':
      return /^(normal|italic|oblique)$/.test(lower);
    case 'text-align':
      return /^(start|end|left|right|center|justify)$/.test(lower);
    case 'direction':
      return lower === 'ltr' || lower === 'rtl';
    case 'vertical-align':
      return /^(baseline|top|middle|bottom|text-top|text-bottom|sub|super)$/.test(lower);
    case 'line-height': {
      if (/^\d+(\.\d+)?$/.test(lower)) {
        const number = Number(lower);
        return number >= 1 && number <= 4;
      }
      return length(12, 72);
    }
    case 'letter-spacing':
      return length(-2, 8);
    case 'white-space':
      return /^(normal|nowrap|pre|pre-wrap|pre-line|break-spaces)$/.test(lower);
    case 'word-break':
      return /^(normal|break-all|keep-all|break-word)$/.test(lower);
    case 'overflow-wrap':
      return /^(normal|break-word|anywhere)$/.test(lower);
    case 'list-style-type':
      return /^[a-z-]{1,40}$/.test(lower);
    case 'border-collapse':
      return lower === 'collapse' || lower === 'separate';
    case 'border-spacing':
      return lengths(value, 2);
    case 'width':
    case 'max-width':
    case 'border-radius':
      return lower === 'auto' || lower === '100%' || length(0, 1600);
    case 'padding':
    case 'padding-top':
    case 'padding-right':
    case 'padding-bottom':
    case 'padding-left':
    case 'margin':
    case 'margin-top':
    case 'margin-right':
    case 'margin-bottom':
    case 'margin-left':
      return lengths(value, 4);
    case 'text-decoration':
    case 'text-decoration-line':
      return lower.split(/\s+/).every((part) => /^(none|underline|overline|line-through|blink)$/.test(part));
    case 'text-decoration-style':
      return /^(solid|double|dotted|dashed|wavy)$/.test(lower);
    default:
      if (property.startsWith('border')) return validBorder(value);
      return false;
  }
}

function lengths(value: string, maxParts: number): boolean {
  const parts = value.trim().split(/\s+/);
  if (!parts.length || parts.length > maxParts) return false;
  return parts.every((part) => /^\d+(\.\d+)?(px|%|em|rem|pt)?$/.test(part.toLowerCase()));
}

function validColor(value: string): boolean {
  const lower = value.trim().toLowerCase();
  if (lower.length > 60) return false;
  if (/^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(lower)) return true;
  const rgb = /^rgba?\(([^)]+)\)$/.exec(lower);
  if (rgb) {
    const parts = (rgb[1] ?? '').split(',').map((part) => part.trim());
    return (parts.length === 3 || parts.length === 4)
      && parts.every((part) => /^\d+(\.\d+)?%?$/.test(part) && Number(part.replace('%', '')) <= 255);
  }
  const hsl = /^hsla?\(([^)]+)\)$/.exec(lower);
  if (hsl) {
    const parts = (hsl[1] ?? '').split(',').map((part) => part.trim());
    return (parts.length === 3 || parts.length === 4)
      && parts.every((part) => /^\d+(\.\d+)?%?$/.test(part) && Number(part.replace('%', '')) <= 360);
  }
  return /^[a-z]{1,30}$/.test(lower);
}

function validBorder(value: string): boolean {
  const lower = value.trim().toLowerCase();
  if (lower === 'none' || lower === '0') return true;
  const parts = lower.split(/\s+/);
  return parts.length > 0 && parts.length <= 3 && parts.every((part) => (
    /^(solid|dashed|dotted|double|groove|ridge|inset|outset)$/.test(part)
    || validColor(part)
    || /^\d+(\.\d+)?px$/.test(part) && Number(part.replace('px', '')) <= 16
  ));
}
