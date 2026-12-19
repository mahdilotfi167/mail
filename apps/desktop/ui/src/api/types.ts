/**
 * Typed UI ↔ native contract. Mirrors apps/desktop/CONTRACT.md.
 *
 * The native side receives `{ request: MailRequest }` on `mail_command` and
 * returns the matching response object. `mail_command` is the only mail IPC
 * entry point; approval decisions have their own capability-scoped commands.
 */

export type Id = string;
export type Iso = string;
export type Language = 'en' | 'fa';
export type ThemeMode = 'light' | 'dark' | 'system';
export type CalendarPreference = 'auto' | 'jalali' | 'gregorian';
export type DigitPreference = 'auto' | 'persian' | 'latin';
export type Density = 'comfortable' | 'compact';
export type CategoryColor =
  | 'red'
  | 'orange'
  | 'yellow'
  | 'green'
  | 'teal'
  | 'blue'
  | 'purple'
  | 'pink'
  | 'gray'
  | 'brown';

export type ExchangeSignInMethod = 'negotiate' | 'ntlm' | 'basic';

export interface Account {
  id: Id;
  displayName: string;
  email: string;
  color: CategoryColor | string;
  server: string;
  signInMethod: ExchangeSignInMethod | 'oauth';
  status: 'ok' | 'signed-out' | 'error';
  unread: number;
}

export type FolderKind =
  | 'inbox'
  | 'drafts'
  | 'sent'
  | 'archive'
  | 'deleted'
  | 'junk'
  | 'outbox'
  | 'custom';

export interface Folder {
  id: Id;
  accountId: Id;
  parentId: Id | null;
  name: string;
  kind: FolderKind;
  unread: number;
  total: number;
  pinned?: boolean;
}

export interface CategoryTag {
  name: string;
  color: CategoryColor;
}

export interface CategoryDef {
  name: string;
  color: CategoryColor;
  description: string;
  aiEnabled: boolean;
  count: number;
  source: 'exchange' | 'local';
}

export interface UncataloguedCategory {
  name: string;
  count: number;
}

/** @deprecated replaced by CategoryDef */
export type Category = CategoryDef;

export interface CategoryListResponse {
  categories: CategoryDef[];
  uncatalogued: UncataloguedCategory[];
  source: 'exchange' | 'local';
}

export interface Contact {
  id?: Id;
  name: string;
  email: string;
  title?: string;
  company?: string;
  external?: boolean;
  directory?: boolean;
}

export interface Attachment {
  id: Id;
  name: string;
  size: number;
  mime: string;
  kind: 'file' | 'image' | 'calendar' | 'document' | 'archive';
  /** Inline `cid:` image that is rendered in the body, not listed as a file. */
  inline: boolean;
  contentId?: string;
  dangerous?: boolean;
}

export interface MailContent {
  /** Sanitized HTML of the unique part only. */
  html?: string;
  /** Plain text of the unique part. */
  text?: string;
  split: 'server' | 'heuristic' | 'none';
  /** Quoted history below the unique part, newest first. */
  quoted: QuotedMessage[];
  /** Original headers when this message is a forward that opened with them. */
  forwarded?: QuotedMessage['headers'];
  /** The native sanitizer flattened an over-limit body to plain text. */
  simplified?: boolean;
}

export interface QuotedMessage {
  headers: {
    from?: Contact;
    sent?: string;
    to: Contact[];
    cc: Contact[];
    subject?: string;
  };
  html?: string;
  text?: string;
  /** Set when this quote duplicates a message already shown in the thread. */
  inThreadMessageId?: Id;
}

export type TriageLabel =
  | 'needs-reply'
  | 'waiting-reply'
  | 'needs-action'
  | 'fyi'
  | 'newsletter'
  | 'notification'
  | 'done'
  | 'vip';

