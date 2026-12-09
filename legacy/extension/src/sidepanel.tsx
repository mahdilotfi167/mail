import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@/index.css';
import { AppProviders } from '@/app/providers';
import { SidePanelApp } from '@/sidepanel/SidePanelApp';

document.documentElement.dataset.surface = 'sidepanel';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <AppProviders>
      <SidePanelApp />
    </AppProviders>
  </StrictMode>,
);
