# Runbook: reporting

Each tester run produces exactly one report: `docs/e2e/reports/<area-file-name>-<runId>.md` (for example `03-delivery-streaming-e2e-20261215-ab3f.md`). Evidence files go to `/tmp/opencode/e2e/<runId>/evidence/<area>/<scenario>/`; the report links them by path.

The report has two jobs: tell the operator what state the area is in, and give a dev agent everything needed to reproduce and fix each failure without asking anything. Write the **Failures** section as if the dev agent has never seen the app, has no access to the live mailboxes, and may not run end-to-end tests.

## Statuses

| Status | Meaning |
|---|---|
| `pass` | App and oracle agree. |
| `fail` | They disagree, or the app showed an error or wrong state. Reproduced twice. |
| `flaky` | Failed once and passed once on the immediate retry. |
| `blocked` | Could not be run because something earlier failed or a prerequisite is missing. Name the blocker. |
| `skipped` | Deliberately not run (safety rule, operator instruction). Say why. |
| `not-supported` | The app has no such feature and Outlook does. Not a bug in existing behavior; it is a gap. |
| `env` | Server or network problem unrelated to the app. |

`blocked`, `skipped`, `not-supported` and `env` are never counted as passes.

## Failure classes

| Class | Meaning |
|---|---|
| `app-bug` | The feature exists and behaves wrongly. |
| `app-gap` | Outlook does it, the app does not. |
| `ux` | Works but is confusing, unreadable, clipped, slow to feel, or inaccessible. |
| `oracle-limit` | The oracle could not establish the truth. Say what was tried. |
| `env` | See above. |

## Layout

```markdown
# <Area title>: run <runId>

## Header
- Run ID, date, commit (`git rev-parse HEAD`) and whether the tree was dirty
- App build: how it was served, data directory choice (isolated copy or real), build time
- Sessions used and their verified accounts
- Tester name, start and end time
- Leases held
- Deviations from the area file

## Summary
Counts by status. One paragraph: is the area healthy, what is the most serious problem.

## Results
| ID | Title | Status | Time | Evidence |
One row per scenario in the area file, in file order. Every scenario appears, even skipped ones.

## Failures
One block per `fail`, `flaky`, `not-supported` (dev-eligible items only; see below).

## Blocked, skipped, env
Table with reason and what unblocks each.

## Timings
Measured propagation times, one row per measurement.

## Parity notes
Outlook behavior seen that the app lacks and that is not already in the area file.

## Cleanup
What was created (from the ledger), what was removed, what remains and why.

## Observations
Anything unexpected that is not a failure.
```

## Failure block (the handoff to a dev agent)

```markdown
### <ID> <title>  [class: app-bug | app-gap | ux | oracle-limit]
- **First seen:** run <runId>, attempt 1 and 2 both failed (or: flaky)
- **Preconditions:** fixtures and state needed, by marker subject
- **Steps:** numbered, exact, so a person or agent can repeat them
- **Expected (Outlook):** what the oracle showed, with the session it came from
- **Observed (app):** exact text, counts, times
- **Evidence:** paths to screenshots (mailbox content only), accessibility snapshot excerpts, console messages, content-free log lines
- **Scope hint:** what else might be affected, stated as a question, not a guess at the cause
- **Does it reproduce offline?** If a mock-Exchange or unit test could reproduce it, say what it would need to model. Do not guess a root cause.
```

Keep causes out. The report states what happened, not why.

## Evidence rules

- Screenshots of mailbox content, never of sign-in views.
- Accessibility snapshots trimmed to the relevant region.
- Console messages and failed request lists: status codes and URLs with query strings removed.
- Log lines: only the content-free sync log, last 50 lines around the event.
- Hash files when bytes matter and put the hash in the report.
- Do not store anything from unmarked mail except counts.

## Re-runs

A re-run after a fix covers only the scenarios that were `fail`, `flaky` or `blocked` last time, plus any scenario the dev notes name as affected. The tester writes a new report with the new run ID and a "Previous report" line pointing at the earlier one. A scenario that fails again with a different symptom is flagged `changed` in its block.

## Operator checklist for a report

- Does the Results table list every scenario of the area file?
- Does every `fail` have steps, expected and observed?
- Is the cleanup section complete?
- Is there any secret or unmarked mail content in it? If so, redact before sharing.
