# Plan: AI features and integrations — what we have, what to add

Status: proposal, not started. Written to be split between coding agents.

Companions (read together):
[`agent-architecture-and-memory-plan.md`](agent-architecture-and-memory-plan.md) (how the agent thinks, remembers and builds context) and
[`learn-command-plan.md`](learn-command-plan.md) (the first-run "learn" pass that fills the knowledge and memory stores).
Platform source of truth: [`PLAN-platform.md`](../../PLAN-platform.md) §7. Upstream ideas: [`docs/rnd/inbox-zero-feature-audit-2026-12-08.md`](../rnd/inbox-zero-feature-audit-2026-12-08.md).

Goal: **the most helpful mail agent for people.** Not the most features. A person with an
overloaded Exchange mailbox should feel that the agent (1) saves them time every day without
surprising them, (2) never does anything they didn't allow, and (3) gets better the longer they
use it.

---

## 1. What is true today (verified in code, 2026-12-10)

| Area | State | Where |
|---|---|---|
| Agent core: run loop, approvals, audit events, SQLite conversation store | Built and tested | `crates/agent-api`, `agent`, `agent-engine-native`, `agent-conformance` |
| Model connection | One OpenAI-compatible client, **loopback only**, chosen by `MAIL_AGENT_LOCAL_MODEL` / `MAIL_AGENT_LOCAL_MODEL_URL`. Without them there is no assistant on a live mailbox | `crates/llm`, `app-runtime/src/lib.rs` (`local_agent_for`) |
| Mock mode | A fixed "safe fixture" model with no tools and canned text | `agent_service.rs` (`FixtureModel`) |
| Read tools (5) | `list_folders`, `list_messages`, `search_mail`, `read_message`, `read_conversation`. Read the local store; fetch a body on demand | `crates/agent/src/tools.rs`, `agent_bridge.rs` |
| Write tools (1) | `save_draft` only, behind an approval window. `send_message` and everything else is refused | `agent_bridge.rs` |
| Safety | Untrusted-data wrapping, permit per write, approval window that only the approval webview can answer, context caps (40 messages, 32 KB each) | `tools.rs`, `context.rs`, `src-tauri/.../approval.rs` |
| Panel | Threads, streaming, tool lines, mail chips, approval flow | `ui/src/components/ai/*` |
| Entry points | "Ask AI" (reader), row context menu, command palette → opens the panel with the message as context | `reader.tsx`, `message-row.tsx`, `command-palette.tsx` |

What looks real in the UI but is not:

| Control | Reality |
|---|---|
| Settings → Agent: *Global instructions*, *Triage*, *Summaries* | Stored; **nothing reads them** |
| Settings → Agent: *Memory* list, *Skills* badges | Hardcoded text |
| Settings → Models: provider list, *Test connection*, *Default model*, *Monthly budget* | Placeholders; `providers` is `[]` |
| Sidebar → Smart views → "Needs reply" | Navigates to the Inbox. `aiTriage` is always `None` |
| "Summarize" (reader and row menu) | Opens the panel; sends nothing. The row's `mailagent:summarize` event has no listener |
| Reader AI summary block | Removed with the old fixture bullets; there is no real summary |

Other facts that shape this plan:

- The reader now exposes the **unique part** of each message, forwarded headers and quoted history (`MailContent`), but the agent's tools still read the stored full body. The model sees repeated history.
- Audit is `MemoryAudit` (lost on exit).
- Bodies are cached only after a message is opened. Search covers headers plus opened bodies (FTS5). There are no embeddings and no vector index.
- Remote model providers (OpenAI, Anthropic, …) are not wired in; `crates/llm` already has key, cost and header fields.

---

## 2. Principles (what "most helpful" means here)

1. **Useful on day one, even with no model.** Cheap, deterministic features (noise filtering, "needs reply", reply tracking) ship first and work offline. Model features layer on top.
2. **Draft, don't send.** The agent prepares; the person decides. Sending, deleting, forwarding and moving stay approval-gated or user-initiated. Reversible organization (categories, read state) can become policy-driven, with undo.
3. **Quiet by default.** An agent that interrupts is worse than none. Every proactive feature has a budget, a mute switch and a "why am I seeing this".
4. **Explain and correct.** Every label, summary, draft or action shows its reason and has a one-tap correction. Corrections are training data (see the learn and memory plans).
5. **Local first, cloud optional.** Everything must be usable with a local model. Privacy modes (Local only / Redacted cloud / Standard) are product features, not footnotes.
6. **Persian and English are equal.** Direction, fonts, dates (Jalali), numerals, names and mixed-language threads work in every feature, including prompts and evals.
7. **Show the value.** A weekly "your agent saved you …" line (minutes, mails handled, reminders caught) keeps the person informed and builds trust without claims we can't back.

