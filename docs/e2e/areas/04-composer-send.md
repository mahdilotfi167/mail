# Area 04: composer and send

Class **W**. Sessions: A, B, C. Lease: `lease-write`.

## Purpose

Everything the user can do to write and send a message in the app works and shows up correctly in Outlook: recipients, drafts, formatting, attachments, reply and forward, undo send, send-time warnings and failure handling.

## Read first

[safety](../runbooks/safety.md) (recipient verification and never-retry rules apply to every scenario) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [reporting](../runbooks/reporting.md)

## Fixtures

Inbound marked mail from C to reply to and forward (plain, HTML, with attachments, thread of several turns, one with Cc), and files for attaching (text, image, PDF, one around 1 MB, one over any limit the app states). Record hashes.

## Rules for this area

- Every compose has the marker in the subject **before** any send. Autosave can create a draft before the subject is typed; identify it positively (see safety) and mark or discard it.
- Recipients are verified from the rendered recipient chips, never typed blind. Only the pair.
- Failure scenarios use input that cannot reach anybody. Never use an outside address.
- A send with an unknown outcome is checked in Outlook before anything else happens.

## Scenarios

### Composing

| ID | Scenario | Oracle |
|---|---|---|
| CS-01 | New message from toolbar, shortcut, and from a contact; composer opens with the right sender | n/a |
| CS-02 | Recipient entry: type a name, pick from suggestions, paste an address, separators, remove a chip, duplicate recipients, invalid text, display-name format, Persian name | C resolves |
| CS-03 | Cc and Bcc fields; Bcc privacy at the receiver | C, B |
| CS-04 | Subject: empty-subject prompt, very long subject, Persian subject | C |
| CS-05 | Body editor: bold, italic, lists, links, quotes, alignment, direction toggle, clear formatting, paste from web and from plain text | C renders |
| CS-06 | Signature and "from" identity | C |
| CS-07 | Attachments: attach by button and by drop, several files, remove, rename conflicts, over-limit file, same file twice | C bytes (hash) |
| CS-08 | Attachment reminder: body mentions an attachment, none attached | n/a |
| CS-09 | Inline images pasted or inserted | C |
| CS-10 | External-recipient warning follows the setting, and "send anyway" works | n/a |
| CS-11 | Importance, read receipt and other send options if offered | C |
| CS-12 | Send later or schedule, if offered | C |
| CS-13 | Composer window modes: inline, pop-out, minimize, restore, close with unsaved changes ("keep draft?") | n/a |

### Drafts

| ID | Scenario | Oracle |
|---|---|---|
| CS-20 | Autosave: draft appears in A's Drafts and in B's Drafts, content matches, sender is the user's own address | B |
| CS-21 | Reopen a draft in A, edit, save; the same draft updates in place in B (no duplicate) | B |
| CS-22 | Edit the draft in B; A shows the change after sync and opens the latest version | B |
| CS-23 | Send a draft from A: Drafts entry is removed, Sent has one copy, C receives one | B, C |
| CS-24 | Discard a draft: removed in both | B |
| CS-25 | Draft with attachments survives save and reopen | B |

### Reply and forward

| ID | Scenario | Oracle |
|---|---|---|
| CS-30 | Reply: To is the sender, "RE:" subject, quoted original, cursor placement; C receives and threads it | C, B |
| CS-31 | Reply all: all original recipients except me; Cc preserved | C |
| CS-32 | Forward: "FW:" subject, empty recipients, original body and attachments included | C |
| CS-33 | Reply to a message with Persian or mixed text: direction and quote correct | C |
| CS-34 | Reply to a meeting mail, a calendar message and a message with no body | C |
| CS-35 | Reply from a multi-message thread: quotes the message acted on | C |

### Undo and outcome handling

| ID | Scenario | Oracle |
|---|---|---|
| CS-40 | Undo send before the window ends: nothing reaches C; draft returns to the composer intact | C, B |
| CS-41 | No undo: exactly one copy at C and one in Sent | C, B |
| CS-42 | Undo-delay setting values (off, short, long) obeyed | measured |
| CS-43 | Invalid or unresolvable recipient: error shown, fields and draft retained, nothing sent | C, B |
| CS-44 | Synthetic send failure (use the mock Exchange or a controlled network fault; never real mail to outsiders): error shown, draft kept, no automatic retry | n/a |
| CS-45 | Send with unknown outcome: the app blocks a blind second send and tells the user to check Sent | B |
| CS-46 | Close the composer during the undo window, quit the app, reopen: no silent double send, no lost draft | B, C |
| CS-47 | Keyboard: send, discard, focus order, shortcut conflicts inside the editor | n/a |

## Out of scope

Meeting-invitation composing (06), AI-assisted writing (12), rules and settings (08).

## Report notes

State the attachment hashes for each byte comparison.
