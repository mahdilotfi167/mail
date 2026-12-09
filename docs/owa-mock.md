# Offline Outlook sandbox

The mock is a standalone loopback HTTP server. It serves a small Outlook page at `/owa/` and handles the extension's normal requests to `/owa/service.svc`. Use it in your regular Chrome; no browser flags, interception, or DNS overrides are needed.

## Run it

```sh
npm run build
npm run mock:owa
```

1. Load or reload `legacy/extension/dist/` at `chrome://extensions`. In **Options → Exchange**, paste the server address printed by the command (normally `http://127.0.0.1:8787`), save, and grant Chrome site access.
2. Click **Open Outlook**. Leave the mock tab open in any Chrome window in the same profile, click the extension icon, then check for **Connected to mock Outlook**. Pick a message in Outlook to set the current item; refresh the tab to see agent changes.
3. Use your configured AI provider. All mailbox tools are available by default. Start a new chat when switching servers to avoid carrying context across mailboxes.

The default export location is ignored `dump/`. Override it with `npm run mock:owa -- --dump /path/to/export --port 8788`. The importer reads the JSONL indexes and `manifest.json`; attachment bytes are loaded on demand only for small plain-text files. Keep any alternate export out of Git too.

**Writes are in memory.** Restarting the process or clicking **Reset mailbox** restores the original mailbox. The export is never modified. The extension still requires approval, and no mail or meeting invitations are delivered. The mock does not log mail bodies or requests. Resetting the server does not clear the extension's normal chat history.

## Try it

Ask your configured model to list the Inbox, find unread mail, summarize a selected message, or draft an email to `nobody@example.invalid`. Deny the first approval and check that the mock Outlook write count is unchanged. Approve a fresh draft and ask the model to send it; the second approval is separate, and the result goes to mock Sent Items.

**Expire session** simulates HTTP 440; **Reject canary** simulates 449. If the server restarts, refresh Outlook to obtain a new session cookie. For private mail, choose a local model you trust: the mock is local, but the selected AI provider still receives the mailbox excerpts the extension reads.

## Coverage and limits

| Area | Mock behavior |
| --- | --- |
| Navigation and reads | Connection check, current item via Outlook URL, paged folders and messages, individual reads, latest conversation item, and text attachments. |
| Search | Search-session lifecycle, grouped conversations, matching message IDs, and a result cap. Supports a subset of AQS: plain terms, quoted phrases, `AND`/`OR`/`NOT`, `subject:`, `body:`, sender/recipient, `folder:`, `is:unread`, attachments, categories, and ISO `received:`/`sent:` comparisons or ranges. Normalizes Persian/Arabic letters and digits. Ranking and indexing are not Exchange's. |
| Calendar and people | Calendar lookup and date windows in the extension's supported zones, create events, and accept/tentatively accept/decline meetings. Uses exported events as-is, not Exchange recurrence expansion. People lookup uses a deduplicated directory of exported senders, recipients, and attendees rather than real contacts or GAL. |
| Mail changes | New, reply, reply-all, and forward drafts; simulated send; move, archive, and move to Deleted Items; read/unread, flags, and categories. Mutations check and advance change keys. |
| Automatic replies | Read and change Disabled, Enabled, and Scheduled settings. Starts disabled; no automatic mail is sent. |

Run the headless browser check with `npm run test:mock-owa` (requires Playwright Chromium). It opens a temporary profile, saves the server through the real Options UI, and uses a scripted local model. Unit tests use synthetic data and exercise the mock through the production OWA adapter. The mock verifies agent behavior, not that live Exchange implements every candidate action identically.
