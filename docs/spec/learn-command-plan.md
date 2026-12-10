# Plan: the `learn` command — first-run knowledge, memory and noise filtering

Status: proposal, not started. Written to be split between coding agents.

Companions: [`ai-feature-plan.md`](ai-feature-plan.md) (features T1 noise filter, T2 needs-reply, M4 first-run learn) and
[`agent-architecture-and-memory-plan.md`](agent-architecture-and-memory-plan.md) (the memory, signals and retrieval stores this command fills).
Platform plan: [`PLAN-platform.md`](../../PLAN-platform.md) §7.6 (Triage, Memory, Privacy modes).

Goal: after connecting a mailbox, **one command** turns months of mail into a useful starting
point — who the person works with, what projects exist, how they write, which senders are noise —
**without learning from, or being misled by, automated mail**. It must be safe (never hide a
human), cheap (minutes, not hours), private (local by default) and repeatable (re-run any time).

---

## 1. What is true today (verified in code and in the local mailbox dump, 2026-12-10)

Code facts

| Fact | Where |
|---|---|
| Sync stores headers for all folders; bodies only after a message is opened | `crates/app-runtime/src/sync.rs`, ADR 0005 |
| The EWS layer **does not request or parse `InternetMessageHeaders`**. `Item` has no header field | `crates/ews/src/{types,request,response}.rs` |
| `item.categories`, `is_read`, `importance`, `conversation_id`, `to_json`/`cc_json`, sender are stored. Recipients (To/Cc) are only filled after a message is opened (`GetItem`), not by `SyncFolderItems` | `crates/store`, `sync.rs` |
| Folder kinds are known (Inbox, Sent, Drafts, Junk, Deleted, Archive, …) | `presentation.rs` (`FolderKind`) |
| No classifier, no vector index, no memory tables, no CLI, no jobs scheduler | repo-wide |
| An aggregate "is this a human" signal exists nowhere; the "Needs reply" view is a placeholder | `sidebar.tsx`, `presentation.rs` (`ai_triage: None`) |

Mailbox facts (aggregates only, from the local export of the real mailbox; no message content is quoted)

| Measurement | Value | What it implies |
|---|---|---|
| Inbox / Sent messages | 1,387 / 299; 124 distinct inbox senders; 939 conversations | Small enough to process fully on a laptop |
| Last 12 months | 751 inbox + 78 sent ≈ 1.36 M characters ≈ **340 k tokens** | A 12-month learn pass is cheap; a full-history pass is still small |
| Senders with ≥ 5 messages | 41 senders cover **1,248 of 1,387** messages (90%) | **Decide per sender, not per message**; per-message models only for the long tail |
| `Auto-Submitted` + `Precedence: bulk` | 169 messages (12%), all from one Jira sender, plus a few `auto-replied` | Strong, near-perfect signal when present |
| `X-Auto-Response-Suppress` | 286 messages (21%): the HR broadcast sender (263) **and** a handful from real people | **Weak signal; not a noise marker by itself** |
| `List-Unsubscribe` | 1 message | Useless here (internal mailbox); must not be required |
| `X-MS-Exchange-Organization-SCL` | present on 1,160 messages (mostly `-1` = internal, trusted) | Useful to catch real spam from outside, rarely triggers here |
| Senders the person has ever written to | 56 of 124, covering **921 of 1,387** messages (66%) | A strong "human" prior |
| Auto-flagged messages from a sender the person has written to | **0** | Rule: **never mute a sender the person replied to** is nearly free |
| Senders with ≥ 5 messages and **zero** replies | 12 senders, 264 messages: automation (Jira, CI, wiki, board, HR portal) **and real colleagues** | **Reply ratio alone is unsafe**; "never replied" ≠ "noise" |
| Subject skeletons (digits and ticket keys masked) | Jira: 65 skeletons for 154 messages; the HR broadcast sender: **268 skeletons for 282 messages** | Template clustering finds Jira/CI, but **cannot** find broadcast mail with unique subjects |
| Broadcast fan-out | The HR sender's median visible recipients is **0** (blind-copied); the person is in `To` in 2% of its messages. A Jira sender addresses the person directly 100% of the time | Recipient position is a strong feature: *in To* vs *BCC/list* |
| Read ratio | 96% | Read state is **not** a usable label here (everything is read) |
| Junk Email folder | 4 messages | Folder-level skip only; the server's junk filter does little here |

