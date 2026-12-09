/**
 * Per-block direction for mail content.
 *
 * The sender's `dir` is only trusted for blocks without strong letters (numbers,
 * tables of figures). Any block with its own text gets the direction computed
 * from that text, because Outlook frequently wraps Persian in `dir="ltr"`.
 */
import { detectDirection, directionEvidence, type Direction } from '@/i18n/direction';

const BLOCK_TAGS = new Set([
  'address', 'article', 'aside', 'blockquote', 'caption', 'center', 'dd', 'div', 'dl', 'dt',
  'figcaption', 'figure', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'li', 'main',
  'nav', 'p', 'pre', 'section', 'td', 'th',
]);

const BLOCK_SELECTOR = Array.from(BLOCK_TAGS).join(',');

const LIST_SELECTOR = 'ul, ol';

/** Text directly owned by a block, excluding nested blocks. */
export function ownText(element: Element): string {
  let text = '';
  for (const child of Array.from(element.childNodes)) {
    if (child.nodeType === Node.TEXT_NODE) {
      text += child.textContent ?? '';
    } else if (child instanceof Element && !BLOCK_TAGS.has(child.tagName.toLowerCase())) {
      text += child.textContent ?? '';
    }
  }
  return text;
}

export function applyDirection(root: ParentNode): void {
  const lists: Element[] = [];

  for (const element of Array.from(root.querySelectorAll(BLOCK_SELECTOR))) {
    if (element.tagName.toLowerCase() === 'ul' || element.tagName.toLowerCase() === 'ol') {
      continue;
    }
    const text = ownText(element);
    const evidence = directionEvidence(text);
    if (evidence.letterCount > 0) {
      element.setAttribute('dir', evidence.direction);
      fixAlignment(element, evidence.direction);
    } else if (!element.hasAttribute('dir')) {
      // Numbers and punctuation inherit the nearest block's direction.
      const inherited = closestDirection(element.parentElement);
      if (inherited) element.setAttribute('dir', inherited);
    }
    if (element.parentElement?.matches(LIST_SELECTOR)) {
      lists.push(element.parentElement);
    }
  }

  for (const list of new Set(lists)) {
    const items = Array.from(list.children).filter((child) => child.tagName.toLowerCase() === 'li');
    let rtl = 0;
    let ltr = 0;
    for (const item of items) {
      if (item.getAttribute('dir') === 'rtl') rtl += 1;
      else if (item.getAttribute('dir') === 'ltr') ltr += 1;
    }
    const direction: Direction = rtl > ltr ? 'rtl' : ltr > rtl ? 'ltr' : detectDirection(ownText(list));
    if (rtl > 0 || ltr > 0) {
      list.setAttribute('dir', direction);
      fixAlignment(list, direction);
    }
  }

  wrapOppositeRuns(root);
}

function closestDirection(element: Element | null): Direction | null {
  let current: Element | null = element;
  while (current) {
    const value = current.getAttribute('dir');
    if (value === 'ltr' || value === 'rtl') return value;
    current = current.parentElement;
  }
  return null;
}

function fixAlignment(element: Element, direction: Direction): void {
  const style = element instanceof HTMLElement ? element.style : null;
  if (!style) return;
  const align = style.textAlign;
  if (!align) return;
  if (direction === 'rtl' && align === 'left') style.textAlign = 'start';
  if (direction === 'ltr' && align === 'right') style.textAlign = 'start';
}

const LATIN_RUN = /(?:[A-Za-z0-9]+)(?:[ .,:/_-]+[A-Za-z0-9]+)+/g;

/**
 * Wraps an opposite-script run that has neutral characters at its edges so
 * digits and punctuation keep their order inside RTL text.
 */
function wrapOppositeRuns(root: ParentNode): void {
  const blocks = Array.from(root.querySelectorAll('[dir="rtl"]'));
  for (const block of blocks) {
    const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        const parent = node.parentElement;
        if (!parent) return NodeFilter.FILTER_REJECT;
        const tag = parent.tagName.toLowerCase();
        if (['a', 'code', 'pre', 'bdi', 'bdo', 'script', 'style'].includes(tag)) {
          return NodeFilter.FILTER_REJECT;
        }
        // A nested block handles its own text; do not double-wrap it here.
        const owner = parent.closest(BLOCK_SELECTOR);
        if (owner && owner !== block) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    const nodes: Text[] = [];
    while (walker.nextNode()) nodes.push(walker.currentNode as Text);
    for (const node of nodes) wrapNode(node);
  }
}

function wrapNode(node: Text): void {
  const value = node.data;
  LATIN_RUN.lastIndex = 0;
  const matches = Array.from(value.matchAll(LATIN_RUN)).filter((match) => (
    /[A-Za-z]/.test(match[0]) && /[0-9.,:/_-]/.test(match[0])
  ));
  if (!matches.length) return;

  const fragment = document.createDocumentFragment();
  let index = 0;
  for (const match of matches) {
    const start = match.index ?? 0;
    if (start > index) fragment.appendChild(document.createTextNode(value.slice(index, start)));
    const bdi = document.createElement('bdi');
    bdi.textContent = match[0];
    fragment.appendChild(bdi);
    index = start + match[0].length;
  }
  if (index < value.length) fragment.appendChild(document.createTextNode(value.slice(index)));
  node.replaceWith(fragment);
}
