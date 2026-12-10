# Spec: connect to Microsoft 365 (Exchange Online) next to private Exchange servers

Status: proposal, not started. Written to be split between coding agents.

Scope: a new provider-neutral backend layer (`crates/backend`), a Microsoft Graph client
(`crates/graph`), a shared OAuth crate (`crates/oauth`), the runtime (`crates/app-runtime`), a mock
Graph server (`tools/mock-graph`), and the sign-in UI. The EWS client (`crates/ews`) keeps working
unchanged for private servers.

Goal, in the product owner's words: connect to the main **Microsoft 365 Exchange Online** service,
with a **good abstraction**, supporting **both private (on-premises) and online Exchange**.

---

## 1. Why this is not optional: EWS is being switched off in Exchange Online

This is the fact that shapes the whole spec. Checked against Microsoft's pages this session:

| Date | What happens | Source |
|---|---|---|
| 2018 | EWS stops getting new features. | Exchange team blog, Learn |
| **1 Oct 2026** | **Phased disablement starts.** Tenants that left `EWSEnabled` unset are changed to `False` in waves. Setting `EWSEnabled=True` without an app allow list also blocks everything. Admins can re-enable EWS only by listing the app ID in `EWSAllowedAppIDs`. | "Exchange Online EWS, Your Time is Almost Up" (5 Feb 2026), "Introducing EWSAllowedAppIDs" (19 Jun 2026) |
| **1 Apr 2027** | **EWS is permanently off in Exchange Online.** "There will be no exceptions." Admins lose the switch. | same |
| Not affected | **Exchange Server on-premises.** The retirement applies to Microsoft 365 and Exchange Online only. | same |

Today is 10 Dec 2026, so many tenants have already been switched. Three consequences:

1. **A new app cannot rely on EWS for Exchange Online.** An admin would have to put our app ID on
   their allow list, and that stops working in April 2027 anyway. I considered the cheap bridge, EWS
   with an OAuth token (`EWS.AccessAsUser.All`, as Thunderbird still does for EWS), and **rejected
   it**: it needs per-tenant allow-listing, and it is gone in four months.
2. **The durable path is Microsoft Graph**, with OAuth 2.0. The first-party Graph mail, calendar and
   contacts APIs cover what the app needs (section 5).
3. **Private servers stay on EWS.** PLAN-platform already says this ("EWS remains valid on-prem"),
   and keeps the Graph question as open question 7 ("after desktop GA, only if requested"). This
   spec answers that question: Graph is needed now.

---

## 2. What is true today (verified in code)

| Fact | Where |
|---|---|
| **There is no mailbox trait.** PLAN-platform §14 says "the `Mailbox` trait keeps a Graph backend possible", but the code has a concrete `struct Mailbox { client: EwsClient, store, … }`. | `crates/app-runtime/src/lib.rs` (~262) |
| The runtime is **coupled to EWS types** in ten files: `presentation.rs` (28 references: `ews::Item`, `Folder`, `Mailbox`, `ItemBody`, `Attachment`, `BodyType`, `ItemKind`, `ItemId`, `FolderId`, `AttachmentId`), `mailbox_settings.rs` (15), `composer.rs` (15), `sync.rs` (13), `calendar.rs` (13), `lib.rs` (10), `account.rs` (10), `writes.rs` (5), plus `agent_bridge.rs` where the agent's `DraftSink` takes a `mail_agent_ews::NewMessage`. | `crates/app-runtime/src/*.rs` |
| The **operations the runtime really calls** are few: `get_folder`, `get_item`, `update_item`, `delete_item`, `create_message`, `find_items`, `create_calendar_event`, `sync_folder_hierarchy`, `sync_folder_items`, `find_folders`, `get_attachment`, `create_attachment`, `send_item`, `move_item`, `respond_to_meeting`, `resolve_names`, `create_folder`, OOF get/set, inbox rules get/update. About 21 of the 31 public client methods. | grep over `app-runtime` |
| The store is **already provider-neutral**. Ids are opaque `TEXT`, `change_key` is optional, and `sync_state(kind, scope_id, state)` stores an opaque cursor string. The sync engine is the only place that turns `ews::Item` into store rows (`item_record`). | `crates/store`, `sync.rs` |
| Sync is **per-folder delta with a stored cursor** (EWS `SyncFolderItems` state). Graph has the same shape (`messages/delta`, per folder). | `sync.rs`, Graph docs |
| Sign-in is EWS-only and password-based: `SavedSession { endpoint, username, domain, mailbox }` in `session.json`, the password in the keychain, NTLM through `sspi`. One mailbox is active at a time (`Mutex<Option<Mailbox>>`). | `lib.rs`, `account.rs` |
| `tauri-plugin-opener` is installed and `open_external_url` validates links. | `src-tauri` |
| `reqwest` (rustls, system proxy) is already used by `ews` and `llm`. `sha2`, `base64`, `getrandom`, `url` are in `app-runtime`. | `Cargo.toml` files |
| The mock Exchange server has a good pattern to copy (`tools/mock-exchange`, axum). | `tools/mock-exchange` |

