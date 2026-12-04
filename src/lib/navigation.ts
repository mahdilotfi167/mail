import type { ProviderId } from '@/providers/config';

function hasExtensionRuntime(): boolean {
  return (
    typeof chrome !== 'undefined' &&
    Boolean(chrome.runtime?.id) &&
    typeof chrome.runtime.getURL === 'function'
  );
}

export function openOptionsAt(provider?: ProviderId): void {
  const fragment = provider ? `#providers/${provider}` : '';

  if (hasExtensionRuntime()) {
    try {
      if (provider) {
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
  const url = `https://email.bluteam.ir/owa/?ItemID=${encodeURIComponent(messageId)}`;
  window.open(url, '_blank', 'noopener,noreferrer');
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

export function openOwa(): void {
  window.open('https://email.bluteam.ir/owa/', '_blank', 'noopener,noreferrer');
}
