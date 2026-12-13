import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { Markdown } from '@/components/ai/markdown';

vi.mock('@/i18n/i18n', () => ({ useI18n: () => ({ t: (key: string) => key }) }));
vi.mock('@/api/attachments', () => ({ openExternalUrl: vi.fn() }));

function render(markdown: string, streaming: boolean) {
  return renderToStaticMarkup(<Markdown streaming={streaming}>{markdown}</Markdown>);
}

describe.each([false, true])('chat markdown (streaming: %s)', streaming => {
  it('uses the right-hand marker gutter when a Persian item starts with an English title', () => {
    const html = render([
      '- **Sprint Planning**: ایمیلی با برنامهٔ بررسی استوری‌های تیم‌ها و بازه‌های زمانی آن‌ها.',
      '- مصاحبه فنی Java: ایمیلی حاوی لینک جلسه.',
      '- English follow-up',
    ].join('\n'), streaming);

    expect(html).toMatch(/<ul dir="rtl"[^>]*>\s*<li[^>]*><div dir="rtl"/);
    expect(html).toMatch(/<li[^>]*><div dir="ltr"[^>]*>English follow-up/);
    expect(html).toMatch(/>Sprint Planning<\/\w+>: ایمیلی/);
  });

  it('uses the dominant direction of the direct items and ignores nested list text', () => {
    const html = render([
      '- English title',
      '  - Another English entry with a longer description',
      '- پیگیری',
      '- مرور برنامه',
    ].join('\n'), streaming);

    expect([...html.matchAll(/<ul dir="(ltr|rtl)"/g)].map(match => match[1])).toEqual(['rtl', 'ltr']);
    expect(html).toMatch(/<li[^>]*><div dir="rtl"[^>]*>مرور برنامه/);
  });

  it('keeps Persian calendar bullets RTL when English names and room labels outnumber Persian letters', () => {
    const html = render([
      '- **دوشنبه ۹ آذر، ۱۴:۰۰ تا ۱۵:۰۰** — مصاحبه فنی Java Developer با Alex Montgomery  ',
      '  مکان: F3-Left Conference Room',
      '- **چهارشنبه ۱۱ آذر، ۱۵:۰۰ تا ۱۶:۰۰** — مصاحبه فنی Java Developer با Jordan Alexander  ',
      '  مکان: F3-Left Conference Room',
    ].join('\n'), streaming);

    expect(html).toMatch(/<ul dir="rtl"[^>]*>\s*<li[^>]*><div dir="rtl"/);
    expect(html.match(/<li[^>]*><div dir="rtl"/g)).toHaveLength(2);
    expect(html).toMatch(/<br\s*\/?>\s*مکان: F3-Left Conference Room/);
  });

  it('keeps an English-first tie LTR and preserves a numbered list’s starting value', () => {
    const html = render('8. English entry\n9. توضیح فارسی برای این مورد', streaming);

    expect(html).toMatch(/<ol\b[^>]*\bstart="8"/);
    expect(html).toMatch(/<ol\b[^>]*\bdir="ltr"/);
    expect(html).toMatch(/<li[^>]*><div dir="rtl"[^>]*>توضیح فارسی/);
  });

  it('places the first Persian column at inline start without changing English cell direction', () => {
    const html = render([
      '| موضوع | خلاصه |',
      '| --- | --- |',
      '| مصاحبه فنی | Java interview |',
      '| باگ مهم | به Mehdi واگذار شد. |',
    ].join('\n'), streaming);

    expect(html).toMatch(/<table\b[^>]*dir="rtl"/);
    expect(html).toMatch(/<th\b[^>]*dir="rtl"[^>]*>موضوع<\/th>\s*<th\b[^>]*dir="rtl"[^>]*>خلاصه<\/th>/);
    expect(html).toMatch(/<td\b[^>]*dir="ltr"[^>]*>Java interview<\/td>/);
    expect(html).toMatch(/<td\b[^>]*dir="rtl"[^>]*>به Mehdi واگذار شد\.<\/td>/);
  });

  it('keeps English columns left to right even with Persian cells', () => {
    const html = render('| Subject | Summary |\n| --- | --- |\n| جلسه | بررسی برنامهٔ هفته |', streaming);

    expect(html).toMatch(/<table\b[^>]*dir="ltr"/);
    expect(html).toMatch(/<th\b[^>]*dir="ltr"[^>]*>Subject<\/th>\s*<th\b[^>]*dir="ltr"[^>]*>Summary<\/th>/);
    expect(html).toMatch(/<td\b[^>]*dir="rtl"[^>]*>جلسه<\/td>/);
  });

  it('keeps short Persian meeting titles RTL despite longer Latin names', () => {
    const html = render([
      '| زمان | جلسه | مکان |',
      '| --- | --- | --- |',
      '| دوشنبه | مصاحبه فنی Java با Alex Montgomery | F3-Left Darya |',
      '| چهارشنبه | Interview: گفت‌وگو دربارهٔ برنامهٔ هفتهٔ آینده | Room 2 |',
    ].join('\n'), streaming);

    expect(html).toMatch(/<table\b[^>]*dir="rtl"/);
    expect(html).toMatch(/<td\b[^>]*dir="rtl"[^>]*>مصاحبه فنی Java با Alex Montgomery<\/td>/);
    expect(html).toMatch(/<td\b[^>]*dir="ltr"[^>]*>F3-Left Darya<\/td>/);
    expect(html).toMatch(/<td\b[^>]*dir="ltr"[^>]*>Interview: گفت‌وگو دربارهٔ برنامهٔ هفتهٔ آینده<\/td>/);
  });

  it('uses the body direction when the headers have no letters', () => {
    expect(render('| 1 | 2 |\n| --- | --- |\n| جلسه | برنامه |', streaming)).toMatch(/<table\b[^>]*dir="rtl"/);
    expect(render('| 1 | 2 |\n| --- | --- |\n| 3 | 4 |', streaming)).toMatch(/<table\b[^>]*dir="ltr"/);
  });
});

describe('chat markdown safety', () => {
  it('does not render images or raw HTML from a model answer', () => {
    const html = renderToStaticMarkup(
      <Markdown>{'![tracker](https://evil.example/p.png)\n\n<script>alert(1)</script><b>raw</b>'}</Markdown>,
    );
    expect(html).not.toMatch(/<img\b/);
    expect(html).not.toMatch(/<script\b/);
  });

  it('forces code blocks left to right inside a Persian answer', () => {
    const html = renderToStaticMarkup(<Markdown>{'نمونه:\n\n```ts\nconst a = 1;\n```'}</Markdown>);
    expect(html).toMatch(/<pre\b[^>]*dir="ltr"/);
  });
});
