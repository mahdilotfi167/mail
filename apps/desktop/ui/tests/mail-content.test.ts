import { describe, expect, it } from 'vitest';
import { prepareMail } from '@/components/mail/content/pipeline';
import { scanHtmlShape } from '@/components/mail/content/limits';
import {
  classifyHtml,
  contrastRatio,
  oklchToRgb,
  parseColor,
  rgbToOklch,
} from '@/components/mail/content/colors';

function htmlOf(fragment: DocumentFragment): string {
  const div = document.createElement('div');
  div.appendChild(fragment.cloneNode(true));
  return div.innerHTML;
}

describe('mail direction', () => {
  it('overrides an LTR sender dir for Persian text', () => {
    const { fragment } = prepareMail({ html: '<p dir="ltr">سلام دنیا</p>' }, { theme: 'light', originalColors: false });
    expect(fragment.querySelector('p')?.getAttribute('dir')).toBe('rtl');
  });

  it('uses the majority of strong letters in a mixed paragraph', () => {
    const { fragment } = prepareMail(
      { html: '<p>This is mostly English with one Persian word سلام</p>' },
      { theme: 'light', originalColors: false },
    );
    expect(fragment.querySelector('p')?.getAttribute('dir')).toBe('ltr');
  });

  it('keeps the sender direction for a numbers-only cell', () => {
    const { fragment } = prepareMail(
      { html: '<table><tr><td dir="ltr">1402 / 03 / 12</td></tr></table>' },
      { theme: 'light', originalColors: false },
    );
    expect(fragment.querySelector('td')?.getAttribute('dir')).toBe('ltr');
  });

  it('fixes physical alignment that contradicts the computed direction', () => {
    const { fragment } = prepareMail(
      { html: '<p style="text-align:left">سلام دنیا</p>' },
      { theme: 'light', originalColors: false },
    );
    expect((fragment.querySelector('p') as HTMLElement).style.textAlign).toBe('start');
  });
});

describe('mail typography', () => {
  it('drops sender fonts and clamps sizes', () => {
    const { fragment } = prepareMail(
      { html: '<p style="font-family:Tahoma;font-size:40px;line-height:1">text</p>' },
      { theme: 'light', originalColors: false },
    );
    const style = (fragment.querySelector('p') as HTMLElement).style;
    expect(style.fontFamily).not.toContain('Tahoma');
    expect(style.fontSize).toBe('calc(22px * var(--mail-zoom, 1))');
    expect(style.lineHeight).toBe('');
  });

  it('keeps monospace families as the app mono token', () => {
    const { fragment } = prepareMail(
      { html: '<pre style="font-family:Consolas">code</pre>' },
      { theme: 'light', originalColors: false },
    );
    expect((fragment.querySelector('pre') as HTMLElement).style.fontFamily).toBe('var(--font-mono)');
  });
});

describe('mail links', () => {
  it('marks a deceptive visible URL', () => {
    const { fragment } = prepareMail(
      { html: '<a href="https://bank.example/login">https://evil.example/login</a>' },
      { theme: 'light', originalColors: false },
    );
    const anchor = fragment.querySelector('a')!;
    expect(anchor.getAttribute('data-mail-domain')).toBe('bank.example');
    expect(anchor.getAttribute('data-mail-deceptive')).toBe('evil.example');
  });

  it('does not mark a matching URL', () => {
    const { fragment } = prepareMail(
      { html: '<a href="https://bank.example/login">https://bank.example/login</a>' },
      { theme: 'light', originalColors: false },
    );
    expect(fragment.querySelector('a')?.hasAttribute('data-mail-deceptive')).toBe(false);
  });
});

describe('mail images', () => {
  it('moves cid and remote sources into inert attributes', () => {
    const { fragment, cids, remoteImages } = prepareMail(
      {
        html: '<p><img src="cid:logo@1x" alt="logo"></p><p><img src="https://tracker.example/pixel.gif"></p>',
      },
      { theme: 'light', originalColors: false },
    );
    const images = Array.from(fragment.querySelectorAll('img'));
    expect(images[0]!.getAttribute('data-cid')).toBe('logo@1x');
    expect(images[0]!.getAttribute('src')).toBeNull();
    expect(images[1]!.getAttribute('data-remote-src')).toBe('https://tracker.example/pixel.gif');
    expect(images[1]!.getAttribute('src')).toBeNull();
    expect(cids).toEqual(['logo@1x']);
    expect(remoteImages).toEqual(['https://tracker.example/pixel.gif']);
  });
});

