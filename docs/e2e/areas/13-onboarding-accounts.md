# Area 13: onboarding and accounts

Class **X**: touches sign-in state. Session: A, on a **throwaway local profile**. Leases: `lease-app`. Run alone.

## Purpose

First run, server discovery, sign-in, credential errors, session restore, account switching and removal work and fail gracefully, without risking the real profile or exposing a secret.

## Read first

[app-control](../runbooks/app-control.md) · [safety](../runbooks/safety.md) (secrets section applies hardest here) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Use a **fresh empty data directory and a throwaway keychain namespace or the in-memory secret store**, never the real profile. If the app cannot run on an isolated secret store, say so and mark scenarios that would need the real keychain `skipped`.
- Agents never type or see the real password. Scenarios that need a valid sign-in use the **mock Exchange** or a one-time session the operator creates. Wrong-password scenarios use a deliberately wrong, obviously fake value.
- Signing in with the real me.lotfi credential is done by the operator only, if at all. A tester then verifies state, not credentials.
- Do not trigger repeated failed sign-ins against the real server (account lockout). Credential-failure scenarios run against the mock.
- Never screenshot sign-in views.

## Scenarios

### First run

| ID | Scenario |
|---|---|
| OB-01 | Empty profile starts on onboarding; no mock or stale data from elsewhere; language follows the system |
| OB-02 | Onboarding steps, progress, back and forward, skip points, accessible names and keyboard |
| OB-03 | Window state, default settings and first sync progress after completing onboarding |

### Discovery and sign-in

| ID | Scenario |
|---|---|
| OB-10 | Enter an address: server discovery for the mock and for `bluteam.ir`'s known host (read-only discovery; no credential sent); manual server entry with and without scheme and path |
| OB-11 | Authentication variants the mock offers (basic, NTLM, none): successful sign-in for each |
| OB-12 | Wrong password, unknown user, locked-looking response, server unreachable, TLS problem, proxy needed, redirect to a login page: each gets a distinct, readable message and the form keeps its input |
| OB-13 | Username formats (address, domain\user, short name) |
| OB-14 | Password field: masked, paste, show-hide, never retained in the DOM after success, not in logs |
| OB-15 | Cancel during discovery and during first sync; retry |
| OB-16 | Slow or hanging server: timeouts, spinner and cancel |

### Session lifecycle

| ID | Scenario |
|---|---|
| OB-20 | Restart restores the saved session without prompting; the credential stays in the OS secret store, not in the data directory |
| OB-21 | Saved credential rejected after a server-side password change: banner and re-sign-in path; local data kept |
| OB-22 | Session file or secret missing: app falls back to onboarding without crashing or exposing partial data |
| OB-23 | Sign out or remove account: local data handling matches the label; secrets removed; a re-add works |
| OB-24 | Multiple accounts: add a second (mock), switch, unified inbox, remove one |
| OB-25 | Account details display (name, server, sync window, signature) accurate |

### Data protection

| ID | Scenario |
|---|---|
| OB-30 | Local store is encrypted or protected as designed; opening it without the key fails; the key lives only in the secret store |
| OB-31 | Files left in the data directory after remove-account hold no mail content or secrets |
| OB-32 | Diagnostics and logs contain no secrets, content or full URLs with tokens |

## Out of scope

Mailbox behavior after sign-in (areas 01 to 09).
