import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { SettingsProvider } from '@/app/settings-context';
import { ActionProvider } from '@/app/actions';
import { I18nProvider } from '@/i18n/i18n';
import { AppErrorBoundary } from '@/components/states/error-boundary';
import { ApprovalApp } from '@/components/approval/approval-app';
import { KeyboardController } from '@/components/shell/keyboard-controller';
import { installNativeMenuGuard } from '@/lib/native-menu';

installNativeMenuGuard();

createRoot(document.getElementById('approval-root')!).render(
  <StrictMode>
    <SettingsProvider>
      <I18nProvider>
        <ActionProvider>
          <AppErrorBoundary>
            <KeyboardController />
            <ApprovalApp />
          </AppErrorBoundary>
        </ActionProvider>
      </I18nProvider>
    </SettingsProvider>
  </StrictMode>,
);