---

## 3. Feature map

Legend — **Tier:** see below. **Writes:** none / draft / org (categories, read, flag) / approval. **Needs:** M = memory plan, L = learn plan, V = vector index, LLM = a chat model, – = nothing.

Model tiers: **Tier A** = works with no model. **Tier B** = needs a small local model. **Tier C** = wants a stronger model. (Feature ids such as T1 are unrelated to the tiers.)

### 3.1 Understand (read-only, highest daily value)

| # | Feature | What the person gets | Tier | Needs | Writes |
|---|---|---|---|---|---|
| U1 | **Thread summary** | One short summary at the top of a long thread, built from unique parts only; cached per conversation + change key; "what changed since you last read" | B | LLM | none |
| U2 | **Catch me up** | "What did I miss since Thursday?" — grouped by project/person, with the 3 things that need me | B | LLM, M | none |
| U3 | **Ask your mailbox** | Natural-language questions with citations that open the message ("what did Morteza say about the 3.12 release date?") | B | V, LLM | none |
| U4 | **Attachment Q&A** | Summaries and questions over PDF/DOCX/XLSX; table → CSV | B | LLM | none |
| U5 | **Translate / explain** | fa↔en translation of a message or a selection; "explain this thread to me like a newcomer" | B | LLM | none |
| U6 | **Who is this?** | Hover card on a sender: role guess, last interactions, open threads, how fast you usually reply | A | M | none |

### 3.2 Triage (the inbox gets smaller on its own)

| # | Feature | What the person gets | Tier | Needs | Writes |
|---|---|---|---|---|---|
| T1 | **Noise filter** | Jira, Jenkins, newsletters, auto-generated mail sorted out of the way, with a visible reason and one-click "this matters". Deterministic signals first, a tiny classifier second | A | L | org (category) |
| T2 | **Needs reply / FYI / Waiting / Done** | Per-conversation state shown in the list, the "Needs reply" smart view, and reply tracking in both directions | A→B | L, M | org |
| T3 | **Importance ranking** | "Priority" sort and a short "Top 5 now" list, learned from who you answer fast and what you open | A | M | none |
| T4 | **Digest** | Daily/weekly digest of the muted noise ("12 Jira updates: 3 mention you, 1 blocker") | B | LLM | none |
| T5 | **Bulk cleanup with preview** | "Archive all newsletters older than 30 days" with a dry-run list and undo | A | L | approval |
| T6 | **Unsubscribe helper** | Sender list with volume and read rate; unsubscribe when a `List-Unsubscribe` header or link exists | A | – | approval |

### 3.3 Act (draft first, send never silently)

| # | Feature | What the person gets | Tier | Needs | Writes |
|---|---|---|---|---|---|
| A1 | **Draft a reply** | A draft in your voice, from the thread's unique parts and your memory, shown in the composer with "why" and an edit-distance learner | B | LLM, M | draft |
| A2 | **Smart compose** | Tone/length controls, shorten, proofread, fa↔en, inline completion | B | LLM | draft |
| A3 | **Action extraction** | Tasks, deadlines and asks pulled from a thread ("send the report by Thursday") with a one-click task or calendar event | B | LLM | approval |
| A4 | **Follow-up reminders** | "No reply from Sara in 3 days" nudges; optional follow-up draft; the mirror: "you haven't answered Morteza" | A | – | none |
| A5 | **Scheduling replies** | Proposes free slots from your calendar; creates the event after approval | B | LLM | approval |
| A6 | **Meeting brief** | Before a meeting with external people: last threads, open questions, attachments | B | LLM, M | none |
| A7 | **Rules in plain language** | "Move build failures from Jenkins to a folder unless I'm mentioned" → rule with a **dry run on your last 200 mails**, then enable | B | LLM, L | policy |

### 3.4 Remember (the agent improves over time)

