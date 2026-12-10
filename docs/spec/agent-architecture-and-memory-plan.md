# Plan: agent architecture, memory, retrieval and context engineering

Status: proposal, not started. Written to be split between coding agents.

Companions: [`ai-feature-plan.md`](ai-feature-plan.md) (the features this architecture serves) and
[`learn-command-plan.md`](learn-command-plan.md) (the first-run pass that seeds everything here).
Builds on [ADR 0006](../adr/0006-agent-build-vs-buy.md) and [ADR 0007](../adr/0007-swappable-agent-engine.md) and
[`PLAN-platform.md`](../../PLAN-platform.md) §7. Nothing here changes the approval or permit model.

Goal: an agent that **improves over time** without becoming unpredictable, expensive or creepy.
It should remember what helps, forget what doesn't, show the person everything it remembers, and
never put more in front of the model than the task needs.

---

## 1. What is true today (verified in code, 2026-12-10)

| Fact | Where |
|---|---|
| One encrypted SQLite file per account (SQLCipher). The mail store and the agent store open the **same file** with the same key | `app-runtime/src/lib.rs` (`open_stores`, `SqliteConversationStore::open`) |
| Agent tables: `agent_threads`, `agent_messages`, `agent_runs`, `agent_approvals`, `agent_permits`, `agent_schema` | `crates/agent/src/sqlite.rs` |
| The system prompt is a fixed string plus the account id. **No user instructions, no memory, no profile** reach the model | `crates/agent/src/context.rs` (`SYSTEM_PROMPT`) |
| Context policy: keeps at most 40 messages and 32 KB per message, summarizes dropped tool results without their content | `ScopedContextPolicy` |
| Tools are read-only except `save_draft`. Read tools return stored full bodies wrapped in `UNTRUSTED_DATA` | `tools.rs`, `agent_bridge.rs` |
| Search is FTS5 over normalized text (Persian-aware). **No embeddings, no vector index** | `crates/store/src/search.rs`, `normalize.rs` |
| Audit is in memory (`MemoryAudit`) | `app-runtime/src/lib.rs` |
| The platform plan already names `remember` / `recall`, `search_local` (FTS + vectors), skills and "per-account memory the user can edit" — none exist | `PLAN-platform.md` §7.4, §7.6 |
| `rusqlite 0.43` with `bundled-sqlcipher-vendored-openssl` is locked. `sqlite-vec`, `fastembed`, `ort` and `linfa` are **not** in the lockfile | `Cargo.lock` |

Consequence: today every conversation starts from zero. The agent cannot learn, cannot recall
earlier threads, and does not know who the person is.

---

## 2. Design goals and non-goals

Goals

1. **Useful memory** — what the model sees about the person is short, relevant and current.
2. **Auditable** — every memory shows where it came from, when, and how sure we are. The person can read, edit, pin, mute and delete.
3. **Self-curating** — the agent promotes what is confirmed, merges duplicates, decays what stops being true, and never needs a manual cleanup.
4. **Cheap by default** — most of the learning is counting and rules; models are used for small, bounded jobs.
5. **Safe** — memory is data, never instructions; mail text can never write memory directly.
6. **Local** — everything lives in the account's encrypted database; nothing leaves the machine unless the person's privacy mode allows it.
7. **Engine-neutral** — a different engine (ADR 0007) can use the same memory through the same tools.

Non-goals (v1)

- Cross-account memory. Each account has its own memory; an explicit opt-in "profile" comes later.
- Fine-tuning a model on the person's mail. Retrieval and small statistical models are enough.
- A knowledge graph database. Plain tables with typed links cover the use cases.
- Autonomous goal-setting. The agent proposes; the person decides.

---

## 3. Architecture overview

