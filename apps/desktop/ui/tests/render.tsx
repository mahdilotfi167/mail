import type { ReactNode } from 'react';
import { render } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { AppProvider } from '@/app/app-context';
import { ActionProvider } from '@/app/actions';
import { TooltipProvider } from '@/components/ui/tooltip';
import { AppShell } from '@/components/shell/app-shell';
import { KeyboardController } from '@/components/shell/keyboard-controller';
import { GlobalActions } from '@/components/shell/global-actions';

export function renderApp(hash = '#/mail/f-inbox') {
  window.location.hash = hash;
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 0 }, mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={0}>
            <ActionProvider>
              <AppProvider>
                <GlobalActions />
                <KeyboardController />
                <AppShell />
              </AppProvider>
            </ActionProvider>
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>,
  );
}

export function Wrapper({ children }: { children: ReactNode }) {
  return <>{children}</>;
}