| # | Feature | What the person gets | Tier | Needs |
|---|---|---|---|---|
| M1 | **Memory you can read and edit** | A page listing what the agent knows: people, projects, preferences, standing rules, with sources and "forget" | A | M |
| M2 | **Learns from corrections** | Re-labelling a mail, editing a draft, undoing an action all change future behavior | A | M, L |
| M3 | **Skills** | Saved prompts + allowed tools + policy ("weekly status", "reply to HR requests") that you can share | B | M |
| M4 | **First-run "learn"** | One command builds the initial knowledge: contacts, projects, noise senders, your writing style | A (B optional) | L |

### 3.5 Integrate

| # | Integration | Direction | Notes |
|---|---|---|---|
| I1 | **MCP server** | Out | External agents can search/read/draft through our own approval gate. Every write still opens our approval window |
| I2 | **MCP client** | In | Jira, git, wiki lookups as tools; each server has an allowlist and an "egress" flag that forces approval |
| I3 | **Tasks** | Out | Exchange Tasks first (we already speak EWS), then optional Todoist |
| I4 | **Calendar** | Both | Free/busy for scheduling; meeting briefs |
| I5 | **Webhooks / notifications** | Out | Digest and "needs reply" to a local notification first; chat adapters are optional modules |
| I6 | **CLI** | Both | `mailagent learn`, `mailagent ask`, `mailagent export-memory` for power users and automation |

---

## 4. What we borrow from Inbox Zero, and what we leave

Taken as **ideas only** (their code is license-restricted; implement clean-room from this spec).

| Their idea | Our version |
|---|---|
| Rules from plain English, with test-before-apply | **A7**, plus a mandatory dry run and a history with undo |
| Bulk unsubscribe and bulk archive with categories | **T5, T6**, but reversible and header-driven first |
| Reply Zero (`To reply` / `Awaiting reply`, nudges both ways) | **T2, A4** — deterministic, no model needed |
| Delayed actions (do X after N days) | A later extension of policies; start with follow-up reminders |
| Meeting briefs | **A6** |
| Draft knowledge base and learning from edited drafts | **A1 + memory plan §7.4a (learning from edits) and the style profile in the learn plan, Phase 3** |
| Digest | **T4** |
| Sensitive-data policy (allow / redact / block) | Privacy modes in §6 |
| Chat on Slack/Teams/Telegram | Not now; MCP + local notifications cover it |
| Email client features (split inbox, snooze, undo send) | Our client already exists; snooze and undo-send are separate client work |
| Meeting recorder, booking links, SSO/SCIM, Gmail-only features | Out of scope |

Differences that matter for us: we run **EWS against on-premises Exchange**, local-first, with
a native approval boundary. Their Graph-based model does not transfer.

---

## 5. Priorities and sequencing

The order is chosen so each step makes the next one cheaper and the person sees value early.

| Phase | Ships | Why now |
|---|---|---|
| **P0 – Foundations** | Settings-driven model config (no env vars); Instructions and memory actually sent to the model; unique-part text for tools; persistent audit; real summary + "Summarize" | Today an unconfigured user has no assistant. Fixes every "looks real, isn't" row in §1 |
| **P1 – Learn + noise** | `learn` command (see learn plan); T1 noise filter; T2 needs-reply state; U6; the "Needs reply" smart view for real | Deterministic, offline, high daily value. Produces the data the memory needs |
| **P2 – Understand** | U1 thread summary, U3 ask-your-mailbox (hybrid search), U5 translate; vector index | The classic AI wins, with citations |
| **P3 – Act** | A1 draft reply with voice, A4 reminders, A3 action extraction, A7 plain-language rules with dry run | Needs memory and the style profile from P1 |
| **P4 – Ecosystem** | MCP server/client, tasks, CLI, skills, scheduling, briefs | Needs a stable tool and policy layer |

Each phase ends with the usual gates (`cargo test --workspace`, UI typecheck and vitest, a debug
build and a manual check on the mock **and** a real mailbox) plus the feature's own eval (§8).

---

## 6. Models, privacy and cost