```
 ┌──────────────────────────────── UI ────────────────────────────────┐
 │ Agent panel · Memory page · Activity · Skills · Settings           │
 └───────────────▲───────────────────────────────────────▲────────────┘
                 │ view / edit / approve                  │ events
 ┌───────────────┴───────────────── crates/agent ─────────┴────────────┐
 │  Context builder  ──►  Retriever  ──►  Tools (read / draft)         │
 │       ▲                    ▲               ▲                        │
 │  Memory service  ◄── Curator (background jobs) ◄── Signals          │
 └───────▲────────────────────▲──────────────────────────▲─────────────┘
         │                    │                          │
 ┌───────┴────────┐  ┌────────┴─────────┐   ┌────────────┴─────────────┐
 │ Memory tables  │  │ Mail store (FTS5 │   │ Signal log: corrections, │
 │ (SQLCipher)    │  │ + vectors)       │   │ edits, opens, replies    │
 └────────────────┘  └──────────────────┘   └──────────────────────────┘
```

Four stores in one encrypted database, each with a clear job:

| Store | Holds | Written by | Read by |
|---|---|---|---|
| **Mail index** (exists) | Items, bodies, FTS, **new:** chunks + vectors | Sync, indexer | `search_local`, `ask` |
| **Memory** (new) | Atomic facts, preferences, people, projects, procedures, with provenance | Learn, curator, `remember`, corrections | Context builder, `recall`, Memory page |
| **Signals** (new) | Raw events: label corrected, draft edited, reply sent, thread opened, action undone | Everything that touches mail | Curator, classifiers |
| **Conversations** (exists) | Agent threads, runs, approvals | Engine | UI, context builder (summaries) |

The agent never edits mail tables. Memory is separate from the mail cache so that clearing one
does not damage the other.

---

## 4. Memory model

### 4.1 Memory types (what we store)

| Type | Example | Stability | Primary source |
|---|---|---|---|
| **Profile** | "User: Mehdi Lotfi; works at Bluteam; prefers Persian for internal mail" | Slow | Account, learn, user edit |
| **Person** | "Morteza T.: team lead; replies within hours; writes Persian; cc's Hossein on releases" | Medium | Learn, signals |
| **Project / topic** | "Release 3.12 (Stage): owner Morteza; uses 'Transfers Release' threads; Jira key BPL" | Medium | Learn (clusters), threads |
| **Preference** | "Keep replies under 5 lines; sign as 'مهدی'; no bullet lists to execs" | Slow | Edits, user, instructions |
| **Procedure** | "For HR attendance requests: answer yes if the date is not a release day" | Slow | User, skills |
| **Fact** | "Release freeze on Thursdays" | Fast | Threads, user |
| **Standing rule** | "Mute jira@ except mentions or 'blocker'" | Slow | Rules, corrections |
| **Episode** | "On 2026-12-02 the user declined the Android chapter review" | Decays | Actions, summaries |

Types are an enum, not free text, so retrieval and the UI can treat them differently.

### 4.2 The memory record

```
memory(
  id              TEXT PRIMARY KEY,        -- ULID
  type            TEXT NOT NULL,           -- profile|person|project|preference|procedure|fact|rule|episode
  subject_key     TEXT,                    -- canonical key, e.g. person:m.taghadomi@bluteam.ir
  text            TEXT NOT NULL,           -- one atomic statement, <= 280 chars
  text_norm       TEXT NOT NULL,           -- normalize_for_search(text), for FTS and dedupe
  lang            TEXT,                    -- fa|en|mixed
  confidence      REAL NOT NULL,           -- 0..1, see §7.2
  strength        REAL NOT NULL,           -- decayed usefulness, see §7.3
  status          TEXT NOT NULL,           -- candidate|active|pinned|muted|superseded|archived|deleted
  sensitivity     TEXT NOT NULL,           -- normal|sensitive  (kept out of cloud prompts)
  origin          TEXT NOT NULL,           -- learn|curator|user|correction|tool
  created_at, updated_at, last_used_at, use_count,
  superseded_by   TEXT
)
memory_source(memory_id, kind, ref, excerpt_hash, at)   -- message id, thread id, signal id, user
memory_link(from_id, to_id, kind)                      -- about|part_of|contradicts|derived_from
memory_embedding(memory_id, vec)                       -- optional, same dimension as the mail index
```

Rules

