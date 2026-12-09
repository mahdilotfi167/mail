import type { ProviderId } from '@/providers/config';
import { savedExchangeServer } from '@/owa/server-config';

function hasExtensionRuntime(): boolean {
  return (
    typeof chrome !== 'undefined' &&
    Boolean(chrome.runtime?.id) &&
    typeof chrome.runtime.getURL === 'function'
  );
}

export function openOptionsAt(provider?: ProviderId | 'exchange'): void {
  const fragment = provider === 'exchange' ? '#exchange' : provider ? `#providers/${provider}` : '';

  if (hasExtensionRuntime()) {
    try {
      if (provider && provider !== 'exchange') {
        localStorage.setItem('owaagent:options-target', provider);
      }
      const url = chrome.runtime.getURL(`options.html${fragment}`);
      if (chrome.tabs?.create) {
        void chrome.tabs.create({ url });
        return;
      }
      void chrome.runtime.openOptionsPage();
      return;
    } catch {
      /* fall through to the browser preview */
    }
  }

  window.open(`options.html${fragment}`, '_blank', 'noopener,noreferrer');
}

export function openOwaMessage(messageId: string): void {
  void savedExchangeServer().then(server => {
    if (server) return chrome.tabs.create({ url: `${server.origin}/owa/?ItemID=${encodeURIComponent(messageId)}` });
  }).catch(() => undefined);
}

export function openExternal(url: string): void {
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== 'https:') return;
    window.open(parsed.toString(), '_blank', 'noopener,noreferrer');
  } catch {
    /* ignore invalid URLs */
  }
}

export function openOwa(origin: string): void {
  window.open(`${origin}/owa/`, '_blank', 'noopener,noreferrer');
}
