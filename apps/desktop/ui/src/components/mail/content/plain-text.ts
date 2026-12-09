import { detectDirection } from '@/i18n/direction';

const URL_PATTERN = /\b(?:https?:\/\/|www\.)[^\s<>"']+/giu;
const EMAIL_PATTERN = /\b[^\s@<>"']+@[^\s@<>"']+\.[^\s@<>"']+\b/gu;

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Converts plain mail text into the same HTML shape the rich pipeline uses.
 * Paragraphs are split on blank lines, line breaks are preserved, and URLs and
 * addresses become links.
 */
export function textToHtml(text: string): string {
  const normalized = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
  if (!normalized) return '';

  return normalized
    .split(/\n{2,}/)
    .map((paragraph) => {
      const linked = linkify(escapeHtml(paragraph));
      const html = linked.replace(/\n/g, '<br>');
      return `<p dir="${detectDirection(paragraph)}">${html}</p>`;
    })
    .join('');
}

function linkify(html: string): string {
  // Escape has already made quotes safe; only raw text remains.
  return html
    .replace(URL_PATTERN, (match) => {
      const href = match.toLowerCase().startsWith('www.') ? `https://${match}` : match;
      return `<a href="${href}">${match}</a>`;
    })
    .replace(EMAIL_PATTERN, (match) => {
      if (match.includes('<a ') || match.includes('</a>')) return match;
      return `<a href="mailto:${match}">${match}</a>`;
    });
}
