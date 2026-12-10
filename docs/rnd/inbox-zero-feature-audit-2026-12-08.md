# Inbox Zero feature audit and blueprint for an open-source on-premises Exchange assistant

**Research snapshot:** December 8, 2026. **Upstream source snapshot:** `elie222/inbox-zero` commit `28b879ff3e4e95fd67a23570d81c9772824c1ac5` on `main`; the isolated clone was clean. This is a documentation-and-source audit, not a live tenant test or a claim that every feature works in a particular self-hosted installation.[57][58]

## Executive findings

1. Inbox Zero is not merely an AI rules engine. Its documented product spans conversational mail management, background automation, a full mail client, bulk cleanup, reply tracking, calendar/meeting workflows, attachment filing, messaging channels, team administration, developer interfaces, and mobile/desktop surfaces. Its README omits many newer capabilities; use the feature documentation index for scope.[1][58]
2. Its Microsoft mailbox implementation is **Entra OAuth + Microsoft Graph** for Microsoft 365/personal Outlook. The existing provider abstraction cannot be assumed to connect to a self-hosted Exchange Server mailbox. Shared mailboxes accessed through another account are explicitly unsupported.[40][60][62]
3. For an on-premises Exchange product, the principal differentiator is a genuine **Exchange Server EWS connector**, separate from Graph for Exchange Online, with supported authentication, change synchronization, calendar/contacts, shared/delegated mailbox access, and air-gapped/local-AI operation. Microsoft states Graph does not support Exchange on-premises mailboxes and that Exchange Online's EWS retirement does not apply to on-premises Server.[48][56]
4. **Do not assume its code is reusable in a conventional unrestricted open-source project.** The root LICENSE includes AGPLv3 text *plus* restrictions on monetization and business use by organizations with at least five users/employees/contractors; enterprise code has a separate license. The Open Source Definition disallows discrimination by person/group and field of endeavor. Its own “open source” branding therefore should not be read as OSI-compliant licensing permission. Obtain qualified legal review before copying, modifying, or deploying the code; independent feature ideas are a different question from copying protected implementation.[57][59][10]

## Evidence conventions and boundaries

- **Documented** means the official feature page describes the behavior; **source-confirmed** means a corresponding implementation path was inspected. Neither establishes live reliability. **Conditional** means account plan, provider, connected service, feature flag, or deployment configuration can restrict it. **Early Access** follows explicit documentation wording; placement in a navigation group alone is not proof of rollout status.[1][58]
- Gmail and Outlook parity is not absolute. The Gmail Tabs extension and Deep Clean are Gmail-only; the Outlook guide excludes delegated shared mailboxes. Messaging-channel actions also differ by channel. The mobile app is not a full substitute for the web administration surface.[33][36][40][29][32]
- “Outlook” in the product docs means a Microsoft 365 work/school or personal Outlook account, **not** native support for an Exchange Server installed on customer premises. Its OAuth code targets `login.microsoftonline.com` and `graph.microsoft.com`.[40][62]

## A. Complete user-facing feature inventory

### 1. Conversational assistant

- Search mail by natural language; retrieve and summarize threads; identify messages needing attention; read supported existing email attachments (PDF, DOCX, plain text, CSV, HTML); attach images to the *chat* for context (not to outgoing emails); use connected calendar context and saved preferences. Chat history can be reopened, renamed, and deleted.[14]
- Archive, delete, mark read/unread, label/categorize, unsubscribe, and act on batches returned by a search. Prepare new messages, replies, and forwards for review on a confirmation card. Create/update/enable/disable/debug rules and change feature settings conversationally. High-impact chat actions such as sending or making outward-communicating automations ask for confirmation.[14][17]
- Chat is also reachable through connected Slack, Microsoft Teams, and Telegram; provider-specific capabilities are not identical (see §9).[14][29]

### 2. Background personal assistant and rules