export type TriageActionKind =
  | 'draft_reply'
  | 'draft_followup'
  | 'create_event'
  | 'summarize'
  | 'translate'
  | 'ask_about_attachment'
  | 'find_related'
  | 'create_rule';

export interface TriageCategory {
  name: string;
  color: CategoryColor;
  state: 'suggested' | 'applied';
}

export interface TriageAction {
  id: string;
  kind: TriageActionKind;
  hint?: string;
}

export interface TriageResult {
  conversationId: Id;
  status: 'ready' | 'pending' | 'stale' | 'failed' | 'off';
  view?: TriageLabel;
  viewSource?: 'ai' | 'user';
  reason?: string;
  summary?: string;
  summaryState?: 'present' | 'skipped' | 'missing';
  actionNeeded?: string;
  categories: TriageCategory[];
  actions: TriageAction[];
  overdue?: boolean;
  waitingDays?: number;
  done?: boolean;
  updatedAt?: Iso;
  model?: string;
  errorKind?: 'auth' | 'rate' | 'timeout' | 'invalid' | 'other';
}

export interface TriageModelInfo {
  provider: string;
  model: string;
  host?: string;
  local: boolean;
}

export interface TriageStatus {
  state: 'off' | 'on' | 'unavailable';
  model?: TriageModelInfo;
  unavailableReason?: 'provider-removed' | 'signed-out' | 'model-missing';
  paused: boolean;
  queued: number;
  running: boolean;
  today: {
    calls: number;
    failures: number;
    inputTokens: number;
    outputTokens: number;
    costMicros?: number;
    cap: number;
  };
  lastError?: string;
  capReachedUntil?: Iso;
}

export interface InboxRuleSummary {
  id: Id;
  displayName: string;
  priority?: number;
  enabled: boolean;
  conditionsSummary?: string;
  actionsSummary?: string;
}

export interface InboxRulesResponse {
  rules: InboxRuleSummary[];
}

export interface InboxRuleMutationResponse {
  updated: number;
  rules?: InboxRuleSummary[];
  needsReconcile: boolean;
}

export interface ConversationSummary {
  id: Id;
  accountId: Id;
  folderId: Id;
  subject: string;
  participants: Contact[];
  preview: string;
  receivedAt: Iso;
  unreadCount: number;
  messageCount: number;
  hasAttachments: boolean;
  flagged: boolean;
  flagTargetId?: Id;
  categories: CategoryColor[];
  categoryTags?: CategoryTag[];
  importance: 'normal' | 'high' | 'low';
  draft?: boolean;
  meeting?: boolean;
  aiTriage?: TriageLabel;
  aiSummary?: string;
}

export interface MailBody {
  mode: 'text' | 'adaptive' | 'paper';
  text?: string;
  html?: string;
}

export interface Meeting {
  id: Id;
  title: string;
  start: Iso;
  end: Iso;
  timeZone: string;
  location?: string;
  /** Omitted when a meeting response does not identify its organizer. */
  organizer?: Contact;
  attendees: Contact[];
  myResponse: 'needs-action' | 'accepted' | 'tentative' | 'declined';
  conflicts?: string[];
  onlineUrl?: string;
  /** How many of the reader's own meetings overlap this one. */
  conflictCount?: number;
  /** The invitation itself, someone's answer to it, or its cancellation. */
  kind?: 'request' | 'response' | 'cancellation';
  allDay?: boolean;
  recurring?: boolean;
  /** A newer version of the invitation exists, so this one cannot be answered. */
  outOfDate?: boolean;
  /** Names the meeting occurrence (UID plus occurrence). Never derived from a subject. */
  identityKey?: string;
  /** The organizer's revision counter for this version of the meeting. */
  sequence?: number;
  /** When the organizer produced this version, UNIX milliseconds. */
  stamp?: number;
  /** On a reply: who answered and what they said. */
  replier?: { contact: Contact; response: Meeting['myResponse'] };
  /** Everyone invited, with the answer recorded for each. */
  invitees?: { contact: Contact; optional: boolean; response: Meeting['myResponse'] }[];
}

