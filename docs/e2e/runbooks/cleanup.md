# Runbook: cleanup

Each tester cleans up its own area at the end, and after any hard stop. The ledger ([safety](safety.md)) is the source of truth for what to remove.

## Principles

- Remove only items that carry this run's marker and appear in the ledger.
- Identify each item individually before deleting. If Outlook's conversation grouping makes it impossible to tell which message a delete would affect, do not delete; list it under "remains and why". An earlier run left residue for exactly this reason.
- Cleanup writes need `lease-write` and a ledger line like any other write.
- Never empty a folder, never use "delete all", never touch unmarked items.

## Order

1. **Calendar first.** Cancel meetings you organized (this sends cancellations to the other party, so it is a send reservation), and delete accepted copies of meetings you attended. Do this before deleting mail, because the request and response mails are evidence for the calendar entries.
2. **Mail.** For each marked subject, delete in the mailbox where it sits (Inbox, Sent, Drafts, other folders), then purge the same item from Deleted Items.
3. **Folders, categories, rules, tasks, contacts** created by the run.
4. **Settings** changed by the run (out of office, rules, preferences) restored to the recorded original values.
5. **App state**: restore language, theme, window size, auto-mark-read. Close your tabs. If an isolated data copy was used, leave it for the operator to delete.
6. **Local files** under `/tmp/opencode/e2e/<runId>/files/`: keep until the report is accepted.

## Verification

Search for the run marker in B and C across all folders, including Deleted Items and Drafts, and in the app. Record the counts found before and after. Zero is the goal; if not zero, list each remaining item with folder and reason.

## Hard-stop cleanup

After a hard stop, clean up only what you are certain you created. If the stop was "outside item changed" or "mail reached an outside party", do not attempt to undo it; report it precisely and let the operator decide.

## Residue that is expected

- Meeting invitations leave Deleted Items entries in both mailboxes.
- Every meeting message you send leaves a copy in your own Sent Items: answers ("Accepted: …", "Tentative: …", "Declined: …"), invitations, updates and cancellations. They carry the marker in the subject, so they are cleaned like any other marked mail, but each answer or update is its own item. Count them from the ledger (every `send:true` meeting line) and check that many in Sent before and after cleanup. The other mailbox gets the matching received copy.
- Recurring or canceled meetings may leave calendar tombstones.
- Folders deleted in the app move to Deleted Items rather than disappearing.

List what you saw; do not hunt for it with broad searches or mass deletes.
