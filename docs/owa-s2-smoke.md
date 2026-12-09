# S2: Isolated OWA session smoke test

See the [live verification matrix](owa-s2-live-verification.md) for subsequent results from independently constructed requests and remaining limits.

This test runs the standalone extension in [`scripts/owa-smoke/`](../legacy/extension/scripts/owa-smoke/), not the main app. It does not modify the main manifest, UI, or `dist/`. The connection button runs an `IdOnly` `GetFolder` request for the distinguished Inbox, without reading a message. The separate conversation button reads one item in a user-selected synthetic conversation. Neither calls an AI provider.

```sh
node legacy/extension/scripts/owa-smoke/run.mjs --mock
node legacy/extension/scripts/owa-smoke/run.mjs --live
```

If the Playwright-managed Chromium executable is not installed, set `CHROMIUM_PATH` to an installed Playwright Chromium executable. The mock verifies browser-to-extension messaging, same-origin cookies, the encoded request, and the success, login, canary, and Exchange-error branches. It runs only against a local server.

For `--live`, sign in directly in the OWA tab of the dedicated Chromium window. Return to **OWA connection check (S2)** and click **Run connection check** once. Then sign out normally in OWA and run the check again. Close the whole test window when done. Only a fixed result code and optional HTTP status are printed; no mail, folder identifiers, or session values are logged. The temporary profile is removed when the runner exits normally.

The signed-out check verifies the sign-in prompt, not necessarily a server-side expired-session response: on a visible login page the extension avoids sending a request. The mock covers HTTP 440 and redirects. A successful live lookup does not by itself verify conversation reads, search, or full folder enumeration.

## Live result — 2026-12-04

The second live run logged `connected 200` while signed in and `login-page` after sign-out. This verifies that the MV3 content script can read the canary directly, use the browser's existing OWA session for a same-origin `GetFolder` request, parse a successful Inbox response, and report only a status to the extension page. The successful request used the percent-encoded header and did not need `cookies` or `webRequest` permissions. The signed-out check detected the login page without making a service call; server-side expiry is still mock-tested only.

The first live attempt logged only `sign-in` and did not establish authenticated success; the second run used separate diagnostic codes for the login page and a service redirect.

## Synthetic conversation check

The first conversation trial assembled a request with an explicit `ItemUniqueBody` projection. It passed the mock but returned HTTP 500 twice on the live server, while the Inbox lookup in the same live run returned HTTP 200. This does not isolate a cause: the projection and several other request fields differed from OWA's native request. Do not retry the same constructed variant or treat this as a session failure.

The revised diagnostic verifies that the extension can send OWA's known-good payload using the same fixed endpoint and session transport as the Inbox check. It is not a production request builder.

1. Use a one-message, already-read test conversation whose body contains `OWA-S2-SYNTHETIC-READ-8472`.
2. In the OWA tab, open DevTools → **Network**, filter for `GetConversationItems`, and open the synthetic message. Use a fresh HTTP 200 request for that conversation with empty or absent `SyncState`. Reload OWA with DevTools open if it serves the conversation from cache. Under **Headers → Request Headers**, copy **only the value** of `X-OWA-UrlPostData` (typically starts with `%7B`). Do not copy request headers wholesale, a cURL export, or the canary.
3. Paste that value directly into **Synthetic conversation request payload** in the standalone extension tab and click **Run conversation check**. Use only a payload for the synthetic test message. The masked field clears on submission. Do not share the payload in chat or save it in the repo.

The test accepts only the single-conversation `GetConversationItems` envelope, keeps encoded input unchanged, and sends it only to the same-origin OWA endpoint. It does not display or save the payload or response. The updated Chromium mock validated exact payload forwarding for encoded input, restricted input handling, marker matching, and no mail-resource loads.

### Conversation trial results

- The native-payload run logged `invalid-conversation-payload` for one input (rejected before sending), then `conversation-marker-missing 200` for another. The latter confirms live transport and parsing: OWA accepted the native conversation payload, the response matched the requested conversation ID, and the extension found a readable `UniqueBody` on an ordinary message. It did **not** find the synthetic marker. The independently constructed variant that returned 500 is still unverified.
- In the signed-in handoff run, the standalone Inbox check again returned `connected 200`. OWA's own search for the synthetic marker returned HTTP 200 with no conversation or item hits; the body-qualified search explicitly reported `SearchResultsCount: 0`. This is a live no-results observation for OWA's native search, not proof that the marker is absent from every folder or that the extension can construct `ExecuteSearch` independently. No arbitrary message was opened as a fallback.
- After the user sent the synthetic message, the handoff run repeated the Inbox check (`connected 200`), found one matching conversation via native OWA search, and opened only the matching test message. The native `GetConversationItems` request returned HTTP 200. The standalone extension then sent that payload and returned **`conversation-ok 200`**: it parsed the matching conversation and found the synthetic marker in `UniqueBody`. No message body, request payload, or conversation ID was saved in the run log.
- A later [live verification run](owa-s2-live-verification.md) also passed with an independently assembled conversation request using `ShapeName: "ItemPart"`. The production adapter should use the verified request shape rather than replaying captured payloads.