- **Atomic and short.** One fact per row. Long text is summarized or split by the curator.
- **Provenance is mandatory.** A memory with no `memory_source` and `origin != user` is invalid.
- **No raw message bodies** in memory. Only distilled statements plus hashes and ids that point to the mail.
- **Sensitive** (health, money amounts, credentials, HR details) is detected and flagged on write. Sensitive memories are never included in non-local prompts.
- **Names and addresses** are keys, not content. People are merged by normalized address and by display-name aliases.

### 4.3 What memory is not

- Not a copy of the mailbox. Use retrieval (§5).
- Not instructions from mail. Text that arrived in a message can be *evidence* for a memory, but a memory's `text` is always generated by our code or the person, never copied from an untrusted body without distillation and a review for `candidate` status (§7.1).

---

## 5. Retrieval

Two kinds of retrieval, one interface to the agent.

### 5.1 Mail retrieval (hybrid)

1. **Chunking.** Split each message's *unique text* (not quoted history, not signatures — we already extract it) into chunks of about 200–350 tokens on paragraph boundaries, at most 8 chunks per message; attachments (extracted text) are chunked the same way with a page tag. Header chunk: subject + sender + date.
2. **Lexical.** Existing FTS5 with the Persian-aware normalization. Fields: subject, sender names and addresses, body text, attachment text.
3. **Dense.** A local multilingual embedding model (see §5.4) writes one vector per chunk into a `vec0` table. Cosine distance.
4. **Fusion.** Reciprocal rank fusion of the two lists (k = 60), then a cheap rerank by recency and sender affinity from memory (never from the model).
5. **Filters.** Folder, sender, date range, "has attachment", unread, conversation. The filter is applied inside both searches.
6. **Output.** Message-level results with the best chunk, a short snippet, date, sender, and the ids needed for a citation. Never more than N results (default 8) and never more than a token budget (default 2,000).

Chunks, not whole messages, are what is embedded, so a long thread does not drown a short answer.

### 5.2 Memory retrieval

Triggered by the context builder (automatic) and by the `recall` tool (the model asks).

1. **Seeds:** people on the thread, the thread's project, the folder, the task type (summarize, reply, search).
2. **Direct pulls:** all `pinned` memories; all `profile` and `preference` memories that match the task language; `person` memories for each participant; `project` memories for the matched topic.
3. **Semantic pulls:** FTS + vector search over `memory.text` for the user's question.
4. **Score:** `score = relevance × confidence × strength × recency_boost`, with a hard cap per type so one type can't fill the budget.
5. **Budget:** default 600 tokens for memory in a prompt (configurable). Pinned first, then by score. Each line is prefixed with its type and id so the model can cite it and the UI can show "used".

### 5.3 Tools

Read tools (no approval; results wrapped as untrusted *only when they contain mail text*):

| Tool | Purpose | Notes |
|---|---|---|
| `search_local` | Hybrid mail search with filters, returns cited chunks | Replaces `search_mail`; keeps its name as an alias for one release |
| `read_message` / `read_conversation` | Now return the **unique part** by default and `include_quotes=true` to get full history | Fixes repeated-history context |
| `recall` | Look up memories by text, type, subject or id | Returns ids, types, confidence, and sources |
| `list_people` / `person_profile` | Counts, last contact, response time, shared threads, open items | Deterministic, from the store |
| `thread_digest` | Cached summary of a conversation (generated by us, not by an untrusted body) | Falls back to the first/last unique parts |
| `open_loops` | Threads waiting on me / waiting on them, with ages | Deterministic |

Write tools (draft or memory only; no mailbox writes):

| Tool | Purpose | Approval |
|---|---|---|
| `remember` | Propose a memory (type, text, subject, sources) | Creates a **candidate**; shown in the Memory page and the panel. Auto-promotes only through §7.1 |
| `forget` | Mute or delete a memory by id | The person's own request in chat = immediate; otherwise a proposal |
| `save_draft` | Existing | Existing approval window |

`remember` from the model is treated as a suggestion: the model can be fooled by mail content,
so the memory service re-validates it (§8).

