import { isTauri } from './native';

export const TRIAGE_EVENT = 'mailagent://triage';

export interface TriageEventPayload {
  changedConversations: string[];
  status: unknown;
}

type Listener = (payload: TriageEventPayload) => void;

const listeners = new Set<Listener>();
let nativeStarted = false;

function dispatch(payload: TriageEventPayload) {
  for (const listener of listeners) listener(payload);
}

export function emitMockTriage(payload: TriageEventPayload): void {
  dispatch(payload);
}

export function subscribeTriage(listener: Listener): () => void {
  listeners.add(listener);
  if (isTauri() && !nativeStarted) {
    nativeStarted = true;
    void import('@tauri-apps/api/event')
      .then(({ listen }) => listen<TriageEventPayload>(TRIAGE_EVENT, (event) => dispatch(event.payload)))
      .catch(() => {
        nativeStarted = false;
      });
  }
  return () => {
    listeners.delete(listener);
  };
}
