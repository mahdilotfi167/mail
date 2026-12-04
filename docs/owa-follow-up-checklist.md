# OWA follow-up verification

See the [second-run results](owa-s1-follow-up.md) before repeating this checklist. Further capture should target only a specific open question.

## In the recording window

Sign in normally. Use a test mailbox with synthetic content if possible. No need to send, move, or delete mail for this pass. If a synthetic Inbox message is unavailable, choose an already-read ordinary message (not a meeting invitation) and don't share its subject or body.

Perform these actions in order. Let the list finish loading after each step; the recorder indexes requests in order but does not record clicks or query text.

1. **Folders and Inbox:** Reload OWA after sign-in. Expand the mailbox folder tree, open a nested folder if one already exists, then return to Inbox. Scroll down once if there are enough messages to load a second page. If the OWA view menu offers a way to turn conversations off, open Inbox once in that view as well.
2. **Read mail:** Open an already-read ordinary message, ideally in a thread with more than one message. If there is an option to open that message in a separate window, use it too. This gives OWA a chance to use an item-level read rather than only a conversation-level read.
3. **Search:** Search for a known subject that gives a hit. Try one search scoped to the current folder and one scoped to the whole mailbox if both are available. Wait for the results and open an already-read hit. Scroll if there is another page. Finally run a search that gives no hits, such as `OWA_SPIKE_NO_MATCH_8472`. If the test mailbox has suitable Persian test mail, search for the same term with Persian and Arabic letter variants (e.g. `کیان` and `كيان`), clearing the search between tries. Note whether both find the same test message; the recorder intentionally redacts query text.
4. **People and Calendar:** Open People, type and submit a search for a test contact or authorized directory entry, then select a result. In Calendar, open a calendar with an existing test event, switch Week/Month, and go forward one period. A recurring test event is useful if available. No invitations needed.
5. **Session:** Sign out normally after the other steps, then close the recording window. The recorder checks only whether the canary cookie name is visible to OWA page JavaScript. If the report says it isn't visible, check the cookie's `HttpOnly` flag in DevTools in a follow-up session; report only “missing”, “HttpOnly”, or “not HttpOnly”, never a value. Normal logout ends the capture session but does not by itself prove the extension's expired-session behavior.

Report which optional steps weren't available and whether each search returned a hit. Do not send screenshots of DevTools headers or export a HAR.

## After the recording

- Match each trace to the operation, sanitized JSON shape, request version, and payload location/encoding. Use Microsoft EWS docs for field semantics. A metadata-only action identifies the next capture target; it does not establish a payload schema.
- If a normal UI workflow still doesn't generate `FindFolder`, ordinary-mail `GetItem`, or `FindItem` with `QueryString`, it only tells us how this OWA UI chose to work. Build any needed alternative against a synthetic mock, then verify the specific read in an authorized test mailbox before live use.
- Run a real read-only extension smoke test in S2. Verify canary-name readability in the content script, same-origin authenticated success, and the panel result. Only if needed, test which observed headers are necessary, one change at a time. Exercise expired-session and retry behavior in a mock first; use a signed-out test session for the live failure path. Do not add broad permissions or force errors on a production mailbox to fill the checklist.
- Save/send/move/delete behavior, write approvals, and provider/Codex flows are separate implementation tests. This passive read-focused capture cannot verify them.