export interface MailMessage {
  id: Id;
  conversationId: Id;
  accountId: Id;
  folderId: Id;
  from: Contact;
  to: Contact[];
  cc: Contact[];
  bcc: Contact[];
  replyTo: Contact[];
  subject: string;
  preview: string;
  receivedAt: Iso;
  sentAt?: Iso;
  unread: boolean;
  flagged: boolean;
  categories: CategoryColor[];
  categoryTags?: CategoryTag[];
  importance: 'normal' | 'high' | 'low';
  body: MailBody;
  content: MailContent;
  /** True when the sender address is the connected account. */
  isMe: boolean;
  attachments: Attachment[];
  externalSender: boolean;
  remoteContent: boolean;
  draft?: boolean;
  meeting?: Meeting;
}

export interface Calendar {
  id: Id;
  name: string;
  color: CategoryColor;
  visible: boolean;
  primary?: boolean;
}

export interface CalendarEvent {
  id: Id;
  calendarId: Id;
  title: string;
  start: Iso;
  end: Iso;
  allDay?: boolean;
  location?: string;
  attendees?: Contact[];
  /** Plain-text notes, used by the editor. */
  notes?: string;
  /** The event body prepared like a mail body. Read-only. */
  content?: MailContent;
  onlineUrl?: string;
  response?: Meeting['myResponse'];
  tentative?: boolean;
  declined?: boolean;
}

export interface Task {
  id: Id;
  title: string;
  due?: Iso;
  done: boolean;
  sourceMessageId?: Id;
}

export interface SyncState {
  status: 'idle' | 'syncing' | 'offline' | 'paused' | 'error';
  message: string;
  progress?: { done: number; total: number };
  lastSyncedAt?: Iso;
  stream?: { state: 'connected' | 'connecting' | 'unavailable'; reason?: string };
}

export type ReadingPane = 'right' | 'bottom' | 'off';

export interface Provider {
  id: Id;
  name: string;
  kind: 'local' | 'openai' | 'openrouter' | 'anthropic' | 'codex';
  model?: string;
  configured: boolean;
}

export type ProviderKind = 'codex' | 'openrouter' | 'custom';
export type ProviderStatus = 'not-configured' | 'signed-out' | 'pending' | 'connected' | 'error';

export interface ProviderView {
  email?: string;
  plan?: string;
  kind: ProviderKind;
  name: string;
  model: string;
  baseUrl?: string;
  preset?: string;
  configured: boolean;
  selected: boolean;
  status: ProviderStatus;
  contextWindow?: number;
  host?: string;
  local: boolean;
  error?: string;
}

export interface ProviderList {
  selected?: ProviderKind;
  profiles: ProviderView[];
  error?: string;
}

export interface ProviderSaveInput {
  kind: ProviderKind;
  baseUrl?: string;
  model: string;
  preset?: string;
  apiKey?: string;
  /** Copied from the chosen model's catalog entry; omitted for a typed model. */
  contextWindow?: number;
}

export interface ModelSummary {
  id: string;
  name: string;
  description?: string;
  contextWindow?: number;
  tools: boolean;
}

export interface ProviderError {
  code: string;
  message: string;
}

export interface ProviderAuthView {
  kind: ProviderKind;
  status: 'signed-out' | 'pending' | 'connected' | 'error';
  authorizeUrl?: string;
  userCode?: string;
  expiresAt?: number;
  error?: string;
}

