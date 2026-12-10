import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { AppProvider } from '@/app/app-context';
import { TooltipProvider } from '@/components/ui/tooltip';
import { AppShell } from '@/components/shell/app-shell';
import { GlobalShortcuts } from '@/components/shell/global-shortcuts';
import { installNativeMenuGuard } from '@/lib/native-menu';
import '@/styles/index.css';

installNativeMenuGuard();

const params = new URLSearchParams(window.location.search);
if (!window.location.hash) {
  if (params.get('window') === 'composer') window.location.hash = '/composer/new';
  else if (params.get('window') === 'message') window.location.hash = '/mail/f-inbox';
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      refetchOnWindowFocus: false,
      staleTime: 10_000,
    },
  },
});

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <SettingsProvider>
        <I18nProvider>
          <TooltipProvider delayDuration={220}>
            <AppProvider>
              <GlobalShortcuts />
              <AppShell />
            </AppProvider>
          </TooltipProvider>
        </I18nProvider>
      </SettingsProvider>
    </QueryClientProvider>
  </StrictMode>,
);