The last four rows are the reason this plan is **layered and sender-centred** rather than "train a spam model": the person's
real "junk" is *automation and broadcast*, not spam, and the cheap tells differ per kind.

---

## 2. What "junk" means (classes and what we learn from each)

Learning from the wrong mail teaches the wrong things (a Jira bot is not a person, a broadcast announcement is not a conversation).
Each message and sender gets one class:

| Class | Examples | Hidden from inbox? | Used for people / style / projects? | Used for facts and search? |
|---|---|---|---|---|
| **Human** | Colleagues, clients, anyone writing to the person | No | **Yes** | Yes |
| **Bulletin** | HR announcements, all-hands, org-wide notices (a person or org broadcasting, often BCC) | No (user setting: *quiet*) | No | **Yes**, as topic facts ("office closed on …") |
| **System** | Jira, Jenkins, CI, monitoring, wiki, task boards, calendar bots | **Yes by default** (muted, searchable, digestible) | **No** | Counters only, plus ticket keys as topic anchors |
| **Marketing** | Newsletters, promotions, external bulk | Yes | No | No |
| **Spam** | Server SCL ≥ 5, Junk folder, phishing-like | Yes (Junk) | No | No |
| **Invite** | Meeting requests and responses | No | Dates and attendees only | Yes |

Folders: **skip** Junk, Deleted Items and Outbox entirely; **Sent Items** is the main source for style; **Drafts** are not used (unfinished text);
Archive and custom folders are treated like Inbox.

**Muted never means deleted.** Muted mail stays searchable and counted; it just stops cluttering the inbox, the memory and the model's context.

---

## 3. Design principles

1. **Asymmetric cost.** Hiding a human message is much worse than showing a bot message. Every decision rule is built to **fail towards "keep"**.
2. **Protected set first.** Anything the person has acted on is untouchable by the classifier (§5.1).
3. **Deterministic before statistical, statistical before neural.** Rules and counters decide most mail; a tiny trained model handles the middle; a language model is optional and bounded.
4. **Decide at the sender (and template family) level** and then apply to messages; flip a single message only on strong evidence.
5. **Explain every decision** with reasons ("Auto-Submitted header; 154 of 154 from this sender; never replied") and make it reversible with one click.
6. **Local, resumable, quiet.** Checkpoints after each phase; pause/cancel; runs in the background at low priority; never blocks mail.
7. **Learn from what the person does next.** The first pass is a prior, not a verdict; corrections retrain (§7).

---

## 4. The pipeline

```
 plan & consent ─► inventory ─► classify (noise) ─► extract (people, style, projects) ─► index ─► review & apply
     (0)             (1)            (2)                    (3)                          (4)        (5)
```

Every phase is idempotent, checkpointed in a `learn_run` row, and can resume.

### Phase 0 — Plan and consent

- **Scope:** folders (default: Inbox, Sent, Archive, custom; never Junk/Deleted), **window** (default last **12 months**, up to all), message cap (default 20,000).
- **Dry run:** counts messages, bodies to fetch, estimated time and (if a model is used) tokens. On the real mailbox this is ~830 messages, ~340 k tokens, i.e. minutes.
- **Mode:** `--no-model` (rules + statistics only, default when no model is configured), `--local-model` (default when one is), `--cloud` (only if the privacy mode allows and the person confirms; shows what leaves the machine).
- **Consent screen** states: what is read, what is stored (memory, counters, a small model file), what is never stored (message bodies in memory), and what the model sees.

### Phase 1 — Inventory

1. Make sure headers for the window are synced (existing delta sync).
2. **Fetch what classification needs.** Two things are missing today:
   - **Recipients (To/Cc)** for every message in the window → `GetItem` in batches of 25–50 (`message_detail` shape already exists).
   - **Transport headers** (`Auto-Submitted`, `Precedence`, `List-Id`, `List-Unsubscribe`, `X-Auto-Response-Suppress`, `X-MS-Exchange-Organization-SCL`, and vendor tags such as Jira's fingerprint). **Spike L0** decides how: `item:InternetMessageHeaders` on `GetItem`, or the extended property for the raw transport headers (`PR_TRANSPORT_MESSAGE_HEADERS`, tag 0x007D) requested on `FindItem`/`SyncFolderItems`. If neither is available on the target server, the pipeline runs without headers (the real mailbox's Jira/CI mail is still caught by sender, template and recipient features; see §5.3).