export interface Settings {
  theme: ThemeMode;
  language: Language;
  calendar: CalendarPreference;
  digits: DigitPreference;
  density: Density;
  readingPane: ReadingPane;
  conversationView: boolean;
  richMailInDark: boolean;
  markRead: 'immediate' | 'after' | 'never';
  undoSeconds: number;
  warnExternal: boolean;
  notifications: boolean;
  notificationPreview: boolean;
  agentInstructions: string;
  triage: boolean;
  hideSecrets: boolean;
  providers: Provider[];
  defaultModel?: string;
  shortcutScheme?: 'standard' | 'outlook';
  singleKeyShortcuts?: boolean;
  triageSummaryLanguage?: 'ui' | 'thread';
  triageApplyCategories?: 'suggest' | 'auto';
  triageWaitingDays?: number;
  triageMaxAgeDays?: number;
  triageDailyCap?: number;
  triageRowSummary?: boolean;
  triagePaused?: boolean;
  triageShowAllLabels?: boolean;
  agentAutoContext?: 'open-and-selected' | 'open' | 'off';
  triageModel?: TriageModelConfig | null;
}

export interface TriageModelConfig {
  provider: string;
  model: string;
  contextWindow?: number;
  consentHost: string;
}

export interface ToolLine {
  id: Id;
  name: string;
  label: string;
  summary: string;
  status: 'running' | 'completed' | 'error';
  input: { label: string; value: string }[];
  output: { label: string; value: string }[];
  error?: string;
}

export type ContextKind = 'conversation' | 'message' | 'person' | 'event' | 'attachment';

export interface ContextRef {
  kind: ContextKind;
  id: string;
  origin?: 'auto-open' | 'auto-selection' | 'manual' | 'triage';
}

export interface AgentSendOrigin {
  type: 'triage';
  conversationId: string;
  actionId: string;
  kind: TriageActionKind;
  hint?: string;
}

export interface AgentSendContext {
  items: ContextRef[];
  origin?: AgentSendOrigin;
  /** Legacy alias kept while the UI migrates to items. */
  messageIds?: Id[];
}

export interface ContextChip {
  ref: string;
  kind: ContextKind;
  label: string;
  sublabel?: string;
  state: 'attached' | 'truncated' | 'unavailable';
  tokens?: number;
}

export type RefInfo =
  | { kind: 'mail'; conversationId: Id; itemId?: Id; subject: string; from: Contact; receivedAt: Iso }
  | { kind: 'person'; name: string; email: string; title?: string; company?: string }
  | { kind: 'event'; eventId: Id; calendarId: Id; title: string; start: Iso; end: Iso; location?: string }
  | { kind: 'draft'; itemId: Id; subject: string };

export type AgentPart =
  | { type: 'text'; text: string }
  | { type: 'reasoning'; text: string; durationMs: number }
  | { type: 'tool'; tool: ToolLine }
  | { type: 'approval'; approvalId: Id }
  | { type: 'context'; items: ContextChip[] };

export interface AgentMessage {
  id: Id;
  role: 'user' | 'assistant';
  createdAt: Iso;
  text?: string;
  parts: AgentPart[];
}

/** How much of the model's context a chat uses. */
export interface AgentUsage {
  used: number;
  /** Absent when the model's window is unknown. It is never guessed. */
  window?: number;
  /** True when `used` is a size estimate rather than a provider count. */
  estimated: boolean;
}

export interface AgentThread {
  id: Id;
  title: string;
  updatedAt: Iso;
  messages: AgentMessage[];
  refs?: Record<string, RefInfo>;
  usage?: AgentUsage;
}

/** One step of a running assistant turn, pushed while it runs. */
export type LiveAgentEvent =
  | { type: 'text'; messageId: Id; delta: string }
  | { type: 'reasoning'; messageId: Id; delta: string }
  | { type: 'tool'; messageId: Id; tool: ToolLine }
  | { type: 'approval'; messageId: Id; approvalId: Id }
  | { type: 'usage'; contextTokens: number; contextWindow?: number }
  | { type: 'finish'; status: string }
  | { type: 'error'; message: string };

export type LiveAgentEnvelope = LiveAgentEvent & { threadId: Id; runId: Id; seq: number };

export interface AgentState {
  threads: AgentThread[];
  activeThread?: AgentThread;
  approval?: Approval;
}

