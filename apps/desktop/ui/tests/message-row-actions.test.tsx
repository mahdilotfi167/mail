import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fireEvent, render, within } from '@testing-library/react';
import { compile } from '@tailwindcss/node';
import { I18nProvider } from '@/i18n/i18n';
import { SettingsProvider } from '@/app/settings-context';
import { TooltipProvider } from '@/components/ui/tooltip';
import { MessageRow } from '@/components/mail/message-row';
import type { ConversationSummary } from '@/api/types';

const item = {
  id: 'c1',
  accountId: 'acc',
  folderId: 'inbox',
  subject: 'Re: a long subject that runs under the hover actions',
  participants: [{ name: 'Parham Damavandi', email: 'p@example.test' }],
  preview: 'preview',
  // The row shows a clock time only for today, so the fixture must be today.
  receivedAt: new Date().toISOString(),
  unreadCount: 0,
  messageCount: 2,
  hasAttachments: true,
  flagged: false,
  categories: [],
  importance: 'normal',
} as unknown as ConversationSummary;

function renderRow(props: { selected?: boolean; compact?: boolean; flagged?: boolean; onFlag?: () => void } = {}) {
  const noop = () => {};
  return render(
    <SettingsProvider>
      <I18nProvider>
        <TooltipProvider>
          <MessageRow
            item={{ ...item, flagged: props.flagged ?? item.flagged }}
            selected={props.selected ?? false}
            compact={props.compact ?? false}
            onOpen={noop}
            onSelect={noop}
            onArchive={noop}
            onDelete={noop}
            onToggleRead={noop}
            onFlag={props.onFlag ?? noop}
          />
        </TooltipProvider>
      </I18nProvider>
    </SettingsProvider>,
  );
}

async function generatedCss(classes: string[]): Promise<string> {
  const base = resolve(__dirname, '../src/styles');
  const compiler = await compile(readFileSync(resolve(base, 'index.css'), 'utf8'), {
    base,
    onDependency() {},
  });
  return compiler.build(classes);
}

const escape = (name: string) => '.' + name.replace(/([:/.\\[\]])/g, '\\$1');

const clean = (text: string | null) => (text ?? '').replace(/[\u200e\u200f\u2066-\u2069]/g, '').trim();
const classesOf = (element: Element) => element.className.toString().split(/\s+/).filter(Boolean);
const rowOf = (container: HTMLElement) => container.querySelector('[role="option"]') as HTMLElement;
const stripOf = (container: HTMLElement) => container.querySelector('[data-row-actions]') as HTMLElement;