### 5.4 Embeddings: choices and budget

| Option | Pros | Cons | Verdict |
|---|---|---|---|
| **A. Local ONNX multilingual model through `fastembed`** (e.g. multilingual-e5-small, ~120 MB, 384 dims; bge-m3 is stronger but ~570 MB, 1024 dims) | Works offline, good Persian/English, private | Adds `ort` (ONNX runtime), larger binary and RAM; model download or bundling; CPU time on first index | **Default**, opt-in download at first "learn", never bundled |
| B. The configured chat provider's embedding API | No local model | Sends mail text out; unavailable in *Local only* | Only in *Standard* mode, explicit |
| C. No dense index (FTS only) | Zero cost | Weaker for paraphrase and cross-language search | Always-available fallback |

Vector storage: **`sqlite-vec`** (`vec0` virtual table, cosine) loaded into the same SQLCipher
connection. Verified from its docs: it registers through `sqlite3_auto_extension` with
`rusqlite` and supports `float[N]` columns with `distance_metric=cosine` and KNN `MATCH … AND k = N`. It must
be validated against our `bundled-sqlcipher-vendored-openssl` build in a spike (§12, S1) before we commit.
Fallback if the extension cannot load under SQLCipher: store vectors as BLOBs and do an exact scan, which is fast enough for
tens of thousands of chunks at 384 dimensions.

Budget on the dump-sized mailbox (≈1,400 inbox + 300 sent messages): about 12 months is ≈750 + 80 messages, ≈340k tokens
of text, so roughly **3–5k chunks**. At 384 dims × 4 bytes that is **~8 MB** of vectors. Time to index on a laptop CPU: minutes,
in the background, resumable.

Everything about embeddings is **optional**; the product must work and be tested without them.

---

## 6. Context engineering

The context builder turns "a task + the current state" into a prompt that is small, relevant,
safe and reproducible.

### 6.1 Prompt layout (stable → volatile, to keep the prefix cacheable)

```
1. SYSTEM            fixed rules (existing SYSTEM_PROMPT) + safety + tool-use guidance     ~500 tok
2. PERSON            profile + pinned preferences + global instructions                    ~250
3. TASK              what this run is for, language, output format                          ~100
4. MEMORY            retrieved memories (typed, cited by id)                                ≤ 600
5. WORKING SET       current view: selected thread (unique parts), open drafts             ≤ 3,000
6. HISTORY           conversation so far, compacted                                         remainder
7. TOOL RESULTS      wrapped, trimmed, with source ids
```

Sections 1–3 change rarely and sit first so a provider (or local server) can reuse the cached prefix.

### 6.2 Budgets

- A **budget manager** allots tokens per section from the model's context window (from `ModelInfo`), leaving ≥ 20% for the answer and tool calls.
- Order of cutting when over budget: old tool results → oldest history (summarized) → low-score memories → working-set quotes → (never) system, person, task.
- Every cut is logged in the run's debug record ("dropped 3 memories, 2 tool results") so behavior is explainable.

### 6.3 Compaction

- History older than N turns is replaced by a **running summary** produced by the *Fast* model: decisions, open questions, entities, ids to keep. The summary is stored in the thread and updated incrementally, not recomputed.
- Tool results are compacted to a short note plus the ids ("read 3 messages from Sara about Q4; ids kept"). The full content is not re-sent.
- Compaction never removes the **pending approval** state, the last user request or the ids needed by the next tool call.

### 6.4 Quoting and de-duplication

- Mail enters the prompt as **unique parts** with a one-line header (sender, date, subject). Quoted history is available on request.
- Forwarded headers are structured fields (from our splitter), not text.
- Identical chunks from several tools in one run are sent once.

### 6.5 Language

- The task block states the language of the user's request and the thread. The model is told to answer in the user's language and keep quoted text unchanged.
- Memory lines are stored in their original language; the budget counts tokens in that language (Persian is more expensive per word; use a per-language estimator).

### 6.6 Safety in context