export interface ApprovalWarning {
  kind: 'external' | 'new-recipient' | 'cross-thread' | 'bulk' | 'invitation';
  text: string;
}

export interface Approval {
  id: Id;
  op: string;
  actionTitle: string;
  source: string;
  requestedAt: Iso;
  expiresAt: Iso;
  risk: 'normal' | 'warning';
  warnings: ApprovalWarning[];
  recipients?: { contact: Contact; external?: boolean; newRecipient?: boolean }[];
  subject?: string;
  body?: string;
  bodyLabel?: string;
  attachments?: Attachment[];
  affected?: { id: Id; sender: string; subject: string; date: Iso }[];
  target?: string;
  responseText?: string;
  explanation?: string;
  changeKey?: string;
}

export interface ActivityEntry {
  id: Id;
  at: Iso;
  source: string;
  action: string;
  target: string;
  decision: 'approved' | 'policy' | 'denied' | 'failed';
  result: string;
  input?: string;
}

export interface Automation {
  id: Id;
  name: string;
  trigger: string;
  actions: string[];
  policy: string;
  lastRunAt?: Iso;
  lastStatus: 'ok' | 'error' | 'never';
  enabled: boolean;
}

export interface Banner {
  id: Id;
  kind: 'sign-in' | 'connection' | 'certificate' | 'provider' | 'offline' | 'conflict';
  message: string;
  actionLabel?: string;
}

export interface OnboardingState {
  complete: boolean;
  step: 1 | 2 | 3 | 4 | 5;
}

export interface BootstrapResponse {
  accounts: Account[];
  folders: Folder[];
  categories: CategoryDef[];
  smartViewCounts?: Partial<Record<TriageLabel, number>>;
  triageStatus?: TriageStatus;
  calendars: Calendar[];
  settings: Settings;
  sync: SyncState;
  onboarding: OnboardingState;
  agent: AgentState;
  tasks: Task[];
  banners: Banner[];
}

export interface ConversationFilter {
  unread?: boolean;
  flagged?: boolean;
  hasAttachments?: boolean;
  toMe?: boolean;
  mentionsMe?: boolean;
  focused?: boolean;
}

export type ConversationSort = 'date-desc' | 'date-asc' | 'sender' | 'subject' | 'size';

