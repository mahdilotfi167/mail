# Area 16: triage, categories, agent context and rules

Class **W**. Sessions: A, B, C. Lease: `lease-write` for scenarios that write to the test mailbox; fixtures marked per the runbooks. Live writes run only on the test mailbox under the safety runbook.

## Purpose

Real Outlook categories, conversation-level AI triage, agent context and citations, and assistant-created inbox rules agree with the app, Outlook Web and the mock, and stay safe when triage is off or the provider fails.

## Read first

[safety](../runbooks/safety.md) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [reporting](../runbooks/reporting.md)

## Scenarios

### Categories

| ID | Scenario |
|---|---|
| TC-01 | Master list parity: categories and colors from Outlook Web appear in A; create, recolor and delete in Settings → Categories matches B (marked test categories only) |
| TC-02 | Apply and remove categories on one conversation and in bulk from the reader, row menu, bulk toolbar and `l` picker; tri-state picker; undo toast |
| TC-03 | Persian category name round-trips; names not in the list appear under "Not in your list" and can be added with one click |
| TC-04 | When the master list cannot be written, the local notice is shown and colors remain local |
| TC-05 | Category sidebar chips filter the cross-folder list; a conversation in Inbox and Archive appears once at its newest folder |

### AI triage

| ID | Scenario |
|---|---|
| TR-01 | Triage is off with no model chosen; the card shows "Choose a triage model" and no calls are made |
| TR-02 | Choosing a remote model opens the consent dialog naming host/model and that data leaves the computer; Cancel saves nothing; picking None turns triage off and empties the queue |
| TR-03 | A new Inbox arrival is labeled after the settle delay; a Sent copy is labeled and shows Waiting reply; replying clears Needs reply within the Sent sync |
| TR-04 | Opening an unclassified recent conversation enqueues it at user priority; an old conversation offers Summarize instead |
| TR-05 | Change label and Mark done persist, leave the smart view, and reopen on a new message; Done/Reopen and Undo work |
| TR-06 | Focused/Other tabs follow the seven labels; untriaged mail is always in Focused; Other shows an unread dot |
| TR-07 | Overdue Waiting reply uses the warning pill and Draft a follow-up first |
| TR-08 | Pause, daily/hourly caps, per-sender throttle and provider failure states show the right status; removing the provider stops calls and sends nothing elsewhere |
| TR-09 | Backfill offer shows estimates for 3 and 14 days; Only new mail starts no backfill; changing model does not re-run old results |
| TR-10 | A short thread gets no summary and no summary field; a long thread gets one; summarized output in Persian and English stays plain text and readable |
| TR-11 | An injection mail cannot add an action, a category outside the list, a URL or markdown in a hint; the action prompt sent to the assistant is unchanged |
| TR-12 | Clearing all triage results removes labels, summaries and queue; the sidebar counts update |

### Agent context, citations and actions

| ID | Scenario |
|---|---|
| AC-01 | Open conversation gives an auto "This email" chip; multi-select replaces it with "{n} selected"; more than 5 selected shows titles-only index; removal sticks until selection changes |
| AC-02 | Pin turns an auto chip manual; 8-item limit; `＋`, `@` and drag-and-drop add mail, people and events; unavailable items are struck through and skipped |
| AC-03 | Sent chips freeze read-only on the user message and reopening the chat shows the same chips |
| AC-04 | Citations for mail, person, event and draft render as chips with hover cards; unknown refs render as muted text; a deleted message shows the toast and becomes unavailable |
| AC-05 | Sources footer appears at 3+ distinct refs in first-citation order; streaming hides incomplete citations; Persian paragraphs, lists and code blocks keep citations outside code |
| AC-06 | A probable action opens a new chat with the fixed localized prompt and context chip; a repeat click within 30 minutes focuses the same chat; writes go to approval; the result has Open draft / Open in calendar |
| AC-07 | Reply, reply-all and forward drafts thread to the original; event approval warns about invitations; draft approval never sends |

### Rules

| ID | Scenario |
|---|---|
| RU-01 | "Add a rule" action appears only for newsletter/notification/FYI mail from one other sender and never for mail from me; it is ranked last |
| RU-02 | The assistant asks what the rule should do, then `create_inbox_rule` always opens approval; the review names sender, folder, earlier-message count and the out-of-Inbox warning; no "always allow" |
| RU-03 | Deleted Items, Junk, Drafts, Outbox and Sent are refused as targets; a duplicate sender rule warns; a hostile mail cannot aim the rule at another address |
| RU-04 | An approved rule is listed in Settings → Rules and Outlook Web, moves a later test message, leaves another sender's mail alone, can be disabled/deleted, and is deleted at the end |
| RU-05 | Settings → Rules shows Outlook-created rules too; empty state and delete confirmation |
