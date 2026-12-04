export const PROVIDER_IDS = ['codex', 'openrouter', 'custom'] as const;
export type ProviderId = (typeof PROVIDER_IDS)[number];

export const PROVIDERS = {
  codex: {
    name: 'OpenAI Codex subscription',
    description: 'Authorize your ChatGPT account to use its Codex access. No API key.',
    detail: 'OpenAI authorization',
  },
  openrouter: {
    name: 'OpenRouter',
    description: "Choose from OpenRouter's model catalog using your own API key.",
    detail: 'API key · hosted models',
  },
  custom: {
    name: 'Custom OpenAI-compatible',
    description: 'Connect a hosted API, local model server, or your own gateway.',
    detail: 'Custom endpoint · optional API key',
  },
} as const;

export const OPENROUTER_BASE = 'https://openrouter.ai/api/v1';
export const CODEX_AUTH = 'https://auth.openai.com';
export const CODEX_BASE = 'https://chatgpt.com/backend-api/codex';
export const CODEX_VERIFICATION_URL = `${CODEX_AUTH}/codex/device`;

export interface ModelInfo {
  id: string;
  name: string;
  description?: string;
  contextWindow?: number;
  tools?: boolean;
}

export function normalizeBaseURL(value: string): string {
  const url = new URL(value.trim());
  const loopback = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
  if (
    !(url.protocol === 'https:' || (url.protocol === 'http:' && loopback)) ||
    url.username || url.password || url.href.includes('?') || url.href.includes('#') ||
    url.hostname.replace(/\.$/, '') === 'email.bluteam.ir'
  ) throw new Error('Invalid provider base URL');
  return url.href.replace(/\/+$/, '');
}

export function providerOrigins(id: ProviderId, baseURL = ''): string[] {
  const urls = id === 'codex' ? [CODEX_AUTH, CODEX_BASE] :
    id === 'openrouter' ? [OPENROUTER_BASE] : [normalizeBaseURL(baseURL)];
  // Match patterns cannot scope to a port. The fetch adapter checks the exact URL.
  return urls.map(value => {
    const url = new URL(value);
    return `${url.protocol}//${url.hostname}/*`;
  });
}