Two earlier specs touch the same code and must be sequenced with this one: the **mail-sync spec**
changes `Mailbox` (splits the client lock out), and the **AI providers spec** adds PKCE and a
loopback listener (section 4.2 here reuses it).

---

## 3. Decisions

1. **Two backends behind one trait.** `EwsBackend` for private servers, `GraphBackend` for
   Microsoft 365. The runtime, the sync engine and the agent only see the trait and neutral types.
2. **The trait is shaped by what the app needs, not by what EWS or Graph look like.** It has about
   25 methods (section 5), not 31 EWS operations or hundreds of Graph endpoints.
3. **Capabilities, not `if backend == …`.** Each backend publishes a `Capabilities` value. The UI
   hides what is not supported (for example "Rooms"). The scheduler asks `streaming?`.
4. **Opaque cursors and ids stay opaque.** The store needs no new columns for Graph.
5. **Microsoft Graph with the v2.0 OAuth endpoint, delegated permissions, public client, PKCE,
   loopback redirect.** No client secret exists in the app. This is what Thunderbird and other
   desktop clients do.
6. **Least privilege and incremental consent.** Ask for mail scopes at sign-in. Ask for calendar,
   contacts and settings scopes only when the user first opens that feature.
7. **Bring-your-own app registration is a first-class option** (section 4.3). It is what makes
   locked-down tenants work, and it needs no publisher verification.
8. **Read-only first**, the same discipline used for EWS: reads are proven against a real tenant
   before any write is enabled.
9. **One shared OAuth crate** (`crates/oauth`) for this spec and the AI providers spec.
10. **Polling is the floor** and the only mode for Graph. It has no streaming equivalent, and its
    push model needs a public webhook (section 6.4).

---

## 4. Sign-in and tenant consent

### 4.1 How a user connects

1. The user enters an email address on the sign-in screen (as today).
2. **Provider detection** (no credentials sent). Candidate methods, to be confirmed in spike E0:
   - Microsoft's home-realm discovery for the domain (tells "managed", "federated" or "not a
     Microsoft tenant");
   - the existing Autodiscover guess, where an `outlook.office365.com` EWS host means Exchange Online.
3. If it is Exchange Online, the screen shows **"Sign in with Microsoft"** and no password or server
   fields. Otherwise it shows today's server, username and password form. A small link lets the user
   switch: "My organization uses Exchange Server" or "My organization uses Microsoft 365".
4. The system browser opens the Microsoft sign-in page. The user does MFA, conditional access and
   consent there. Mail Agent **never sees the password**.
5. The loopback listener receives the code, exchanges it, stores the refresh token in the keychain
   and starts the first read-only sync.

### 4.2 OAuth details (`crates/oauth`)