- Generate rules from plain-English instructions or create them manually. Conditions can use semantic AI instructions, static From/To/Subject checks, or both. Test one or all rules against an email/sample text without applying actions; inspect action history, explanation and corrections; edit/remove learned sender/domain patterns. Choose first-message-only or whole-thread application, and optionally allow multiple rules to match one mail.[15][13]
- The documented action inventory is: **label/category; move to folder; archive; delete; draft reply; send reply; forward; send a new email; mark read; star; mark spam; add to digest; call webhook; create Todoist task; notify via Slack/Teams/Telegram; deliver a draft into messaging for review; notify the sender.** A rule can combine actions; provider and integration prerequisites apply. Free text in editable actions can contain `{{AI-generated instruction}}` blocks.[15][67]
- Supported per-action delays are 1 minute to 90 days for archive, label, send reply, send email, forward, read, star, delete, and folder move. Other actions cannot be delayed; multiple actions in one rule can have different delays. Outbound actions in an *enabled rule* run automatically, unlike a confirmation-gated chat request.[20][17]
- Daily/weekly scheduled digests summarize mail selected by contributing rules; delivery can be email or configured messaging channels. Digest requires a Plus-or-higher plan in the hosted documentation. Rule webhooks POST metadata and `X-Webhook-Secret`; their one-second timeout and lack of retry are material reliability limitations.[21][22][29]

### 3. Draft intelligence, memory and controls

- Auto-draft replies without auto-sending; choose drafting threshold (all/standard/high confidence); customize voice, stable personal instructions, signature, and a draft knowledge base; learn from corrected classifications and edited drafts. Configure follow-up reminder delays and optional follow-up drafts.[13][37]
- BYO provider API key/model for hosted usage; self-hosted configuration supports OpenAI, Anthropic, Azure/Azure Foundry, Google, OpenRouter, Bedrock, Ollama, OpenAI-compatible servers, and other listed providers; default/economy/chat/draft/nano model tiers with ordered fallbacks. Optional specialized decision models handle some classification tasks. A ChatGPT Plus subscription does not provide API credits. Detected credential/card-number policy is allow, redact, or block; it is **not** a comprehensive DLP/PHI classifier.[18][13]

### 4. Triage, cleanup, and analytics

- **Bulk Unsubscribe:** aggregate newsletter senders and volume/read signals; unsubscribe using available mechanisms or visit an unsubscribe page; approve/block/auto-archive a sender and clean up historical mail in bulk. **Bulk Archive:** AI/sender categorization into Newsletter, Marketing, Receipt, Notification, Other; review/reclassify/exclude; archive, mark read, or delete selections. **Cold Email Blocker:** test/correct an AI rule for unsolicited outreach, with Outlook-specific folder handling rather than the Gmail-oriented standalone surface.[23][24][31]
- **Deep Clean (Early Access, Gmail only, premium):** protect replies needed, starred mail, future-event mail, receipts and custom exceptions; select age and archive/read outcome; inspect a 50-message preview before full run, undo individual actions, inspect history. It does not delete mail. Do not equate it with Bulk Archive or promise Exchange support.[36]
- **Analytics:** received/sent/read/archived counts, sender and recipient rankings, median/average response time and within-one-hour fraction, distribution and trend, rule activity; date filtering/grouping and import of older history. **Reply Zero:** `To Reply`/`Awaiting Reply`, nudges for either side of a conversation, optional follow-up draft and mark-done flow.[25][37]

### 5. Email client and form factors

- Optional web/Electron desktop email client, distinct from the background assistant: combined/account-specific inbox, customizable AI split inbox, categories/labels/folders, search, keyboard actions/command access, compose/reply/forward, attachments, editable assistant drafts, scheduled send, snooze, undo, and private team comments with @mentions on mail threads. The README calls the web and desktop code open source, but this must be interpreted alongside its restrictive license.[46][58][57]
- iOS/Android apps offer combined inbox, chat, reading/sending, triage, individual/batch archive/trash/restore/undo and rule creation/editing/toggling. Advanced settings/administration require web. The native Swift iOS app is **not published as open source yet** according to the README, though it can point at a self-hosted instance; Android is described there as an older React Native app. Desktop downloads are offered separately.[32][58][47]
- A separate Gmail-only Inbox Zero Tabs browser extension provides customized Gmail search tabs (Chromium/Firefox) and optional synchronization of suitable label-based rules; it is not an Outlook or Exchange client feature.[33][13]

### 6. Calendar, scheduling, and meetings

- Google/Microsoft calendar connection, multi-calendar conflict checking, working hours/timezone, AI replies that propose available times, and one public booking link per email account with duration, lead time, destination calendar, optional video link, pausing, and guest reschedule/cancel. Users can instead supply an external booking link.[26][27]
- Meeting Briefs deliver pre-meeting summaries for external attendees using prior email, calendar history, optional business-tool context and research; delivery by email or chat at configured timing. Meeting Recorder adds a **visible** participant to supported Google Meet/Zoom/Teams calls, creates speaker-attributed transcript, summary, decisions, action items and open questions, and optionally creates a recap email or an **unsent** follow-up draft. Recorder requires Plus-or-higher and a connected calendar; recording consent is required where law/policy demands it.[28][35]

