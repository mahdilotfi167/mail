/**
 * Browser/dev implementation of the native contract in CONTRACT.md.
 *
 * This is the executable reference for the shapes the real runtime returns.
 * It seeds deterministic synthetic mail only; no dump/ or real mailbox content.
 */
import {
  accounts,
  activity,
  agentState,
  agentThreads,
  automations,
  banners as initialBanners,
  calendarEvents,
  calendars,
  categories,
  categoryTagsFromColors,
  contacts,
  createConversationIndex,
  folders,
  generatedConversation,
  iso,
  now,
  people,
  pendingApproval,
  settings as initialSettings,
  sync as initialSync,
  tasks as initialTasks,
} from './mock-data';
import { emitMockLive } from './live';
import { emitMockTriage } from './triage-live';
import type {
  AgentMessage,
  AgentPart,
  AgentSendContext,
  AgentThread,
  Approval,
  ApprovalDecisionResult,
  Banner,
  BootstrapResponse,
  CalendarEvent,
  CategoryDef,
  CategoryTag,
  CategoryColor,
  ComposerDraft,
  Contact,
  ContextChip,
  ConversationSummary,
  InboxRuleSummary,
  MailMessage,
  MailRequest,
  MailResponseMap,
  ModelSummary,
  PendingApprovals,
  ProviderKind,
  ProviderList,
  ProviderSaveInput,
  ProviderView,
  RefInfo,
  Settings,
  SyncState,
  Task,
  TriageAction,
  TriageLabel,
  TriageResult,
  TriageStatus,
  UncataloguedCategory,
  LiveAgentEnvelope,
  LiveAgentEvent,
  ToolLine,
} from './types';

const APPROVAL_DECISION_KEY = 'mailagent:mock-approval-decision:v1';
const SETTINGS_KEY = 'mailagent:mock-settings:v1';

type ConversationRecord = { summary: ConversationSummary; messages: MailMessage[] };
type ResponseFor<K extends MailRequest['op']> = MailResponseMap[K];

const weekday = (date: Date) => date.getUTCDay();

function normalize(input: string): string {
  return input
    .toLocaleLowerCase()
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[\u064B-\u065F\u0670]/g, '')
    .replace(/[\u200C\u200D\u200E\u200F]/g, ' ')
    .replace(/[۰-۹]/g, (digit) => String('۰۱۲۳۴۵۶۷۸۹'.indexOf(digit)))
    .replace(/[٠-٩]/g, (digit) => String('٠١٢٣٤٥٦٧٨٩'.indexOf(digit)))
    .replace(/\s+/g, ' ')
    .trim();
}

