import { useEffect, useState } from 'react';
import { errorKey, ProviderError } from '@/providers/network';
import { listModels } from '@/providers/registry';
import { readSettings, saveCatalog, saveModel } from '@/storage/settings';
import { withProviderLock } from '@/storage/settings-context';

/** Restore a usable chat configuration even if sign-in completed with no Options page open. */
export function useCodexModelBootstrap(needed: boolean) {
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState<string>();

  useEffect(() => {
    setError(undefined);
    if (!needed) return;
    const controller = new AbortController();
    const { signal } = controller;
    const load = async () => {
      const { profiles } = await readSettings();
      signal.throwIfAborted();
      const cached = profiles.codex.catalog;
      const models = cached ?? await listModels('codex', undefined, signal);
      const firstModel = models[0];
      if (!firstModel) throw new ProviderError('codexEmptyCatalog');
      signal.throwIfAborted();

      const saved = await withProviderLock(async () => {
        signal.throwIfAborted();
        await saveModel('codex', firstModel.id, { onlyIfMissing: true });
        if (!cached) await saveCatalog('codex', '', models);
      });
      if (!saved) setError('Wait for the current AI request to finish.');
    };
    void load().catch(error => {
      if (!signal.aborted) setError(errorKey(error, 'catalog'));
    });
    return () => controller.abort();
  }, [needed, attempt]);

  return { error, loading: needed && !error, retry: () => setAttempt(current => current + 1) };
}
