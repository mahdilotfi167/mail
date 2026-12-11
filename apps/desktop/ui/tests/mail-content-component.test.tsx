import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, waitFor } from '@testing-library/react';
import { I18nProvider } from '@/i18n/i18n';
import { SettingsProvider } from '@/app/settings-context';
import type { ReactNode } from 'react';
import type { Attachment, MailContent as MailContentValue } from '@/api/types';

const mocks = vi.hoisted(() => ({
  openExternalUrl: vi.fn(async () => {}),
  getAttachmentBytes: vi.fn(async () => new Blob(['image'], { type: 'image/png' })),
  loadRemoteImages: vi.fn(async () => []),
}));

vi.mock('@/api/attachments', () => ({
  openExternalUrl: mocks.openExternalUrl,
  getAttachmentBytes: mocks.getAttachmentBytes,
  loadRemoteImages: mocks.loadRemoteImages,
  saveAttachment: vi.fn(),
  saveAttachments: vi.fn(),
  openAttachment: vi.fn(),
  setTrustedImageSender: vi.fn(),
  isTrustedImageSender: () => false,
}));

const { openExternalUrl, getAttachmentBytes, loadRemoteImages } = mocks;

import { MailContent } from '@/components/mail/content/mail-content';

function Providers({ children }: { children: ReactNode }) {
  return <SettingsProvider><I18nProvider>{children}</I18nProvider></SettingsProvider>;
}

function content(html: string): MailContentValue {
  return { html, text: html.replace(/<[^>]+>/g, ' '), split: 'none', quoted: [] };
}

function shadowOf(container: HTMLElement): ShadowRoot {
  const host = container.querySelector('[aria-label="Message content"]') as HTMLElement;
  expect(host).toBeTruthy();
  const root = host.shadowRoot;
  expect(root).toBeTruthy();
  return root!;
}

const baseProps = {
  accountId: 'acc-1',
  messageId: 'm-1',
  attachments: [] as Attachment[],
  theme: 'light' as const,
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe('MailContent', () => {
  it('opens a normal link through the native command once', async () => {
    const { container } = render(
      <Providers>
        <MailContent {...baseProps} content={content('<p><a href="https://example.com/x">Example</a></p>')} />
      </Providers>,
    );
    const anchor = shadowOf(container).querySelector('a')!;
    fireEvent.click(anchor);
    await waitFor(() => expect(openExternalUrl).toHaveBeenCalledTimes(1));
    expect(openExternalUrl).toHaveBeenCalledWith('https://example.com/x');
  });

  it('confirms a deceptive link before opening it', async () => {
    const { container } = render(
      <Providers>
        <MailContent
          {...baseProps}
          content={content('<p><a href="https://bank.example/login">https://evil.example/login</a></p>')}
        />
      </Providers>,
    );
    const anchor = shadowOf(container).querySelector('a')!;
    fireEvent.click(anchor);
    expect(openExternalUrl).not.toHaveBeenCalled();
    const dialog = container.querySelector('[role="alertdialog"]');
    expect(dialog).toBeTruthy();
    fireEvent.click(dialog!.querySelectorAll('button')[1]!);
    await waitFor(() => expect(openExternalUrl).toHaveBeenCalledWith('https://bank.example/login'));
  });

  it('routes mailto links to the composer instead of the browser', () => {
    const onMailto = vi.fn();
    const { container } = render(
      <Providers>
        <MailContent
          {...baseProps}
          onMailto={onMailto}
          content={content('<p><a href="mailto:a@example.com?subject=Hi">Mail</a></p>')}
        />
      </Providers>,
    );
    fireEvent.click(shadowOf(container).querySelector('a')!);
    expect(onMailto).toHaveBeenCalledWith('mailto:a@example.com?subject=Hi');
    expect(openExternalUrl).not.toHaveBeenCalled();
  });

  it('renders an inline cid image from attachment bytes', async () => {
    const attachments: Attachment[] = [{
      id: 'att-1',
      name: 'logo.png',
      size: 10,
      mime: 'image/png',
      kind: 'image',
      inline: true,
      contentId: 'logo@1x',
    }];
    const { container } = render(
      <Providers>
        <MailContent
          {...baseProps}
          attachments={attachments}
          content={content('<p><img src="cid:logo@1x" alt="logo"></p>')}
        />
      </Providers>,
    );
    const image = shadowOf(container).querySelector('img')!;
    await waitFor(() => expect(image.getAttribute('src')).toBeTruthy());
    expect(getAttachmentBytes).toHaveBeenCalledWith('acc-1', 'm-1', attachments[0]);
  });

  it('offers Ask AI for a selection inside the content', () => {
    const onSelectionAsk = vi.fn();
    const { container } = render(
      <Providers>
        <MailContent
          {...baseProps}
          onSelectionAsk={onSelectionAsk}
          content={content('<p>Select this sentence</p>')}
        />
      </Providers>,
    );
    const shadow = shadowOf(container);
    const paragraph = shadow.querySelector('p')!;
    const range = document.createRange();
    range.selectNodeContents(paragraph);
    // jsdom does not reflect Shadow DOM ranges through window.getSelection, so
    // provide the shape the browser returns.
    const selection = {
      toString: () => 'Select this sentence',
      anchorNode: paragraph.firstChild,
      rangeCount: 1,
      getRangeAt: () => range,
      removeAllRanges: () => {},
    } as unknown as Selection;
    const spy = vi.spyOn(window, 'getSelection').mockReturnValue(selection);
    fireEvent.mouseUp(paragraph);
    const askButton = Array.from(container.querySelectorAll('button')).find((button) => button.textContent?.includes('Ask AI about selection'));
    expect(askButton).toBeTruthy();
    fireEvent.click(askButton!);
    expect(onSelectionAsk).toHaveBeenCalledWith('Select this sentence');
    spy.mockRestore();
  });

  it('keeps remote images as placeholders until allowed', async () => {
    const { container, rerender } = render(
      <Providers>
        <MailContent
          {...baseProps}
          content={content('<p><img src="https://tracker.example/pixel.gif"></p>')}
        />
      </Providers>,
    );
    const image = shadowOf(container).querySelector('img')!;
    expect(image.getAttribute('data-remote-src')).toBe('https://tracker.example/pixel.gif');
    expect(image.getAttribute('src')).toBeNull();
    expect(loadRemoteImages).not.toHaveBeenCalled();

    rerender(
      <Providers>
        <MailContent
          {...baseProps}
          allowRemoteImages
          content={content('<p><img src="https://tracker.example/pixel.gif"></p>')}
        />
      </Providers>,
    );
    await waitFor(() => expect(loadRemoteImages).toHaveBeenCalledWith('m-1', ['https://tracker.example/pixel.gif']));
  });

  it('shows the simplified notice for a flattened body', () => {
    const { container } = render(
      <Providers>
        <MailContent
          {...baseProps}
          content={{ ...content('<p>Plain body</p>'), simplified: true }}
        />
      </Providers>,
    );
    const host = container.querySelector('[data-mail-simplified="true"]');
    expect(host).toBeTruthy();
    expect(host?.querySelector('[role="status"]')?.textContent).toContain('too complex');
  });
});