| Item | Value |
|---|---|
| Authority | `https://login.microsoftonline.com/{tenant}` where `{tenant}` is `organizations` by default, or a tenant id or domain when set. The host is configurable (the US government cloud uses `login.microsoftonline.us`, per Thunderbird's docs). |
| Flow | Authorization code with PKCE (S256) and a random `state`, `response_mode=query`. |
| Redirect | `http://localhost:<free port>` for a **public client** registered with `http://localhost`. Microsoft accepts any port for loopback redirects. Bind `127.0.0.1`, check `Host` and `state`, accept one request, then close. Spike E1 confirms the exact `localhost` versus `127.0.0.1` behavior. |
| Fallback | Device code flow, for machines where the browser round trip fails. Needs "Allow public client flows" on the registration. |
| Scopes, mail (at sign-in) | `offline_access`, `User.Read`, `Mail.ReadWrite`, `Mail.Send`, `MailboxFolder.ReadWrite` |
| Scopes, later (on first use) | `Calendars.ReadWrite`, `Contacts.ReadWrite`, `MailboxSettings.ReadWrite`, `People.Read`; the `.Shared` variants for shared mailboxes |
| Admin consent | The Graph permissions reference lists **no admin consent required** for delegated `Mail.ReadWrite`, `Mail.Send`, `MailboxFolder.ReadWrite` and `Mail.ReadWrite.Shared` (checked this session). The others are checked in spike E0. Tenant policy can still block user consent. |
| Tokens | Access token in memory only (about one hour). **Refresh token in the OS keychain**, key `graph/<account>/refresh-token`. Refresh a few minutes early, **single flight** behind one `Mutex`, and **persist a rotated refresh token before using it**, as the Codex flow in the AI spec does. |
| Errors | Typed and fixed: `consent_required`, `interaction_required` (MFA or conditional access changed, show "Sign in again"), `invalid_grant` (revoked or expired, clear the session), `network`, `throttled`. Never a response body, token or URL with a code. |
| Sign out | Delete the keychain item and local data. The UI tells the user that removing the app's access in their Microsoft account's "My apps" page revokes it at the source. |

Never log a URL with a `code`, a token, or an `Authorization` header. Never send the webview a
token. The webview only gets a status.

### 4.3 The consent problem, and what to do about it (the main non-code risk)

Microsoft's rules (checked this session) decide whether a user can sign in at all:

- **Risk-based step-up consent** (on by default): a **multi-tenant app that is not publisher
  verified** and asks for more than basic sign-in permissions cannot be consented to by users in
  other tenants. They get "needs permission … that only an admin can grant" (`AADSTS90094`), or an
  "Approval required" request if the admin consent workflow is on.
- **Publisher verification** needs a verified Microsoft AI Cloud Partner Program account, and the app
  must be registered by a work or school account in a tenant tied to it. It is a company process,
  not a coding task.
- Many tenants also set user consent to "verified publishers only" or disable it.
- Thunderbird hit exactly this and now publishes its client id for admins to allow-list, and offers
  a **custom application and tenant id** override for locked-down organizations.

Our options, and the recommended order:

| Option | Who it works for | Cost |
|---|---|---|
| **A. Bring your own app registration** (client id and tenant id in the sign-in screen, under "Advanced"). The org's admin registers a single-tenant public client (steps in section 8), grants consent once, and everyone in that tenant signs in. | **Every tenant, including the owner's own, today.** | A docs page and one settings screen. No Microsoft process. |
| **B. A shipped default client id**, multi-tenant, publisher verified. Smoothest for end users. | Organizations that allow verified publishers. | Needs a legal entity, a Partner Program account and the verification process. Ongoing ownership. |
| **C. An admin-consent link and a one-page "for your IT admin" document**, including the client id, the exact scopes and what each does. | Tenants that block user consent but accept a request. | A docs page. |

**v1 ships A and C.** B is a business decision (open question 2). The code supports all three,
because the client id and authority are just configuration.

---

## 5. The abstraction

### 5.1 Crate layout and dependency direction

```
crates/backend    neutral domain types, MailBackend trait, Capabilities, conformance suite   (new, no network)
crates/oauth      PKCE, loopback listener, token set, single-flight refresh                  (new, shared with the AI spec)
crates/ews        raw EWS client (unchanged) + `backend.rs` implementing MailBackend         (depends on backend)
crates/graph      raw Graph REST client + `backend.rs` implementing MailBackend              (new, depends on backend, oauth)
crates/store      unchanged shape; sync engine writes neutral types
crates/app-runtime  holds `Box<dyn MailBackend>`; no `mail_agent_ews` imports outside the EWS account module
tools/mock-graph  fake login.microsoftonline.com + graph.microsoft.com                       (new)
```

`ews` and `graph` each implement the trait next to their own client, so there are no new "adapter"
crates. The runtime depends on `backend` only, and on `ews`/`graph` only inside one `accounts`
module that builds the right backend from an account record.

### 5.2 Neutral types (what leaves a backend)

These replace `ews::Item`, `Folder`, `Mailbox`, `Attachment` and friends inside the runtime. They
carry **only what the app uses** (the store's columns plus detail), so they are small.

```rust
pub struct RemoteFolder   { id, parent_id, name, kind: FolderKind, total, unread, can_write }
pub struct RemoteItem     { id, folder_id, conversation_id, subject, sender, to, cc, bcc, reply_to,
                            received_at, sent_at, is_read, is_draft, has_attachments, importance,
                            categories, flag, change_key: Option<String>, preview, size }
pub struct MessageDetail  { item: RemoteItem, html, text, unique_html, unique_text,
                            attachments: Vec<RemoteAttachment>, internet_message_id }
pub struct RemoteAttachment { id, name, mime, size, is_inline, content_id, kind: File|Item|Reference }
pub struct Participant    { name, address }
pub struct Cursor(String);                    // opaque: EWS SyncState or Graph deltaLink
pub struct Delta<T>       { upserts: Vec<T>, deleted: Vec<Id>, next: Cursor, more: bool, reset: bool }
pub struct OutgoingMessage { to, cc, bcc, subject, html, text, attachments, in_reply_to?, importance }
pub struct RemoteEvent / NewEvent / EventChange   (calendar, section 5.4)
```

`FolderKind` is the app's existing enum (inbox, drafts, sent, deleted, archive, junk, custom).
Each backend maps its well-known folders to it. EWS uses distinguished ids. Graph uses
well-known names (`inbox`, `sentitems`, `deleteditems`, `drafts`, `junkemail`, `archive`).

### 5.3 The trait

```rust
#[async_trait]
pub trait MailBackend: Send {
    fn kind(&self) -> BackendKind;                  // ExchangeServer | ExchangeOnline
    fn capabilities(&self) -> &Capabilities;
    fn identity(&self) -> &BackendIdentity;         // account email, display name, server label

    // Read and sync
    async fn sync_folders(&mut self, cursor: Option<Cursor>) -> Result<Delta<RemoteFolder>>;
    async fn sync_items(&mut self, folder: &str, cursor: Option<Cursor>, window: SyncWindow)
                        -> Result<Delta<RemoteItem>>;
    async fn message_detail(&mut self, id: &str) -> Result<MessageDetail>;
    async fn attachment_bytes(&mut self, message: &str, attachment: &str) -> Result<Bytes>;
    async fn server_search(&mut self, query: &str, folder: Option<&str>, limit: u32) -> Result<Vec<RemoteItem>>;
    async fn resolve_people(&mut self, query: &str) -> Result<Vec<Participant>>;

    // Mailbox writes (each returns the new id/change key where the server changes them)
    async fn set_read(&mut self, ids: &[String], read: bool) -> Result<()>;
    async fn set_flag(&mut self, ids: &[String], flag: Flag) -> Result<()>;
    async fn set_categories(&mut self, id: &str, add: &[String], remove: &[String]) -> Result<()>;
    async fn move_items(&mut self, ids: &[String], to_folder: &str) -> Result<Vec<MovedItem>>;
    async fn delete_items(&mut self, ids: &[String], mode: DeleteMode) -> Result<()>;
    async fn create_folder(&mut self, parent: &str, name: &str) -> Result<RemoteFolder>;

    // Compose
    async fn save_draft(&mut self, msg: &OutgoingMessage, existing: Option<&str>) -> Result<SavedDraft>;
    async fn send_draft(&mut self, id: &str, save_copy: bool) -> Result<()>;
    async fn send_new(&mut self, msg: &OutgoingMessage, save_copy: bool) -> Result<()>;
    async fn reply(&mut self, id: &str, all: bool, body: &OutgoingMessage) -> Result<SavedDraft>;
    async fn forward(&mut self, id: &str, body: &OutgoingMessage) -> Result<SavedDraft>;
    async fn add_attachment(&mut self, draft: &str, file: NewAttachment) -> Result<RemoteAttachment>;

    // Optional services; `None` means unsupported, and `capabilities()` says so too
    fn calendar(&mut self) -> Option<&mut dyn CalendarBackend>;
    fn settings(&mut self) -> Option<&mut dyn SettingsBackend>;   // out-of-office, rules
    fn notifier(&mut self) -> Option<&mut dyn ChangeNotifier>;    // streaming (EWS only)
}
```

`CalendarBackend` mirrors today's `CalendarService` (list for a range, create, update, delete, respond).
`SettingsBackend` covers out-of-office and inbox rules. `ChangeNotifier` is what the mail-sync spec's
streaming phase becomes: only the EWS backend returns `Some`.

Rules that keep the abstraction honest:

- **Errors are neutral**: `Offline`, `Auth`, `ConsentRequired`, `Throttled { retry_after }`,
  `NotFound`, `Conflict`, `Unsupported`, `Server`, `Ambiguous` (a write that may have happened, as
  `CalendarError::Ambiguous` does today). Backends translate their own errors. No error text carries
  a body, token or address.
- **No automatic retry of writes.** Reads may retry on `Throttled` with the server's `Retry-After`,
  bounded. This is today's EWS rule too.
- **A write must not claim success it cannot prove.** Same discipline as the agent's approval flow.
- **No leaking**: no `mail_agent_ews` or `mail_agent_graph` type appears in `backend`, `store`,
  `presentation`, `agent_bridge` or the UI contract.

### 5.4 Capabilities

```rust
pub struct Capabilities {
    pub recipients_in_list: bool,   // Graph yes; EWS needs a per-message GetItem (today's fetch_details)
    pub unique_body: bool,
    pub real_flag: bool,            // Graph followupFlag; EWS needs item:Flag support added
    pub categories: CategoryModel,  // names only (EWS) vs names with colors (Graph master categories)
    pub archive_folder: ArchiveSupport, // Server well-known folder, CreateOnDemand, or None
    pub server_search: SearchKind,  // EWS QueryString vs Graph KQL ($search, up to 1000 results)
    pub streaming: bool,            // EWS true; Graph false
    pub calendar: bool, pub optional_attendees: bool, pub online_meeting_url: bool,
    pub oof: bool, pub rules: bool, pub rooms: bool, pub user_configuration: bool,
    pub shared_mailboxes: bool,
    pub max_concurrent_requests: u8,
}
```

The UI reads this from `bootstrap.accounts[].capabilities`. Examples: "Rooms" hides when
`rooms=false`. The "Flag" action stops showing "not supported yet" when `real_flag=true`. The
scheduler picks polling when `streaming=false`.

### 5.5 Where EWS and Graph differ, and how the trait absorbs it

Marked: ✔ checked against Microsoft docs this session, ◐ from prior knowledge, **verify in spike E0**.

| Area | EWS (private) | Graph (Microsoft 365) | How it is absorbed |
|---|---|---|---|
| Change tracking | `SyncFolderItems` with a state string per folder ✔ | **Per-folder** `messages/delta`, state is the whole `@odata.deltaLink` URL; only `receivedDateTime` filter and `receivedDateTime desc` order; **no `$search`** ✔ | Opaque `Cursor`. The store's `sync_state` already holds a text blob. |
| Read-state changes | `ReadFlagChange` list ✔ | Arrive as normal updates; Graph also emits `@removed` rows for read-state noise and says clients must handle them ✔ | `Delta.upserts` carry `is_read`. `deleted` is applied defensively (below). |
| IDs when an item moves | The id **changes** | Changes too, unless the request sends `Prefer: IdType="ImmutableId"` ✔ | **Always send ImmutableId.** The store key stays stable across moves. |
| Move shows up twice | n/a | With immutable ids, a move appears as a removal in the source folder's delta **and** an add in the destination's ✔ (inferred from per-folder delta) | **Apply a removal only if the stored row is still in that folder.** Otherwise a destination-first order would delete a live item. This needs a test. |
| Recipients in lists | `FindItem`/`SyncFolderItems` cannot return To/Cc ✔ (the bug fixed in the reader plan) | `toRecipients`, `ccRecipients`, `from` come back in list and delta with `$select` ✔ | `recipients_in_list`. Graph backend skips the per-message fetch for recipients. |
| Unique body | `item:UniqueBody` | `uniqueBody`, only through `$select` ✔ | Same field in `MessageDetail`. |
| Inline images | `IsInline`, `ContentId` | `isInline`, `contentId`. `hasAttachments` is **false for inline-only** ✔ | `has_attachments` is computed from the attachment list in `message_detail`, as today's reader does. |
| Attachments > 3 MB | `CreateAttachment` | POST for small files, **upload session** for large ones ◐ | Hidden inside `add_attachment`. |
| Conversation | `ConversationId` | `conversationId` ✔ | Same grouping in the store. |
| Folder names | Distinguished ids | Well-known names, locale independent. `archive` exists only if Outlook created it; **in-place archive mailbox is not supported** ✔ | `archive_folder`. Fall back to creating an "Archive" folder. |
| Search | `FindItem` query string | `$search` KQL (from, subject, body, `hasAttachments:true`…), up to 1000 results, sorted by sent date, **cannot be combined with `$filter`**, not for shared mailboxes ✔ (the last from a secondary source) | `server_search`. The local FTS index is unchanged. |
| Categories | Names | Names, with colors from `masterCategories` ◐ | `CategoryModel`. A mapping layer turns the UI's color keys into Graph presets. |
| Flag | `item:Flag` (not implemented in our client yet) | `flag.flagStatus` ◐ | `set_flag`. Finally makes real flagging possible. |
| Write concurrency | `ChangeKey` in the request | `changeKey` exists; whether PATCH honors `If-Match` for stale-write checks is **unverified** | Spike E3. The agent's stale-change-key approval check depends on it. |
| Calendar view | `CalendarView` (expanded, server side) | `/calendarView` expanded; delta per **fixed range**, `$select` unsupported on it ✔ | `CalendarBackend::list(range)`. |
| Optional attendees, online meeting link | Our contract has a **single flat attendee list** and rejects `onlineUrl` (documented gaps in `calendar.rs`) | `attendees[].type` and `onlineMeeting.joinUrl` ◐ | `optional_attendees`, `online_meeting_url`. Graph lets us close both gaps. |
| Event identity | no UID field in our client | `iCalUId`, which for a recurring **occurrence includes the date** ✔ | Also needed by the system-calendar spec's de-duplication. |
| Streaming push | `Subscribe`/`GetStreamingEvents` ✔ | **None.** Only webhooks to a public URL (subscriptions expire and need renewal) or polling ✔ | `streaming=false`. See 6.4. |
| Rooms, user configuration | `GetRooms`, `GetUserConfiguration` | Rooms need the Places API and a higher permission ◐; no equivalent for user configuration | `rooms=false`, `user_configuration=false` for Graph in v1. |
| Out of office, rules | `GetUserOofSettings`, inbox rules | `mailboxSettings/automaticRepliesSetting`, `messageRules` ◐ | `SettingsBackend`. OOF in phase 3, rules later. |
| Throttling | Server policy | **10,000 requests / 10 min and 4 concurrent per app and mailbox** ✔, `429` with `Retry-After` | `max_concurrent_requests=4`, a request gate in the Graph client, honor `Retry-After`. |
| Auth | NTLM, Basic, later Kerberos | OAuth bearer. (Basic and NTLM do not apply to Exchange Online; Basic for EWS was retired earlier ◐.) | `BackendIdentity` and the account record. |
| Mailbox in the id | An EWS id carries its mailbox | Not so. Every request names the mailbox in the URL ✔ | The Graph client always uses `/me` (or `/users/{id}` for shared) and stores the mailbox with the account, never inside an item id. |

### 5.6 Accounts

`SavedSession` becomes a tagged record, so both kinds can be stored and restored:

```jsonc
{ "kind": "exchange-server", "endpoint": "...", "username": "...", "domain": null, "mailbox": "..." }
{ "kind": "exchange-online", "tenant": "organizations|<id>", "clientId": "<guid>|default",
  "mailbox": "...", "homeAccountId": "...", "cloud": "global" }
```

`session.json` written today has no `kind` and **must keep loading** as `exchange-server`. The
account id is derived per kind with a different prefix, so a Graph account and an EWS account for the
same address can never share a database. Secrets: EWS keeps `ews/<account>/password`, Graph uses
`graph/<account>/refresh-token`. Nothing else is stored.

---

## 6. Phases

### Phase 0: the backend seam (refactor, no behavior change, no network)

The biggest and riskiest step. It changes shape, not features.

1. Create `crates/backend` with the neutral types, `Capabilities`, the trait and the error type.
2. Implement `EwsBackend` in `crates/ews`. It wraps `EwsClient` and moves the existing mapping code
   (`item_record`, `folder_from_ews`, attachment mapping, `NewMessage` building) behind the trait.
3. Change `Mailbox.client` to `Box<dyn MailBackend>`. Change `SyncEngine`, `presentation`,
   `composer`, `calendar`, `mailbox_settings` and `agent_bridge` to take neutral types.
4. Tag `SavedSession` with `kind` and keep loading old files.
5. Add `bootstrap.accounts[].capabilities` and `backendKind` (the UI ignores them for now).
6. **Backend conformance suite** (like `crates/agent-conformance`): one scenario list that any
   `MailBackend` must pass against its mock. Run it for `EwsBackend` against `mock-exchange`.
   Scenarios: first sync, new mail, delete, move, read change, cursor survives a restart, draft then
   send, reply, forward, attachment bytes, search, throttling, auth failure mid-sync.

Gate: **every existing test passes unchanged** (the last full run was 238 Rust tests and 52 UI tests
passing, 3 ignored), plus the new conformance run. No UI change. Do this **after** the mail-sync
spec's lock split, or inside the same change. Both rewrite `Mailbox`.

Effort: L. Owner: runtime agent.

### Phase 1: OAuth core and read-only Microsoft 365

1. `crates/oauth` (shared with the AI spec): PKCE, state, loopback listener, device code, token
   set, single-flight refresh, typed errors. Tests for every wrong-path case (wrong state, wrong
   `Host`, second callback, port busy, timeout, cancel).
2. `crates/graph`: a small typed REST client on `reqwest`. Bearer injection and refresh, the
   `Prefer: IdType="ImmutableId"` and body-type headers, paging through `@odata.nextLink`, a request
   gate (4 concurrent), `429`/`503` handling with `Retry-After` for **reads only**, bounded response
   sizes, no redirects to other hosts, JSON decoding into private wire types.
3. `GraphBackend` read side: `sync_folders` (`mailFolders/delta`, a recursive child walk if needed),
   `sync_items` (per-folder `messages/delta` with `$select`, a `receivedDateTime` window and
   `odata.maxpagesize`), `message_detail` (body, `uniqueBody`, recipients, attachments),
   `attachment_bytes`, `server_search`, `resolve_people`. **Every write returns `Unsupported`**.
4. `tools/mock-graph`: fake authorize, token and refresh endpoints, `/me`, folders, messages, delta
   with `nextLink`/`deltaLink`, attachments, `429` with `Retry-After`, an expired token (`401`), and a
   revoked refresh token. Seeded with the Persian and English fixtures used by the reader tests.
5. Sign-in UI: provider detection, "Sign in with Microsoft", the Advanced panel (client id, tenant),
   the "ask your admin" help page, the browser-waiting state with Cancel. Strings in English and
   Persian.
6. Run the conformance suite against `GraphBackend` + `mock-graph`.
7. **Live, read-only** check against a real tenant (needs the owner's go-ahead and a tenant, see
   open question 1): sign in, list folders, one delta round, open a message, read an attachment.

Effort: L. Parallel: `crates/oauth` + mock, `crates/graph` + backend, UI.

### Phase 2: writes

Mark read/unread, flag, categories, move, archive, soft delete, drafts, send, reply, forward,
attachment upload, create folder. Each write is proven against the mock first, and then **once on a
test mailbox** before it is enabled for real users. The agent's draft approval path switches to the
neutral `OutgoingMessage`. Includes spike E3 (stale-write protection).

Effort: M.

### Phase 3: calendar, people and settings

`CalendarBackend` for Graph (`/calendarView`, create, update, delete, accept/tentative/decline),
including optional attendees and the online meeting link. People and name resolution. Out of office.
Scopes for these are requested **now**, with a short explanation, not at sign-in. The system-calendar
spec's `ExchangeCalendar` source is built on `backend.calendar()`, so Graph calendars show up there
for free.

Effort: M.

### Phase 4: background sync, notifications and rate behavior

The mail-sync spec's scheduler asks `capabilities().streaming`. Graph uses its polling path (Inbox
delta about every 30 seconds while the window is visible, slower in the background, 5 minutes when
hidden), with jitter and backoff on `Throttled`. Notifications reuse the same "new unread" detection.
Budget check: a 30 second Inbox poll is about 20 requests per 10 minutes against a limit of 10,000.

Effort: S.

### Phase 5: hardening and reach (optional, in this order)

- Both account types **at the same time** (a real multi-account runtime: a map of account id to
  mailbox, not one `Option<Mailbox>`). The UI types already model several accounts, but the unified
  inbox is hard-coded to `acc-1`.
- Shared mailboxes (`Mail.ReadWrite.Shared`, `/users/{id}`), national clouds (authority and Graph
  host from configuration), personal Outlook.com accounts (`consumers` authority), webhook relay.
- **EWS retirement messaging** (section 6.5).

### 6.4 Why not push notifications

EWS streaming has no Graph counterpart. Graph change notifications are webhooks: Microsoft calls a
public HTTPS endpoint, and subscriptions expire and must be renewed. A desktop app has no public
endpoint, so the only push route is a **relay service we would have to run** (the optional relay in
PLAN-platform §3, which also serves mobile). Not in scope. Delta polling is the supported desktop
pattern, and its cost is small (above). One more consequence: delta reports **net changes**, so a
message created and deleted between two polls is never seen, and "new" must be decided by comparing
with what we already stored. The mail-sync spec's new-mail rule ("an id not in the store before")
already does that.

### 6.5 EWS retirement messaging for existing users

A user who connected a Microsoft 365 mailbox through the EWS form will start seeing failures, or
may already. Two small additions:

- At sign-in, if the typed address resolves to Exchange Online, **do not offer the password form**.
  Offer Microsoft sign-in.
- If an existing EWS account gets the "EWS is disabled" style of failure from an
  `outlook.office365.com` host, show a banner: "Your organization has turned off EWS for Microsoft
  365. Sign in with Microsoft to keep using this mailbox." The exact error the service returns is not
  known yet. Spike E2 captures it from a tenant where EWS is off.

---

## 7. Tests

- **Conformance suite** (section 5.6 / Phase 0): one scenario list, run against `EwsBackend` +
  `mock-exchange` and `GraphBackend` + `mock-graph`. A new backend is "done" when it passes.
- **Graph-specific:** delta paging and restart from a saved cursor; a move seen as removal then add in
  either order (the live row must survive); read-state noise; `429` with `Retry-After` honored on
  reads and **never retried on writes**; `401` triggers exactly one refresh and one retry;
  refresh-token rotation with two concurrent calls; an `invalid_grant` clears the session; inline
  image and `hasAttachments` edge case; Persian text round trip; no token or code ever appears in a
  log line, error string or IPC reply (a check over captured output, like the AI spec's).
- **OAuth listener:** every wrong-path case in Phase 1.
- **Store:** an old `session.json` still loads; a Graph cursor longer than a few KB round-trips.
- **UI (Vitest):** provider detection branches, the Advanced panel, the "Sign in again" banner, the
  capability-driven hiding of unsupported actions.
- **Live:** Phase 1 read-only check, then writes one by one, as was done for EWS. Never against the
  owner's real mailbox without a go-ahead.
- **Gates:** `cargo test --locked --workspace -- --test-threads=1`, `npm run typecheck -w apps/desktop/ui`,
  `npm test -w apps/desktop/ui -- --maxWorkers=1`, `npm run check:devtools -w apps/desktop`, debug
  build, manual walk against the mocks.

---

## 8. For the tenant admin (goes into a docs page)

Register an application in the Microsoft Entra admin center:

1. App registrations → New registration. Name "Mail Agent". Supported account types: **this
   organization only** (or multiple organizations if you want to share it).
2. Authentication → Add a platform → **Mobile and desktop applications** → custom redirect URI
   `http://localhost`. Turn on "Allow public client flows" only if you want the device code fallback.
3. API permissions → Microsoft Graph → **Delegated**: `offline_access`, `User.Read`, `Mail.ReadWrite`,
   `Mail.Send`, `MailboxFolder.ReadWrite`. Later: `Calendars.ReadWrite`, `Contacts.ReadWrite`,
   `MailboxSettings.ReadWrite`, `People.Read`.
4. Grant admin consent for the organization if user consent is restricted.
5. Copy the **Application (client) ID** and **Directory (tenant) ID** into Mail Agent → Advanced.

No client secret and no certificate are created or needed.

---

## 9. Dispatch plan for coding agents

| Agent | Tasks | Depends on | Parallel with |
|---|---|---|---|
| **A. Seam** | Phase 0 | the mail-sync lock split (or the same change) | – |
| **B. OAuth** | `crates/oauth`, shared with the AI spec | – | A, C |
| **C. Graph client** | `crates/graph` wire client, `tools/mock-graph` | B types | A |
| **D. Graph backend** | `GraphBackend` read side, conformance run | A, C | UI |
| **E. UI** | Sign-in screen, Advanced panel, banners, capability hiding | A (capabilities), D (mock) | D |
| **F. Writes** | Phase 2 | D, owner's go-ahead for the live check | – |
| **G. Calendar and settings** | Phase 3 | D, system-calendar spec's source trait | F |

Contract to agree before starting: the neutral types and trait (section 5), `Cursor` as an opaque
string, the `Capabilities` field names, the error enum, the `kind`-tagged account record, and the
`mailagent://auth` event payload `{ account, phase: 'waiting'|'done'|'error', error? }`.

Suggested merge order: 0 → 1 (A, B, C, D, E in parallel) → 2 → 4 → 3 → 5. After Phase 1 a user can
read a Microsoft 365 mailbox. After Phase 2 they can work in it. Phases 3 and 5 are improvements.

---

## 10. Spikes

| # | Spike | Needs | Pass | If it fails |
|---|---|---|---|---|
| **E0** | **Documentation pass.** Check the ◐ rows in 5.5 against the Learn pages: attachment upload limits, `$expand=attachments`, `flag`, category colors, `mailboxSettings`, `messageRules`, people search, and the admin-consent status of every scope in 4.2. Confirm the provider-detection call. | network only | Every ◐ becomes ✔ or is corrected here | Adjust the capability flags. |
| **E1** | **Loopback sign-in against Microsoft.** A throwaway single-tenant public client, `http://localhost` redirect with a random port. | an Entra tenant, an app registration | Sign-in completes, refresh works, MFA works in the system browser | Use the exact redirect forms Microsoft documents, or device code only. |
| **E2** | **What EWS returns when disabled** for a Microsoft 365 tenant. | a tenant with EWS off | A stable error to key the banner on | Fall back to host-based detection only. |
| **E3** | **Stale-write protection.** Does `PATCH /messages/{id}` honor `If-Match` with the `@odata.etag`/`changeKey`? | a test mailbox | A stale key is rejected | The agent approval flow re-reads the item and compares fields, instead of relying on the server. |
| **E4** | **Delta behavior with immutable ids.** Move a message between folders, delete, flip read state, and record exactly what each folder's delta returns. | a test mailbox | Matches the assumptions in 5.5 | Adjust the removal rule and its test. |
| **E5** | **Throttling in practice.** Initial sync of a large mailbox with 4 concurrent requests. | a large test mailbox | No sustained `429` | Lower concurrency, narrow `$select`, and widen the first-sync window gradually. |

E0 and E1 can start now and need no mailbox. E2 to E5 need the owner's go-ahead and a tenant.

---

## 11. Risks

| Risk | Mitigation |
|---|---|
| **User consent is blocked in many tenants.** | Bring-your-own client id (v1), an admin document, publisher verification as a later business step. |
| **Phase 0 breaks the working EWS path.** | It changes no behavior. The existing suite is the safety net, plus the conformance run on the EWS side, before any Graph code exists. |
| **The trait grows into a lowest-common-denominator or a leaky one.** | It is shaped by the app's use. Anything one backend cannot do becomes a capability, not a hack. A neutral-type check forbids provider types outside the adapters. |
| **Delta semantics differ subtly** (net changes, per-folder, moves). | The immutable-id rule, the "removal only if still in that folder" rule, spike E4 and tests. |
| **Throttling** (4 concurrent, 10,000 per 10 min). | A request gate, `Retry-After`, a bounded first-sync window, slow background polling. |
| **Token theft or leak.** | Keychain for refresh tokens, memory-only access tokens, no token in IPC, logs or errors, PKCE and `state` checks, one-shot listener. |
| **No push.** | Polling at a modest cadence. A relay is a separate project. |
| **Stale-write semantics unknown.** | Spike E3, with a documented fallback. |
| **Two specs rewrite `Mailbox` at once.** | Sequence them (section 9) or give both to one agent. |
| **A Microsoft 365 tenant for testing is not available.** | The mock covers Phase 1 to 3 logic. Live checks wait for a tenant. Microsoft's developer program may supply one (eligibility to be confirmed). |
| **Scope creep into every Graph feature** (Teams, OneDrive, tasks). | Section 12. |

---

## 12. Out of scope

- Teams, OneDrive, SharePoint, To Do and Planner. Mail, calendar, contacts and people only.
- Application (daemon) permissions and tenant-wide access. Delegated sign-in only.
- A server relay for push notifications, and Graph webhooks.
- Archive mailbox (in-place), public folders, and retention or compliance features.
- IMAP or POP access to Microsoft 365, and EWS with OAuth for Exchange Online (section 1).
- Migrating an existing EWS account's local data to a Graph account. A Graph account is a new
  account. (`translateExchangeIds` exists if this is ever wanted.)
- Kerberos for private servers (tracked in PLAN-platform, unrelated to this work).
- Moving the sync scheduler, the reader or the agent onto new designs. They only consume the trait.

## 13. Open questions for the product owner

1. **Do you have a Microsoft 365 tenant and mailbox for testing**, and someone who can register an
   Entra app in it? Is your own organization on Microsoft 365, or is this for other users? (The
   mailbox used so far, `email.bluteam.ir`, is a private server.)
2. **App registration:** is bring-your-own client id plus an admin document enough for v1, or do you
   want a **shipped, publisher-verified** client id? That one needs a legal entity and a Microsoft
   Partner Program account.
3. **One account at a time or both together?** Recommended for v1: one at a time (the runtime
   already works that way). Multi-account is Phase 5.
4. Is **read-only first** acceptable, with writes enabled after each is proven on a test mailbox?
5. Which clouds: **global only** for v1? (US government and China are configuration, not code, but
   they need their own tenants to test.)
6. Should personal **Outlook.com / Hotmail** accounts be supported, in addition to work and school
   accounts? (Graph supports them, with a different authority and some differences.)
7. May we run the **read-only live checks** (E1 to E5) against a tenant you name?
8. Do you accept that **a Microsoft 365 account added through the old EWS form is not carried
   forward** and must sign in again with Microsoft?
