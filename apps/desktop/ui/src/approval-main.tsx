import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { SettingsProvider } from '@/app/settings-context';
import { I18nProvider } from '@/i18n/i18n';
import { ApprovalApp } from '@/components/approval/approval-app';
import { installNativeMenuGuard } from '@/lib/native-menu';

installNativeMenuGuard();

createRoot(document.getElementById('approval-root')!).render(
  <StrictMode>
    <SettingsProvider>
      <I18nProvider>
        <ApprovalApp />
      </I18nProvider>
    </SettingsProvider>
  </StrictMode>,
);
