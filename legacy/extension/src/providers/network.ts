import { providerOrigins, type ProviderId } from './config';

export const ERRORS = {
  permission: 'Allow provider site access to continue.',
  auth: 'The provider rejected your credentials. Check your API key or sign in again.',
  codexSession: 'Your Codex session has ended. Authorize with OpenAI again.',
  codexDevice: 'Could not start device sign-in. Enable it in your ChatGPT account or workspace settings, then try again.',
  codexExpired: 'Authorization code expired. Start again.',
  codexDenied: 'OpenAI authorization was denied. Start again.',
  codexExchange: 'Could not finish OpenAI authorization. Start again.',
  codexBackend: 'Codex could not serve this request. The backend may have changed, or your plan may not include this model.',
  codexEmptyCatalog: 'OpenAI did not list any Codex models. Retry model discovery or enter a model ID available to your account.',
  oauth: 'OpenRouter sign-in did not complete. Try again or paste an API key.',
  quota: 'The provider reported a rate or usage limit. Check your allowance and try again.',
  network: 'Could not reach the provider. Check the endpoint, your network, and site access.',
  response: 'The provider returned an unsupported response. Check the endpoint and model ID.',
  catalog: 'Could not load models. You can still enter an exact model ID.',
  timeout: 'The provider took too long to respond. Try again.',
  size: 'The provider response exceeded the size limit.',
  noAnswer: 'The model did not return a reply. Try again or choose another model.',
  probe: 'The model answered but did not call the test tool. Plain chat is available; choose a different model for tools.',
  storage: 'Could not save or load local data. Try again.',
  exchangeOrigin: 'Use separate addresses for Exchange and the AI provider.',
} as const;

export type ProviderErrorCode = keyof typeof ERRORS;
export class ProviderError extends Error {
  constructor(readonly code: ProviderErrorCode) {
    super(ERRORS[code]);
  }
}

export function errorKey(error: unknown, fallback: ProviderErrorCode = 'response'): string {
  if (error instanceof ProviderError) return error.message;
  // Stream errors cross the SDK's UI boundary as strings; accept our own messages only.
  if (error instanceof Error && Object.values<string>(ERRORS).includes(error.message)) return error.message;
  if (error instanceof DOMException && error.name === 'TimeoutError') return ERRORS.timeout;
  return ERRORS[fallback];
}

export function requestProviderAccess(id: ProviderId, baseURL?: string) {
  // Called directly from a click, without any preceding asynchronous work.
  return chrome.permissions.request({ origins: providerOrigins(id, baseURL) });
}

export async function assertProviderAccess(id: ProviderId, baseURL?: string) {
  if (!await chrome.permissions.contains({ origins: providerOrigins(id, baseURL) })) {
    throw new ProviderError('permission');
  }
}

type Limits = { timeoutMs?: number; maxBytes?: number };

/** Keep limits in force through body consumption, without buffering an SSE stream. */
export async function providerFetch(
  url: string,
  init: RequestInit = {},
  { timeoutMs = 15_000, maxBytes = 5 * 1024 * 1024 }: Limits = {},
): Promise<Response> {
  const timeout = AbortSignal.timeout(timeoutMs);
  const signal = init.signal ? AbortSignal.any([timeout, init.signal]) : timeout;
  let response: Response;
  try {
    response = await fetch(url, {
      ...init, signal, redirect: 'error', credentials: 'omit', cache: 'no-store', referrerPolicy: 'no-referrer',
    });
  } catch (error) {
    if (init.signal?.aborted) throw error;
    throw new ProviderError(timeout.aborted ? 'timeout' : 'network');
  }
  if (Number(response.headers.get('content-length')) > maxBytes) {
    void response.body?.cancel().catch(() => undefined);
    throw new ProviderError('size');
  }
  if (!response.body) return response;

  const reader = response.body.getReader();
  let received = 0;
  const bounded = new ReadableStream<Uint8Array>({
    async pull(controller) {
      try {
        const { done, value } = await reader.read();
        if (done) return controller.close();
        received += value.byteLength;
        if (received > maxBytes) {
          void reader.cancel().catch(() => undefined);
          controller.error(new ProviderError('size'));
        } else {
          controller.enqueue(value);
        }
      } catch (error) {
        controller.error(timeout.aborted ? new ProviderError('timeout') : error);
      }
    },
    cancel: (reason) => reader.cancel(reason),
  });
  return new Response(bounded, { status: response.status, statusText: response.statusText, headers: response.headers });
}

export function rejectHTTP(response: Response, fallback: ProviderErrorCode) {
  if (response.ok) return;
  void response.body?.cancel().catch(() => undefined);
  const code = response.status;
  throw new ProviderError(code === 401 || code === 403 ? 'auth' : code === 402 || code === 429 ? 'quota' : fallback);
}

export const STREAM_LIMITS = { timeoutMs: 180_000, maxBytes: 16 * 1024 * 1024 };

export function exactEndpointFetch(endpoint: string): typeof fetch {
  return async (input, init) => {
    if (String(input) !== endpoint || init?.method !== 'POST') throw new ProviderError('response');
    const response = await providerFetch(endpoint, init, STREAM_LIMITS);
    rejectHTTP(response, 'response');
    return response;
  };
}