### 7. Files, integrations, and automations

- Auto-File Attachments: connect Google Drive/OneDrive, select folders, describe filing policy in natural language, preview candidate matches, create subfolders when configured, correct filing decisions, and route alerts. This is an adjacent document-management workflow, not just mail labeling.[30]
- **Early Access, Plus-or-higher context integrations:** read-oriented lookups from Notion, Stripe, Linear, Attio, Intercom, Monday.com; curated read lookups through Composio for HubSpot, Salesforce, Airtable, Google Sheets, Slack, Asana, ClickUp, Jira, Zendesk, QuickBooks, Calendly; optional Pipedream breadth. Pause a connection or disable individual tools. **Todoist differs:** it is a task-creation rule action, not read-only drafting context. Do not claim arbitrary write automation across all these services.[16]

### 8. Collaboration, privacy and enterprise operations

- Organizations support owner/admin/member roles, invites, premium seats, managed rules copied to member mailboxes (members can toggle but not edit definitions), aggregate usage and member-level analytics only on member consent; an admin's analytics permission does not imply access to email content. Organization rules do not support messaging-channel actions.[34]
- Separate enterprise SAML SSO and SCIM provisioning are documented for self-hosted organizational deployments, with app-admin configuration and identity-provider prerequisites. SCIM deprovisioning does not instantly invalidate every cached session; the docs describe up to five minutes for existing session cookies. Application role assignment is not automatically conferred by SCIM.[19]
- User/deployment controls include confirmation of high-impact chat actions, account-provider revocation, per-account rule kill switch, history/correction, deletion-recovery guidance and sensitive-data scan policy. These are product safety controls, not proof of formal regulatory compliance.[17]

### 9. External surfaces and developer APIs

- Slack/Teams/Telegram deliver rule alerts, drafts for review, meeting briefs, reply reminders, digest, document-filing alerts and scheduled check-ins; all can host assistant chat. Slack has richer interactive edit/send/archive/read cards and channel/DM delivery. Telegram can send an already prepared draft but cannot edit it there. Teams draft editing/sending is not yet available via its chat interface.[29]
- Scoped REST API documents rule CRUD, period/response-time stats and sender unsubscribe; npm CLI wraps the API. Optional remote MCP lets external assistants search/read mail, create drafts, manage rules and inspect stats using OAuth. Self-hosted MCP is disabled by default; `mcp:read`, `mcp:write` and separately consented/configuration-gated `mcp:send` are distinct. Standard draft tools do not send, but a write-capable rule can independently have outbound actions—do not mistake `mcp:write` for a global no-send guarantee.[41][42][38]

## B. What the code actually shows

- A TypeScript/Next.js application with Prisma/PostgreSQL and Redis. `EmailProvider` centralizes common mail operations; a factory selects Gmail or Microsoft provider, not an EWS/IMAP connector. The separate LLM abstraction supports hosted and local models; the queue layer supports multiple backends. Self-hosting docs and Compose include web, database/Redis choices, workers and scheduled jobs, with OAuth, LLM and secrets configuration.[61][60][70][71][68][69]
- Microsoft mail code uses Entra OAuth and Graph SDK/REST. It includes a substantial Outlook provider for search, send/drafts/reply/forward, categories/folders, contacts and attachments, Graph delta mailbox sync and Graph change-subscription watches/webhooks. This code is useful to study conceptually, **not** evidence that the present app can point to on-premises Exchange by changing a base URL.[62][65][63][64]
- The code was inspected statically at the pinned commit. I did not run its tests, connect a real Graph tenant, benchmark its rule precision, or install it in production. Provider and feature docs are product claims at that boundary, not runtime guarantees.[58][60]

## C. On-premises Exchange architecture: requirements and cautions

