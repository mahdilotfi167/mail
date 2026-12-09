# UI ↔ native contract (apps/desktop)

Status: **draft for lead integration, 2026-12-09**. The UI is built against this
contract in browser mock mode; the native side should implement it in
`crates/app-runtime` (`Runtime::dispatch`) and the Tauri command layer.

## Calls

### Main window

```ts
invoke('mail_command', { request }) => Promise<JsonValue>
```

- `request` is a JSON object with a snake_case `op` plus camelCase fields.
- Success resolves with the response object documented below.
- Failure rejects with a readable string (Tauri `Err(String)`); the UI shows it
  as an inline error. No stack traces, credentials or raw EWS/XML cross the IPC.
- The UI never sends credentials. Tokens, provider keys and the mailbox session
  stay native. In particular, `connect_exchange` carries only non-secret account
  metadata; the native runtime obtains passwords through the OS keychain and
  never returns them to the webview.
- Streaming (agent tokens, sync progress) is not part of this first contract.
  Until Channels are wired, `agent_send` returns a complete thread snapshot and
  the UI animates it locally. Channel/event additions must be additive.

### Approval window (separate capability)

```ts
invoke('approval_list') => PendingApprovals
invoke('approval_decide', { approvalId, decision }) => ApprovalDecisionResult
invoke('approval_focus') => void
```

These are **not** accepted from the main window's capability. Approving is a
deliberate action in the trusted approval window only. The native command layer
also checks the calling window label (`approval`) in addition to the capability
file. The UI also has `approval://changed` as an optional future event;
polling/refresh by invoke is enough for now.

The native commands call the runtime's dedicated trusted-window methods
`Runtime::approval_list()` and `Runtime::approval_decide(approval_id, decision)`.
They deliberately do **not** go through `Runtime::dispatch`; the runtime rejects
approval ops on the `mail_command` surface. No approval state is duplicated in
`src-tauri`.

### Window helpers (separate, shell-only)

`open_composer_window({ draftId? })`, `open_message_window({ accountId, messageId })`,
`focus_approval_window()`. These are UI/window plumbing, not mail operations.

## Shared shapes (camelCase)