export type MailRequest =
  | { op: 'ping' }
  | { op: 'bootstrap'; accountId?: Id }
  | {
      op: 'list_conversations';
      accountId: Id;
      folderId?: Id;
      offset?: number;
      limit?: number;
      filter?: ConversationFilter;
      sort?: ConversationSort;
      query?: string;
      focused?: 'focused' | 'other' | boolean;
      smartView?: TriageLabel;
      category?: string;
    }
  | { op: 'get_conversation'; accountId: Id; conversationId: Id }
  | { op: 'get_message'; accountId: Id; messageId: Id }
  | { op: 'mark_read'; accountId: Id; ids: Id[] }
  | { op: 'mark_unread'; accountId: Id; ids: Id[] }
  | { op: 'toggle_flag'; accountId: Id; ids: [Id]; value: boolean }
  | { op: 'archive_messages'; accountId: Id; ids: Id[] }
  | { op: 'delete_messages'; accountId: Id; ids: Id[] }
  | { op: 'move_messages'; accountId: Id; ids: Id[]; folderId: Id }
  | { op: 'create_folder'; accountId: Id; parentFolderId?: Id; name: string }
  | { op: 'rename_folder'; accountId: Id; folderId: Id; expectedName: string; name: string }
  | { op: 'delete_folder'; accountId: Id; folderId: Id; confirmedName: string; confirmedParentId: Id | null; confirmed: true }
  | {
      op: 'categorize_messages';
      accountId: Id;
      ids: Id[];
      add?: string[];
      remove?: string[];
      source?: 'user' | 'triage-accept';
    }
  | { op: 'list_categories'; accountId: Id }
  | {
      op: 'save_category';
      accountId: Id;
      name: string;
      color: CategoryColor;
      description?: string;
      aiEnabled?: boolean;
    }
  | { op: 'delete_category'; accountId: Id; name: string }
  | { op: 'triage_status' }
  | {
      op: 'triage_set_model';
      provider: string | null;
      model?: string;
      contextWindow?: number;
      consentHost?: string;
    }
  | { op: 'triage_run'; accountId: Id; conversationId: Id; forceSummary?: boolean }
  | { op: 'triage_set_view'; conversationId: Id; view: TriageLabel | null }
  | { op: 'triage_mark_done'; conversationId: Id; done: boolean }
  | { op: 'triage_category'; conversationId: Id; name: string; decision: 'accept' | 'dismiss' }
  | { op: 'triage_backfill_estimate'; days: 3 | 14 }
  | { op: 'triage_backfill'; days: 3 | 14 }
  | { op: 'triage_clear'; accountId: Id }
  | { op: 'resolve_refs'; accountId: Id; refs: { kind: ContextKind; id: string }[] }
  | { op: 'list_inbox_rules'; accountId: Id }
  | {
      op: 'create_inbox_rule';
      accountId: Id;
      rule: { displayName: string; priority: number; fromContains?: string; moveToFolder?: string; markAsRead?: boolean };
    }
  | { op: 'set_inbox_rule_enabled'; accountId: Id; id: Id; enabled: boolean }
  | { op: 'delete_inbox_rule'; accountId: Id; id: Id }
  | { op: 'search'; accountId: Id; query: string; limit?: number; server?: boolean }
  | { op: 'resolve_recipients'; query: string }
  | { op: 'list_people'; query?: string }
  | { op: 'search_people'; query: string }
  | { op: 'list_calendar_events'; accountId: Id; start: Iso; end: Iso }
  | { op: 'save_calendar_event'; accountId: Id; event: Omit<CalendarEvent, 'id'> & { id?: Id } }
  | { op: 'delete_calendar_event'; accountId: Id; eventId: Id }
  | {
      op: 'respond_to_meeting';
      accountId: Id;
      messageId: Id;
      response: Meeting['myResponse'];
    }
  | { op: 'list_tasks' }
  | { op: 'save_task'; task: Omit<Task, 'id'> & { id?: Id } }
  | { op: 'toggle_task'; id: Id; done: boolean }
  | { op: 'agent_threads' }
  | { op: 'agent_thread'; threadId: Id }
  | {
      op: 'agent_send';
      threadId?: Id;
      text: string;
      context?: AgentSendContext;
    }
  | { op: 'agent_new_thread' }
  | { op: 'agent_stop'; threadId: Id }
  | { op: 'activity_list'; source?: string; decision?: ActivityEntry['decision'] }
  | { op: 'list_automations' }
  | { op: 'set_automation_enabled'; id: Id; enabled: boolean }
  | { op: 'update_settings'; patch: Partial<Settings> }
  | { op: 'save_draft'; draft: ComposerDraft }
  | { op: 'send_message'; draft: ComposerDraft }
  | { op: 'acknowledge_composer_send'; accountId: Id; receipt: string }
  | { op: 'sync_action'; action: 'now' | 'pause' | 'resume' | 'folder'; folderId?: Id }
  | { op: 'discover_account'; email: string }
  | { op: 'connect_mock'; endpoint: string }
  | {
      op: 'connect_exchange';
      endpoint: string;
      /** Non-secret identity only: `DOMAIN\user`, `user@domain` or a bare name. */
      username: string;
      /** Optional NetBIOS domain when the username omits it. */
      domain?: string;
      /** SMTP mailbox; optional only when `username` is already a UPN. */
      mailbox?: string;
    }
  | { op: 'provider_list' }
  | { op: 'provider_save'; profile: ProviderSaveInput }
  | { op: 'provider_remove'; kind: ProviderKind }
  | { op: 'provider_models'; kind: ProviderKind; baseUrl?: string; preset?: string; apiKey?: string }
  | { op: 'provider_test'; kind: ProviderKind }
  | { op: 'provider_select'; kind?: ProviderKind | null }
  | { op: 'provider_auth_start'; kind: ProviderKind; device?: boolean }
  | { op: 'provider_auth_status'; kind: ProviderKind }
  | { op: 'provider_auth_open'; kind: ProviderKind }
  | { op: 'provider_auth_cancel'; kind: ProviderKind }
  | { op: 'onboarding_complete'; provider?: Id }
  | {
      op: 'simulate';
      state: {
        offline?: boolean;
        banners?: Banner[];
        sync?: SyncState;
        triage?: 'off' | 'on' | 'unavailable' | 'cap';
        categorySource?: 'exchange' | 'local';
      };
    };