describe('mail sanitization', () => {
  it('removes active content and overlay styles', () => {
    const html = htmlOf(
      prepareMail(
        {
          html: `<p onmouseover="steal()">keep</p>
            <img src=x onerror="alert(1)">
            <svg onload="alert(1)"></svg>
            <p style="background:url(https://tracker);position:fixed;z-index:9999">overlay</p>
            <a href="javascript:alert(1)">bad</a>`,
        },
        { theme: 'light', originalColors: false },
      ).fragment,
    );
    expect(html).not.toContain('onmouseover');
    expect(html).not.toContain('onerror');
    expect(html).not.toContain('<svg');
    expect(html).not.toContain('javascript:');
    expect(html).not.toContain('url(');
    expect(html).not.toContain('position');
    expect(html).toContain('keep');
  });
});

describe('mail colour math', () => {
  it('round-trips sRGB through OKLCH', () => {
    const original = { r: 37, g: 105, b: 200 };
    const round = oklchToRgb(rgbToOklch(original));
    expect(Math.abs(round.r - original.r)).toBeLessThan(2);
    expect(Math.abs(round.g - original.g)).toBeLessThan(2);
    expect(Math.abs(round.b - original.b)).toBeLessThan(2);
  });

  it('classifies a plain reply, a branded newsletter and a dark promo', () => {
    expect(classifyHtml('<p style="color:#253035">Hello</p>')).toBe('plain');
    expect(
      classifyHtml('<div style="background-color:#ffffff"><p style="color:#1155cc">Brand news</p></div>'),
    ).toBe('light');
    expect(
      classifyHtml('<div style="background-color:#0b0b0b"><p style="color:#f5f5f5">Dark promo</p></div>'),
    ).toBe('dark');
  });

  it('keeps remapped text readable on a dark canvas', () => {
    const background = parseColor('#ffffff')!;
    const text = parseColor('#777777')!;
    expect(contrastRatio(text, background)).toBeLessThan(4.5);
    // The guard is exercised through the pipeline below.
    const { fragment } = prepareMail(
      {
        html: '<div style="background-color:#ffffff"><p style="color:#777777;font-size:15px">Gray text</p></div>',
      },
      { theme: 'dark', originalColors: false },
    );
    const paragraph = fragment.querySelector('p') as HTMLElement;
    const parent = fragment.querySelector('div') as HTMLElement;
    const textColor = parseColor(paragraph.style.color);
    const backgroundColor = parseColor(parent.style.backgroundColor) ?? parseColor('#1b2028')!;
    expect(textColor).not.toBeNull();
    expect(contrastRatio(textColor!, backgroundColor)).toBeGreaterThanOrEqual(4.4);
  });
});

describe('mail safety limits', () => {
  const options = { theme: 'light' as const, originalColors: false };
  const nested = (depth: number) => `${'<div>'.repeat(depth)}deep text${'</div>'.repeat(depth)}`;

  it('detects over-limit nesting with a linear scan', () => {
    expect(scanHtmlShape('<div><p>normal</p></div>').overLimit).toBe(false);
    expect(scanHtmlShape(nested(2_000)).overLimit).toBe(true);
    expect(scanHtmlShape(`<p>${'x'.repeat(600 * 1024)}</p>`).overLimit).toBe(true);
  });

  it('flattens over-limit HTML to plain text without throwing', () => {
    const input = nested(2_000);
    let prepared: ReturnType<typeof prepareMail> | undefined;

    expect(() => {
      prepared = prepareMail({ html: input }, options);
    }).not.toThrow();

    expect(prepared!.simplified).toBe(true);
    const html = htmlOf(prepared!.fragment);
    expect(html).toContain('deep text');
    expect(html).not.toContain('<div>');
  });

  it('finds real addresses and links in normal plain text', () => {
    const { fragment } = prepareMail(
      { text: 'Write to sara@example.com or read https://example.com/path.' },
      options,
    );
    const hrefs = Array.from(fragment.querySelectorAll('a')).map((anchor) => anchor.getAttribute('href'));
    expect(hrefs).toContain('mailto:sara@example.com');
    expect(hrefs).toContain('https://example.com/path');
  });

  it('renders 200,000 dotted characters quickly and escapes them', () => {
    const text = 'a.a.a.'.repeat(Math.ceil(200_000 / 6)).slice(0, 200_000);
    const started = performance.now();
    const { fragment } = prepareMail({ text }, options);
    const elapsed = performance.now() - started;

    expect(elapsed).toBeLessThan(1_000);
    expect(htmlOf(fragment)).toContain('a.a.a.');
  });
});
