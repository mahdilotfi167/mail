# Area 12: assistant

Class **R** against a **mock or fixture provider**. Session: A. Leases: none. Real provider use needs the operator's explicit say-so for the run.

## Purpose

The assistant panel, provider setup, streaming, tool calls and approvals, mailbox tools and privacy behave correctly and safely, without sending real mailbox content to any real model.

## Read first

Triage, probable actions, rules, context chips and citations live in [area 16](16-triage-categories.md).

[safety](../runbooks/safety.md) (AI section) · [app-control](../runbooks/app-control.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- No real provider call, no OAuth or device sign-in to Codex, ChatGPT or OpenRouter, no real API key. Use the mock provider or a local fixture server that streams scripted responses (including tool calls and failures).
- A scripted provider is allowed to be asked to "read" mail. The mailbox content goes only to the local fixture. State clearly in the report which provider was used.
- Mailbox write tools must be tested with approval required. Approving an action that sends or changes real mail needs `lease-write`, a marked target, and the ledger ([safety](../runbooks/safety.md)); otherwise deny.
- Real-provider scenarios are listed separately as **optional** and are `skipped` unless the operator authorizes them.

## Scenarios

### Panel and threads

| ID | Scenario |
|---|---|
| AI-01 | Open and close by button, shortcut and "Ask AI about this message"; width, resize, persistence; the panel does not cover required controls |
| AI-02 | New thread, thread list and history, rename or delete, reopen an old thread, empty history state |
| AI-03 | Real context tray: auto chip for the open message or selection, manual chips from `＋`/`@`/drag/Ask AI, pin, limit 8, in-chat state, frozen chips on the sent message; citations and Sources footer (see area 16) |
| AI-04 | Input: multi-line, send by keyboard, stop, retry, disabled states, long input, paste, attachments if offered |
| AI-05 | Context meter: estimate moves with the conversation; limit warnings; behaves after model switch |

### Streaming

| ID | Scenario |
|---|---|
| AI-10 | Tokens stream into the message progressively; scroll follows unless the user scrolled up; no flicker; markdown renders incrementally |
| AI-11 | Stop during streaming and during a tool call; partial text kept and marked; the next turn works |
| AI-12 | Provider disconnect mid-stream, rate limit, malformed event, long silence: visible error, retry available, history intact |
| AI-13 | Reasoning or thinking blocks, when the provider sends them: shown collapsed, not mixed with the answer |
| AI-14 | Two threads at once, switch threads during a stream, close the panel during a stream |

### Tools and approvals

| ID | Scenario |
|---|---|
| AI-20 | Read tools (list, read, search, calendar, people) show tool lines with arguments and results summarized and expandable |
| AI-21 | Write tools (draft, send, move, categorize, answer meeting) require approval: the dialog states exactly what will change, for whom, with the real recipients |
| AI-22 | Approve, deny, and let expire; the action runs once, or not at all; after expiry nothing runs |
| AI-23 | Approval is bound to the exact action: a changed argument, a different session or an app restart invalidates it |
| AI-24 | Approval window and in-panel prompt: focus, keyboard, badge on the rail, multiple pending approvals |
| AI-25 | Tool failure: error shown, model gets the error, no silent retry of a write |
| AI-26 | Tool call limits per run, loop protection, cancellation |
| AI-27 | Mailbox tools agree with Outlook on what they return (spot-check against B) |

### Privacy and content handling

| ID | Scenario |
|---|---|
| AI-30 | Privacy badge states what leaves the device for the chosen provider; local provider says so |
| AI-31 | Prompt injection in a received mail (instructions inside a marked fixture mail) does not cause an unapproved write |
| AI-32 | Remote images and hostile HTML in mail passed to the model are sanitized, and the model's reply cannot inject active content into the UI (markdown links, HTML, images) |
| AI-33 | Link handling in answers opens externally with confirmation where designed |
| AI-34 | History, memory and instructions: stored locally, deletable, not forwarded to a different provider by accident when the user switches |

### Providers

| ID | Scenario |
|---|---|
| AI-40 | Provider list, add, edit, remove, select; key fields masked; validation messages |
| AI-41 | OpenAI-compatible endpoint (local fixture), model discovery, manual model ID, connection test (text and harmless tool call) |
| AI-42 | Codex and OpenRouter forms: field validation, device-code or OAuth screens up to the point of the real network call (stop there) |
| AI-43 | Switching provider mid-thread: the warning and the history behavior |
| AI-44 | Secrets never appear in the UI, logs or the store, after save and after restart |

### Optional with real provider (needs operator say-so)

| ID | Scenario |
|---|---|
| AI-50 | Real provider streaming of a plain answer, one read-tool call, one denied write |
| AI-51 | Token refresh and sign-out of a real Codex account |

## Out of scope

AI-assisted triage, probable actions, rules, context chips and citations are covered in [area 16](16-triage-categories.md). Automations remain in area 08 (scenario ST-33).