export interface ComposerDraft {
  accountId: Id;
  id?: Id;
  to: Contact[];
  cc: Contact[];
  bcc: Contact[];
  subject: string;
  body: string;
  attachments: Attachment[];
  replyTo?: Id;
  kind?: 'new' | 'reply' | 'reply-all' | 'forward';
}

export interface ListConversationsResponse {
  items: ConversationSummary[];
  total: number;
  hasMore: boolean;
}
export interface GetConversationResponse {
  summary: ConversationSummary;
  messages: MailMessage[];
  triage?: TriageResult;
}

export interface ResolveRefsResponse {
  items: {
    kind: ContextKind;
    id: string;
    exists: boolean;
    folderId?: Id;
    conversationId?: Id;
    label: string;
  }[];
}
export interface GetMessageResponse {
  message: MailMessage;
}
export interface WriteResponse {
  updated: number;
  undoToken?: string;
  needsReconcile?: boolean;
}
export type FolderWriteResponse =
  | { outcome: 'confirmed'; folderId: Id; parentFolderId: Id; movedToDeletedItems: boolean }
  | { outcome: 'refresh-needed'; folderId: Id }
  | { outcome: 'unconfirmed' };
export interface SearchResponse {
  items: ConversationSummary[];
  total: number;
  serverSearched: boolean;
}
export interface PeopleResponse {
  people: Contact[];
}
export interface CalendarEventsResponse {
  events: CalendarEvent[];
}
export interface TasksResponse {
  tasks: Task[];
}
export interface AgentThreadsResponse {
  threads: AgentThread[];
}
export interface AgentThreadResponse {
  thread: AgentThread;
}
export interface AgentSendResponse {
  thread: AgentThread;
  pendingApproval?: Approval;
  redactions?: { hidden: number; byCategory?: Record<string, number> };
}
export interface ActivityResponse {
  entries: ActivityEntry[];
}
export interface AutomationsResponse {
  automations: Automation[];
}
export interface SettingsResponse {
  settings: Settings;
}
type ComposerWriteFailure = { status: 'rejected' | 'unknown' | 'blocked'; error: string };

export type SaveDraftResponse = {
  status: 'confirmed';
  draftId: Id;
  savedAt: Iso;
  needsReconcile?: boolean;
} | ComposerWriteFailure;
export type SendMessageResponse = {
  status: 'confirmed';
  messageId: Id | null;
  undoToken?: string;
  undoSeconds: number;
  needsReconcile?: boolean;
  receipt?: string;
} | ComposerWriteFailure;
export interface SyncResponse {
  sync: SyncState;
}
export interface DiscoverAccountResponse {
  ok: boolean;
  server?: string;
  endpoint?: string;
  signInMethod?: Account['signInMethod'];
  username?: string;
  mailbox?: string;
  domain?: string | null;
  suggested?: boolean;
  autodiscover?: boolean;
  note?: string;
  error?: string;
}
export interface ConnectExchangeResponse {
  status: 'ok';
  accountId: Id;
  inboxId: string;
  encrypted: boolean;
  serverVersion: string | null;
  account: Account;
  sync: SyncState;
}
export interface ConnectMockResponse {
  status: 'ok';
  inboxId: string;
  encrypted: boolean;
  serverVersion: string;
}
export interface OnboardingCompleteResponse {
  onboarding: OnboardingState;
}

