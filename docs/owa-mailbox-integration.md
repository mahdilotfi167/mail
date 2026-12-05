# Mailbox integration: verification status

The production bridge runs in an isolated content script injected on demand into the configured server's `/owa/` tab. There is no default server, and Chrome requests site access on save. The bridge checks the exact origin, including port, and sends fixed, typed requests to `/owa/service.svc` using the browser's cookies and the visible canary header. Downloads and raw Exchange JSON stay in the content script; the panel does not receive session credentials. The model cannot select a server or call arbitrary OWA actions.

| Tool path | Evidence and limits |
| --- | --- |
| Connection, folder and message listing | Uses S2 `GetFolder`, `FindFolder`, and the minimal `FindItem` variant without unverified server-side filters or sorting. Folder results include parent IDs and pagination; the service determines item ordering and which metadata is present. |
| Message and conversation read | Uses the S2 `GetItem` variant with `Body` and the one-item `ItemPart` conversation variant. There is no conversation continuation. OWA does not reliably put the selected message ID in the URL, so the current-view tool can return no item ID. |
| New draft | Body-mode `CreateItem` / `SaveOnly` matches the native S1 capture. `UTF-8` charset is inferred; the captured value was redacted. Test in Drafts before relying on it. |
| Indexed search | Recorded result structure and native search-session lifecycle, but session initialization, application ID, scope and sort values are inferred. Reports when results may be incomplete; no continuation or query expansion. |
| Calendar and contacts | Uses the observed view/persona response types with folder selectors built from `GetFolder` or explicit IDs. Default and additional folders, the four mapped time zones, and positive contacts hits still need live checks. No GAL-wide search. |
| Mutations beyond new drafts | Candidate OWA contracts using EWS semantics from [exchangelib documentation](https://ecederstrand.github.io/exchangelib/) and its [UpdateItem](https://github.com/ecederstrand/exchangelib/blob/master/exchangelib/services/update_item.py), [SendItem](https://github.com/ecederstrand/exchangelib/blob/master/exchangelib/services/send_item.py), and [SetUserOofSettings](https://github.com/ecederstrand/exchangelib/blob/master/exchangelib/services/set_user_oof_settings.py) sources. EWS SOAP does not verify OWA JSON action names, types, or transport. |
| Attachments | Candidate `GetAttachment` only extracts small UTF-8 `text/plain` files. PDF and binary attachment extraction are not wired. |

All tools are available without a settings toggle. The SDK asks for approval for every write, and the bridge additionally requires a single-use ticket bound to the exact validated inputs, operation, settings and OWA session. Existing-item mutations also re-read change keys. Expired tickets, interrupted approvals, and uncertain writes are not replayed. A batch that fails after submission may have changed some items.

## When Exchange is reachable

Use a test mailbox with synthetic messages and a model that supports function calls. If using a hosted model, confirm it is appropriate for the mailbox data before running the tools.

1. Reload the extension, configure the live Exchange URL in **Options → Exchange**, and sign in to Outlook. Run **Check Outlook connection**, then list folders and read a known synthetic message by ID. Verify an expired session gives a sign-in prompt and no mail is returned.
2. Save an approved new draft with a synthetic subject and check the draft in Outlook. Deny a second request and confirm no draft appears. Refresh Outlook during a third pending approval and verify it cannot write.
3. Verify each request variant against the test mailbox rather than retrying it with a different payload mode. For search, capture full start/execute/end fields, a known hit, and a no-hit. For calendar and contacts, try a known event/contact and the default and secondary folders. For sends, use a test recipient, review the actual draft and recipients, and check Sent Items. Verify each move/update/meeting/automatic-reply outcome in Outlook before widening use.

Do not treat the mock or successful HTTP status as live verification. Preserve sanitized captures separately from synthetic examples.
