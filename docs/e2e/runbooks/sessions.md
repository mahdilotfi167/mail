# Runbook: sessions

Three browser sessions, one Chrome instance each, each with its own profile directory and loopback debugging port. Agents attach to them with Playwright over CDP. Agents never see or type a password.

## Fixed assignments

| ID | Port | Profile directory | Page | Account |
|---|---|---|---|---|
| A | 9231 | `/tmp/opencode/e2e/chrome-9231` | the debug-served app ([app control](app-control.md)) | me.lotfi |
| B | 9232 | existing, see below | `https://email.bluteam.ir/owa/` | me.lotfi |
| C | 9233 | existing, see below | `https://email.bluteam.ir/owa/` | a.sedighi |

Bind debugging to `127.0.0.1` only. A debugging port grants full access to its profile, so nothing else may expose it.

### What is running today

Two user services already hold signed-in Chrome instances: `mail-agent-e2e-b.service` on 9232 and `mail-agent-e2e-c.service` on 9233. Their profile directories are **named the opposite way round** from the sessions (`profile-c` serves B, `profile-b` serves C). Do not rename or move them. Identify sessions by port and by the verified account, never by directory name.

Reuse them. Only start fresh instances if an identity check below fails.

## Bring-up

1. Check memory first (`free -m`). Three Chrome instances are heavy.
2. For each session, check whether the port answers: `curl -s http://127.0.0.1:<port>/json/version`.
3. If a port is free, start Chrome with its own profile, for example:
   ```sh
   install -d -m 700 /tmp/opencode/e2e/chrome-9231
   google-chrome --no-first-run --no-default-browser-check \
     --remote-debugging-address=127.0.0.1 --remote-debugging-port=9231 \
     --user-data-dir=/tmp/opencode/e2e/chrome-9231 --new-window <url>
   ```
   Prefer a transient user service (`systemd-run --user --unit mail-agent-e2e-a ...`) so it survives the agent that started it.
4. The operator signs in to B and C. The assistant says which window is which and waits until both show the mail list. Session A needs no sign-in: the app restores its saved session.

## Identity check (before every area run)

A tester must prove each session it uses is on the expected account before touching anything. Use visible, non-secret signals only:

- Outlook Web: the page title and account menu show the mailbox address. Expect `me.lotfi@bluteam.ir` on B and `a.sedighi@bluteam.ir` on C.
- Session A: the app shows the me.lotfi account and the real Inbox, not seeded mock rows.

If a session shows a login page, a different account, or an unexpected sign-out: **hard stop** ([safety](safety.md)). Do not try to sign in again.

## Tabs

A debugging port serves every tab of that browser. Each tester:

- opens **its own tab** and works only in it;
- never navigates, reloads or closes tabs it did not open (sign-in tabs, other sites such as Confluence in B's browser, other testers' tabs);
- closes its tab at the end.

## Playwright MCP wiring

One Playwright MCP server controls one browser, so each session needs its own server entry attached by CDP. Add to the `mcp` block of the OpenCode config (shown here for reference; the operator applies it):

```json
"pw-app": { "type": "local", "command": ["npx", "-y", "@playwright/mcp@latest", "--cdp-endpoint", "http://127.0.0.1:9231"] },
"pw-me":  { "type": "local", "command": ["npx", "-y", "@playwright/mcp@latest", "--cdp-endpoint", "http://127.0.0.1:9232"] },
"pw-as":  { "type": "local", "command": ["npx", "-y", "@playwright/mcp@latest", "--cdp-endpoint", "http://127.0.0.1:9233"] }
```

- `pw-app` = A, `pw-me` = B, `pw-as` = C.
- Connecting by CDP reuses the running browser and its logins; the MCP server never launches or closes it. Do not call `browser_close` on these sessions: that would end the operator's browser.
- A freshly attached server may report an existing tab as current. The first action of a tester is to open its own tab and select it.
- If a tester agent cannot see all three servers, it must say so and stop rather than improvise another way into a session.

## Tear-down

Close only tabs you opened. Leave Chrome instances and profiles in place unless the operator says otherwise: they hold the logins. Stopping the app (A) is covered by [app control](app-control.md).

## Leftovers from earlier runs

An older isolated app instance (`mail-agent-round6-w7-a.service`) and its data directory under `/tmp/opencode/e2e/live-20261213-wuyaWZ/` may still exist. They are not part of this plan. The operator decides whether to stop them; a tester never does.
