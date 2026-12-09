import { useEffect, useState } from 'react';

/** Use the synchronous mirror for first paint, then reconcile with extension storage. */
export function useAppearance<T extends string>(key: string, isValue: (value: unknown) => value is T, fallback: () => T) {
  const [value, setValue] = useState<T>(() => {
    const saved = localStorage.getItem(key);
    return isValue(saved) ? saved : fallback();
  });
  useEffect(() => {
    let active = true;
    let updated = false;
    const apply = (next: T) => {
      localStorage.setItem(key, next);
      setValue(next);
    };
    const listener: Parameters<typeof chrome.storage.onChanged.addListener>[0] = (changes, area) => {
      if (area !== 'local' || !changes[key]) return;
      updated = true;
      const next = changes[key].newValue;
      if (isValue(next)) apply(next);
      else { localStorage.removeItem(key); setValue(fallback()); }
    };
    chrome.storage.onChanged.addListener(listener);
    void chrome.storage.local.get(key).then(values => {
      if (active && !updated && isValue(values[key])) apply(values[key]);
    }).catch(() => undefined);
    return () => { active = false; chrome.storage.onChanged.removeListener(listener); };
  }, [key, isValue, fallback]);

  return [value, (next: T) => {
    localStorage.setItem(key, next);
    setValue(next);
    void chrome.storage.local.set({ [key]: next }).catch(() => undefined);
  }] as const;
}
