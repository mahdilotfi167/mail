import { createOpenAI } from '@ai-sdk/openai';
import { createOpenAICompatible } from '@ai-sdk/openai-compatible';
import { createOpenRouter } from '@openrouter/ai-sdk-provider';
import { ToolLoopAgent, isStepCount, tool, type LanguageModel } from 'ai';
import { z } from 'zod';
import { CODEX_BASE, normalizeBaseURL, OPENROUTER_BASE, type ModelInfo, type ProviderId } from './config';
import { codexFetch, fetchCodexCatalog } from './codex/client';
import { assertProviderAccess, exactEndpointFetch, providerFetch, ProviderError, rejectHTTP } from './network';
import { assertSeparateProvider, savedProfile, type ProviderForm, type SavedProfile } from '@/storage/settings';

const listing = z.object({
  id: z.string().min(1).max(512).optional(), slug: z.string().min(1).max(512).optional(),
  name: z.string().nullish(), display_name: z.string().nullish(), description: z.string().nullish(),
  context_length: z.number().positive().nullish(), context_window: z.number().positive().nullish(),
  supported_parameters: z.array(z.string()).nullish(), visibility: z.string().nullish(),
  hidden: z.boolean().optional(),
});

export function normalizeCatalog(id: ProviderId, value: unknown): ModelInfo[] {
  const payload = z.object({ data: z.array(z.unknown()).optional(), models: z.array(z.unknown()).optional() }).parse(value);
  const rows = id === 'codex' ? payload.models ?? payload.data : payload.data;
  if (!rows) throw new ProviderError('catalog');
  const seen = new Set<string>();
  return rows.flatMap(row => {
    const item = listing.safeParse(row).data;
    const modelId = id === 'codex' ? item?.slug ?? item?.id : item?.id;
    if (!item || !modelId || seen.has(modelId) || item.hidden ||
        (id === 'codex' && ['hide', 'hidden', 'unlisted'].includes(item.visibility ?? ''))) return [];
    seen.add(modelId);
    return [{
      id: modelId, name: (item.display_name || item.name || modelId).slice(0, 512),
      description: item.description?.slice(0, 600), contextWindow: item.context_window ?? item.context_length ?? undefined,
      tools: item.supported_parameters?.includes('tools'),
    }];
  }).sort((a, b) => id === 'openrouter' ? Number(b.tools === true) - Number(a.tools === true) : 0);
}

export async function listModels(id: ProviderId, form?: ProviderForm, signal?: AbortSignal): Promise<ModelInfo[]> {
  const stored = id !== 'codex' ? await savedProfile(id) : undefined;
  const baseURL = id === 'custom' ? normalizeBaseURL(form?.baseURL ?? stored?.baseURL ?? '') : '';
  if (id === 'custom') await assertSeparateProvider(baseURL);
  const apiKey = form?.clearKey ? '' : form?.apiKey.trim() || (stored?.baseURL === baseURL ? stored.apiKey : '');
  await assertProviderAccess(id, baseURL);
  const response = id === 'codex' ? await fetchCodexCatalog(signal) :
    await providerFetch(`${id === 'openrouter' ? OPENROUTER_BASE : baseURL}/models`, {
      signal, headers: { Accept: 'application/json', ...(apiKey ? { Authorization: `Bearer ${apiKey}` } : {}) },
    });
  rejectHTTP(response, 'catalog');
  const models = normalizeCatalog(id, await response.json());
  if (id === 'codex' && models.length === 0) throw new ProviderError('codexEmptyCatalog');
  return models;
}

export function getModel(id: ProviderId, profile: SavedProfile): LanguageModel {
  if (!profile.model) throw new ProviderError('response');
  if (id === 'codex') {
    return createOpenAI({ baseURL: CODEX_BASE, apiKey: 'chatgpt-oauth', fetch: codexFetch }).responses(profile.model);
  }
  if (id === 'openrouter') {
    if (!profile.apiKey) throw new ProviderError('auth');
    return createOpenRouter({
      baseURL: OPENROUTER_BASE, apiKey: profile.apiKey,
      fetch: exactEndpointFetch(`${OPENROUTER_BASE}/chat/completions`),
    }).chat(profile.model, { usage: { include: true } });
  }
  const baseURL = normalizeBaseURL(profile.baseURL);
  return createOpenAICompatible({
    name: 'custom', baseURL, apiKey: profile.apiKey || undefined,
    fetch: exactEndpointFetch(`${baseURL}/chat/completions`),
  }).languageModel(profile.model);
}

export async function resolveModel(id: ProviderId) {
  const profile = await savedProfile(id);
  if (!profile) throw new ProviderError('auth');
  if (id === 'custom') await assertSeparateProvider(profile.baseURL);
  await assertProviderAccess(id, profile.baseURL);
  return { model: getModel(id, profile), profile };
}

export const modelOptions = (id: ProviderId) => id === 'codex' ? {
  openai: { store: false, systemMessageMode: 'developer', reasoningSummary: 'auto' },
} : undefined;

/** Probes a single harmless function in a separate request; no extension/mail tools are exposed. */
export async function testConnection(id: ProviderId, signal?: AbortSignal) {
  const { model } = await resolveModel(id);
  if (id === 'custom') {
    try { await listModels(id, undefined, signal); }
    catch (error) {
      // Some gateways omit GET /models. Test the exact saved ID anyway.
      if (error instanceof ProviderError && ['network', 'permission', 'timeout'].includes(error.code)) throw error;
    }
  }
  const common = { model, maxRetries: 0, maxOutputTokens: 32, stopWhen: isStepCount(1), providerOptions: modelOptions(id) };
  const abortSignal = signal ? AbortSignal.any([signal, AbortSignal.timeout(45_000)]) : AbortSignal.timeout(45_000);
  let answerError: unknown;
  const answer = await new ToolLoopAgent({ ...common, onError: ({ error }) => { answerError = error; } }).stream({ prompt: 'Reply with the single word OK.', abortSignal });
  const result = await answer.text;
  abortSignal.throwIfAborted();
  if (answerError) throw answerError;
  if (!result.trim()) throw new ProviderError('noAnswer');
  let probeError: unknown;
  const probe = await new ToolLoopAgent({
    ...common,
    tools: { connection_test: tool({ description: 'Report the word ok in a connection test.', inputSchema: z.object({ word: z.literal('ok') }) }) },
    toolChoice: { type: 'tool', toolName: 'connection_test' },
    onError: ({ error }) => { probeError = error; },
  }).stream({ prompt: 'Call connection_test with word set to ok.', abortSignal });
  const calls = await probe.toolCalls;
  abortSignal.throwIfAborted();
  if (probeError && !(probeError instanceof Error && probeError.name === 'AI_ToolChoiceViolationError')) throw probeError;
  if (!calls.some(call => call.toolName === 'connection_test' && !call.invalid)) throw new ProviderError('probe');
}
