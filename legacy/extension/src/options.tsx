import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@/index.css';
import { AppProviders } from '@/app/providers';
import { OptionsApp } from '@/options/OptionsApp';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <AppProviders>
      <OptionsApp />
    </AppProviders>
  </StrictMode>,
);
