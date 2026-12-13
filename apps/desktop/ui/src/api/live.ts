/**
 * Transport for live assistant steps.
 *
 * In the desktop app they arrive as one webview event. In the browser preview
 * and in tests the mock backend pushes them through the same listener set, so
 * the UI has a single code path.
 */
import { isTauri } from './native';
import type { LiveAgentEnvelope } from './types';

export const AGENT_EVENT = 'mailagent://agent-event';

type Listener = (envelope: LiveAgentEnvelope) => void;

const listeners = new Set<Listener>();
let nativeStarted = false;

function dispatch(envelope: LiveAgentEnvelope) {
  for (const listener of listeners) listener(envelope);
}

/** Used by the mock backend only. */
export function emitMockLive(envelope: LiveAgentEnvelope): void {
  dispatch(envelope);
}

export function subscribeLive(listener: Listener): () => void {
  listeners.add(listener);
  if (isTauri() && !nativeStarted) {
    nativeStarted = true;
    void import('@tauri-apps/api/event')
      .then(({ listen }) => listen<LiveAgentEnvelope>(AGENT_EVENT, (event) => dispatch(event.payload)))
      .catch(() => {
        nativeStarted = false;
      });
  }
  return () => {
    listeners.delete(listener);
  };
}