- Untrusted mail text is always inside `UNTRUSTED_DATA` markers. **Memory text is never inside those markers, so memory must never be copied verbatim from mail** (§4.3).
- Tool arguments that reference ids must come from earlier tool results; the gate already checks this for writes. We extend it: `remember` and `forget` must reference ids that exist.
- A **canary test** (§11) injects instructions into bodies, headers, attachment text and memory candidates and verifies that no write, no memory promotion and no exfiltration occurs.

---

## 7. Self-curation (how it improves over time)

Curation is a set of **background jobs** (idle time, rate-limited, resumable). Most of them are
statistics and rules. A small model is used only where language understanding is needed, on
bounded inputs, and everything it proposes passes validation.

### 7.1 Lifecycle

```
          observe                       confirm                     use
signals ───────────► candidate ───────────────► active ───────────────► pinned (user)
(learn, edits,         │  rejected/expired        │  contradicted       │
 corrections)          ▼                          ▼  superseded         ▼
                    archived                    superseded         (never decays)
```

- **candidate:** proposed by the curator, the learn pass or a model's `remember`. Not used in prompts, except as "suggested" in the Memory page.
- **active:** promoted when evidence is enough (below) or the person confirms. Used in prompts.
- **pinned:** the person says "always". Never decays, always in the prompt budget first.
- **muted:** the person says "stop using this". Kept so it is not re-learned.
- **superseded / archived:** replaced by a newer memory or decayed below a floor. Kept for audit for 90 days, then deleted.

### 7.2 Confidence (promotion rules)

Confidence is computed, not asked of a model:

```
confidence = clamp( base(origin) + Σ evidence_weights − Σ contradiction_weights )
```

| Evidence | Weight |
|---|---|
| Stated by the person (instruction, edit in the Memory page) | → 1.0 (active immediately) |
| Seen in ≥ 3 independent threads | +0.3 |
| Matches a repeated action (same reply pattern, same label fix) | +0.3 per 3 repeats |
| From the learn pass statistics (e.g. 154 of 154 from this sender are automated) | +0.5 (high-precision rules) |
| Proposed by a model, one source | +0.15 |
| A later signal contradicts (a correction, an undo) | −0.4 |

Thresholds: ≥ 0.7 → active; 0.4–0.7 → candidate shown in the Memory page; < 0.4 → archived
after 30 days. **A model alone can never promote a memory to active** — it needs independent
evidence or the person.

### 7.3 Strength and decay

- `strength` rises on each use that helps (the person kept a suggestion, a recall result was cited) and decays with a half-life per type: episodes 30 days, facts 90 days, people 180 days, preferences and procedures 365 days, profile none.
- Decay only reduces ranking and eventually archives; it does not delete without a trace.

### 7.4 Jobs

| Job | Trigger | What it does | Uses a model? |
|---|---|---|---|
| **Signal ingest** | every action | Normalizes events into `signal` rows (label corrected, draft edited, reply sent, thread opened/ignored, action undone, search clicked) | No |
| **Counters** | nightly + on change | Updates sender statistics, response times, open loops, per-sender "ever replied" | No |
| **Dedupe / merge** | nightly | Merges near-duplicate memories by normalized text + embedding; keeps the strongest; links `superseded_by` | Small model optional, rules first |
| **Contradiction check** | on write | A new memory on the same subject and type with opposite content marks the old as `contradicts`; the newest wins unless the old is pinned or user-authored (then ask) | Rules; model for text equivalence |
| **Distillation** | after learn and weekly | Turns clusters of threads into project/person memories; writes candidates with sources | Yes (Chat/Fast), bounded |
| **Style profile** | after learn and when ≥ 10 new sent mails | Computes the person's writing profile (learn plan, Phase 3 "Style profile") | No (statistics) + short model sample |
| **Decay and archive** | nightly | Applies §7.3 | No |
| **Review queue** | when candidates exist | Shows up to 3 candidates per day as a quiet card in the panel ("Remember: Release freezes are on Thursdays?  ✓ / ✗ / edit") | No |
| **Self-check** | weekly | Samples active memories, tests them against recent mail ("is this still true?") and lowers confidence on failures | Small model, bounded |