```ts
type Id = string;
type Iso = string;

interface Account { id: Id; displayName: string; email: string; color: string;
  server: string; signInMethod: 'negotiate'|'ntlm'|'basic'|'oauth'; status: 'ok'|'signed-out'|'error'; unread: number }
interface Folder { id: Id; accountId: Id; parentId: Id|null; name: string;
  kind: 'inbox'|'drafts'|'sent'|'archive'|'deleted'|'junk'|'outbox'|'custom';
  unread: number; total: number; pinned?: boolean }
interface Category { id: Id; name: string; color: CategoryColor }
type CategoryColor = 'red'|'orange'|'yellow'|'green'|'teal'|'blue'|'purple'|'pink'|'gray'|'brown';

interface Contact { id?: Id; name: string; email: string; title?: string;
  company?: string; external?: boolean; directory?: boolean }

interface Attachment { id: Id; name: string; size: number; mime: string;
  kind: 'file'|'image'|'calendar'|'document'|'archive'; dangerous?: boolean }

interface ConversationSummary { id: Id; accountId: Id; folderId: Id; subject: string;
  participants: Contact[]; preview: string; receivedAt: Iso;
  unreadCount: number; messageCount: number; hasAttachments: boolean;
  flagged: boolean; categories: CategoryColor[]; importance: 'normal'|'high'|'low';
  draft?: boolean; meeting?: boolean; aiTriage?: 'needs-reply'|'fyi'|'newsletter'|'notification'|'vip' }

interface MailBody { mode: 'text'|'adaptive'|'paper'; text?: string; html?: string }

interface MailMessage { id: Id; conversationId: Id; accountId: Id; folderId: Id;
  from: Contact; to: Contact[]; cc: Contact[]; bcc: Contact[];
  subject: string; preview: string; receivedAt: Iso; unread: boolean;
  flagged: boolean; categories: CategoryColor[]; importance: 'normal'|'high'|'low';
  body: MailBody; attachments: Attachment[]; externalSender: boolean;
  remoteContent: boolean; draft?: boolean; meeting?: Meeting }

interface Meeting { id: Id; title: string; start: Iso; end: Iso; timeZone: string;
  location?: string; organizer: Contact; attendees: Contact[];
  myResponse: 'needs-action'|'accepted'|'tentative'|'declined';
  conflicts?: string[]; onlineUrl?: string }

interface Calendar { id: Id; name: string; color: CategoryColor; visible: boolean; primary?: boolean }
interface CalendarEvent { id: Id; calendarId: Id; title: string; start: Iso; end: Iso;
  allDay?: boolean; location?: string; attendees?: Contact[]; notes?: string;
  onlineUrl?: string; response?: Meeting['myResponse']; tentative?: boolean; declined?: boolean }

interface Task { id: Id; title: string; due?: Iso; done: boolean; sourceMessageId?: Id }

interface SyncState { status: 'idle'|'syncing'|'offline'|'paused'|'error';
  message: string; progress?: { done: number; total: number }; lastSyncedAt?: Iso }

interface Settings { theme: 'light'|'dark'|'system'; language: 'en'|'fa';
  calendar: 'auto'|'jalali'|'gregorian'; digits: 'auto'|'persian'|'latin';
  density: 'comfortable'|'compact'; readingPane: 'right'|'bottom'|'off';
  conversationView: boolean; richMailInDark: boolean; markRead: 'immediate'|'after'|'never';
  undoSeconds: number; warnExternal: boolean; notifications: boolean; notificationPreview: boolean;
  agentInstructions: string; triage: boolean; aiMode: 'local'|'cloud-redacted'|'cloud';
  providers: Provider[]; defaultModel?: string }

interface Provider { id: Id; name: string; kind: 'local'|'openai'|'openrouter'|'anthropic'|'codex';
  model?: string; configured: boolean }

interface AgentThread { id: Id; title: string; updatedAt: Iso; messages: AgentMessage[] }
interface AgentMessage { id: Id; role: 'user'|'assistant'; createdAt: Iso; text?: string;
  parts: AgentPart[] }
type AgentPart =
  | { type: 'text'; text: string }
  | { type: 'reasoning'; text: string; durationMs: number }
  | { type: 'tool'; tool: ToolLine }
  | { type: 'approval'; approvalId: Id };
interface ToolLine { id: Id; name: string; label: string; summary: string;
  status: 'running'|'completed'|'error'; input: { label: string; value: string }[];
  output: { label: string; value: string }[]; error?: string }

interface Approval { id: Id; op: string; actionTitle: string; source: string; requestedAt: Iso;
  expiresAt: Iso; risk: 'normal'|'warning';
  warnings: { kind: 'external'|'new-recipient'|'cross-thread'|'bulk'|'invitation'; text: string }[];
  recipients?: { contact: Contact; external?: boolean; newRecipient?: boolean }[];
  subject?: string; body?: string; bodyLabel?: string; attachments?: Attachment[];
  affected?: { id: Id; sender: string; subject: string; date: Iso }[];
  target?: string; responseText?: string; explanation?: string; changeKey?: string }

interface ActivityEntry { id: Id; at: Iso; source: string; action: string; target: string;
  decision: 'approved'|'policy'|'denied'|'failed'; result: string; input?: string }
```

## Operations

Each response is `{ ...fields }`; the UI ignores unknown fields.

