import { Direction } from 'radix-ui';
import type { ReactNode } from 'react';
import { SettingsProvider, useSettings } from '@/storage/settings-context';
import { I18nProvider, useI18n } from '@/i18n/i18n';
import { ThemeProvider } from '@/theme/theme';
import { ToastProvider } from '@/components/ui/toast';
import { TooltipProvider } from '@/components/ui/tooltip';

function DirectionAndUi({ children }: { children: ReactNode }) {
  const { dir } = useI18n();
  return (
    <Direction.Provider dir={dir}>
      <TooltipProvider delayDuration={250} skipDelayDuration={120}>
        <ToastProvider>{children}</ToastProvider>
      </TooltipProvider>
    </Direction.Provider>
  );
}

function LocaleFromSettings({ children }: { children: ReactNode }) {
  const { state } = useSettings();
  return (
    <I18nProvider
      calendar={state.agent.calendar}
      digits={state.agent.digits}
      timeZone={state.agent.timeZone}
    >
      <DirectionAndUi>{children}</DirectionAndUi>
    </I18nProvider>
  );
}

export function AppProviders({ children }: { children: ReactNode }) {
  return (
    <SettingsProvider>
      <ThemeProvider>
        <LocaleFromSettings>{children}</LocaleFromSettings>
      </ThemeProvider>
    </SettingsProvider>
  );
}
