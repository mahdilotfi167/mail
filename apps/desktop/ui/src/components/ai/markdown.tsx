import type { ReactNode } from 'react';
import { detectDirection } from '@/i18n/direction';

function inline(text: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const pattern = /(\*\*[^*]+\*\*|`[^`]+`)/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let index = 0;
  while ((match = pattern.exec(text))) {
    if (match.index > last) nodes.push(text.slice(last, match.index));
    const token = match[0];
    if (token.startsWith('**')) nodes.push(<strong key={`${keyPrefix}-b-${index}`}>{token.slice(2, -2)}</strong>);
    else nodes.push(<code key={`${keyPrefix}-c-${index}`} className="rounded bg-surface-default-secondary px-1 font-mono text-xs">{token.slice(1, -1)}</code>);
    index += 1;
    last = match.index + token.length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

/** Safe subset renderer for assistant text. No raw HTML is ever inserted. */
export function Markdown({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  const paragraphs = text.trim().split(/\n{2,}/);
  let list: string[] = [];

  const flushList = () => {
    if (list.length === 0) return;
    blocks.push(
      <ul key={`ul-${blocks.length}`} className="my-1 list-disc space-y-0.5 ps-5">
        {list.map((item, index) => (
          <li key={index}>{inline(item, `li-${blocks.length}-${index}`)}</li>
        ))}
      </ul>,
    );
    list = [];
  };

  for (const paragraph of paragraphs) {
    const lines = paragraph.split('\n');
    const isList = lines.every((line) => /^\s*[-*]\s+/.test(line));
    if (isList) {
      list = lines.map((line) => line.replace(/^\s*[-*]\s+/, ''));
      continue;
    }
    flushList();
    blocks.push(
      <p key={`p-${blocks.length}`} dir={detectDirection(paragraph)} className="whitespace-pre-wrap">
        {inline(paragraph.replace(/\n/g, ' '), `p-${blocks.length}`)}
      </p>,
    );
  }
  flushList();
  return <>{blocks}</>;
}