/** Responses keyed by op, used by the typed client and mock. */
export interface MailResponseMap {
  ping: { status: 'ok' };
  bootstrap: BootstrapResponse;
  list_conversations: ListConversationsResponse;
  get_conversation: GetConversationResponse;
  get_message: GetMessageResponse;
  mark_read: WriteResponse;
  mark_unread: WriteResponse;
  toggle_flag: WriteResponse;
  archive_messages: WriteResponse;
  delete_messages: WriteResponse;
  move_messages: WriteResponse;
  create_folder: FolderWriteResponse;
  rename_folder: FolderWriteResponse;
  delete_folder: FolderWriteResponse;
  categorize_messages: WriteResponse;
  list_categories: CategoryListResponse;
  save_category: { category: CategoryDef };
  delete_category: { deleted: boolean };
  triage_status: TriageStatus;
  triage_set_model: { status: TriageStatus };
  triage_run: { queued: true };
  triage_set_view: { triage: TriageResult };
  triage_mark_done: { triage: TriageResult };
  triage_category: { triage: TriageResult; updated?: number };
  triage_backfill_estimate: { conversations: number };
  triage_backfill: { queued: number };
  triage_clear: { cleared: number };
  resolve_refs: ResolveRefsResponse;
  list_inbox_rules: InboxRulesResponse;
  create_inbox_rule: InboxRuleMutationResponse;
  set_inbox_rule_enabled: InboxRuleMutationResponse;
  delete_inbox_rule: InboxRuleMutationResponse;
  search: SearchResponse;
  resolve_recipients: PeopleResponse;
  list_people: PeopleResponse;
  search_people: PeopleResponse;
  list_calendar_events: CalendarEventsResponse;
  save_calendar_event: { event: CalendarEvent };
  delete_calendar_event: { deleted: true };
  respond_to_meeting: GetMessageResponse;
  list_tasks: TasksResponse;
  save_task: { task: Task };
  toggle_task: { task: Task };
  agent_threads: AgentThreadsResponse;
  agent_thread: AgentThreadResponse;
  agent_send: AgentSendResponse;
  agent_new_thread: AgentThreadResponse;
  agent_stop: { stopped: true };
  activity_list: ActivityResponse;
  list_automations: AutomationsResponse;
  set_automation_enabled: { automation: Automation };
  update_settings: SettingsResponse;
  save_draft: SaveDraftResponse;
  send_message: SendMessageResponse;
  acknowledge_composer_send: { acknowledged: boolean };
  sync_action: SyncResponse;
  discover_account: DiscoverAccountResponse;
  connect_mock: ConnectMockResponse;
  connect_exchange: ConnectExchangeResponse;
  provider_list: ProviderList;
  provider_save: ProviderList;
  provider_remove: ProviderList;
  provider_models: { models: ModelSummary[]; error?: ProviderError };
  provider_test: { ok: boolean; message?: string; error?: ProviderError };
  provider_select: ProviderList;
  provider_auth_start: ProviderAuthView;
  provider_auth_status: ProviderAuthView;
  provider_auth_open: ProviderAuthView;
  provider_auth_cancel: ProviderAuthView;
  onboarding_complete: OnboardingCompleteResponse;
  simulate: { sync: SyncState; banners: Banner[] };
}

export interface PendingApprovals {
  approvals: Approval[];
  approval: Approval | null;
  index: number;
  pendingCount: number;
}

export interface ApprovalDecisionResult {
  status: 'approved' | 'denied' | 'expired' | 'stale';
  approval: Approval | null;
  next: PendingApprovals;
}