1. **Separate connectors:** an EWS connector for Exchange Server SE, a Graph connector for Exchange Online/personal Outlook where authorized, and optional limited IMAP4 + SMTP fallback only when administrators explicitly enable them. Graph does not target on-prem mailbox data. IMAP/SMTP alone misses calendar, contact and meeting depth. Exchange Server 2016/2019 reached end of support October 14, 2025; prefer supported SE. Online EWS retirement started phasing in October 2026, with permanent shutdown starting April 1, 2027, but does not apply to on-prem EWS.[48][49][55][56]
2. **Auth and discovery are configuration-specific:** use Autodiscover/EWS URL verification and explicit certificate validation. Exchange Server 2019 CU13+ and SE can support AD FS-issued OAuth for pure on-prem deployments; hybrid modern auth has a different Entra setup. Legacy NTLM/Basic availability is not universal; never assume one unattended token flow works across tenants. Scope service identity/impersonation to only authorized mailboxes, or prefer per-user delegated access where practical.[52][53][54]
3. **Change capture:** use EWS streaming/pull/push notification modes as appropriate, with persisted per-folder synchronization cursors and `SyncFolderItems`/hierarchy reconciliation after disconnects, missed events, failover or throttling. Notifications are triggers, not durable complete truth. An internal-only deployment may favor streaming outbound connections over publicly reachable callback endpoints. Test mailbox/folder moves, deletions, recurring calendar changes and recovery from stale sync state.[50][51]
4. **Security/product boundary:** isolate mailbox adapters from AI and automation. Make read-only tools the default; require an explicit policy and user/admin confirmation before send, delete, forward, external webhook, or cross-mailbox read. Use tenant-specific network egress controls, encrypted credentials/rotations, audited action provenance, idempotent jobs, retention controls, no-training/no-egress mode, prompt-injection defenses for untrusted email/attachment content, and least-privilege model/tool grants. These are recommendations, not claims that Inbox Zero has implemented every item.[17][45]
5. **Do not promise feature parity blindly:** shared/delegated mailboxes, public folders, archive mailboxes, EWS access policy, service impersonation, TLS termination, transport rules, localized Outlook folders and calendar delegation need validation against target Exchange builds and administrator policy. Treat each as a signed-off test case rather than assume Graph and EWS behavior match.[40][54]

## D. Recommended product scope and prioritization

**P0 — differentiating, trustworthy foundation:** Exchange SE EWS read/sync/send/draft connector; explicit mailbox discovery/auth diagnostics; shared/delegated mailbox authorization model; search and unified inbox; rule engine with semantic + deterministic conditions, dry-run/test/history/explanations, undo for reversible operations, fine-grained action gates and idempotent retries; human-reviewed draft generation; reply tracking/reminders; local or customer-chosen LLM with no forced cloud egress; per-tenant RBAC, audit, retention and admin kill switch. Deliver CLI/Compose/Helm or comparable repeatable self-host setup, backup/restore and health checks. This is a proposed roadmap, not a description of upstream behavior.

**P1 — high-value parity:** bulk unsubscribe/archive with preview and recoverability; analytics with privacy boundaries; multi-account/team workspace; calendar availability, scheduling and briefs; attachment classification/filing to on-prem storage (file share, S3-compatible object store, SharePoint Server where supported); Slack/Teams and webhook delivery via deployable adapters; REST/MCP read/draft interfaces with explicit scopes. For users who need mailbox actions more than a replacement client, make the assistant work alongside Outlook first.

**P2 — selective expansions:** full web/desktop/mobile client; Gmail/Exchange Online connectors; booking pages; meeting recorder; CRM/ticketing context; organization-distributed policies and consented analytics; tab/extension equivalents. Prioritize via actual Exchange-user interviews rather than mirroring every Gmail-specific feature. In particular, Teams/Slack bots, external booking pages, public webhooks and hosted transcription conflict with some air-gapped deployments; make them optional modules.

**Acceptance tests to avoid valuable omissions:** migration/connectivity matrix by Exchange version, auth mode and mailbox type; receiving/editing/moving/deleting/recurring-calendar and attachment test fixtures; reconnect/failover and exactly-once effect tests; prompt-injection attempts in email bodies/attachments; wrong-recipient/unsafe-link tests; bulk preview/undo; rule conflict/delay/correction; disabled-feature/no-egress tests; end-to-end backup-and-restore. These are recommended design tests, not upstream benchmark results.

## E. License and project strategy

The root license asserts AGPLv3 with **additional commercial monetization and >=5-business-user enterprise restrictions**, while `apps/web/ee` contains separately licensed code. That combination conflicts on its face with OSI non-discrimination criteria; calling the repository “open source” in its README does not resolve permission to fork, combine, sell, or use it for the intended organization. **Do not copy source, UI assets, or substantial implementation into the new project without legal advice or written permission.** A clean-room implementation based on independently specified behavior and supported Microsoft APIs is the safer project plan. For your own project, choose a recognized OSI-approved license (e.g. Apache-2.0 for permissive adoption or AGPL-3.0-only for network copyleft), preserve third-party notices, and publish an explicit security/data-flow policy. This is a risk assessment, not legal advice.[57][59][10]

