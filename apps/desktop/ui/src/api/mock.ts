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
import type {
  AgentMessage,
  AgentPart,
  AgentThread,
  Approval,
  ApprovalDecisionResult,
  Banner,
  BootstrapResponse,
  CalendarEvent,
  ComposerDraft,
  Contact,
  ConversationSummary,
  MailMessage,
  MailRequest,
  MailResponseMap,
  ModelSummary,
  PendingApprovals,
  ProviderKind,
  ProviderList,
  ProviderSaveInput,
  ProviderView,
  Settings,
  SyncState,
  Task,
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
    return 'Here is what I found. The budget thread is the most relevant: Sara asks two questions and needs an answer by Thursday. The Atlas review and the Contoso invoice are the other items that need action.';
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
          categories,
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
        let items = this.conversationsFor(request.folderId).map((summary) => this.flagSummary(summary));
        if (request.accountId) items = items.filter((item) => item.accountId === request.accountId);
        if (request.focused === 'focused') items = items.filter((item) => item.aiTriage === 'needs-reply' || item.aiTriage === 'vip');
        if (request.focused === 'other') items = items.filter((item) => item.aiTriage !== 'needs-reply' && item.aiTriage !== 'vip');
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
        return { summary: { ...record.summary, flagged: record.messages.some((item) => item.flagged) }, messages: record.messages.map((item) => ({ ...item })) };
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
        this.updateSummaries(request.ids, (summary) => {
          const next = new Set(summary.categories);
          for (const color of request.remove ?? []) next.delete(color);
          for (const color of request.add ?? []) next.add(color);
          summary.categories = [...next];
        });
        return { updated: request.ids.length };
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
          thread = { id: `thread-${this.nextId++}`, title: 'New chat', updatedAt: iso(Date.now()), messages: [] };
          this.threads = [thread, ...this.threads];
        }
        this.activeThreadId = thread.id;
        const userMessage: AgentMessage = {
          id: `am-${this.nextId++}`,
          role: 'user',
          createdAt: iso(Date.now()),
          text: request.text,
          parts: [{ type: 'text', text: request.text }],
        };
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
