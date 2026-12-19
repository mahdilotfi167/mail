# End-to-end and live integration testing: plan

Goal: the Mail Agent desktop app must show what Outlook Web shows, and everything done in the app must show up correctly in Outlook Web. Two real mailboxes on `email.bluteam.ir` (`me.lotfi`, `a.sedighi`) send and receive real mail and meetings so UI, backend, streaming and Outlook features can be checked against an independent oracle.

This file defines **areas, divisions and shared runbooks only**. Scenarios live in each area file. Nothing here lists test cases.

## How it is used

1. The operator (you) brings the sessions up once ([sessions](runbooks/sessions.md), [app control](runbooks/app-control.md)).
2. Per area, the operator spawns one **tester** agent with: its area file, the runbooks it links, and a run ID.
3. The tester runs the area, and writes one report to `docs/e2e/reports/` ([reporting](runbooks/reporting.md)). The report ends with a **Failures** section written to be handed to a dev agent unchanged.
4. The operator hands the Failures section to a **dev** agent, then spawns the same tester again to re-run only the failed and blocked scenarios.
5. An area is done when a full run of it has no failures. A run of every area with no failures is the release gate.

Areas are independent files. Any one can be run, re-run or skipped without the others, subject to the locks in [safety](runbooks/safety.md).

## Sessions

| ID | What | Account | Driver |
|---|---|---|---|
| **A** | Mail Agent, debug build, real runtime, real Exchange | me.lotfi (saved password) | Playwright on Chrome, port 9231 |
| **B** | Outlook Web, independent oracle | me.lotfi | Playwright on Chrome, port 9232 |
| **C** | Outlook Web, counterpart | a.sedighi | Playwright on Chrome, port 9233 |

Details, profile directories, MCP configuration and identity checks: [sessions](runbooks/sessions.md).

## Areas

Class: **R** read-only, parallel with anything. **W** writer: sends mail or changes mailbox state, holds the write lease. **X** exclusive: also needs a quiet app or mailbox (restarts, account settings, credentials), holds both leases.

| # | File | Covers | Sessions | Class |
|---|---|---|---|---|
| 01 | [mailbox-read](areas/01-mailbox-read.md) | Folder tree, counts, message list, reader, threads, body rendering, inbound attachments, store health | A B | R |
| 02 | [search](areas/02-search.md) | Mail search, filters, scopes, pagination, both languages | A B C | W |
| 03 | [delivery-streaming](areas/03-delivery-streaming.md) | Mail arriving and leaving between the pair, latency, push vs poll, bursts, in-app new-mail signals | A B C | W |
| 04 | [composer-send](areas/04-composer-send.md) | Compose, recipients, drafts, rich text, outbound attachments, reply/forward, undo send, send failures | A B C | W |
| 05 | [mailbox-actions](areas/05-mailbox-actions.md) | Read state, flags, categories, move/archive/delete, bulk, folder management, two-way propagation | A B C | W |
| 06 | [meetings-calendar](areas/06-meetings-calendar.md) | Invitation lifecycle, answering, calendar views, event create/edit/delete | A B C | W |
| 07 | [people-tasks](areas/07-people-tasks.md) | Directory and contacts, recipient resolution, tasks, notes | A B C | W |
| 08 | [mailbox-settings](areas/08-mailbox-settings.md) | Out of office, inbox rules, mailbox-level preferences, app automations | A B | X |
| 09 | [sync-resilience](areas/09-sync-resilience.md) | Restart, cursors, duplicates, offline, session expiry, recovery, scale | A B | X |
| 10 | [ui-ux](areas/10-ui-ux.md) | Shell, layout, keyboard, selection, themes, window sizes, motion, accessibility, virtual list | A | R |
| 11 | [i18n-rtl](areas/11-i18n-rtl.md) | Persian and English, RTL mirroring, mixed-direction text, numbers and dates | A B C | R |
| 12 | [assistant](areas/12-assistant.md) | AI panel, providers, streaming, tool approval, mailbox tools, privacy | A | R |
| 13 | [onboarding-accounts](areas/13-onboarding-accounts.md) | First run, discovery, sign-in, credential errors, session restore, sign-out | A | X |
| 14 | [native-shell](areas/14-native-shell.md) | Tray, menu, OS notifications, windows, external URLs, attachment open/save | native window | X |
| 15 | [parity-audit](areas/15-parity-audit.md) | Outlook Web feature inventory against the app; produces the gap list | A B C | R |

### Divisions

- **Sessions needed** decides what can run together: areas that need only B/C and A in separate tabs of the same browser can overlap if both are read-only.
- **Fixture producers** (02 to 07) create their own marked fixtures through [fixtures](runbooks/fixtures.md). They do not depend on another area having run.
- **Account-level** areas (08, 09, 13) change or interrupt something that every other area depends on. Run them alone.
- **Native-only** area 14 cannot run in a browser. See [app control](runbooks/app-control.md) for why and how.
- **Area 15** is a discovery pass. Its output is a list of Outlook features the app lacks, which feeds the dev backlog and may add scenarios to other areas.

### Suggested order for a first full pass

15 (map the gap list first) → 01 → 10 and 11 in parallel with 12 → 03 → 04 → 05 → 02 → 16 → 06 → 07 → 08 → 09 → 13 → 14.

## Shared runbooks

| Runbook | Purpose |
|---|---|
| [sessions](runbooks/sessions.md) | Start, verify, reuse and tear down the three browser sessions; MCP wiring |
| [app-control](runbooks/app-control.md) | How session A is served and controlled; bridge contract; native fallback |
| [safety](runbooks/safety.md) | Allowed recipients, markers, leases, ledger, hard stops |
| [fixtures](runbooks/fixtures.md) | How to create marked mail, meetings and files from either side |
| [oracle-and-timing](runbooks/oracle-and-timing.md) | How to read Outlook as ground truth, quiet windows, wait budgets |
| [reporting](runbooks/reporting.md) | Report layout, statuses, failure classes, evidence rules |
| [cleanup](runbooks/cleanup.md) | Removing run artifacts from both mailboxes and the app |

## Pass definition

A scenario passes only when the app and the Outlook oracle agree on the observed behavior. Missing features, partial coverage and blocked scenarios are never counted as passes; they are reported under their own statuses.

## Prerequisites and their current state

| Item | State |
|---|---|
| Session B and C Chrome windows | Already running and signed in on ports 9232 (me.lotfi) and 9233 (a.sedighi). Verify before use. |
| Session A in a browser | **Not available yet.** Outside Tauri the UI serves seeded mock data. A debug bridge is required; its contract is in [app control](runbooks/app-control.md). Until it exists, areas that need A cannot run under Playwright. |
| Playwright MCP with three endpoints | Not configured. Snippet in [sessions](runbooks/sessions.md). The current config has one default-profile Playwright server only. |
| Earlier harness | An earlier plan and WebDriver harness exist on branch `fix/e2e` (`docs/e2e-live-test-plan.md`, `tools/e2e/`). They are not on `master` and these docs do not depend on them. |

## Not planned here

Load testing beyond the volumes each area states, security review, other mail servers, other operating systems, and any real AI-provider sign-in (needs the operator's explicit say-so, per [safety](runbooks/safety.md)).