## Sources

[1] https://docs.getinboxzero.com/llms.txt
[10] https://opensource.org/osd
[13] https://docs.getinboxzero.com/essentials/assistant-settings.md
[14] https://docs.getinboxzero.com/essentials/ai-chat.md
[15] https://docs.getinboxzero.com/essentials/email-ai-personal-assistant.md
[16] https://docs.getinboxzero.com/essentials/context-integrations.md
[17] https://docs.getinboxzero.com/essentials/security-and-data.md
[18] https://docs.getinboxzero.com/hosting/llm-setup.md
[19] https://docs.getinboxzero.com/hosting/sso.md
[20] https://docs.getinboxzero.com/essentials/delayed-actions.md
[21] https://docs.getinboxzero.com/essentials/email-digest.md
[22] https://docs.getinboxzero.com/essentials/call-webhook.md
[23] https://docs.getinboxzero.com/essentials/bulk-email-unsubscriber.md
[24] https://docs.getinboxzero.com/essentials/bulk-archiver.md
[25] https://docs.getinboxzero.com/essentials/email-analytics.md
[26] https://docs.getinboxzero.com/essentials/calendar-integration.md
[27] https://docs.getinboxzero.com/essentials/booking-links.md
[28] https://docs.getinboxzero.com/essentials/meeting-briefs.md
[29] https://docs.getinboxzero.com/essentials/channels.md
[30] https://docs.getinboxzero.com/essentials/auto-file-attachments.md
[31] https://docs.getinboxzero.com/essentials/cold-email-blocker.md
[32] https://docs.getinboxzero.com/essentials/mobile-apps.md
[33] https://docs.getinboxzero.com/essentials/inbox-zero-tabs-extension.md
[34] https://docs.getinboxzero.com/essentials/organizations.md
[35] https://docs.getinboxzero.com/essentials/meeting-recorder.md
[36] https://docs.getinboxzero.com/essentials/deep-clean.md
[37] https://docs.getinboxzero.com/essentials/reply-zero.md
[38] https://docs.getinboxzero.com/api-reference/mcp.md
[40] https://docs.getinboxzero.com/essentials/outlook-guide.md
[41] https://docs.getinboxzero.com/api-reference/introduction.md
[42] https://docs.getinboxzero.com/api-reference/cli.md
[45] https://docs.getinboxzero.com/hosting/security-hardening.md
[46] https://www.getinboxzero.com/email-client
[47] https://www.getinboxzero.com/download
[48] https://learn.microsoft.com/en-us/graph/migrate-exchange-web-services-overview
[49] https://learn.microsoft.com/en-us/exchange/new-features/feature-availability
[50] https://learn.microsoft.com/en-us/exchange/client-developer/exchange-web-services/notification-subscriptions-mailbox-events-and-ews-in-exchange
[51] https://learn.microsoft.com/en-us/exchange/client-developer/exchange-web-services/mailbox-synchronization-and-ews-in-exchange
[52] https://learn.microsoft.com/en-us/exchange/plan-and-deploy/post-installation-tasks/enable-modern-auth-in-exchange-server-on-premises
[53] https://learn.microsoft.com/en-us/microsoft-365/enterprise/configure-exchange-server-for-hybrid-modern-authentication
[54] https://learn.microsoft.com/en-us/exchange/client-developer/exchange-web-services/how-to-configure-impersonation
[55] https://learn.microsoft.com/en-us/exchange/plan-and-deploy/supportability-matrix
[56] https://learn.microsoft.com/en-us/office/dev/add-ins/concepts/faq-exchange-web-services
[57] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/LICENSE
[58] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/README.md
[59] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/ee/LICENSE.md
[60] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/email/provider.ts
[61] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/email/types.ts
[62] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/outlook/oauth.ts
[63] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/outlook/mailbox-sync.ts
[64] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/outlook/watch.ts
[65] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/email/microsoft.ts
[67] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/ai/actions.ts
[68] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/docker-compose.yml
[69] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/docs/hosting/self-hosting.mdx
[70] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/llms/model.ts
[71] https://github.com/elie222/inbox-zero/blob/28b879ff3e4e95fd67a23570d81c9772824c1ac5/apps/web/utils/queue/backend.ts
