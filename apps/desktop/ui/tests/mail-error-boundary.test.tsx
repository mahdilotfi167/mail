import { afterEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { AppErrorBoundary, MailErrorBoundary } from '@/components/states/error-boundary';

function Providers({ children }: { children: ReactNode }) {
  return <SettingsProvider><I18nProvider>{children}</I18nProvider></SettingsProvider>;
}

function Boom(): never {
  throw new Error('render failed');
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe('reader error boundaries', () => {
  it('keeps the rest of the reader mounted when one body fails', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(
      <Providers>
        <div>
          <span data-testid="outside">rest of the reader</span>
          <MailErrorBoundary text={'first paragraph\n\nsecond paragraph'}>
            <Boom />
          </MailErrorBoundary>
        </div>
      </Providers>,
    );

    expect(screen.getByTestId('outside')).toBeTruthy();
    expect(screen.getByText('first paragraph')).toBeTruthy();
    expect(screen.getByText('second paragraph')).toBeTruthy();
    expect(screen.getByText(/Showing its text instead/)).toBeTruthy();
  });

  it('shows the root error screen with a reload action', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { container } = render(
      <Providers>
        <AppErrorBoundary>
          <Boom />
        </AppErrorBoundary>
      </Providers>,
    );

    expect(container.querySelector('[data-app-error="true"]')).toBeTruthy();
    expect(screen.getByText('Something went wrong.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Reload' })).toBeTruthy();
  });
});