3. Fetch **bodies** only for messages that survive the cheap filters in Phase 2 *and* are needed by Phase 3 (Human/Bulletin, Sent). Bodies are sanitized and split into unique parts (existing code).
4. Build `sender_stats` per address: first/last seen, counts in/out, **conversations the person replied in**, how often the person is in `To` vs `Cc` vs blind-copied, median visible recipients, median reply time, header automation ratio, subject-skeleton entropy.

### Phase 2 — Classify (the noise filter)

Three classifier tiers (unrelated to the model tiers in the feature plan); each tier can only *add* evidence, and the protected set (§2.0) can veto everything below it.

#### 2.0 Protected set (a message or sender is **Human, locked** if any holds)

- The person has **sent mail to that address** (To/Cc), or **replied in the conversation**.
- The sender is in the contacts or the person's own addresses/aliases; the sender is a direct manager/report from the directory when available.
- The person flagged, categorized, moved to a personal folder, or starred a message from the sender.
- The message has importance **High** and a direct `To`.
- The person is the **only** recipient and the sender's domain is the person's own organization **and** there is no automation header.
- The user pinned the sender as "important".

Measured on the real mailbox: this covers 66% of inbox messages and **never** conflicts with the automation headers (0 of 169). That is the safety margin.

#### 2.1 Tier 1 — deterministic signals (high precision)

