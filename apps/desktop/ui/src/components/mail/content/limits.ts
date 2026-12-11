/**
 * Reader safety limits shared by the mail pipeline and the plain-text linker.
 *
 * These mirror `crates/sanitize/src/lib.rs`. The native sanitizer is the real
 * guard; this copy lets the webview refuse the same shapes before DOMPurify or
 * a large DOM sees them.
 */
export const MAIL_HTML_LIMITS = {
  maxDepth: 128,
  maxElements: 10_000,
  maxBytes: 512 * 1024,
} as const;

/** Past this many characters, plain text is escaped but not linkified. */
export const MAX_LINKIFY_CHARS = 100_000;

export interface HtmlShape {
  depth: number;
  elements: number;
  bytes: number;
  overLimit: boolean;
}

const VOID_ELEMENTS = new Set([
  'area',
  'base',
  'br',
  'col',
  'embed',
  'hr',
  'img',
  'input',
  'link',
  'meta',
  'param',
  'source',
  'track',
  'wbr',
]);

/** Elements whose content is raw text, not markup. */
const RAW_TEXT_ELEMENTS = new Set([
  'script',
  'style',
  'textarea',
  'title',
  'xmp',
  'iframe',
  'noembed',
  'noframes',
  'plaintext',
]);

function isNameChar(character: string): boolean {
  return (
    (character >= 'a' && character <= 'z')
    || (character >= 'A' && character <= 'Z')
    || (character >= '0' && character <= '9')
    || character === '-'
    || character === ':'
    || character === '_'
  );
}

/**
 * Counts tags and nesting with a single linear scan.
 *
 * It never builds a DOM and stops as soon as a limit is crossed, so hostile
 * input cannot make the guard itself expensive. Quoted attributes, comments
 * and raw-text element bodies are skipped so their `<` characters are not
 * mistaken for tags.
 */
export function scanHtmlShape(html: string): HtmlShape {
  const bytes = html.length;
  if (bytes > MAIL_HTML_LIMITS.maxBytes) {
    return { depth: 0, elements: 0, bytes, overLimit: true };
  }

  const lower = html.toLowerCase();
  const length = html.length;
  const stack: string[] = [];
  let index = 0;
  let depth = 0;
  let maxDepth = 0;
  let elements = 0;

  while (index < length) {
    const open = html.indexOf('<', index);
    if (open < 0) break;
    index = open;

    if (html.startsWith('<!--', index)) {
      const end = html.indexOf('-->', index + 4);
      if (end < 0) break;
      index = end + 3;
      continue;
    }
    if (html.startsWith('<![CDATA[', index)) {
      const end = html.indexOf(']]>', index + 9);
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
      if (!isNameChar(character)) break;
      name += character;
      cursor += 1;
    }
    if (!name) {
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
    const selfClosing = html.charAt(end - 1) === '/';
    index = end + 1;

    if (closing) {
      const match = stack.lastIndexOf(tag);
      if (match >= 0) {
        stack.length = match;
        depth = stack.length;
      }
      continue;
    }

    elements += 1;
    if (elements > MAIL_HTML_LIMITS.maxElements) {
      return { depth: maxDepth, elements, bytes, overLimit: true };
    }

    if (selfClosing || VOID_ELEMENTS.has(tag)) continue;

    stack.push(tag);
    depth = stack.length;
    maxDepth = Math.max(maxDepth, depth);
    if (depth > MAIL_HTML_LIMITS.maxDepth) {
      return { depth, elements, bytes, overLimit: true };
    }

    if (RAW_TEXT_ELEMENTS.has(tag)) {
      const close = lower.indexOf(`</${tag}`, index);
      if (close < 0) break;
      index = close;
    }
  }

  return { depth: maxDepth, elements, bytes, overLimit: false };
}
