# 0004 — Hand-written EWS SOAP client on `quick-xml`

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §2, §6, §12, [ADR 0002](0002-shell.md), [ADR 0003](0003-rust-core.md)

## Context

The target mailbox is on-premises Exchange. EWS is still supported on
Exchange Server 2016, 2019 and Subscription Edition; Microsoft is retiring it
only in Exchange Online, with phased blocking from October 2026 and shutdown
on 1 April 2027. The existing extension has protocol evidence for the target
server but uses OWA's JSON endpoint, not EWS.

The client must be strict about hostile or unexpected server responses, keep
credentials and connection reuse inside Rust, map Exchange errors to one
application error type, and support throttling and incremental sync. It also
must be testable against sanitized fixtures and a mock server.

## Decision

Implement a **hand-written EWS SOAP client** in `crates/ews`, using
`quick-xml` with `serde` where it helps and explicit streaming parsing where
it does not.

- One module per operation under `crates/ews/src/ops/`, each with a request
  builder, a response parser, known limits and fixtures.
- An `Envelope` builder sets `t:RequestServerVersion` (detected from
  `ServerVersionInfo`, default `Exchange2016`), `t:TimeZoneContext` and
  optional impersonation.
- Requests are XML built from typed values, never string-concatenated from
  untrusted input. Responses are parsed by streaming and keeping only
  allowlisted elements, with byte and item caps. DTDs and entity expansion
  are disabled.
- Parse failures and `ResponseClass`/`ResponseCode` values map to one
  `MailError` enum. The mapping includes `ErrorServerBusy` with
  `BackOffMilliseconds`, `ErrorInvalidSyncStateData`, `ErrorItemNotFound`,
  `ErrorIrresolvableConflict` and `ErrorChangeKeyRequiredForWriteOperations`,
  plus HTTP 401/403/440/5xx.
- At most 3 requests are in flight per account by default. Back-off hints are
  honoured. `GetItem` batches up to 50 IDs.
- A failed write is **never retried automatically**. A write requires a
  `Permit` from the approval broker, and an uncertain outcome is reported to
  the user.
- Connection reuse, NTLM/Negotiate/Basic authentication, system proxy, OS
  trust store and optional per-account CA pinning live in `crates/net`, not
  in the EWS operation modules. NTLM is validated by spike R1.
- Autodiscover tries SOAP, then POX, then `autodiscover.<domain>` and SRV
  records, then manual URL entry. Spike R4 covers the target domain.
- The CLDR → Windows time-zone table is generated at build time.
- The `Mailbox` interface sits above EWS. A Graph backend for Exchange Online
  can be added later behind the same interface without changing the UI or
  agent tools.

### Testing

- Sanitized SOAP fixtures captured through `tools/capture` live under
  `tests/fixtures/ews/`, separate from synthetic error fixtures.
- `wiremock` covers HTTP behaviour; `tools/mock-exchange` covers full user
  scenarios including NTLM test mode, throttling, session expiry and
  change-key conflicts.
- Snapshot tests (`insta`) cover envelope building, parsing, error mapping and
  the time-zone table.

## Consequences

**Positive**

- The parser accepts only the elements the product knows about, which limits
  the impact of malformed or hostile responses.
- No generated WSDL bindings bring in a large, opaque dependency or types
  that are hard to audit.
- Errors, throttling and write safety are explicit product behaviour, not
  library defaults.
- The same `Mailbox` boundary supports a future Graph backend.

**Negative**

- Each new operation needs a builder, parser, limits and fixtures. This is
  deliberate but real maintenance work.
- Exchange schema quirks must be handled by us; there is no generated type
  safety net.
- EWS itself has a finite life in Exchange Online. The Graph backend is a
  later cost, not avoided by this ADR.
- XML parsing is security-sensitive; the allowlist and size caps must be
  tested and kept current.

**Follow-ups**

- Keep `tools/capture` output sanitized and allowlisted; never commit a raw
  mailbox dump.
- Add a contract test for every operation before wiring it into a UI flow.
- Record any server-version difference in a fixture and a note next to the
  operation module.

## Alternatives considered

- **Generated bindings from the EWS WSDL.** Rejected: the generated surface is
  large, version-sensitive and hard to audit for allowlisted parsing. It also
  tends to expose schema types directly to callers.
- **A third-party Rust EWS crate.** Rejected for v1: the available crates are
  thin, unevenly maintained and still need our authentication, throttling and
  error policy. Owning the small set of operations we need is safer.
- **Reuse the extension's OWA JSON API.** Rejected for the desktop app: it
  depends on a browser session and OWA internals, while the product needs its
  own authenticated connection and offline sync.
- **Graph only.** Rejected for the first target: the on-premises server does
  not offer Graph. A Graph backend remains a later addition.

## References

- [PLAN-platform.md §2 — what we keep from the extension](../../PLAN-platform.md#2-what-we-keep-from-the-extension)
- [PLAN-platform.md §6 — Exchange integration](../../PLAN-platform.md#6-exchange-integration-ews)
- [PLAN-platform.md §12 — testing strategy](../../PLAN-platform.md#12-testing-strategy)
- [docs/platform-validation.md](../platform-validation.md)
- [ADR 0003 — Rust core](0003-rust-core.md)