describe('message row hover actions: comfortable layout', () => {
  it('puts the actions in the row flow, under the subject, never on top of it', () => {
    const { container } = renderRow();
    const strip = stripOf(container);
    const subject = [...container.querySelectorAll('div')].find((div) => clean(div.textContent) === item.subject && div.children.length === 0)!;

    expect(subject).toBeTruthy();
    // The strip comes after the subject and is not inside it.
    expect(subject.contains(strip)).toBe(false);
    expect(subject.compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // And it shares a parent column with the subject, so they stack instead of overlap.
    expect(subject.parentElement!.contains(strip)).toBe(true);
  });

  it('is not positioned over the row and has no gradient fade', () => {
    const { container } = renderRow();
    for (const element of [stripOf(container), stripOf(container).parentElement!]) {
      const classes = classesOf(element);
      expect(classes).not.toContain('absolute');
      expect(classes.some((name) => /^bg-(linear|gradient)-/.test(name))).toBe(false);
    }
  });

  it('sits at the end of the third line, after the preview, like the time on the first line', () => {
    const { container } = renderRow();
    const strip = stripOf(container);
    const line = strip.parentElement!;
    const preview = [...line.children].find((child) => child !== strip)!;

    expect(classesOf(line)).toContain('flex');
    expect(preview.textContent).toContain('preview');
    // Preview first, actions last, in one flex line: nothing overlaps.
    expect(preview.compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(classesOf(strip)).toContain('shrink-0');
    expect(classesOf(strip)).toContain('justify-end');
    // The preview is never hidden or swapped out.
    expect(classesOf(preview).some((name) => name.includes('opacity-0'))).toBe(false);
  });

  it('takes no space and no clicks until the row is hovered', () => {
    const { container } = renderRow();
    const classes = classesOf(stripOf(container));

    expect(classes).toEqual(expect.arrayContaining(['w-0', 'overflow-hidden', 'opacity-0']));
    expect(classes).toEqual(expect.arrayContaining(['group-hover/row:w-auto', 'group-hover/row:opacity-100']));
    expect(classes).toContain('group-focus-within/row:w-auto');
  });

  it('is inset from the corner by the same amount as the date on the first line', () => {
    const { container } = renderRow();
    const classes = classesOf(stripOf(container));

    // The date ends 12.3px from the right edge (row pe-3 plus the date group's pe-0.5)
    // and sits 8px from the top (row py-2). The button box must mirror both:
    // the same right inset, and 8px from the bottom.
    expect(classes).toContain('me-0.5');
    expect(classes).toContain('-my-1');
    expect(classes).toContain('translate-y-[4px]');
    const dateGroup = [...container.querySelectorAll('span')].find((span) => classesOf(span).includes('pe-0.5'))!;
    expect(dateGroup).toBeTruthy();
    expect(classesOf(rowOf(container).firstElementChild!)).toContain('pe-3');
    expect(classesOf(rowOf(container).querySelector('.pe-3')!)).toContain('py-2');
  });

  it('keeps the same four actions reachable by name', () => {
    const { container } = renderRow();
    const names = [...stripOf(container).querySelectorAll('button')].map((button) => button.getAttribute('aria-label'));

    expect(names).toEqual(['Archive', 'Delete', 'Mark unread', 'Flag latest message']);
  });

  it('explicitly clears only the newest flagged message on a multi-message row', () => {
    let clicked = 0;
    const { container } = renderRow({ flagged: true, onFlag: () => { clicked += 1; } });
    fireEvent.click(within(stripOf(container)).getByRole('button', { name: 'Clear newest flagged message' }));
    expect(clicked).toBe(1);
    expect(within(rowOf(container)).getByLabelText('Flagged')).toBeInTheDocument();
  });

  it('keeps the row height so hovering does not move the list', () => {
    const { container } = renderRow();

    expect(rowOf(container).style.height).toBe('76px');
  });

  it('generates CSS for every class it relies on', async () => {
    const { container } = renderRow();
    const strip = stripOf(container);
    const preview = [...strip.parentElement!.children].find((child) => child !== strip)!;
    const classes = [...new Set([...classesOf(strip), ...classesOf(preview), ...classesOf(strip.parentElement!)])];
    const css = await generatedCss(classes);

    for (const name of classes) expect(css, `${name} must generate CSS`).toContain(escape(name));
  });
});

describe('message row hover actions: compact layout', () => {
  it('replaces the time and icons in place instead of overlaying the subject', () => {
    const { container } = renderRow({ compact: true });
    const strip = stripOf(container);
    const cell = strip.parentElement!;
    const classes = classesOf(strip);

    expect(classes).not.toContain('absolute');
    expect(classes.some((name) => /^bg-(linear|gradient)-/.test(name))).toBe(false);
    // The time and the actions share one cell; the time steps aside on hover.
    const time = [...cell.children].find((child) => child !== strip)!;
    expect(classesOf(time)).toContain('group-hover/row:hidden');
    expect(classes).toContain('group-hover/row:opacity-100');
    expect(cell.textContent).toMatch(/\d{1,2}:\d{2}\s?(AM|PM)/);
  });

  it('is a sibling of the subject column, not inside it', () => {
    const { container } = renderRow({ compact: true });
    const strip = stripOf(container);
    const subject = [...container.querySelectorAll('span')].find((span) => clean(span.textContent) === item.subject)!;

    expect(subject.closest('div')!.contains(strip)).toBe(false);
  });

  it('generates CSS for every class it relies on', async () => {
    const { container } = renderRow({ compact: true });
    const strip = stripOf(container);
    const classes = [...new Set([...classesOf(strip), ...classesOf(strip.parentElement!)])];
    const css = await generatedCss(classes);

    for (const name of classes) expect(css, `${name} must generate CSS`).toContain(escape(name));
  });
});

describe('message row hover actions: selection', () => {
  it('does not change the layout when the row is selected', () => {
    const plain = stripOf(renderRow().container).className;
    const selected = stripOf(renderRow({ selected: true }).container).className;

    expect(selected).toBe(plain);
  });
});
