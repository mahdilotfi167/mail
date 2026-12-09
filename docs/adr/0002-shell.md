# 0002 — Desktop shell: Tauri v2 with a Rust core, Electron as fallback

- **Status:** Accepted, conditional on spikes R1 (NTLM) and R2 (WebKitGTK rendering)
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §1, §3–§5, §10, [ADR 0003](0003-rust-core.md), [ADR 0006](0006-agent-build-vs-buy.md)

## Context

The product needs a desktop Exchange client that:

- talks to on-premises Exchange over EWS, including NTLM/Negotiate;
- keeps credentials and provider keys out of JavaScript;
- runs sync, notifications and the agent without a window;
- ships on Linux first, then Windows and macOS, with mobile later;
- renders hostile mail HTML in a sandboxed viewer and mixed Persian/English
  RTL content correctly.

The webview cannot call Exchange directly because EWS sends no CORS headers,
so networking must live outside the browser context in any design. The choice
is therefore about the shell and the language of the trusted core, not about
whether native code is involved.

## Decision

Use **Tauri v2** as the desktop shell, pinned to a tested minor version, with a
**Rust core**. The webview is UI only. It receives normalized data over
Tauri commands and Channels and never receives credentials, provider keys or
raw EWS XML.

The app uses the official Tauri plugins for updater, notifications,
deep links, single instance, window state, autostart, opener and logging. The
tray uses Tauri's built-in tray API. `tauri-specta` generates the TypeScript
command and event bindings from Rust; generated bindings are checked in and
verified in CI.

The shell must enforce the security model from PLAN-platform §8:

- a strict Content Security Policy and Tauri's isolation pattern;
- per-window capabilities, with no IPC for the mail-viewer iframe;
- no remote URL granted IPC; navigation locked to bundled content;
- mail bodies displayed in a Shadow DOM after native and webview
  sanitization, with link activation routed through native commands
  ([ADR 0008](0008-in-app-mail-rendering.md)); a sandboxed iframe without
  scripts is allowed only for "View original";
- external links opened in the system browser after confirmation;
- approvals accepted only from the dedicated approval window or sheet.

### Fallback trigger

Electron with a TypeScript core is the fallback. It is selected only when the
relevant spike can run and fails; a blocked or partial run is not a failure.
The trigger is deliberately narrow:

- **R1 — NTLM transport.** A `GetFolder(inbox)` followed by 20 `FindItem`
  calls must succeed with one NTLM handshake per kept-alive connection, both
  directly and through the user's usual proxy, and must recover after a
  server-side reset. If the first `reqwest` design fails, a lower-level
  `hyper` connection with manual NTLM handling is tried before changing the
  shell. If that also fails, switch to Electron.
- **R2 — WebKitGTK rendering.** 50 real, sanitized HTML messages plus mixed
  Persian/English threads, RTL layout, bundled fonts and the contrast tokens
  must render acceptably in native WebKitGTK compared with Chrome, including
  inside Tauri and the `mail://` scheme. CSS bugs are fixed in CSS. Only
  serious, fundamental rendering failures that cannot be fixed reopen the
  shell decision.

A switch is recorded in a new ADR. It does not silently rewrite this one. The
core contracts in [ADR 0003](0003-rust-core.md) are intended to survive a
shell change, but a TypeScript core would be a new decision, not an
implementation detail.

## Consequences

**Positive**

- Installers are small (roughly 10 MB) and idle memory is lower than a
  Chromium-based shell.
- Rust owns the authenticated HTTP connection, which is a requirement for
  NTLM connection reuse.
- Sync, the agent scheduler and background work run as Tokio tasks in the
  core, not in a webview that the OS may suspend.
- The same core is reused by the CLI, MCP server and optional relay.
- Native SSPI on Windows allows integrated login without storing a password.

**Negative**

- Three webview engines must be tested: WebKitGTK, WebView2 and WKWebView.
  Persian/RTL text and real mail HTML are the highest-risk areas.
- The team needs Rust skills, and Rust compile times are longer.
- Tauri v2 and its plugins move quickly; versions must be pinned and upgraded
  deliberately.
- WebKitGTK is the first-ship platform, so a rendering problem there has the
  largest schedule impact.

## Validation status

This ADR is conditional. Current evidence is recorded in
[docs/platform-validation.md](../platform-validation.md):

- **R1:** the read-only diagnostic exercises connection reuse and reconnects
  against a synthetic loopback server. The live HTTPS acceptance run is
  blocked by an unreachable target network. That is **not** a failed NTLM
  result and does not select Electron.
- **R2:** 67 synthetic screenshot cases were captured in Chromium and native
  WebKitGTK in a disposable Linux container; a wide table clipped in WebKitGTK
  and was fixed in the spike stylesheet. Tauri and `mail://` remain
  unverified, and the 50-real-message comparison cannot run because the
  mailbox export is absent from this checkout.

Do not describe either spike as passed until the acceptance runs above are
completed. The fallback is selected only by a genuine failure of a runnable
test.

## Alternatives considered

- **Electron with a TypeScript core.** A mature, uniform Chromium runtime and
  a familiar stack. Rejected as the default because the core would be Node
  rather than Rust, installers and memory are larger, and a Node/Bun sidecar
  is not viable on iOS. It remains the recorded fallback if R1 or R2 fails.
- **Native toolkit (Qt, GTK or Slint).** Rejected for Phase S: it discards the
  existing React/shadcn design vocabulary, slows UI delivery and still needs
  the same Rust networking core. It remains an option for a constrained
  platform if WebKitGTK proves fundamentally unsuitable.
- **Progressive web app.** Rejected: it cannot reach EWS directly, cannot own
  NTLM or the OS keychain, and cannot run the agent with no window.
- **A local HTTP server plus a browser UI.** Rejected: it adds an
  unauthenticated local attack surface, complicates packaging and does not
  solve background execution on mobile.

## References

- [PLAN-platform.md §1 — why this architecture](../../PLAN-platform.md#1-why-this-architecture)
- [PLAN-platform.md §5.3 — inside the app](../../PLAN-platform.md#53-inside-the-app)
- [PLAN-platform.md §8 — security model](../../PLAN-platform.md#8-security-model)
- [PLAN-platform.md §10 — spikes](../../PLAN-platform.md#10-spikes-before-or-alongside-phase-s)
- [docs/platform-validation.md](../platform-validation.md)
- [ADR 0003 — Rust core](0003-rust-core.md)