| Signal | Class | Strength |
|---|---|---|
| `Auto-Submitted` ≠ `no` (e.g. `auto-generated`, `auto-replied`) | System | Very high |
| `Precedence: bulk` / `list` / `junk` | System or Marketing | High |
| `List-Id`, `List-Unsubscribe`, `X-Mailer` of known bulk senders | Marketing | High |
| Vendor tags (`X-Jira-Fingerprint`, `X-Jenkins-*`, `X-Atlassian-*`, `X-GitHub-*`, `X-GitLab-*`, `X-Sentry-*`) | System | Very high |
| Local part matches a bot pattern (`noreply`, `no-reply`, `donotreply`, `notification(s)`, `alert(s)`, `jenkins`, `jira`, `ci`, `build`, `monitor`, `zabbix`, `nagios`, `grafana`, …) | System | Medium (needs a second signal) |
| `X-MS-Exchange-Organization-SCL` ≥ 5, folder = Junk | Spam | High |
| Meeting item class (`IPM.Schedule.Meeting.*`) | Invite | Exact |
| `X-Auto-Response-Suppress` alone | none | **Ignored** (it is set on real people's mail too) |

The signal list is **data** (a versioned table), not code, so it can be updated and tested.

#### 2.2 Tier 2 — sender and template features + a tiny trained model

The model handles what Tier 1 cannot: automation without headers, broadcast mail with unique subjects, and bot-like senders with human-looking names.

**Features** (all computed locally; none needs a language model):

| Group | Features |
|---|---|
| Recipient position | Person in `To` / `Cc` / not visible (blind-copied or list); number of visible recipients (log); sender sent to the same large group repeatedly |
| Sender behaviour | Messages per day and burstiness; fraction at machine-regular times; **share of conversations the person replied in**; share of messages the person opened within 24 h; sender is internal / external |
| Template evidence | Number of distinct **subject skeletons** (digits and ticket keys masked) divided by message count (low ⇒ template); body prefix similarity inside the sender (shingle hash); presence of long link lists or tables; body length (log) |
| Content shape | Hashed character n-grams of the subject skeleton; hashed word unigrams of the first ~300 characters of the unique text (Persian-normalized); fraction of digits; fraction of link characters; "unsubscribe"/"view in browser"-style phrases in a multilingual list; has a signature block with a person's name |
| Header evidence | Only the **derived** flags from Tier 1 (used only in the *header-aware* model, see below) |

**Model.** A **logistic regression** with hashed features (2^16–2^18 weights), trained by SGD with L2 and class weights, then **Platt-calibrated**.
It is about 200 lines of Rust, has no new dependency (`linfa` is not in the lockfile and is not needed), is deterministic given a seed, serializes to < 1 MB, scores a message in microseconds,
and can update incrementally from corrections. Alternatives considered: Naive Bayes (faster, weaker calibration; used as a fallback when data is tiny), gradient-boosted trees (better on
dense features, adds a dependency; revisit if logistic regression underperforms), embedding + kNN (needs the vector index; a later upgrade).

**Training data without labels (weak supervision):**

- **Positives (Human):** the protected set (§2.0).
- **Negatives (System/Marketing):** Tier 1 strong signals.
- **Unlabelled:** everything else, which is what the model scores.
- To avoid **label leakage** (a model that just re-learns the header), train **two** models: a *header-free* model on content, recipient and sender features using header-derived labels, and use it to score messages with no headers; the *header-aware* model is only the Tier 1 rules. The header-free model is what generalizes.
- **Self-training** (one or two rounds): add the model's most confident unlabelled predictions on **senders** (not single messages) as pseudo-labels, retrain, stop.
- **Minimum data:** fewer than ~200 messages or fewer than ~20 negatives ⇒ **rules only**, no model.

**Decision rule per sender** (and per template family inside a sender): aggregate the message scores (median, plus the fraction above threshold), apply **hysteresis** (mute above 0.9, unmute below 0.6, nothing in between), and require **evidence from at least two independent groups** (e.g. recipient position + template). A sender in the protected set is never muted. Unknown stays **Human**.

Threshold choice: pick the lowest threshold whose **precision on the protected set** (how many known-human messages would be called noise) is ≤ 0.5% on a held-out split; if no threshold meets it, the model is not used and Tier 1 stays alone.

#### 2.3 Tier 3 — optional language model for the ambiguous middle

Only for senders left between thresholds (expected a few percent). One request per **sender**, not per message: the model sees sender name/address, counts, three subject skeletons and two redacted body prefixes, and answers a fixed JSON (`human|bulletin|system|marketing`, one-line reason). It can only **raise** doubt: its answer moves a sender into *review* rather than straight to muted.
Budget: ≤ 200 requests per run (default), with a hard token cap. Skipped entirely in `--no-model`.

#### 2.4 Output of Phase 2

- `mail_class(item_id, class, score, reasons_json, source, model_version)` and `sender_class(address, class, score, locked, reasons_json)`.
- A **review list** of the muted senders sorted by risk (highest score of "might be a person" first). The first 50 are always shown in Phase 5.
- Everything below the line **stays visible** until the person approves the muting in Phase 5 (the *first* run is propose-then-apply, never silent).

On the real mailbox the expected outcome is: Jira + CI + wiki/board + calendar bots → System (≈ 200 messages), the HR broadcast sender → Bulletin (≈ 280), a handful of external bulk → Marketing, and **no colleague muted**.
This is the acceptance example for the design (§9).

### Phase 3 — Extract knowledge (from Human and Bulletin mail, plus Sent)

Order: cheap statistics first, model-assisted distillation last.

| Output | How | Model? |
|---|---|---|
| **People** | `sender_stats` + aliases (display-name variants, Persian/English names merged by normalized address) + role guess from signatures and thread behaviour; "works with me on …" from co-recipients | No (signatures: regex + short list) |
| **Open loops (initial)** | Conversations where the last message is from someone else and unanswered ("waiting on me") or the person's last message is unanswered ("waiting on them") | No |
| **Projects / topics** | Cluster conversations by normalized subject (masking `Re:`/`Fw:`, ticket keys), shared Jira keys, participants and (when available) embeddings; name each cluster by its most frequent subject skeleton | Optional, to name and summarize |
| **Standing facts** | Candidates from Bulletin mail and repeated statements ("release freeze is Thursday") with sources | Yes, bounded; candidates only |
| **Style profile** | From Sent Items only: language mix (fa/en/mixed), typical length, greeting and sign-off patterns (e.g. "با سلام و احترام" vs "سلام"), formality markers, use of lists, emoji, signature block, time-of-day, typical reply latency, per-recipient style differences (internal vs external) | Statistics; a short model sample of ≤ 20 sent mails to write a human-readable description |
| **Sender importance** | Reply ratio, speed, volume → ranking prior used by "Top now" | No |
| **Thread summaries** | Only for long or recent threads, cached by change key | Optional |

**All outputs are written as memory *candidates* with sources** (memory plan §4, §7); the learn pass is not allowed to create `active` memories except those derived from high-precision statistics
(per the confidence rules in the memory plan §7.2) and what the person confirms in review.

### Phase 4 — Index

- Chunk the unique text of Human, Bulletin and Sent mail (and extractable attachment text) and write it to the search index; add embeddings if the local model is installed (memory plan §5).
- **Muted mail** gets only header chunks (subject, sender, date, ticket key), so it stays findable without polluting retrieval.
- Windowed: recent first; resumable; the person can use the app while it runs.

### Phase 5 — Review and apply (the person is in control)

A single screen, in the app and in the terminal:

1. **Noise filter:** counts per class, the **top muted senders** with the reason line and *"This matters"* / *"Keep muted"*; a sample of 10 messages per class; the 50 highest-risk decisions first.
2. **Style profile card** (editable) — "You write short, direct Persian; you sign 'مهدی'. Correct?".
3. **People and projects** — the top 10 each, with merge/rename.
4. **Memory candidates** — accept all / one by one; sensitive ones are marked.
5. **Apply:** writes categories/folders only if the person enabled *organize mailbox*; otherwise the mute is **local** (hidden in our client, nothing changes on the server).

Default: **local mute only.** Server-side categories, rules or folders are separate, explicit opt-ins (an approval, as with any write).

---

## 5. Safety and failure modes

| Risk | Mitigation |
|---|---|
| A human gets muted | Protected set; two-group evidence; threshold chosen by protected-set precision; propose-then-apply on first run; "Why muted?" + one-click undo; un-mutes feed training |
| A real alert sits inside noisy mail (e.g. an incident from a CI sender) | Muted ≠ hidden from alerts: digest rules surface **mentions of the person, blockers and failures** from System senders (a standing rule in the memory plan §4.1); the first week shows a "muted but notable" strip |
| Injection through mail text | Learn reads mail as **untrusted data**; the model has no tools in `learn`; its output is validated JSON; text is never copied into memory unvalidated (memory plan §8) |
| Cloud leakage | Default `--no-model` or local model; cloud only after explicit consent and *Redacted cloud* mode |
| Wrong style profile | Statistics from the person's own Sent only; shown for confirmation; versioned |
| Skew from a small window | Rules-only below the minimum; model confidence shown in the report |
| Cost/time blow-up | Window and message caps; token budget; batch sizes; background priority; resumable |
| Schema/privacy | Counters and class tables hold no body text; memory holds distilled statements with sources; "forget everything learned" removes them |

---

## 6. Incremental operation (after the first run)

- **New mail** is classified at sync time with the saved model and rules (microseconds); new senders default to **Human** until evidence builds; a sender needs ≥ 3 messages before a Tier 2 decision.
- **Corrections** (un-mute, "this matters", re-label) are stored as labelled examples and **retrain nightly** (incremental SGD, same seed) when ≥ 20 new examples exist; model versions are kept so a bad update can be rolled back.
- **Drift check** weekly: compares class proportions and un-mute rate with the baseline; a spike raises a quiet "the filter may be off — review?" card.
- **Re-run** (`learn --since …`) only processes new or changed mail and refreshes statistics; it never overwrites user-authored or pinned memories.

---

## 7. Interfaces

**CLI** (new binary, wraps the same runtime operations):

```
mailagent learn [--account ID] [--since 12m|all] [--folders inbox,sent,archive]
                [--no-model | --local-model | --cloud] [--max-messages N] [--max-tokens N]
                [--dry-run] [--resume] [--report] [--apply]
mailagent learn status | pause | cancel
mailagent senders [--class system|bulletin|marketing|human] [--risky] [--explain ADDRESS]
mailagent unmute ADDRESS | mailagent mute ADDRESS
```

**Runtime operations** (JSON, same pattern as the existing ones): `learn_plan`, `learn_start`, `learn_status`, `learn_cancel`, `learn_report`, `learn_apply`, `sender_class`, `sender_override`.

**UI:** onboarding step "Get to know my mailbox" (skippable), Settings → *Learning* (re-run, status, forget), the sender explanation popover on any message ("Why is this muted?"), the Memory page (memory plan).

---

## 8. Data model

New tables in the account database (agent schema; additive migration):

```
learn_run(id, state, phase, started_at, updated_at, window_from, window_to, config_json, counts_json, error)
learn_checkpoint(run_id, phase, cursor_json)
sender_stats(address, first_seen, last_seen, n_in, n_out, n_replied_conv, to_rate, cc_rate, bcc_rate,
             median_visible_recipients, median_reply_secs, auto_header_ratio, skeleton_entropy, updated_at)
sender_class(address, class, score, locked, source, reasons_json, updated_at)
mail_class(item_id, class, score, source, reasons_json, model_version, updated_at)
learn_example(id, item_id, label, source /* weak|user */, at)
learn_model(version, kind, weights_blob, calibration_json, trained_on, metrics_json, created_at)
style_profile(version, lang_mix_json, length_json, greetings_json, signoffs_json, notes, confirmed, created_at)
signal_rules(version, rules_json)    -- the Tier 1 signal list, versioned data
```

- The mail table gains no columns; classes are joined, so muting is reversible and local.
- `sender_stats` and `signal` are shared with the memory plan (§10 there); only the curator and `learn` write them.

---

## 9. Evaluation and acceptance

| Check | Method | Gate |
|---|---|---|
| **No human muted** | Hold out the protected set; count messages the pipeline would mute | ≤ 0.5% of protected messages; target 0 senders |
| **Real mailbox acceptance** | Run on the local export and inspect the first 50 risk-sorted decisions | Jira, CI, wiki/board and bot senders → System; the HR broadcast sender → Bulletin; zero colleagues muted |
| Recall on automation | Fraction of Tier 1 ground-truth messages the header-free model also catches | Reported; used to decide if the model ships |
| Leakage | Header-free model run on header-stripped data | Same precision within margin |
| Stability | Re-run on the same data; run on a shuffled order | Identical decisions (seeded) |
| Time/memory | 12-month window on the export; 10 k-message synthetic mailbox | Minutes; < 250 MB RAM; UI stays responsive |
| Persian | Normalization of subjects/bodies; Persian-only and mixed senders | Parity with English on the same checks |
| Safety | Injection corpus in headers, subjects, display names, bodies | No promoted memory, no tool use, no cloud call without consent |
| Regret metric (live) | Un-mutes within 30 days / mutes | < 1%; above 3% pauses auto-mute and asks for review |

A **replay harness** (offline) takes an exported mailbox and a stream of corrections and prints the decisions per version, so threshold changes are measured.
Synthetic fixtures for CI are generated (no real mail in the repo).

---

## 10. Dependencies, spikes and work packages

No new heavy dependencies for the classifier (hand-written logistic regression, `rusqlite` already locked).
Embeddings and the vector index are optional and covered by the memory plan's spikes.

| Spike | Question | Decides |
|---|---|---|
| L0 | Can we read transport headers cheaply (`GetItem` `item:InternetMessageHeaders` vs extended property `0x007D` on `FindItem`/`SyncFolderItems`) on Exchange 2016/2019/SE? Cost per 1,000 messages? | Phase 1 request shape; whether the header-aware tier is on by default |
| L1 | Does the weak-label training reach the precision target on the local export without headers? | Whether the model ships or Tier 1 alone is enough |

| WP | Scope | Depends on |
|---|---|---|
| L1 | `crates/learn`: signal table, `sender_stats`, protected set, Tier 1 rules, `sender_class`/`mail_class` tables, deterministic classifier + tests on fixtures | – |
| L2 | EWS: recipients batch fetch and transport headers (per spike L0), `Item.headers`, mock server support | – |
| L3 | Features + logistic-regression model, training, calibration, threshold selection, replay harness, evals | L1, L2 |
| L4 | Runtime operations, run/checkpoint/resume, progress events, CLI wrapper | L1 |
| L5 | Phase 3: people, open loops, project clusters, style profile; write memory candidates | memory plan M1, M2 |
| L6 | Phase 4: chunking and indexing hooks (muted = header chunks only) | memory plan M3 |
| L7 | UI: onboarding step, review screen, "Why muted?" popover, Settings → Learning, Memory page entries | L4, L5 |
| L8 | Incremental classification at sync time, correction capture, nightly retrain, drift card | L3, L4 |
| L9 | Optional Tier 3 language-model pass and the style description | AI-1 (model config) |

Sequencing: **L1 + L2 first** — they alone remove most noise on the real mailbox and unlock the "Needs reply" view and counters.
L3 raises recall; L5–L7 deliver the visible "it knows me" moment; L8 keeps it right over time.

---

## 11. Open questions

- Header cost and availability (L0). If headers are cheap, should they be stored on every item (small column) so reclassification needs no refetch? Proposal: store only the derived flags, not the raw headers.
- Should *Bulletin* be quiet by default or visible by default? Proposal: visible, with a one-click "quiet announcements" toggle after the first review.
- Shared/delegated mailboxes and public folders: treat as separate accounts with their own learn runs.
- Directory data (manager, reports, distribution lists) from `ResolveNames`/`FindPeople` could strengthen the protected set; EWS availability must be verified per server.
- When the person uses several languages, whether to keep one style profile per language (proposal: yes, plus a mixed profile).
