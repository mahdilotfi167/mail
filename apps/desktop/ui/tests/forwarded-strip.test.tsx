import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/react';
import type { ReactNode } from 'react';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { ForwardedStrip } from '@/components/mail/forwarded-strip';

function Providers({ children }: { children: ReactNode }) {
  return <SettingsProvider><I18nProvider>{children}</I18nProvider></SettingsProvider>;
}

const person = (name: string, email: string) => ({ id: email, name, email });

describe('ForwardedStrip', () => {
  it('shows the original sender, date, recipients and subject as UI', () => {
    const { getByLabelText, container } = render(
      <Providers>
        <ForwardedStrip
          headers={{
            from: person('Amin Mahmoudvandi', 'amin@example.test'),
            sent: 'Wednesday, November 18, 2026 2:34 PM',
            to: [person('Reza T', 'reza@example.test'), person('Devops', 'devops@example.test')],
            cc: [person('Hossein K', 'hossein@example.test')],
            subject: 'Re: Release - Stage 3.12',
          }}
        />
      </Providers>,
    );
    expect(getByLabelText('Forwarded message')).toBeTruthy();
    const text = container.textContent ?? '';
    expect(text).toContain('Amin Mahmoudvandi');
    expect(text).toContain('Wednesday, November 18, 2026 2:34 PM');
    expect(text).toContain('Reza T');
    expect(text).toContain('Hossein K');
    expect(text).toContain('Re: Release - Stage 3.12');
    expect(text).not.toContain('From:');
  });

  it('gives a Persian subject a right-to-left direction', () => {
    const { container } = render(
      <Providers>
        <ForwardedStrip headers={{ from: person('سارا احمدی', 's@example.test'), to: [], cc: [], subject: 'صورت جلسه' }} />
      </Providers>,
    );
    const subject = Array.from(container.querySelectorAll('span[dir]')).find((node) => node.textContent?.includes('صورت جلسه'));
    expect(subject?.getAttribute('dir')).toBe('rtl');
  });

  it('collapses long recipient lists to a count', () => {
    const many = Array.from({ length: 6 }, (_, index) => person(`User ${index}`, `u${index}@example.test`));
    const { container } = render(
      <Providers>
        <ForwardedStrip headers={{ from: person('A', 'a@example.test'), to: many, cc: [] }} />
      </Providers>,
    );
    expect(container.textContent).toContain('+3');
    expect(container.textContent).not.toContain('User 5');
  });
});

describe('history with no text', () => {
  it('says so instead of showing an empty card', async () => {
    const { QuotedHistory } = await import('@/components/mail/quoted-history');
    const { fireEvent } = await import('@testing-library/react');
    const { container, getByRole } = render(
      <Providers>
        <QuotedHistory
          accountId="acc"
          messageId="m1"
          attachments={[]}
          theme="light"
          quoted={[{ headers: { from: person('Amin M', 'a@example.test'), to: [], cc: [], subject: 'card-account-stage' } }]}
        />
      </Providers>,
    );
    fireEvent.click(getByRole('button', { name: /earlier message/ }));
    expect(container.textContent).toContain('Amin M');
    expect(container.textContent).toContain('card-account-stage');
    expect(container.textContent).toContain('No message text');
  });
});
