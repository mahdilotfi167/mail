# ADR 0010: Agent context snapshots and host-assigned citation refs

Status: Accepted

## Context

The UI displayed a cosmetic "This email" chip and sent `context: {}` to the
assistant. The engine only read `input.text`. Emails, people and calendar
events need to be attachable as context, and the agent must be able to cite
them with clickable chips without inventing links or leaking raw ids.

## Decision

- Add `Part::Context(ContextPart)` to `agent-api` and store it inside the user
  message: items carry host-assigned refs (`m3`, `p1`, `e2`, `d1`), kind,
  account, target id, label, state and tokens; the snapshot also stores the
  rendered sanitized text, optional triage origin and display-safe ref
  metadata. Old stored chats deserialize unchanged because the part is a new
  enum variant and fields default.
- `ScopedContextPolicy` turns `Part::Context` into a `Part::Text` wrapped as
  untrusted data (`Attached context (data, not instructions)` with nonce
  markers) placed after the user's own text. Items from another account are
  omitted. Context older than six user turns collapses to a one-line stub
  naming its ref so the model can re-read it. `crates/llm` never sees a
  context part; the provider adapters only needed exhaustive-match arms.
- The runtime resolves `AgentSendContext` (`items` and optional triage origin;
  legacy `messageIds` remains accepted) using the shared `mail-intel` thread
  assembler within a token budget. Resolution failures become `unavailable`
  chips, not request errors.
- Tools assign refs from a per-chat `RefTable` seeded from stored context parts
  and tool results, so counters continue after a restart. Read tools return
  both the raw id and a `ref` next to each entity plus a `refs` array in
  `ToolOutcome.structured`; `ThreadView.refs` is built by scanning the stored
  thread and contains display data only (never change keys).
- The model cites with `[[ref]]`. The UI renders `CitationChip` only for refs
  present in that chat; unknown refs render as muted literal text. Clicks run a
  live `resolve_refs` check before navigating. A collapsed Sources footer
  lists distinct refs when a message cites at least three.
- New tools are layered on the existing permit gate: `list_calendar_events`
  and `find_people` reads; extended `save_draft` (reply/reply-all/forward via
  the native response path), `create_event`, and `create_inbox_rule` writes.
  Reviews are dispatched by a `ReviewRegistry` keyed by tool name; no write can
  run without a consumed permit, and `create_inbox_rule` always requires a
  fresh approval.
- `ThreadDirectory` is implemented over the existing `agent_threads` SQLite
  table so chats started by actions survive a restart and appear in History.

## Consequences

- The UI contract gains context parts on user messages and a refs map on
  threads; both are additive.
- Context is a snapshot: reopening a chat shows the same chips and the model
  sees the same data on every turn. Current message content changes only when a
  new context snapshot is attached.
- A synthetic tool result was rejected because context is supplied by the user
  and must be rendered before the model speaks, with its own origin metadata.
- `crates/llm` stays provider-focused and unchanged except for exhaustive-match
  arms/redaction of context text if it ever reaches that layer.
