import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import { DEFAULT_SETTINGS, isSettingsKey, PROVIDER_LOCK, readSettings, type Settings } from './settings';

export const PROVIDER_ACTIVITY = 'owaagent:provider-activity';
const SettingsContext = createContext({ state: DEFAULT_SETTINGS, loaded: false, failed: false, providerBusy: false });

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [snapshot, setSnapshot] = useState({ state: DEFAULT_SETTINGS, loaded: false, failed: false });
  const [providerBusy, setProviderBusy] = useState(false);
  useEffect(() => {
    let active = true;
    let request = 0;
    let activityRequest = 0;
    const update = () => {
      const current = ++request;
      void readSettings().then(
        state => {
          if (active && current === request) setSnapshot(previous => ({
            state: {
              ...state,
              agent: JSON.stringify(previous.state.agent) === JSON.stringify(state.agent) ? previous.state.agent : state.agent,
              codex: JSON.stringify(previous.state.codex) === JSON.stringify(state.codex) ? previous.state.codex : state.codex,
            },
            loaded: true, failed: false,
          }));
        },
        () => { if (active && current === request) setSnapshot(previous => ({ ...previous, loaded: false, failed: true })); },
      );
    };
    const updateBusy = () => {
      const current = ++activityRequest;
      void navigator.locks.query().then(({ held }) => {
        if (active && current === activityRequest) setProviderBusy(Boolean(held?.some(lock => lock.name === PROVIDER_LOCK)));
      });
    };
    const onChanged: Parameters<typeof chrome.storage.onChanged.addListener>[0] = (changes, area) => {
      if (area === 'local' && Object.keys(changes).some(isSettingsKey)) update();
    };
    chrome.storage.onChanged.addListener(onChanged);
    chrome.permissions.onAdded.addListener(update);
    chrome.permissions.onRemoved.addListener(update);
    const channel = new BroadcastChannel(PROVIDER_ACTIVITY);
    channel.onmessage = updateBusy;
    window.addEventListener('focus', updateBusy);
    update();
    updateBusy();
    return () => {
      active = false;
      channel.close();
      window.removeEventListener('focus', updateBusy);
      chrome.storage.onChanged.removeListener(onChanged);
      chrome.permissions.onAdded.removeListener(update);
      chrome.permissions.onRemoved.removeListener(update);
    };
  }, []);
  return <SettingsContext.Provider value={{ ...snapshot, providerBusy }}>{children}</SettingsContext.Provider>;
}

export const useSettings = () => useContext(SettingsContext);

export async function withProviderLock(fn: () => Promise<void>) {
  const channel = new BroadcastChannel(PROVIDER_ACTIVITY);
  try {
    return await navigator.locks.request(PROVIDER_LOCK, { ifAvailable: true }, async lock => {
      if (!lock) return false;
      channel.postMessage(null);
      await fn();
      return true;
    });
  } finally {
    channel.postMessage(null);
    channel.close();
  }
}