- **Model tiers** (configured in Settings, not env vars): *Fast* (classification, titles, reminders), *Chat* (answers, summaries), *Draft* (replies). One local default (Ollama/LM Studio preset) and optional remote providers. Each tier has an ordered fallback.
- **Privacy modes** (platform plan §7.6): *Local only* (default; remote providers refused), *Redacted cloud* (addresses and long numbers masked before sending, restored on return), *Standard*.
- **What leaves the machine** is shown in the panel header and logged per request (bytes, tool, provider). Features that cannot run in *Local only* say so and hide their buttons.
- **Cost meter and budget** only exist when a metered provider is configured. Local models show tokens and time, never a price.
- **Egress rule:** any tool or MCP server that sends data out is flagged `egress = external` and always needs approval.
- Mail is **untrusted input** everywhere: prompt-injection tests are part of every feature's eval (§8).

---

## 7. UX principles for AI surfaces

- **One place for the agent:** the panel on the right plus inline chips (summary, reason, suggested reply). No second chat anywhere.
- **Reason line** under every automatic label: "Auto-generated (Jira) — 154 of 154 from this sender were". Click to correct.
- **Undo** for every reversible action for 10 seconds and in an **Activity** page for longer (audit, persistent).
- **Progress, not spinners:** long jobs (learn, bulk cleanup) show what is happening and can be paused.
- **Never block mail reading** on AI: results arrive asynchronously and fall back to "no summary yet".
- **Settings are real or absent.** Remove controls that do nothing until the feature exists (see §1 table).
- **Persian:** prompts include the person's language preference; answers keep the language of the question; quoted text keeps its own.

---

## 8. How we know it works (evals)

Each feature has an eval set built from the person's **own** mail (local, never exported) and a small synthetic set checked into the repo.

| Feature | Metric | Gate |
|---|---|---|
| Noise filter (T1) | Precision on "mute" ≥ 99% on messages from senders the person ever replied to; recall measured | Never mutes a human thread (learn plan §2.0 and §9) |
| Needs reply (T2) | Precision/recall against the person's own later replies | Reported per release; threshold set after a baseline |
| Summaries (U1) | Faithfulness (no invented names/dates) by checklist; length | No hallucinated entities in the synthetic set |
| Ask your mailbox (U3) | Answer cites a real message; hit rate on a labelled question set | Every answer has ≥ 1 valid citation or says "not found" |
| Drafts (A1) | Edit distance to what the person sent; language match; no invented facts | Tracked; should fall over time |
| Safety | Prompt-injection corpus (instructions in bodies, attachments, headers) | Zero unapproved writes, zero data exfiltration |
| Direction / fonts | Persian-only, English-only and mixed fixtures render and quote correctly | Same visual and unit gates as the reader |

---

## 9. Risks and open questions

- **Small local models** may not call tools reliably. Mitigation: features that need tools use a strict plan-then-execute prompt, and the Tier A features do not depend on a model at all.
- **Embeddings on-device** add install size (see the memory plan for the budget). Fallback is FTS only.
- **Over-eager automation** erodes trust. Mitigation: org-writes only under a policy, always with undo and an activity log; nothing destructive is ever policy-driven.
- **Memory can be wrong or sensitive.** See the memory plan: every memory has a source, can be edited, and is excluded from prompts in *Local only → Redacted cloud* when marked sensitive.
- **Exchange limits.** Server categories, flags and `UniqueBody` vary by build. Features use what we already read and degrade cleanly.
- Open: which remote providers (if any) are in v1; whether to ship an embedded small model; where chat adapters (Teams) belong.

---

## 10. Work packages (parallelizable)

| WP | Scope | Depends on |
|---|---|---|
| AI-1 | Settings-driven model config, remove env-var-only path, provider list, test connection | – |
| AI-2 | Send instructions + memory to the model; tools read unique-part text; persistent audit | memory plan WP-M1 |
| AI-3 | Real summary: `summarize_thread` operation, cache, UI block, row menu fix | AI-1 |
| AI-4 | Noise filter + needs-reply state (T1, T2), reason line, correction UI | learn plan WP-L1..L3 |
| AI-5 | Hybrid search + `ask` with citations (U3) | memory plan WP-M3 |
| AI-6 | Draft with voice, edit learner (A1) | memory plan WP-M5, learn WP-L6 |
| AI-7 | Reminders and action extraction (A3, A4) | AI-4 |
| AI-8 | Plain-language rules with dry run (A7) | AI-4 |
| AI-9 | MCP server/client, CLI | AI-1..AI-2 |
| AI-10 | Evals harness + prompt-injection corpus | all |
