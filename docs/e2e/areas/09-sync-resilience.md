# Area 09: sync and resilience

Class **X**: restarts and interrupts the app and its connection. Sessions: A, B. Leases: `lease-write` and `lease-app`. Run alone, on an isolated copy of the local store ([app control](../runbooks/app-control.md)).

## Purpose

The local store and the sync engine stay correct across restarts, resets, network loss, session expiry, server errors, clock changes, and large mailboxes, without duplicates, mass re-reads, lost writes or stuck states.

## Read first

[app-control](../runbooks/app-control.md) · [safety](../runbooks/safety.md) (app-data rules apply strictly) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Work on a copy of the store. Never restore a backup over a directory that a process has open.
- Inspect the store only through a read-only copy. Never print the keychain key or the saved password.
- Network faults must be process-scoped or app-scoped and reversible (for example a controlled proxy or the mock Exchange). Do not take the machine offline, and never block Outlook B or C. If no safe method exists for a scenario, mark it `skipped` and say why.
- Use `MAIL_AGENT_SYNC_LOG=1`; it is content-free.

## Scenarios

### Restart and persistence

| ID | Scenario | Oracle |
|---|---|---|
| SY-01 | Restart on the same store: no re-read of every folder, no duplicates, counts unchanged, sync status returns to idle | store copy, B |
| SY-02 | Kill the app abruptly during sync and during a write; restart: store opens, no corruption, no lost or doubled writes | store copy, B |
| SY-03 | Restart after mail arrived while closed: exactly the new mail appears | B |
| SY-04 | Restart with a message open and the composer open: what is restored | n/a |
| SY-05 | Upgrade path: start a build with changed storage or marker versions on an older store; one-time re-reads happen once and only when intended | log, store copy |

### Cursors and markers

| ID | Scenario | Oracle |
|---|---|---|
| SY-10 | Reset one folder cursor: that folder re-syncs, markers survive, other folders do not re-read | log |
| SY-11 | Reset all cursors: full sync completes, counts match Outlook, no duplicates | B |
| SY-12 | Corrupt or missing cursor, missing marker, stale folder row: the engine heals itself | log, B |
| SY-13 | Folder class marker: non-mail folders stay excluded after a reset | store copy |
| SY-14 | Empty store with saved session: first sync from nothing; time and volume reported | B |

### Connectivity and errors

| ID | Scenario | Oracle |
|---|---|---|
| SY-20 | Connection cut for tens of seconds then restored: status shows offline then recovers; no duplicates; no full re-read | B |
| SY-21 | Slow server: UI stays responsive, progress and status honest | n/a |
| SY-22 | Server errors (5xx, malformed response, throttling) on list, item fetch, write: classified, retried only where safe, writes never retried | mock Exchange |
| SY-23 | Session expiry and re-authentication: banner, recovery path, no data loss, queued writes not duplicated | B |
| SY-24 | Certificate and proxy problems show the right banner | mock Exchange |
| SY-25 | Streaming drops and resumes; backup polling takes over; no gap | B |
| SY-26 | Two clients acting on the mailbox at once (app and Outlook): no conflicts that lose data | B |
| SY-27 | System clock jumps and time zone change while running | n/a |
| SY-28 | Disk full or read-only store: clear error, no corruption | n/a |

### Scale

| ID | Scenario | Oracle |
|---|---|---|
| SY-30 | Large mailbox first sync: memory, time, UI responsiveness during sync | measured |
| SY-31 | Large folder scroll and search after sync | measured |
| SY-32 | Long-running session (hours): memory growth, sync cadence, no leaks in the event stream | measured |
| SY-33 | Sync window: what the app declares versus what is actually stored; mail outside it is handled as documented | B |

### Writes and the outbox

| ID | Scenario | Oracle |
|---|---|---|
| SY-40 | Queued or in-flight writes at exit: shown as pending after restart, resolved once, never blindly replayed | B |
| SY-41 | Unknown-outcome send then restart: the guard on identical content still holds | B |
| SY-42 | Draft and item-ID changes after server-side edits: no orphaned local rows | store copy |

## Out of scope

Credential entry and discovery (13).
