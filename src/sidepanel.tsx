import { createRoot } from 'react-dom/client';
import '@/index.css';

createRoot(document.getElementById('root')!).render(
  <main className="space-y-2 p-6">
    <h1 className="text-xl font-bold">AI Mail Agent</h1>
    <p>Mailbox and AI provider connections are not configured in this build.</p>
  </main>,
);
