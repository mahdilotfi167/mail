# Area 05: mailbox actions

Class **W**. Sessions: A, B, C. Lease: `lease-write`.

## Purpose

State changes made in the app reach Outlook, and state changes made in Outlook reach the app: read state, flags, categories, moves, archive, delete, bulk actions, folder management, junk, undo.

## Read first

[safety](../runbooks/safety.md) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [reporting](../runbooks/reporting.md)

## Fixtures

Create from C a batch of marked mails for each scenario that mutates (one fixture per mutation, not shared). Include individual messages and multi-message threads, so scenarios can tell message-level from conversation-level behavior. Outlook groups conversations, so identify each message by subject plus body token and, where needed, switch the Outlook list to message view only if it can be restored exactly (record the original setting; see the oracle-limit note in [fixtures](../runbooks/fixtures.md)).

## Known design limits (not failures)

- Non-Inbox folders propagate when opened, when the window regains focus after more than 20 seconds, and on the periodic full sync. Open the folder before checking a result there, and say so in the report ([oracle-and-timing](../runbooks/oracle-and-timing.md)).
- If a feature is absent in the app, record it as `not-supported`, not as a failure of the existing behavior.

## Scenarios

### Read state

| ID | Scenario | Oracle |
|---|---|---|
| MA-01 | Mark read and unread from A (button, shortcut, menu) | B |
| MA-02 | Same from B; A updates and counts follow | A |
| MA-03 | Conversation-level mark read/unread affects exactly the messages the app says it does | B |
| MA-04 | Open-to-read behavior against the app's setting, in both directions | B |
| MA-05 | Mark all as read for a folder; counts everywhere | B |
| MA-06 | Counts follow every toggle: the folder badge, the sidebar total, the unread filter and the conversation's unread count change by exactly the number of messages toggled, in A and in B, from either side | B, A |
| MA-07 | Each "Mark as read" mode the app offers (never, immediately, after a delay, when leaving the message): timing and the exact message affected. Compare with Outlook's own reading-pane rule | B |
| MA-08 | Read state of messages the user did not toggle stays put: sibling messages in a thread, other items in a bulk selection that was narrowed, items on the page that loaded after the action | B |
| MA-09 | Read-state edge cases: own sent mail and drafts, meeting requests, messages in Junk, Deleted Items and Archive, items just moved, and mail that arrives already read | B |

### Flags

| ID | Scenario | Oracle |
|---|---|---|
| MA-10 | Flag and clear on one message from A; conversation indicator vs message indicator | B |
| MA-11 | Flag and clear from B; A shows both transitions | A |
| MA-12 | Flagged filter, sort or view, if offered | B |
| MA-13 | Completed state, due date, reminder, if Outlook exposes them and the app claims support | B |

### Categories

| ID | Scenario | Oracle |
|---|---|---|
| MA-20 | Add a category from A, remove it; colors and names match Outlook's master list | B |
| MA-21 | Category added in B shows in A with the right color | A |
| MA-22 | Multiple categories, category on a conversation, category with a Persian name | B |
| MA-23 | Create, recolor and delete a category (rename is explicitly `not-supported`); rows MA-20 to MA-23 now apply to the master-list category manager in area 16 | B |

### Move, archive, delete

| ID | Scenario | Oracle |
|---|---|---|
| MA-30 | Move to a folder via menu, shortcut and drag; lands in the right folder in B | B |
| MA-31 | Archive: Outlook's Archive folder, not an invented one; unarchive path | B |
| MA-32 | Delete moves to Deleted Items; delete from Deleted Items is permanent only after confirmation | B |
| MA-33 | Junk and not-junk, block sender, if offered | B |
| MA-34 | Move or delete from B; A reflects it (record time per folder) | A |
| MA-35 | Undo after delete, move and archive: the item returns to its original folder | B |
| MA-36 | Delete/move of the open message: reader and selection move to a sensible next item | n/a |
| MA-37 | Move of a multi-message conversation: only the messages Outlook would move, and the same ones | B |

### Bulk

| ID | Scenario | Oracle |
|---|---|---|
| MA-40 | Select several, select a range, select all on page, "select all in folder" prompt text and count | B |
| MA-41 | Bulk read, flag, categorize, move and delete (marked mail only) | B |
| MA-42 | Bulk action while new mail arrives or the list reloads: selection is not lost or misapplied | B |
| MA-43 | A bulk action that partly fails: partial result is reported honestly | n/a |

### Folders

| ID | Scenario | Oracle |
|---|---|---|
| MA-50 | Create a folder and a subfolder (marked name) | B |
| MA-51 | Rename; moved items keep identity | B |
| MA-52 | Delete a folder: confirmation, contents handling, ends in Deleted Items | B |
| MA-53 | Create, rename or delete in B; A reflects it | A |
| MA-54 | Favorites and pinning, collapse and expand state persists | n/a |
| MA-55 | Empty a folder; folder properties, if offered (only on marked folders) | B |

### Consistency

| ID | Scenario | Oracle |
|---|---|---|
| MA-60 | Action then immediate refresh or full sync: the state does not revert or flicker | B |
| MA-61 | Same item changed on both sides at nearly the same time: final state matches Outlook's | B |
| MA-62 | Action on a message that was already deleted in B: clear error, list repairs itself | n/a |
| MA-63 | Failure of an action (offline, server error): optimistic UI rolls back and tells the user | B |
| MA-64 | Read state survives sync: toggle in A, then trigger a manual sync, wait for the periodic sync and restart the app; the state never flips back and the counts stay equal to B's | B |
| MA-65 | Rapid toggling (read, unread, read within a second) and toggling many messages at once: the final state equals the last action, in A and in B, with no stuck or reverted rows | B |
| MA-66 | Mark read in B while the same message is open or selected in A; and mark unread in A while B has it open: neither side loses the change | A, B |

## Out of scope

Compose and send (04), meeting responses (06), rules (08).
