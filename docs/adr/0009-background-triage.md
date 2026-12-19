# ADR 0009: Background AI triage and category management

Status: Accepted

## Context

The desktop app lists mail in folders and the assistant only reads what the
user asks about. The product needs real Outlook categories and a small,
background model call that labels each new conversation in Inbox and Sent
Items, suggests categories and probable actions, and summarizes long threads.
Background egress is a larger data flow than an assistant turn and must be
explicitly consented to and bounded.

## Decision

- Add `crates/mail-intel` (package `mail-agent-intel`) with no Tauri, network or
  Rig dependency. It owns the shared thread assembler, deterministic facts,
  token budget, versioned prompt/schema, strict validation and guards, and the
  fingerprint. Both triage and agent context use the same assembler.
- Triage runs at conversation level across folders. Inbox and Sent Items
  arrivals are reported by the store's sync batch (`new_items`); the worker
  settles the thread for 10 seconds, coalesces repeats, and calls one
  tool-free `ChatModel` with closed JSON output.
- **Triage has its own model** chosen in Settings → Agent → Triage. There is no
  default and no fallback to the assistant model. `triage_set_model` is the
  only writer of `triageModel` and refuses unless the call or stored consent
  covers the computed host. Removing the provider or signing out moves the
  worker to `unavailable` without sending anywhere else.
- **Consent and limits:** the consent dialog names the provider host and
  whether data leaves the computer. The worker enforces a persisted bounded
  queue, daily/hourly caps, a per-sender throttle, interactive priority while
  a chat streams, exponential backoff for transient failures, and a 45 s / 120 s
  timeout for cloud/local calls.
- **Deterministic guards:** the app computes who wrote last and recipient
  facts; impossible labels are coerced after the model call. Categories come
  only from the user's AI-enabled list and hints are stripped of URLs,
  markdown, control and bidi characters.
- Summary production is conditional (`needsSummary`) so short threads get no
  summary field in the schema or prompt. The output schema has two forms, both
  versioned by `PROMPT_VERSION`.
- **Categories:** identity is the category name. The Exchange master category
  list (`CategoryList` user configuration XmlData) supplies names and colors;
  `categorize_messages` accepts names. Description and AI-enabled hint live in
  `category_meta`; `item_categories` indexes items. If the master list cannot be
  read or written, colors are stored locally and the UI says so.
- **Probable actions** are typed (`draft_reply`, `draft_followup`,
  `create_event`, `summarize`, `translate`, `ask_about_attachment`,
  `find_related`, `create_rule`). The app owns the localized prompt sent to a
  new chat; the hint is untrusted data inside the context block, never in the
  user message. Writes still go through the approval window; drafts, never
  sends.
- **Rules:** `create_rule` leads to the agent tool `create_inbox_rule`, which
  always asks and is never automatic. The sender comes from a stored message
  ref held by the chat, only move-to-folder and mark-as-read are supported,
  forbidden target folders are refused, and rules are visible in Settings →
  Rules.

## Consequences

- New store migrations V8 (categories) and V9 (triage) ride alongside the
  existing encrypted database and must not clear sync cursors.
- Triage writes only local rows except opt-in auto-applied categories (add-only,
  60 items/hour, Activity entry); auto-apply stays off by default until the
  audit sink becomes durable.
- Result lists are cross-folder for smart views and category filters; the
  store indexes `item_categories` and `triage_results(view)`.
- E2E lives in `docs/e2e/areas/16-triage-categories.md`; the golden eval set and
  scripted/opt-in runner live in `crates/mail-intel/tests/evals/` and
  `crates/mail-intel/tests/evals.rs`. Live server behavior of `CategoryList`
  writes and rules is tracked by spikes T1 and T6 in `docs/platform-validation.md`.