| `op` | Request fields | Response |
|---|---|---|
| `ping` | — | `{status:'ok'}` |
| `bootstrap` | `accountId?` | `{accounts, folders, categories, calendars, settings, sync, onboarding:{complete:boolean,step:1..5}, agent:{threads,activeThread?,approval?}, tasks, banners}` |
| `list_conversations` | `accountId, folderId, offset=0, limit=50, filter?, sort?, query?, focused?` | `{items: ConversationSummary[], total, hasMore}` |
| `get_conversation` | `accountId, conversationId` | `{summary, messages: MailMessage[]}` |
| `get_message` | `accountId, messageId` | `{message: MailMessage}` |
| `mark_read` / `mark_unread` | `accountId, ids[]` | `{updated:number, undoToken?}` |
| `toggle_flag` | `accountId, ids[], value?` | `{updated:number, flagged:boolean, undoToken?}` |
| `archive_messages` / `delete_messages` | `accountId, ids[]` | `{updated:number, undoToken?}` |
| `move_messages` | `accountId, ids[], folderId` | `{updated:number, undoToken?}` |
| `categorize_messages` | `accountId, ids[], add?: CategoryColor[], remove?: CategoryColor[]` | `{updated:number, undoToken?}` |
| `search` | `accountId, query, limit=50, server?: boolean` | `{items: ConversationSummary[], total, serverSearched:boolean}` |
| `resolve_recipients` | `query` | `{contacts: Contact[]}` |
| `list_people` / `search_people` | `query?` | `{people: Contact[]}` |
| `list_calendar_events` | `accountId, start, end` | `{events: CalendarEvent[]}` |
| `save_calendar_event` | `accountId, event` | `{event: CalendarEvent}` |
| `delete_calendar_event` | `accountId, eventId` | `{deleted:true}` |
| `respond_to_meeting` | `accountId, messageId, response` | `{message: MailMessage}` |
| `list_tasks` | — | `{tasks: Task[]}` |
| `save_task` / `toggle_task` | `task` / `id, done` | `{task: Task}` |
| `agent_threads` | — | `{threads: AgentThread[]}` |
| `agent_thread` | `threadId` | `{thread: AgentThread}` |
| `agent_send` | `threadId?, text, context?: {messageIds?: Id[]}` | `{thread: AgentThread, pendingApproval?: Approval}` |
| `agent_new_thread` | — | `{thread: AgentThread}` |
| `agent_stop` | `threadId` | `{stopped:true}` |
| `activity_list` | `filter?` | `{entries: ActivityEntry[]}` |
| `list_automations` | — | `{automations: Automation[]}` |
| `set_automation_enabled` | `id, enabled` | `{automation: Automation}` |
| `update_settings` | `patch: Partial<Settings>` | `{settings: Settings}` |
| `save_draft` | `draft:{accountId, id?, to, cc, bcc, subject, body, attachments, replyTo?}` | `{draftId, savedAt}` |
| `send_message` | `draft` | `{messageId, undoToken, undoSeconds}` |
| `sync_action` | `action:'now'|'pause'|'resume'` | `{sync: SyncState}` |
| `discover_account` | `email` | `{ok:boolean, server?, endpoint?, signInMethod?, username?, mailbox?, domain?, suggested?, autodiscover?, note?, error?}` |
| `connect_mock` | `endpoint` | `{status:'ok', inboxId, encrypted, serverVersion}` — demo path for a local Exchange mock (default `http://127.0.0.1:8080/EWS/Exchange.asmx`, mock server `--none`) |
| `connect_exchange` | `endpoint, username, domain?, mailbox?` — non-secret fields only; no password | `{status:'ok', accountId, inboxId, encrypted, serverVersion, account: Account, sync: SyncState}` |
| `onboarding_complete` | `aiMode?, provider?` | `{onboarding:{complete:true}}` |
| `simulate` (mock/dev only) | `state` | `{sync?, banners?}` |

`Automation` (list contract): `{id, name, trigger, actions: string[], policy, lastRunAt,
lastStatus:'ok'|'error'|'never', enabled}`.

### Account setup and credentials

- The production path is `discover_account` (alias `discover_exchange`) →
  `connect_exchange`. It carries only the mailbox address, EWS endpoint and
  optional non-secret username/domain. `password` is deliberately absent from
  the contract.
- The native runtime loads the NTLM password from the OS keychain itself and
  resolves `connect_exchange` with `Account` and `SyncState`. A sync failure is
  returned as `sync.status:'error'` without rejecting the connection; the UI
  shows that message instead of a simulated progress count. Errors never
  include raw XML, stack traces or credential material.
- Production connects over HTTPS directly and uses the OS/system proxy (and
  PAC) when configured. No per-account proxy field is part of D4.
- The local demo path is still `connect_mock` with a loopback endpoint; it is
  chosen explicitly in onboarding and is unchanged.

## Behaviour the UI assumes

- **Reads are local-first and may be incomplete**; `total` is the local total.
- **Writes are confirmed** by the response, never optimistic across restarts. The
  UI may show an undo toast using `undoToken`; a later `undo` op is additive.
- **Approvals** come only from the approval window. The main window never gets a
  decision command.
- **Errors** are user-ready: "Can't reach the server." with no error codes.
- **Dates** are ISO 8601 UTC; formatting and Jalali conversion happen in the UI
  through `Intl`.
- **Mail HTML** is already sanitized by the core; `mode:'paper'` means rich mail.
  The UI still renders it in a sandboxed iframe without scripts.
- The mock implementation of every op above lives in
  `apps/desktop/ui/src/api/mock.ts`; it is the executable reference for shapes.