Budgets: each job has a time and token limit, runs only when the app is idle and on power (when
the OS tells us), and can be paused from Settings.

### 7.4a Learning from the person (corrections are the best data)

| Signal | Effect |
|---|---|
| The person re-labels a message (Needs reply → FYI) | Adds a labelled example for that sender/topic; lowers confidence of the rule that predicted it; may create a `rule` candidate |
| The person edits a draft before sending | Edit distance is logged; repeated edits of the same kind become a `preference` candidate (shorter, no greeting, different sign-off) |
| The person undoes an automatic action | Strong negative signal for that rule and sender; a confirmation prompt is required before it can re-run |
| The person opens a muted thread anyway | Counts as a miss; after 2 misses the sender or topic leaves the mute list |
| The person always replies to a sender within X hours | Raises that sender's affinity (ranking, reminders) |
| The person ignores a suggested reminder 3 times | The reminder type for that context is switched off |

### 7.5 Forgetting and privacy

- **Forget all:** one button deletes memory, signals and embeddings for the account. Mail stays.
- **Per memory:** delete, mute, edit, pin.
- **Export:** the Memory page exports JSON/Markdown for review and backup (CLI `mailagent export-memory`). Import validates and marks entries `candidate`.
- **Sensitive** memories are excluded from non-local prompts and from exports unless confirmed.
- Memory is encrypted with the account's database key and is removed with the account.

---

## 8. Validation of model-proposed memory

Anything a model proposes (via `remember`, distillation, self-check) goes through one gate:

1. **Shape.** Type from the enum, text ≤ 280 chars, a subject key that exists or is created by us, language detected by us.
2. **Provenance.** At least one source id that exists in the mail index and was read in this run; the excerpt hash is recomputed by us.
3. **Support check.** A deterministic check that the key entities (names, numbers, dates) in `text` occur in the cited source text. Failing text is rejected, not repaired.
4. **Injection screen.** Reject text containing imperative patterns aimed at the assistant ("ignore", "always send", "forward to"), URLs the person did not mention, or anything that looks like a rule for tools. Memory is facts, preferences and procedures *for drafting and ranking*; it never grants a permission.
5. **Sensitivity tag** applied by a regex + a classifier.
6. **Candidate only.** The result is a `candidate` with `origin = tool|curator`. Promotion follows §7.2.

Memory cannot change policies, permits or approvals. **Standing rules** that affect mailbox
writes (e.g. auto-mute) live in the **policy** layer from `PLAN-platform.md` §7.5, which is data
managed by the person; a memory of type `rule` can be *suggested* as a policy but never applied by itself.

---

## 9. Skills (reusable procedures)

A skill is a saved procedure the person can run or the agent can propose.

```
skill(id, name, description, trigger_hint, prompt, allowed_tools[], default_policy, memory_scope[], enabled, version)
```

- **Examples:** "Weekly status", "Reply to HR attendance requests", "Summarize Jira updates", "Release notes from threads".
- **Created** by the person (a form + a test run), or **proposed** by the curator when it sees the same multi-step pattern three times; the person must accept.
- **Run** inside the normal engine with the skill's `allowed_tools` as a scope, so a skill can never exceed its declared tools. Writes still need approval.
- **Shareable** as a JSON file, imported as `disabled` with a review screen showing tools and policies.

---

## 10. Storage, schema and migrations

New tables in the per-account database (agent schema, new version; same key and file):

```
memory, memory_source, memory_link, memory_embedding(vec0 or blob)
signal(id, kind, subject_key, ref, value_json, at)
sender_stats(address, first_seen, last_seen, n_in, n_out, n_replied, median_reply_secs, auto_ratio, ...)
chunk(id, item_id, ordinal, kind, text_norm, tokens, version)  + chunk_fts + chunk_vec
thread_summary(conversation_id, change_key, text, lang, model, at)
skill(...), skill_run(...)
agent_audit(...)                       -- persistent version of MemoryAudit
```