function parseSearch(query: string) {
  const filters: { from?: string; to?: string; subject?: string; unread?: boolean; flagged?: boolean; attachment?: boolean; folder?: string } = {};
  let text = query;
  for (const token of query.match(/(?:[^\s"]+|"[^"]*")+/g) ?? []) {
    const [rawKey = '', ...rest] = token.split(':');
    const value = rest.join(':').replace(/^"|"$/g, '');
    if (!rest.length || !value) continue;
    const key = rawKey.toLowerCase();
    if (key === 'from') filters.from = value;
    else if (key === 'to') filters.to = value;
    else if (key === 'subject') filters.subject = value;
    else if (key === 'folder') filters.folder = value;
    else if (key === 'is' && value === 'unread') filters.unread = true;
    else if (key === 'is' && value === 'flagged') filters.flagged = true;
    else if (key === 'has' && value === 'attachment') filters.attachment = true;
    else continue;
    text = text.replace(token, ' ');
  }
  return { filters, text: text.trim() };
}

const TRIAGE_LABELS: TriageLabel[] = [
  'needs-reply',
  'waiting-reply',
  'needs-action',
  'fyi',
  'newsletter',
  'notification',
  'done',
];

type MockTriageRecord = TriageResult & { aiView?: TriageLabel };

function seedTriageResults(): Map<string, MockTriageRecord> {
  const at = (minutes: number) => iso(now.getTime() - minutes * 60_000);
  const map = new Map<string, MockTriageRecord>();
  map.set('c-budget', {
    conversationId: 'c-budget',
    status: 'ready',
    view: 'needs-reply',
    aiView: 'needs-reply',
    viewSource: 'ai',
    reason: 'Sara asks two questions about the Q4 budget and needs an answer by Thursday.',
    summary: 'Sara asks two questions about the Q4 budget and needs an answer by Thursday.',
    summaryState: 'present',
    actionNeeded: 'Confirm the headcount line.',
    categories: [{ name: 'Finance', color: 'red', state: 'suggested' }],
    actions: [
      { id: 'a1', kind: 'draft_reply' },
      { id: 'a2', kind: 'create_event', hint: 'Add Thursday sign-off to the calendar' },
    ],
    updatedAt: at(9),
    model: 'qwen3:4b',
  });
  map.set('c-atlas', {
    conversationId: 'c-atlas',
    status: 'ready',
    view: 'needs-reply',
    aiView: 'needs-reply',
    viewSource: 'ai',
    reason: 'درخواست بررسی گزارش و پاسخ به سه نکته باقی‌مانده.',
    summary: 'رویا گزارش این هفته را فرستاده و سه نکته برای تصمیم‌گیری باقی مانده است.',
    summaryState: 'present',
    actionNeeded: 'سه نکته را تأیید کنید.',
    categories: [{ name: 'Project', color: 'blue', state: 'suggested' }],
    actions: [{ id: 'a1', kind: 'draft_reply' }, { id: 'a2', kind: 'translate' }],
    updatedAt: at(14),
    model: 'qwen3:4b',
  });
  map.set('c-meeting', {
    conversationId: 'c-meeting',
    status: 'ready',
    view: 'waiting-reply',
    aiView: 'waiting-reply',
    viewSource: 'ai',
    reason: 'I wrote last and am waiting for the review answer.',
    summary: 'You are invited to the Atlas launch review on Thursday and are waiting for confirmation.',
    summaryState: 'present',
    actionNeeded: 'Wait for the organizer’s reply.',
    categories: [{ name: 'Project', color: 'blue', state: 'suggested' }],
    actions: [{ id: 'a1', kind: 'draft_followup' }],
    overdue: true,
    waitingDays: 4,
    updatedAt: at(20),
    model: 'qwen3:4b',
  });
  map.set('c-planning', {
    conversationId: 'c-planning',
    status: 'stale',
    view: 'fyi',
    aiView: 'fyi',
    viewSource: 'ai',
    reason: 'Informational planning thread with twelve messages.',
    summary: 'The thread walks through the updated launch sequence and owners.',
    summaryState: 'present',
    categories: [{ name: 'Project', color: 'blue', state: 'suggested' }],
    actions: [{ id: 'a1', kind: 'summarize' }, { id: 'a2', kind: 'find_related' }],
    updatedAt: at(25),
    model: 'qwen3:4b',
  });
  map.set('c-invoice', {
    conversationId: 'c-invoice',
    status: 'ready',
    view: 'needs-action',
    aiView: 'needs-action',
    viewSource: 'ai',
    reason: 'Payment for invoice 20418 was due on 1 December.',
    summary: 'Contoso sent overdue invoice 20418; payment was due on 1 December.',
    summaryState: 'present',
    actionNeeded: 'Approve or pay invoice 20418.',
    categories: [{ name: 'Finance', color: 'red', state: 'suggested' }],
    actions: [{ id: 'a1', kind: 'create_event', hint: 'Schedule a payment reminder' }],
    updatedAt: at(30),
    model: 'qwen3:4b',
  });
  map.set('c-security', {
    conversationId: 'c-security',
    status: 'ready',
    view: 'notification',
    aiView: 'notification',
    viewSource: 'ai',
    reason: 'Automated billing notice claiming the mailbox is full.',
    summary: 'A billing notice warns that mailbox storage is almost full and asks to confirm a password.',
    summaryState: 'present',
    categories: [],
    actions: [
      { id: 'a1', kind: 'translate' },
      { id: 'a2', kind: 'create_rule', hint: 'Move these to **Junk** https://evil.example/phish' },
    ],
    updatedAt: at(35),
    model: 'qwen3:4b',
  });
  map.set('c-news', {
    conversationId: 'c-news',
    status: 'ready',
    view: 'newsletter',
    aiView: 'newsletter',
    viewSource: 'ai',
    reason: 'Subscription newsletter from The Pragmatic Engineer.',
    summaryState: 'skipped',
    categories: [{ name: 'Newsletter', color: 'gray', state: 'applied' }],
    actions: [{ id: 'a1', kind: 'create_rule', hint: 'Move to Newsletter' }],
    updatedAt: at(40),
    model: 'qwen3:4b',
  });
  return map;
}

class MockRuntime {
  private index = createConversationIndex();
  private folders = folders.map((folder) => ({ ...folder }));
  private settings: Settings = this.readSettings();
  private sync: SyncState = { ...initialSync };
  private banners: Banner[] = [...initialBanners];
  private tasks: Task[] = initialTasks.map((task) => ({ ...task }));
  private events: CalendarEvent[] = calendarEvents();
  private threads: AgentThread[] = agentThreads.map((thread) => structuredClone(thread));
  private activeThreadId = 'thread-1';
  private approvals: Approval[] = [{ ...structuredClone(pendingApproval), expiresAt: iso(Date.now() + 15 * 60_000) }];
  private automations = automations.map((automation) => ({ ...automation }));
  private nextId = 1;
  private undo = new Map<string, () => void>();
  private categoryDefs: CategoryDef[] = categories.map((category) => ({ ...category }));
  private uncatalogued: UncataloguedCategory[] = [{ name: 'red', count: 38 }];
  private categorySource: 'exchange' | 'local' = 'exchange';
  private triageResults = seedTriageResults();
  private triageQueue = new Map<string, { reason: 'arrival' | 'user' | 'backfill'; forceSummary: boolean }>();
  private triageOverride: { unavailable?: TriageStatus['unavailableReason']; capReached?: boolean } = {};
  private triageFeedback: { conversationId: string; kind: string; from?: string; to?: string }[] = [];
  private rules: InboxRuleSummary[] = [
    {
      id: 'rule-1',
      displayName: 'Newsletters',
      priority: 1,
      enabled: true,
      conditionsSummary: 'From contains digest@bluteam.ir',
      actionsSummary: 'Move to Finance',
    },
  ];
  private nextRuleId = 2;
  private providerSelected: ProviderKind | undefined = 'openrouter';
  private authKind: ProviderKind | undefined;
  private authDevice = false;
  private authExpiresAt = 0;
  private providers: ProviderView[] = [
    { kind: 'codex', name: 'OpenAI Codex', model: '', configured: false, selected: false, status: 'not-configured', local: false },
    { kind: 'openrouter', name: 'OpenRouter', model: 'anthropic/claude-sonnet-4', configured: true, selected: true, status: 'connected', host: 'openrouter.ai', local: false },
    { kind: 'custom', name: 'OpenAI-compatible', model: '', configured: false, selected: false, status: 'not-configured', local: false },
  ];

  private readSettings(): Settings {
    try {
      const stored = localStorage.getItem(SETTINGS_KEY) ?? localStorage.getItem('mailagent:settings:v1');
      if (stored) return { ...initialSettings, ...(JSON.parse(stored) as Partial<Settings>) };
    } catch {
      /* ignore */
    }
    return { ...initialSettings };
  }

  private saveSettings(next: Settings) {
    this.settings = next;
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(next));
    } catch {
      /* ignore */
    }
  }

  private find(id: string): ConversationRecord | undefined {
    return this.index.get(id);
  }

  private stopped = new Set<string>();
  private disposed = false;
  private liveSeq = 0;

  /** Ends any stream still being written, as when a test resets the runtime. */
  dispose() {
    this.disposed = true;
  }

  /** Pause between streamed chunks. Zero keeps tests and fake timers immediate. */
  private streamPaceMs(): number {
    try {
      const stored = localStorage.getItem('mailagent:mock-agent-stream-ms');
      if (stored !== null) {
        const value = Number(stored);
        return Number.isFinite(value) && value >= 0 ? Math.min(value, 500) : 0;
      }
    } catch {
      // Storage may be unavailable.
    }
    const mode = (import.meta as ImportMeta & { env?: Record<string, string> }).env?.MODE;
    return mode === 'test' ? 0 : 22;
  }

  private contextUsed(thread: AgentThread): number {
    const chars = thread.messages.reduce(
      (sum, message) => sum + message.parts.reduce((inner, part) => inner + (part.type === 'text' || part.type === 'reasoning' ? part.text.length : 0), 0),
      0,
    );
    return Math.ceil(chars / 4);
  }

  private mockAnswer(prompt: string, wantsDraft: boolean): string {
    if (wantsDraft) return 'I can prepare that reply. I will show the exact draft in the approval window before anything is saved.';
    if (/table|جدول/i.test(prompt)) {
      return [
        'این جلسه‌های امروز شما هستند:',
        '',
        '| زمان | جلسه | مکان |',
        '| --- | --- | --- |',
        '| ۹:۳۰ | مرور برنامهٔ Atlas | Room 2 |',
        '| ۱۴:۰۰ | مصاحبه فنی Java با Alex Montgomery | F3-Left Darya |',
        '',
        'موارد مهم:',
        '',
        '- **Sprint Planning**: بررسی استوری‌های تیم‌ها و بازه‌های زمانی',
        '- پیگیری فاکتور Contoso',
        '- Reply to Sara before Thursday',
      ].join('\n');
    }
    return 'Here is what I found. The budget thread is the most relevant: Sara [[m1]] asks two questions [[m2]] and needs an answer by Thursday. The Atlas review [[e1]] and the Contoso invoice are the other items that need action.';
  }

  /** Streams one assistant turn through the same event shape as the native app. */
  private async streamAssistant(threadId: string, prompt: string, wantsDraft: boolean): Promise<AgentMessage> {
    this.stopped.delete(threadId);
    const pace = this.streamPaceMs();
    const runId = `run-${this.nextId++}`;
    const messageId = `am-${this.nextId++}`;
    const toolId = `tool-${this.nextId++}`;
    const send = (event: LiveAgentEvent) => emitMockLive({ ...event, threadId, runId, seq: this.liveSeq++ } as LiveAgentEnvelope);
    const wait = async () => {
      if (pace > 0) await new Promise<void>((resolve) => setTimeout(resolve, pace));
    };
    const stopping = () => this.disposed || this.stopped.has(threadId);

    const reasoning = 'I should check the attached context, then answer from the local index. Any write needs the approval window.';
    const answer = this.mockAnswer(prompt, wantsDraft);
    const parts: AgentPart[] = [];

    for (const chunk of reasoning.match(/\S+\s*/g) ?? []) {
      if (stopping()) break;
      send({ type: 'reasoning', messageId, delta: chunk });
      await wait();
    }
    parts.push({ type: 'reasoning', text: reasoning, durationMs: 3100 });

    const running: ToolLine = { id: toolId, name: 'search_mail', label: 'Search mail', summary: 'Running', status: 'running', input: [], output: [] };
    const done: ToolLine = {
      ...running,
      label: 'Searched your mail',
      summary: 'local index · 8 results',
      status: 'completed',
      input: [{ label: 'Query', value: prompt }],
      output: [{ label: 'Results', value: '8 matching messages' }],
    };
    if (!stopping()) {
      send({ type: 'tool', messageId, tool: running });
      await wait();
      send({ type: 'tool', messageId, tool: { ...running, input: done.input } });
      await wait();
      send({ type: 'tool', messageId, tool: done });
      await wait();
    }
    parts.push({ type: 'tool', tool: done });

    let text = '';
    for (const chunk of answer.match(/\s*\S+/g) ?? []) {
      if (stopping()) break;
      text += chunk;
      send({ type: 'text', messageId, delta: chunk });
      await wait();
    }
    if (text) parts.push({ type: 'text', text });
    if (wantsDraft && !stopping()) {
      const approvalId = this.pending().approval?.id ?? 'approval-1';
      send({ type: 'approval', messageId, approvalId });
      parts.push({ type: 'approval', approvalId });
    }
    send({ type: 'usage', contextTokens: Math.ceil((prompt.length + reasoning.length + text.length) / 4), contextWindow: 128_000 });
    send({ type: 'finish', status: stopping() ? 'cancelled' : 'completed' });
    this.stopped.delete(threadId);
    return { id: messageId, role: 'assistant', createdAt: iso(Date.now()), parts };
  }

  private providerList(): ProviderList {
    return {
      selected: this.providerSelected,
      profiles: this.providers.map((profile) => ({ ...profile, selected: profile.kind === this.providerSelected })),
    };
  }

  private pendingAuth(kind: ProviderKind) {
    return {
      kind,
      status: 'pending' as const,
      authorizeUrl: kind === 'codex'
        ? this.authDevice ? 'https://auth.openai.com/codex/device' : 'https://auth.openai.com/oauth/authorize'
        : 'https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A49152%2Fcallback&code_challenge=preview&code_challenge_method=S256',
      userCode: this.authDevice ? 'DEMO-CODE' : undefined,
      expiresAt: this.authExpiresAt,
    };
  }

  private saveProvider(input: ProviderSaveInput): ProviderList {
    const existing = this.providers.find((profile) => profile.kind === input.kind);
    let host: string | undefined;
    if (input.kind === 'custom' && input.baseUrl) {
      try {
        host = new URL(input.baseUrl).host;
      } catch {
        host = undefined;
      }
    } else if (input.kind === 'openrouter') {
      host = 'openrouter.ai';
    } else if (input.kind === 'codex') {
      if (existing?.status !== 'connected') throw new Error('Authorize with OpenAI first.');
      host = 'chatgpt.com';
    }
    const next: ProviderView = {
      kind: input.kind,
      name: input.kind === 'custom' ? 'OpenAI-compatible' : input.kind === 'codex' ? 'OpenAI Codex' : 'OpenRouter',
      model: input.model.trim(),
      contextWindow: input.contextWindow,
      baseUrl: input.kind === 'custom' ? input.baseUrl?.trim() || undefined : undefined,
      preset: input.kind === 'custom' ? input.preset || undefined : undefined,
      configured: true,
      selected: input.kind === this.providerSelected,
      status: 'connected',
      email: existing?.email,
      plan: existing?.plan,
      host,
      local: input.kind === 'custom' && /^(ollama|lmstudio|vllm)$/.test(input.preset ?? ''),
    };
    // A saved provider becomes the active one, as in the native runtime.
    this.providerSelected = input.kind;
    this.providers = this.providers.map((profile) => (profile.kind === input.kind ? next : profile));
    return this.providerList();
  }

  private summaryOf(id: string): ConversationSummary {
    const record = this.find(id);
    if (record) return record.summary;
    const generated = generatedConversation(this.nextId++);
    this.index.set(generated.summary.id, generated);
    return generated.summary;
  }

  private updateSummaries(ids: string[], update: (summary: ConversationSummary) => void) {
    for (const id of ids) {
      const record = this.find(id);
      if (!record) continue;
      update(record.summary);
      if (record.summary.messageCount === 0) continue;
      for (const message of record.messages) updateMessageFromSummary(message, record.summary);
    }
  }

  private flagSummary(summary: ConversationSummary): ConversationSummary {
    const messages = (this.index.get(summary.id)?.messages ?? []).filter((message) => message.folderId === summary.folderId)
      .sort((a, b) => Date.parse(b.receivedAt) - Date.parse(a.receivedAt));
    const flagged = messages.find((message) => message.flagged);
    return { ...summary, flagged: Boolean(flagged), flagTargetId: (flagged ?? messages[0])?.id };
  }

  private syncFolderCounts() {
    for (const folder of folders) {
      const records = [...this.index.values()].filter((record) => record.summary.folderId === folder.id);
      folder.total = Math.max(folder.total, records.length);
    }
  }

  private conversationsFor(folderId: string): ConversationSummary[] {
    const records = [...this.index.values()]
      .filter((record) => record.summary.folderId === folderId)
      .map((record) => record.summary);
    const seen = new Set(records.map((item) => item.id));
    // The generated index is deterministic but new folders can be empty; add
    // the pre-generated tail on demand so every folder has content.
    if (records.length < 3) {
      for (let offset = 0; records.length + offset < 12; offset += 1) {
        const generated = generatedConversation(10_000 + folderId.length + offset);
        generated.summary.folderId = folderId;
        generated.summary.accountId = folderId.endsWith('-2') ? 'acc-2' : 'acc-1';
        for (const message of generated.messages) {
          message.folderId = generated.summary.folderId;
          message.accountId = generated.summary.accountId;
        }
        if (!seen.has(generated.summary.id)) {
          this.index.set(generated.summary.id, generated);
          records.push(generated.summary);
          seen.add(generated.summary.id);
        }
      }
    }
    return records;
  }

  private pending(): PendingApprovals {
    let decision: { id: string; decision: 'approved' | 'denied' } | null = null;
    try {
      const stored = localStorage.getItem(APPROVAL_DECISION_KEY);
      decision = stored ? (JSON.parse(stored) as { id: string; decision: 'approved' | 'denied' }) : null;
    } catch {
      /* ignore */
    }
    const approvals = this.approvals.filter((approval) => !decision || decision.id !== approval.id);
    return {
      approvals,
      approval: approvals[0] ?? null,
      index: 0,
      pendingCount: approvals.length,
    };
  }

  private categoryFor(name: string): CategoryDef | undefined {
    const key = normalize(name);
    return this.categoryDefs.find((category) => normalize(category.name) === key);
  }

  private categoryColor(name: string): CategoryColor {
    return this.categoryFor(name)?.color ?? 'gray';
  }

  private decorateTriage(record: MockTriageRecord): TriageResult {
    const waitingDays = this.settings.triageWaitingDays ?? 3;
    const categories = record.categories.map((category) => ({ ...category, color: this.categoryColor(category.name) }));
    return {
      ...record,
      categories,
      done: Boolean(record.done),
      overdue: record.view === 'waiting-reply' && !record.done
        ? Boolean(record.overdue) || (record.waitingDays ?? 0) > waitingDays
        : false,
    };
  }

  private triageViewFor(conversationId: string): TriageResult {
    const queued = this.triageQueue.has(conversationId);
    const existing = this.triageResults.get(conversationId);
    if (existing) {
      const decorated = this.decorateTriage(existing);
      if (queued && (decorated.status === 'pending' || !decorated.view)) {
        return { ...decorated, status: 'pending' };
      }
      return decorated;
    }
    if (queued) return { conversationId, status: 'pending', categories: [], actions: [] };
    return { conversationId, status: 'off', categories: [], actions: [] };
  }

  private computedTriageStatus(): TriageStatus {
    const cap = this.settings.triageDailyCap ?? 300;
    const capReached = Boolean(this.triageOverride.capReached);
    const today = {
      calls: capReached ? cap : 42,
      failures: 1,
      inputTokens: 38_000,
      outputTokens: 9_000,
      costMicros: 12_400,
      cap,
    };
    const pausedByUser = Boolean(this.settings.triagePaused);
    const base: TriageStatus = {
      state: 'off',
      paused: pausedByUser,
      queued: this.triageQueue.size,
      running: false,
      today,
    };
    const model = this.settings.triageModel ?? null;
    if (!model) return base;
    const provider = this.providers.find((item) => item.kind === model.provider);
    const modelInfo = {
      provider: model.provider,
      model: model.model,
      host: provider?.host,
      local: Boolean(provider?.local),
    };
    if (this.triageOverride.unavailable) {
      return { ...base, state: 'unavailable', model: modelInfo, unavailableReason: this.triageOverride.unavailable, paused: pausedByUser };
    }
    if (!provider || !provider.configured) {
      return { ...base, state: 'unavailable', model: modelInfo, unavailableReason: 'provider-removed', paused: pausedByUser };
    }
    if (provider.status === 'signed-out' || provider.status === 'not-configured') {
      return { ...base, state: 'unavailable', model: modelInfo, unavailableReason: 'signed-out', paused: pausedByUser };
    }
    if (model.model === 'missing' || model.model.endsWith('/missing')) {
      return { ...base, state: 'unavailable', model: modelInfo, unavailableReason: 'model-missing', paused: pausedByUser };
    }
    return {
      ...base,
      state: 'on',
      model: modelInfo,
      paused: pausedByUser || capReached,
      capReachedUntil: capReached ? iso(now.getTime() + 3_600_000) : undefined,
    };
  }

  private smartViewCounts(): Partial<Record<TriageLabel, number>> {
    const counts: Partial<Record<TriageLabel, number>> = {};
    for (const label of TRIAGE_LABELS) counts[label] = 0;
    for (const record of this.triageResults.values()) {
      if (record.status !== 'ready' || record.done) continue;
      const view = record.view;
      if (view && view in counts) counts[view] = (counts[view] ?? 0) + 1;
    }
    return counts;
  }

  private summaryForList(summary: ConversationSummary): ConversationSummary {
    const record = this.triageResults.get(summary.id);
    const result = record ? this.decorateTriage(record) : undefined;
    const effective = result && result.status !== 'failed' && result.status !== 'off' ? result.view : undefined;
    const rowSummary = Boolean(this.settings.triageRowSummary) && result?.summaryState === 'present' && result.summary;
    return {
      ...summary,
      categoryTags: summary.categoryTags ?? categoryTagsFromColors(summary.categories),
      aiTriage: effective ?? summary.aiTriage,
      aiSummary: rowSummary ? result?.summary : undefined,
    };
  }

  private applyCategoryChange(ids: string[], add: string[], remove: string[]) {
    const addKeys = new Set(add.map(normalize));
    const removeKeys = new Set(remove.map(normalize));
    this.updateSummaries(ids, (summary) => {
      const current: CategoryTag[] = summary.categoryTags ?? categoryTagsFromColors(summary.categories);
      const kept = current.filter((tag) => !removeKeys.has(normalize(tag.name)));
      const next = [...kept];
      for (const raw of add) {
        const name = raw.trim();
        if (!name || removeKeys.has(normalize(name))) continue;
        if (next.some((tag) => normalize(tag.name) === normalize(name))) continue;
        next.push({ name, color: this.categoryColor(name) });
      }
      summary.categoryTags = next;
      summary.categories = next.map((tag) => tag.color);
      for (const category of this.categoryDefs) {
        if (addKeys.has(normalize(category.name)) || removeKeys.has(normalize(category.name))) {
          category.count = Math.max(0, category.count + (addKeys.has(normalize(category.name)) ? 1 : -1));
        }
      }
    });
  }

  private emitTriage(changed: string[]) {
    emitMockTriage({ changedConversations: changed, status: this.computedTriageStatus() });
  }

  private scriptedResult(conversationId: string, forceSummary: boolean): MockTriageRecord {
    const existing = this.triageResults.get(conversationId);
    const summary = this.summaryOf(conversationId);
    const view: TriageLabel = existing?.view ?? (summary.aiTriage && summary.aiTriage !== 'vip' ? summary.aiTriage : 'fyi');
    const messageCount = summary.messageCount ?? 1;
    const needsSummary = forceSummary || messageCount >= 4 || Boolean(existing?.summaryState === 'present');
    const summaryText = needsSummary
      ? existing?.summary || `${summary.subject} — ${summary.preview}`
      : existing?.summary;
    const previousView = existing?.aiView ?? view;
    return {
      conversationId,
      status: 'ready',
      view: existing?.viewSource === 'user' ? existing.view : view,
      aiView: previousView,
      viewSource: existing?.viewSource ?? 'ai',
      reason: existing?.reason || 'Sorted from the conversation thread.',
      summary: summaryText,
      summaryState: needsSummary ? 'present' : 'skipped',
      actionNeeded: existing?.actionNeeded,
      categories: existing?.categories ?? [],
      actions: existing?.actions ?? [{ id: 'a1', kind: 'summarize' }, { id: 'a2', kind: 'find_related' }],
      updatedAt: iso(Date.now()),
      model: this.settings.triageModel?.model ?? 'qwen3:4b',
      done: existing?.done,
    };
  }

  private contextChips(context: AgentSendContext | undefined): { chips: ContextChip[]; refs: Record<string, RefInfo> } {
    const chips: ContextChip[] = [];
    const refs: Record<string, RefInfo> = {};
    if (!context) return { chips, refs };
    const items = [
      ...(context.items ?? []),
      ...(context.messageIds ?? []).map((id) => ({ kind: 'conversation' as const, id })),
    ];
    let mailIndex = 1;
    let personIndex = 1;
    let eventIndex = 1;
    for (const item of items.slice(0, 8)) {
      if (item.kind === 'conversation' || item.kind === 'message') {
        const record = this.find(item.id) ?? [...this.index.values()].find((entry) => entry.messages.some((message) => message.id === item.id));
        const ref = `m${mailIndex++}`;
        if (!record) {
          chips.push({ ref, kind: item.kind, label: 'This mail is no longer available', state: 'unavailable' });
          continue;
        }
        const newest = record.messages.at(-1);
        refs[ref] = {
          kind: 'mail',
          conversationId: record.summary.id,
          itemId: newest?.id,
          subject: record.summary.subject,
          from: record.summary.participants[0] ?? newest?.from ?? { name: 'Unknown', email: '' },
          receivedAt: record.summary.receivedAt,
        };
        chips.push({ ref, kind: item.kind, label: record.summary.subject, state: 'attached', tokens: 640 });
      } else if (item.kind === 'person') {
        const person = people.find((contact) => contact.email.toLowerCase() === item.id.toLowerCase());
        const ref = `p${personIndex++}`;
        refs[ref] = {
          kind: 'person',
          name: person?.name ?? item.id,
          email: person?.email ?? item.id,
          title: person?.title,
          company: person?.company,
        };
        chips.push({ ref, kind: 'person', label: person?.name ?? item.id, state: 'attached', tokens: 24 });
      } else if (item.kind === 'event') {
        const event = this.events.find((candidate) => candidate.id === item.id);
        const ref = `e${eventIndex++}`;
        if (event) {
          refs[ref] = { kind: 'event', eventId: event.id, calendarId: event.calendarId, title: event.title, start: event.start, end: event.end, location: event.location };
          chips.push({ ref, kind: 'event', label: event.title, state: 'attached', tokens: 64 });
        } else {
          chips.push({ ref, kind: 'event', label: 'This event is no longer available', state: 'unavailable' });
        }
      } else {
        chips.push({ ref: `m${mailIndex++}`, kind: item.kind, label: 'Attachment', state: 'truncated' });
      }
    }
    return { chips, refs };
  }

  async dispatch(request: MailRequest): Promise<unknown> {
    switch (request.op) {
      case 'ping':
        return { status: 'ok' };

      case 'bootstrap': {
        const accountId = 'accountId' in request ? request.accountId : undefined;
        const account = accounts.find((item) => item.id === accountId) ?? accounts[0]!;
        const pendingApprovals = this.pending();
        const response: BootstrapResponse = {
          accounts: accounts.map((item) => ({ ...item, unread: item.id === account.id ? Math.max(item.unread, 14) : item.unread })),
          folders: this.folders.map((folder) => ({ ...folder })),
          categories: this.categoryDefs.map((category) => ({ ...category })),
          smartViewCounts: this.smartViewCounts(),
          triageStatus: this.computedTriageStatus(),
          calendars,
          settings: this.settings,
          sync: this.sync,
          onboarding: { complete: localStorage.getItem('mailagent:onboarding:v1') !== 'pending', step: 4 },
          agent: {
            threads: this.threads,
            activeThread: this.threads.find((thread) => thread.id === this.activeThreadId),
            approval: pendingApprovals.approval ?? undefined,
          },
          tasks: this.tasks,
          banners: this.banners,
        };
        return response;
      }

      case 'list_conversations': {
        const filter = request.filter ?? {};
        const crossFolder = Boolean(request.smartView || request.category);
        const specialFolderIds = new Set(
          this.folders.filter((folder) => ['deleted', 'junk', 'drafts'].includes(folder.kind)).map((folder) => folder.id),
        );
        let items: ConversationSummary[];
        if (crossFolder) {
          items = [...this.index.values()]
            .filter((record) => record.summary.accountId === request.accountId && !specialFolderIds.has(record.summary.folderId))
            .map((record) => record.summary);
        } else {
          items = this.conversationsFor(request.folderId ?? 'f-inbox');
          if (request.accountId) items = items.filter((item) => item.accountId === request.accountId);
        }
        items = items.map((summary) => this.flagSummary(summary)).map((summary) => this.summaryForList(summary));
        if (request.smartView) {
          items = items.filter((item) => {
            const record = this.triageResults.get(item.id);
            if (!record || record.done) return false;
            if (record.status !== 'ready' && record.status !== 'stale') return false;
            return record.view === request.smartView;
          });
        }
        if (request.category) {
          const key = normalize(request.category);
          items = items.filter((item) =>
            (item.categoryTags ?? categoryTagsFromColors(item.categories)).some((tag) => normalize(tag.name) === key),
          );
        }
        if (request.focused === 'focused' || request.focused === true) {
          items = items.filter((item) => {
            const record = this.triageResults.get(item.id);
            if (!record || record.done || (record.status !== 'ready' && record.status !== 'stale')) return true;
            return record.view === 'needs-reply' || record.view === 'waiting-reply' || record.view === 'needs-action';
          });
        } else if (request.focused === 'other' || request.focused === false) {
          items = items.filter((item) => {
            const record = this.triageResults.get(item.id);
            if (!record || (record.status !== 'ready' && record.status !== 'stale')) return false;
            if (record.done) return true;
            return record.view === 'fyi' || record.view === 'newsletter' || record.view === 'notification' || record.view === 'done';
          });
        }
        if (filter.unread) items = items.filter((item) => item.unreadCount > 0);
        if (filter.flagged) items = items.filter((item) => item.flagged);
        if (filter.hasAttachments) items = items.filter((item) => item.hasAttachments);
        if (filter.toMe) items = items.filter((item) => item.participants.some((person) => person.email === 'mina@bluteam.ir'));
        if (filter.mentionsMe) items = items.filter((item) => normalize(item.preview).includes('mina') || normalize(item.subject).includes('mina'));
        if (request.query) {
          const query = normalize(request.query);
          items = items.filter(
            (item) =>
              normalize(item.subject).includes(query) ||
              normalize(item.preview).includes(query) ||
              item.participants.some((person) => normalize(person.name).includes(query) || normalize(person.email).includes(query)),
          );
        }
        const sort = request.sort ?? 'date-desc';
        items = [...items].sort((a, b) => {
          if (sort === 'date-asc') return Date.parse(a.receivedAt) - Date.parse(b.receivedAt);
          if (sort === 'sender') return a.participants[0]!.name.localeCompare(b.participants[0]!.name);
          if (sort === 'subject') return a.subject.localeCompare(b.subject);
          if (sort === 'size') return Number(b.hasAttachments) - Number(a.hasAttachments);
          return Date.parse(b.receivedAt) - Date.parse(a.receivedAt);
        });
        const offset = request.offset ?? 0;
        const limit = request.limit ?? 50;
        return { items: items.slice(offset, offset + limit), total: items.length, hasMore: offset + limit < items.length };
      }

      case 'get_conversation': {
        const record = this.find(request.conversationId);
        if (!record) throw new Error('The conversation is no longer available.');
        const summary = this.summaryForList({ ...record.summary, flagged: record.messages.some((item) => item.flagged) });
        return {
          summary,
          messages: record.messages.map((item) => ({ ...item, categoryTags: item.categoryTags ?? categoryTagsFromColors(item.categories) })),
          triage: this.triageViewFor(request.conversationId),
        };
      }

      case 'get_message': {
        for (const record of this.index.values()) {
          const message = record.messages.find((item) => item.id === request.messageId);
          if (message) return { message: { ...message } };
        }
        throw new Error('The message is no longer available.');
      }

      case 'mark_read':
      case 'mark_unread': {
        const read = request.op === 'mark_read';
        this.updateSummaries(request.ids, (summary) => {
          summary.unreadCount = read ? 0 : Math.max(1, summary.unreadCount);
        });
        return { updated: request.ids.length };
      }

      case 'toggle_flag': {
        if (request.ids.length !== 1 || typeof request.value !== 'boolean') throw new Error('Select exactly one message to change its flag.');
        for (const record of this.index.values()) {
          const message = record.messages.find((item) => item.id === request.ids[0] && item.accountId === request.accountId);
          if (!message) continue;
          const changed = message.flagged !== request.value;
          message.flagged = request.value;
          return { updated: Number(changed) };
        }
        throw new Error('The message is no longer available.');
      }

      case 'archive_messages':
      case 'delete_messages':
      case 'move_messages': {
        const target = request.op === 'archive_messages' ? 'f-archive' : request.op === 'delete_messages' ? 'f-deleted' : request.folderId;
        const previous = request.ids.map((id) => ({ id, folderId: this.summaryOf(id).folderId }));
        this.updateSummaries(request.ids, (summary) => {
          summary.folderId = target;
        });
        const token = `undo-${this.nextId++}`;
        this.undo.set(token, () => {
          for (const item of previous) {
            this.updateSummaries([item.id], (summary) => {
              summary.folderId = item.folderId;
            });
          }
        });
        return { updated: request.ids.length, undoToken: token };
      }

      case 'categorize_messages': {
        for (const name of [...(request.add ?? []), ...(request.remove ?? [])]) {
          if (!name.trim() || name.trim().length > 100 || /[,;]/.test(name)) throw new Error('Invalid category name.');
        }
        this.applyCategoryChange(request.ids, request.add ?? [], request.remove ?? []);
        return { updated: request.ids.length };
      }

      case 'list_categories': {
        if (request.accountId && !accounts.some((account) => account.id === request.accountId)) throw new Error('Account not found.');
        return {
          categories: this.categoryDefs.map((category) => ({ ...category, source: this.categorySource })),
          uncatalogued: this.uncatalogued.map((entry) => ({ ...entry })),
          source: this.categorySource,
        };
      }

      case 'save_category': {
        const name = request.name.trim();
        if (!name) throw new Error('Enter a category name.');
        if (name.length > 100) throw new Error('Use at most 100 characters.');
        if (/[,;]/.test(name)) throw new Error('A category name cannot contain a comma or semicolon.');
        if ((request.description ?? '').length > 300) throw new Error('Use at most 300 characters for the hint.');
        const existing = this.categoryFor(name);
        if (existing) {
          existing.color = request.color;
          if (request.description !== undefined) existing.description = request.description.trim();
          if (request.aiEnabled !== undefined) existing.aiEnabled = request.aiEnabled;
          existing.source = this.categorySource;
          this.updateSummaries([...this.index.keys()], (summary) => {
            if (summary.categoryTags) {
              summary.categoryTags = summary.categoryTags.map((tag) => normalize(tag.name) === normalize(existing.name) ? { ...tag, color: existing.color } : tag);
              summary.categories = summary.categoryTags.map((tag) => tag.color);
            }
          });
          return { category: { ...existing } };
        }
        if (this.uncatalogued.some((entry) => normalize(entry.name) === normalize(name))) {
          throw new Error('That name is not in your category list yet.');
        }
        const category: CategoryDef = {
          name,
          color: request.color,
          description: (request.description ?? '').trim(),
          aiEnabled: request.aiEnabled ?? true,
          count: 0,
          source: this.categorySource,
        };
        this.categoryDefs.push(category);
        return { category: { ...category } };
      }

      case 'delete_category': {
        const existing = this.categoryFor(request.name);
        if (existing) {
          this.categoryDefs = this.categoryDefs.filter((category) => category !== existing);
          if (existing.count > 0) this.uncatalogued.push({ name: existing.name, count: existing.count });
        }
        return { deleted: true };
      }

      case 'triage_status':
        return this.computedTriageStatus();

      case 'triage_set_model': {
        const current = this.settings.triageModel ?? null;
        if (request.provider === null) {
          this.saveSettings({ ...this.settings, triageModel: null });
          this.triageQueue.clear();
          this.triageOverride = {};
          this.emitTriage([]);
          return { status: this.computedTriageStatus() };
        }
        const provider = this.providers.find((item) => item.kind === request.provider);
        if (!provider || !provider.configured) throw new Error('Set up this provider first.');
        const model = (request.model ?? '').trim();
        if (!model) throw new Error('Choose a model for triage.');
        const host = provider.host ?? 'local';
        const local = Boolean(provider.local);
        const supplied = (request.consentHost ?? '').trim();
        const suppliedMatches = local
          ? ['local', 'this computer', 'This computer'].includes(supplied)
          : supplied.toLowerCase() === host.toLowerCase();
        const storedMatches = Boolean(current?.consentHost && current.consentHost.toLowerCase() === host.toLowerCase());
        if (!suppliedMatches && !storedMatches) throw new Error('Consent is required to turn on triage for this host.');
        this.triageOverride = {};
        this.saveSettings({
          ...this.settings,
          triageModel: { provider: request.provider, model, contextWindow: request.contextWindow, consentHost: host },
        });
        this.emitTriage([]);
        return { status: this.computedTriageStatus() };
      }

      case 'triage_run': {
        const status = this.computedTriageStatus();
        if (!this.settings.triageModel) throw new Error('triage_off');
        if (status.state !== 'on') throw new Error('triage_unavailable');
        if (!this.find(request.conversationId)) throw new Error('Conversation not found');
        this.triageQueue.set(request.conversationId, {
          reason: 'user',
          forceSummary: Boolean(request.forceSummary),
        });
        this.triageQueue.delete(request.conversationId);
        const result = this.scriptedResult(request.conversationId, Boolean(request.forceSummary));
        this.triageResults.set(request.conversationId, result);
        this.emitTriage([request.conversationId]);
        return { queued: true };
      }

      case 'triage_set_view': {
        const record = this.triageResults.get(request.conversationId);
        if (!record) throw new Error('No triage result for this conversation');
        if (request.view === null) {
          record.view = record.aiView ?? record.view;
          record.viewSource = 'ai';
        } else {
          record.aiView = record.aiView ?? record.view;
          this.triageFeedback.push({ conversationId: request.conversationId, kind: 'view', from: record.view, to: request.view });
          record.view = request.view;
          record.viewSource = 'user';
        }
        record.updatedAt = iso(Date.now());
        this.emitTriage([request.conversationId]);
        return { triage: this.triageViewFor(request.conversationId) };
      }

      case 'triage_mark_done': {
        const record = this.triageResults.get(request.conversationId);
        if (!record) throw new Error('No triage result for this conversation');
        record.done = request.done;
        record.updatedAt = iso(Date.now());
        this.emitTriage([request.conversationId]);
        return { triage: this.triageViewFor(request.conversationId) };
      }

      case 'triage_category': {
        const record = this.triageResults.get(request.conversationId);
        if (!record) throw new Error('No triage result for this conversation');
        const key = normalize(request.name);
        const entry = record.categories.find((category) => normalize(category.name) === key);
        let updated: number | undefined;
        if (request.decision === 'accept') {
          if (entry) entry.state = 'applied';
          else record.categories.push({ name: request.name, color: this.categoryColor(request.name), state: 'applied' });
          this.triageFeedback.push({ conversationId: request.conversationId, kind: 'category_accept', to: request.name });
          this.applyCategoryChange([request.conversationId], [request.name], []);
          updated = 1;
        } else {
          this.triageFeedback.push({ conversationId: request.conversationId, kind: 'category_dismiss', from: request.name });
          record.categories = record.categories.filter((category) => normalize(category.name) !== key);
        }
        record.updatedAt = iso(Date.now());
        this.emitTriage([request.conversationId]);
        return { triage: this.triageViewFor(request.conversationId), updated };
      }

      case 'triage_backfill_estimate': {
        const days = request.days;
        const since = now.getTime() - days * 86_400_000;
        const specialFolderIds = new Set(
          this.folders.filter((folder) => ['deleted', 'junk', 'drafts'].includes(folder.kind)).map((folder) => folder.id),
        );
        let conversations = 0;
        for (const record of this.index.values()) {
          if (specialFolderIds.has(record.summary.folderId) || record.summary.draft) continue;
          if (Date.parse(record.summary.receivedAt) >= since) conversations += 1;
        }
        return { conversations };
      }

      case 'triage_backfill': {
        const estimate = (await this.dispatch({ ...request, op: 'triage_backfill_estimate', days: request.days })) as { conversations: number };
        return { queued: Math.min(200, estimate.conversations) };
      }

      case 'triage_clear': {
        const cleared = this.triageResults.size;
        this.triageResults.clear();
        this.triageQueue.clear();
        this.triageFeedback = [];
        this.emitTriage([...this.index.keys()].slice(0, 20));
        return { cleared };
      }

      case 'resolve_refs': {
        return {
          items: request.refs.map((ref) => {
            if (ref.kind === 'person') {
              const person = people.find((contact) => contact.email.toLowerCase() === ref.id.toLowerCase());
              return { kind: ref.kind, id: ref.id, exists: Boolean(person), label: person?.name ?? ref.id };
            }
            if (ref.kind === 'event') {
              const event = this.events.find((candidate) => candidate.id === ref.id);
              return { kind: ref.kind, id: ref.id, exists: Boolean(event), label: event?.title ?? '' };
            }
            const direct = this.find(ref.id);
            if (direct) {
              return {
                kind: ref.kind,
                id: ref.id,
                exists: true,
                folderId: direct.summary.folderId,
                conversationId: direct.summary.id,
                label: direct.summary.subject,
              };
            }
            for (const record of this.index.values()) {
              if (record.messages.some((message) => message.id === ref.id)) {
                return {
                  kind: ref.kind,
                  id: ref.id,
                  exists: true,
                  folderId: record.summary.folderId,
                  conversationId: record.summary.id,
                  label: record.summary.subject,
                };
              }
            }
            return { kind: ref.kind, id: ref.id, exists: false, label: '' };
          }),
        };
      }

      case 'list_inbox_rules':
        return { rules: this.rules.map((rule) => ({ ...rule })) };

      case 'set_inbox_rule_enabled': {
        const rule = this.rules.find((item) => item.id === request.id);
        if (!rule) throw new Error('The rule is no longer available.');
        rule.enabled = request.enabled;
        return { updated: 1, rules: this.rules.map((item) => ({ ...item })), needsReconcile: false };
      }

      case 'delete_inbox_rule': {
        this.rules = this.rules.filter((item) => item.id !== request.id);
        return { updated: 1, rules: this.rules.map((item) => ({ ...item })), needsReconcile: false };
      }

      case 'create_inbox_rule': {
        const rule: InboxRuleSummary = {
          id: `rule-${this.nextRuleId++}`,
          displayName: request.rule.displayName,
          priority: request.rule.priority,
          enabled: true,
          conditionsSummary: request.rule.fromContains ? `From contains ${request.rule.fromContains}` : undefined,
          actionsSummary: request.rule.moveToFolder ? 'Move to a folder' : request.rule.markAsRead ? 'Mark as read' : undefined,
        };
        this.rules.push(rule);
        return { updated: 1, rules: this.rules.map((item) => ({ ...item })), needsReconcile: false };
      }

      case 'create_folder':
      case 'rename_folder':
      case 'delete_folder': {
        const accountId = request.accountId;
        const root = `root-${accountId}`;
        const trash = this.folders.find((folder) => folder.accountId === accountId && folder.kind === 'deleted');
        const find = (id: string) => this.folders.find((folder) => folder.id === id && folder.accountId === accountId);
        const requireFolder = (id: string) => {
          const folder = find(id);
          if (!folder) throw new Error('Could not verify the folder in Exchange. No change was sent.');
          return folder;
        };
        const requireWritable = (id: string, allowInbox = false) => {
          const folder = requireFolder(id);
          if (folder.kind === 'custom' && folder.parentId) requireWritable(folder.parentId, true);
          if (folder.kind !== 'custom' && !(allowInbox && folder.kind === 'inbox')) {
            throw new Error("System folders and folders in Deleted Items can't be changed here.");
          }
          return folder;
        };
        if (!accounts.some((account) => account.id === accountId)) throw new Error('Mailbox is not connected');
        const outcome = 'confirmed';
        if (request.op === 'delete_folder') {
          if (!request.confirmed) throw new Error('Confirm the folder move to Deleted Items first.');
          const folder = requireWritable(request.folderId);
          if (folder.name !== request.confirmedName || folder.parentId !== request.confirmedParentId) {
            throw new Error('This folder changed. Sync and check the folder before trying again.');
          }
          if (folder.total || this.conversationsFor(folder.id).length || this.folders.some((child) => child.parentId === folder.id)) {
            throw new Error('Only empty folders without subfolders can be moved to Deleted Items.');
          }
          if (!trash) throw new Error('Exchange rejected the folder change.');
          folder.parentId = trash.id;
          return { outcome, folderId: folder.id, parentFolderId: trash.id, movedToDeletedItems: true };
        }
        const name = request.name.trim();
        if (!name || [...name].length > 255 || /[\u0000-\u001f\u007f-\u009f\ufffe\uffff]/u.test(name)) {
          throw new Error('Enter a valid folder name (1–255 characters).');
        }
        const target = request.op === 'rename_folder' ? requireWritable(request.folderId) : undefined;
        if (request.op === 'rename_folder' && target?.name !== request.expectedName) {
          throw new Error('This folder changed. Sync and check the folder before trying again.');
        }
        const parentId = request.op === 'create_folder'
          ? (request.parentFolderId ? requireWritable(request.parentFolderId, true).id : null)
          : target?.parentId ?? null;
        if (this.folders.some((folder) => folder.id !== target?.id && folder.accountId === accountId && folder.parentId === parentId && folder.name.toLowerCase() === name.toLowerCase())) {
          throw new Error('A folder with that name already exists in the destination.');
        }
        const folderId = target?.id ?? `custom-${this.nextId++}`;
        if (target) target.name = name;
        else this.folders.push({ id: folderId, accountId, parentId, name, kind: 'custom', unread: 0, total: 0 });
        return { outcome, folderId, parentFolderId: parentId ?? root, movedToDeletedItems: false };
      }

      case 'search': {
        const { filters, text } = parseSearch(request.query);
        const query = normalize(text);
        const all = [...this.index.values()].map((record) => this.flagSummary(record.summary));
        const items = all
          .filter((item) => {
            if (filters.unread && item.unreadCount === 0) return false;
            if (filters.flagged && !item.flagged) return false;
            if (filters.attachment && !item.hasAttachments) return false;
            if (filters.folder && !item.folderId.includes(filters.folder)) return false;
            if (filters.subject && !normalize(item.subject).includes(normalize(filters.subject))) return false;
            if (filters.from && !item.participants.some((person) => normalize(person.name).includes(normalize(filters.from!)) || normalize(person.email).includes(normalize(filters.from!)))) return false;
            if (filters.to && !normalize(item.participants.map((person) => person.email).join(' ')).includes(normalize(filters.to))) return false;
            if (!query) return true;
            return (
              normalize(item.subject).includes(query) ||
              normalize(item.preview).includes(query) ||
              item.participants.some((person) => normalize(person.name).includes(query) || normalize(person.email).includes(query))
            );
          })
          .sort((a, b) => Date.parse(b.receivedAt) - Date.parse(a.receivedAt))
          .slice(0, request.limit ?? 50);
        return { items, total: items.length, serverSearched: Boolean(request.server) };
      }

      case 'resolve_recipients':
      case 'list_people':
      case 'search_people': {
        const query = 'query' in request ? request.query ?? '' : '';
        const normalized = normalize(query);
        const result = query
          ? people.filter((person) => normalize(`${person.name} ${person.email} ${person.company ?? ''}`).includes(normalized))
          : people;
        return { people: result };
      }

      case 'list_calendar_events': {
        const start = Date.parse(request.start);
        const end = Date.parse(request.end);
        return { events: this.events.filter((event) => Date.parse(event.end) > start && Date.parse(event.start) < end) };
      }

      case 'save_calendar_event': {
        const event: CalendarEvent = {
          ...request.event,
          id: request.event.id ?? `e-${Date.now()}-${this.nextId++}`,
        };
        this.events = [...this.events.filter((item) => item.id !== event.id), event].sort((a, b) => Date.parse(a.start) - Date.parse(b.start));
        return { event };
      }

      case 'delete_calendar_event': {
        this.events = this.events.filter((event) => event.id !== request.eventId);
        return { deleted: true };
      }

      case 'respond_to_meeting': {
        const record = this.find(Array.from(this.index.values()).find((item) => item.messages.some((message) => message.id === request.messageId))?.summary.id ?? '');
        if (!record) throw new Error('The meeting invitation is no longer available.');
        record.messages = record.messages.map((message) =>
          message.id === request.messageId && message.meeting
            ? { ...message, meeting: { ...message.meeting, myResponse: request.response } }
            : message,
        );
        const event = this.events.find((item) => item.id === 'e-3');
        if (event) event.response = request.response;
        return { message: { ...record.messages.find((message) => message.id === request.messageId)! } };
      }

      case 'list_tasks':
        return { tasks: this.tasks };

      case 'save_task': {
        const task: Task = { ...request.task, id: request.task.id ?? `t-${this.nextId++}` };
        this.tasks = [...this.tasks.filter((item) => item.id !== task.id), task];
        return { task };
      }

      case 'toggle_task': {
        this.tasks = this.tasks.map((task) => (task.id === request.id ? { ...task, done: request.done } : task));
        return { task: this.tasks.find((task) => task.id === request.id)! };
      }

      case 'agent_threads':
        return { threads: this.threads };

      case 'agent_thread':
        return { thread: this.threads.find((thread) => thread.id === request.threadId) ?? this.threads[0]! };

      case 'agent_new_thread': {
        const thread: AgentThread = {
          id: `thread-${this.nextId++}`,
          title: 'New chat',
          updatedAt: iso(Date.now()),
          messages: [],
          refs: {},
        };
        this.threads = [thread, ...this.threads];
        this.activeThreadId = thread.id;
        return { thread };
      }

      case 'agent_send': {
        let delayMs = 0;
        try {
          delayMs = Number(localStorage.getItem('mailagent:mock-agent-delay-ms'));
        } catch {
          // Storage may be unavailable; ordinary mock calls stay immediate.
        }
        if (Number.isFinite(delayMs) && delayMs > 0) {
          await new Promise<void>((resolve) => setTimeout(resolve, Math.min(delayMs, 10_000)));
        }
        let thread = this.threads.find((item) => item.id === request.threadId) ?? this.threads.find((item) => item.id === this.activeThreadId);
        if (!thread) {
          thread = { id: `thread-${this.nextId++}`, title: 'New chat', updatedAt: iso(Date.now()), messages: [], refs: {} };
          this.threads = [thread, ...this.threads];
        }
        this.activeThreadId = thread.id;
        const context = this.contextChips(request.context);
        const parts: AgentPart[] = [{ type: 'text', text: request.text }];
        if (context.chips.length > 0) parts.push({ type: 'context', items: context.chips });
        const userMessage: AgentMessage = {
          id: `am-${this.nextId++}`,
          role: 'user',
          createdAt: iso(Date.now()),
          text: request.text,
          parts,
        };
        thread.refs = { ...(thread.refs ?? {}), ...context.refs };
        const wantsDraft = /draft|reply|پاسخ|پیش‌نویس/i.test(request.text);
        const assistant = await this.streamAssistant(thread.id, request.text, wantsDraft);
        thread.messages = [...thread.messages, userMessage, assistant];
        thread.title = thread.title === 'New chat' ? request.text.slice(0, 42) : thread.title;
        thread.updatedAt = iso(Date.now());
        thread.usage = { used: this.contextUsed(thread), window: 128_000, estimated: false };
        return { thread: structuredClone(thread), pendingApproval: this.pending().approval ?? undefined };
      }

      case 'agent_stop':
        this.stopped.add(request.threadId);
        return { stopped: true };

      case 'activity_list':
        return {
          entries: activity.filter((entry) => (!request.source || entry.source.includes(request.source)) && (!request.decision || entry.decision === request.decision)),
        };

      case 'list_automations':
        return { automations: this.automations };

      case 'set_automation_enabled': {
        this.automations = this.automations.map((automation) =>
          automation.id === request.id ? { ...automation, enabled: request.enabled } : automation,
        );
        return { automation: this.automations.find((automation) => automation.id === request.id)! };
      }

      case 'provider_list':
        return this.providerList();

      case 'provider_save':
        return this.saveProvider(request.profile);

      case 'provider_remove': {
        this.providers = this.providers.map((profile) =>
          profile.kind === request.kind
            ? { ...profile, model: '', baseUrl: undefined, preset: undefined, configured: false, selected: false, status: 'not-configured' as const, host: undefined, error: undefined, email: undefined, plan: undefined }
            : profile,
        );
        if (this.providerSelected === request.kind) this.providerSelected = undefined;
        return this.providerList();
      }

      case 'provider_select': {
        if (request.kind) {
          const profile = this.providers.find((item) => item.kind === request.kind);
          if (!profile?.configured) throw new Error('Save the provider before selecting it.');
          this.providerSelected = request.kind;
        } else {
          this.providerSelected = undefined;
        }
        return this.providerList();
      }

      case 'provider_models': {
        if (request.kind === 'custom') {
          return { models: [], error: { code: 'provider', message: 'The server did not list its models.' } };
        }
        const models: ModelSummary[] = request.kind === 'codex'
          ? [
              { id: 'test-codex-model', name: 'Test Codex Model', contextWindow: 272000, tools: true },
              { id: 'test-codex-mini', name: 'Test Codex Mini', contextWindow: 128000, tools: true },
            ]
          : [
              { id: 'anthropic/claude-sonnet-4', name: 'Claude Sonnet 4', contextWindow: 200000, tools: true },
              { id: 'openai/gpt-4o-mini', name: 'GPT-4o mini', contextWindow: 128000, tools: true },
              { id: 'meta/llama-plain', name: 'Llama (no tools)', contextWindow: 32768, tools: false },
            ];
        return { models };
      }

      case 'provider_test':
        return { ok: true, message: "Connection works. The model called the test tool. You're ready to chat." };

      case 'provider_auth_start':
        if (request.kind === 'custom') throw new Error('This sign-in method is not available in this build.');
        this.authKind = request.kind;
        this.authDevice = request.kind === 'codex' && !!request.device;
        this.authExpiresAt = Date.now() + 5 * 60_000;
        return this.pendingAuth(request.kind);

      case 'provider_auth_open':
        return this.authKind === request.kind ? this.pendingAuth(request.kind) : { kind: request.kind, status: 'signed-out' as const };

      case 'provider_auth_status': {
        if (this.authKind !== request.kind) return { kind: request.kind, status: 'signed-out' as const };
        this.authKind = undefined;
        if (Date.now() >= this.authExpiresAt) return { kind: request.kind, status: 'error' as const, error: 'Sign-in timed out.' };
        this.providers = this.providers.map((profile) =>
          profile.kind === request.kind ? {
            ...profile, configured: request.kind === 'openrouter' || profile.configured, status: 'connected' as const,
            ...(request.kind === 'codex' ? { host: 'chatgpt.com', email: 'demo@example.test', plan: 'Demo' } : {}),
          } : profile,
        );
        return { kind: request.kind, status: 'connected' as const };
      }

      case 'provider_auth_cancel':
        if (this.authKind === request.kind) this.authKind = undefined;
        return { kind: request.kind, status: 'signed-out' as const };

      case 'update_settings': {
        const next = { ...this.settings, ...request.patch };
        this.saveSettings(next);
        return { settings: next };
      }

      case 'save_draft': {
        if (request.draft.replyTo) throw new Error('Replies and forwards are not saved before Send.');
        const draftId = request.draft.id ?? `draft-${this.nextId++}`;
        const record: ConversationRecord = {
          summary: {
            id: `c-${draftId}`,
            accountId: request.draft.accountId,
            folderId: 'f-drafts',
            subject: request.draft.subject || '(no subject)',
            participants: [contacts.mina, ...request.draft.to],
            preview: request.draft.body.slice(0, 140),
            receivedAt: iso(Date.now()),
            unreadCount: 0,
            messageCount: 1,
            hasAttachments: request.draft.attachments.length > 0,
            flagged: false,
            categories: [],
            importance: 'normal',
            draft: true,
          },
          messages: [
            {
              id: draftId,
              conversationId: `c-${draftId}`,
              accountId: request.draft.accountId,
              folderId: 'f-drafts',
              from: contacts.mina,
              to: request.draft.to,
              cc: request.draft.cc,
              bcc: request.draft.bcc,
              replyTo: [],
              subject: request.draft.subject,
              preview: request.draft.body.slice(0, 140),
              receivedAt: iso(Date.now()),
              unread: false,
              flagged: false,
              categories: [],
              importance: 'normal',
              body: { mode: 'text', text: request.draft.body },
              content: { text: request.draft.body, split: 'none', quoted: [] },
              isMe: true,
              attachments: request.draft.attachments,
              externalSender: false,
              remoteContent: false,
              draft: true,
            },
          ],
        };
        this.index.set(record.summary.id, record);
        return { status: 'confirmed', draftId, savedAt: iso(Date.now()) };
      }

      case 'send_message': {
        if (request.draft.replyTo) return { status: 'rejected', error: 'Native replies and forwards require a connected Exchange mailbox.' };
        const messageId = `sent-${this.nextId++}`;
        const token = `undo-${this.nextId++}`;
        this.undo.set(token, () => {});
        return { status: 'confirmed', messageId, undoToken: token, undoSeconds: this.settings.undoSeconds };
      }

      case 'acknowledge_composer_send':
        return { acknowledged: false };

      case 'sync_action': {
        if (request.action === 'now') {
          this.sync = { status: 'syncing', message: 'Syncing…', progress: { done: 0, total: 1200 } };
          setTimeout(() => {
            this.sync = { status: 'idle', message: 'Up to date', lastSyncedAt: iso(Date.now()) };
          }, 1400);
        } else if (request.action === 'pause') {
          this.sync = { status: 'paused', message: 'Sync paused' };
        } else {
          this.sync = { status: 'idle', message: 'Up to date', lastSyncedAt: iso(Date.now()) };
        }
        return { sync: this.sync };
      }

      case 'discover_account': {
        const email = request.email.trim();
        if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
          return { ok: false, error: 'Enter a complete email address.' };
        }
        if (/fail|invalid/i.test(email)) {
          return { ok: false, error: "We couldn't find your server automatically." };
        }
        return {
          ok: true,
          server: `https://mail.${email.split('@')[1]}/EWS/Exchange.asmx`,
          endpoint: `https://mail.${email.split('@')[1]}/EWS/Exchange.asmx`,
          signInMethod: 'ntlm',
          username: email,
          mailbox: email,
          domain: null,
          suggested: true,
          autodiscover: false,
        };
      }

      case 'connect_exchange': {
        let endpoint: URL;
        try {
          endpoint = new URL(request.endpoint.trim());
        } catch {
          throw new Error('Enter a complete EWS server URL.');
        }
        if (endpoint.protocol !== 'https:') {
          throw new Error('Use an https:// EWS endpoint for production sign-in.');
        }
        if (endpoint.username || endpoint.password || endpoint.search || endpoint.hash) {
          throw new Error('The Exchange URL must not contain credentials, a query or a fragment.');
        }
        if (endpoint.pathname !== '/EWS/Exchange.asmx') {
          throw new Error('The Exchange URL must end with /EWS/Exchange.asmx.');
        }
        const username = request.username.trim();
        if (!username) throw new Error('Enter the Exchange username.');
        const domain = request.domain?.trim();
        const usernameDomain = username.includes('\\') ? username.split('\\')[0] : undefined;
        if (domain && usernameDomain && domain.toLowerCase() !== usernameDomain.toLowerCase()) {
          throw new Error('The domain does not match the username.');
        }
        const mailbox = request.mailbox?.trim() || (!username.includes('\\') && username.includes('@') ? username : '');
        if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(mailbox)) {
          throw new Error('Enter the mailbox address.');
        }
        if (/fail|invalid/i.test(username) || /fail|invalid/i.test(mailbox)) {
          throw new Error('Exchange rejected the username or password.');
        }
        const authUser = domain && !username.includes('\\') ? `${domain}\\${username}` : username;
        const displayName = authUser.replace(/^.*\\/, '').split('@')[0] || mailbox.split('@')[0] || mailbox;
        const account = {
          ...accounts[0]!,
          email: mailbox,
          displayName,
          server: request.endpoint.trim(),
          signInMethod: 'ntlm' as const,
          status: 'ok' as const,
        };
        const syncFailed = /sync-error/i.test(mailbox) || /sync-error/i.test(username);
        this.sync = syncFailed
          ? { status: 'error', message: 'Could not synchronize the mailbox' }
          : { status: 'idle', message: 'Mailbox synchronized' };
        return {
          status: 'ok' as const,
          accountId: account.id,
          inboxId: 'f-inbox',
          encrypted: true,
          serverVersion: 'Exchange2016',
          account,
          sync: this.sync,
        };
      }

      case 'connect_mock': {
        this.sync = { status: 'syncing', message: 'Getting your folders…', progress: { done: 0, total: 1204 } };
        return { status: 'ok', inboxId: 'f-inbox', encrypted: true, serverVersion: 'Exchange2016' };
      }

      case 'onboarding_complete': {
        try {
          localStorage.setItem('mailagent:onboarding:v1', 'complete');
        } catch {
          /* ignore */
        }
        return { onboarding: { complete: true, step: 4 } };
      }

      case 'simulate': {
        if (typeof request.state.offline === 'boolean') {
          this.sync = request.state.offline
            ? { status: 'offline', message: 'Offline · last synced 10:42', lastSyncedAt: iso(now.getTime() - 2 * 60_000) }
            : { status: 'idle', message: 'Up to date', lastSyncedAt: iso(Date.now()) };
        }
        if (request.state.sync) this.sync = request.state.sync;
        if (request.state.triage) {
          if (request.state.triage === 'off') {
            this.saveSettings({ ...this.settings, triageModel: null });
            this.triageOverride = {};
          } else if (request.state.triage === 'on') {
            this.triageOverride = {};
            this.saveSettings({
              ...this.settings,
              triageModel: { provider: 'openrouter', model: 'anthropic/claude-haiku-4', contextWindow: 200_000, consentHost: 'openrouter.ai' },
            });
          } else if (request.state.triage === 'unavailable') {
            this.triageOverride = { unavailable: 'provider-removed' };
          } else if (request.state.triage === 'cap') {
            this.triageOverride = { ...this.triageOverride, capReached: true };
          }
        }
        if (request.state.categorySource) this.categorySource = request.state.categorySource;
        this.banners = request.state.banners ?? (request.state.offline ? [...initialBanners, { id: 'offline', kind: 'offline', message: "You're offline. Changes will be sent when you're back." }] : initialBanners);
        return { sync: this.sync, banners: this.banners };
      }

      default:
        throw new Error('Unsupported mailbox command.');
    }
  }

  async approvalList(): Promise<PendingApprovals> {
    return this.pending();
  }

  async approvalDecide(approvalId: string, decision: 'approve' | 'deny'): Promise<ApprovalDecisionResult> {
    const approval = this.approvals.find((item) => item.id === approvalId) ?? null;
    if (!approval) return { status: 'expired', approval: null, next: this.pending() };
    try {
      localStorage.setItem(APPROVAL_DECISION_KEY, JSON.stringify({ id: approvalId, decision: decision === 'approve' ? 'approved' : 'denied' }));
    } catch {
      /* ignore */
    }
    this.approvals = this.approvals.filter((item) => item.id !== approvalId);
    const next = this.pending();
    return { status: decision === 'approve' ? 'approved' : 'denied', approval: next.approval, next };
  }

  resetApproval() {
    try {
      localStorage.removeItem(APPROVAL_DECISION_KEY);
    } catch {
      /* ignore */
    }
  }
}

let runtime: MockRuntime | null = null;
export function mockRuntime(): MockRuntime {
  runtime ??= new MockRuntime();
  return runtime;
}

export function resetMockRuntime(): void {
  runtime?.dispose();
  runtime = null;
}

export async function mockDispatch<K extends MailRequest['op']>(
  request: Extract<MailRequest, { op: K }>,
): Promise<MailResponseMap[K]> {
  return mockRuntime().dispatch(request) as Promise<MailResponseMap[K]>;
}

export function updateMessageFromSummary(message: MailMessage, summary: ConversationSummary) {
  message.unread = summary.unreadCount > 0 && message.unread;
  message.categories = summary.categories;
  message.folderId = summary.folderId;
}

export type MockRuntimeType = MockRuntime;
export type { ComposerDraft, Contact, AgentThread };