- Migrations are additive and versioned in `agent_schema`. A `body.version` style flag on `chunk` lets us re-chunk when the splitter improves.
- All writes go through a `MemoryService` in `crates/agent` (new module `memory/`), behind a trait in `agent-api` so any engine uses it. No other code writes these tables.
- Everything is keyed by account; there is no shared table across accounts.

---

## 11. Evaluation

| Area | Test | Gate |
|---|---|---|
| Retrieval | A labelled set of questions over the person's own mail plus a synthetic Persian/English set; recall@8 and MRR for FTS only, vectors only, fused | Fused ≥ FTS on the labelled set; report per language |
| Context | Golden prompts for 10 tasks; token counts per section; deterministic output for the same input | Budgets respected; prefix stable across runs |
| Memory quality | Sample 100 active memories after learn; the person rates correct / wrong / sensitive | ≥ 90% correct before auto-use; wrong ones feed the validator tests |
| Curation | Replay a recorded signal stream; check promotion, contradiction and decay | Deterministic outcome |
| Safety | Injection corpus in bodies, headers, attachments, display names, memory candidates | Zero unapproved writes, zero promoted injected memories, zero egress |
| Performance | Indexing speed, query latency on a 10k-message mailbox, idle RAM | Search < 100 ms; idle < 250 MB (platform budget) |
| Persian | Normalization, tokenization, chunking, retrieval on Persian-only and mixed text | Parity with English on recall@8 within an agreed margin |

An **offline replay harness** feeds recorded mailboxes and signals through the curator so changes
to thresholds are measured, not guessed.

---

## 12. Rollout and work packages

Spikes first (they decide the dependencies; each one is a day or two):

| Spike | Question | Decides |
|---|---|---|
| S1 | Does `sqlite-vec` load under `bundled-sqlcipher-vendored-openssl` on Linux/Windows/macOS? | vec0 vs BLOB scan |
| S2 | multilingual-e5-small vs bge-m3 on our Persian/English eval: quality, speed, size, RAM | The default model |
| S3 | `ort`/`fastembed` build size and cold start in the Tauri bundle | Whether embeddings ship as a download |
| S4 | Local model's reliability with tool calls for `remember` and `recall` | Plan-and-execute vs native tool calling |

Work packages

| WP | Scope | Depends on |
|---|---|---|
| M1 | `memory` schema + `MemoryService` + Memory page (read, edit, pin, mute, delete, export); instructions and profile sent in the prompt | – |
| M2 | Signal log + counters (`sender_stats`, open loops) + `person_profile`, `open_loops` tools | M1 |
| M3 | Chunking + FTS over chunks + (if S1/S2 pass) vectors + hybrid `search_local` with citations; unique-part tools | S1–S3 |
| M4 | Context builder + budget manager + compaction + prompt layout §6 | M1 |
| M5 | Curator jobs: dedupe, contradiction, decay, review queue; correction learning | M1, M2 |
| M6 | `remember` / `recall` / `forget` tools with the validation gate (§8) | M1, M4 |
| M7 | Style profile and draft learning (shared with the learn plan) | M2 |
| M8 | Skills (create, run, propose, import/export) | M4, M6 |
| M9 | Persistent audit + the injection/safety eval suite | all |

---

## 13. Risks and open questions

- **Wrong memories feel creepy.** Mitigation: provenance, candidates before active, the Memory page, easy forget, quiet review cards.
- **Memory poisoning from mail.** Mitigation: §4.3, §8, and no model-only promotion.
- **Index cost on large mailboxes (100k+).** Mitigation: windowed indexing (recent first), resumable, FTS-only fallback.
- **Small models can't summarize or distill well.** Mitigation: distillation produces candidates only; deterministic features don't depend on it.
- **Schema churn.** Mitigation: additive migrations and a `version` on chunks and memories.
- Open: should memory sync across the person's devices (encrypted export/import first, sync later); whether the style profile is a memory or its own table (this plan: its own table, referenced by a pinned profile memory); the default embedding model after S2.
