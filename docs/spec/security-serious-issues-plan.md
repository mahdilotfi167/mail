# Spec: stop crafted emails from freezing or crashing the app, and remove unused webview permissions

Status: proposal, not started. Written to be split between coding agents.

Scope: the mail splitter (`crates/sanitize`), the body fetch path (`crates/app-runtime`,
`crates/store`), the mail renderer and error handling (`apps/desktop/ui`) and the Tauri
capability file (`apps/desktop/src-tauri`).

Goal: nobody can make the app freeze, crash or blank by putting special structure or characters in
an email they send. The webview holds no permission the app does not use.

Lower-severity findings from the same audit are in
[security-remaining-issues-plan.md](security-remaining-issues-plan.md).

---

## 1. What is true today (measured, not assumed)

All timings are from throw-away probe tests that I wrote, ran and deleted. "Debug" is the dev build.
"Release" is `cargo test --release`. Stack size is the 2 MB default of a worker thread, because the
app sets no other size (`grep stack_size` finds nothing).

| # | Finding | Evidence | Where |
|---|---|---|---|
| S1 | **The quote splitter slows down with the square of the nesting depth.** | Debug: 200 nested `<div>` = 0.4 s, 600 = 6.6 s, 1,000 = 25 s, 1,500 = 79 s. Release: 400 = 0.2 s, 800 = 1.1 s, 1,600 = 7.2 s, 3,200 = 50 s. A 12 KB email is enough in debug. | `crates/sanitize/src/quote.rs` |
| S2 | **The same code overflows the stack and aborts the whole process.** | Release, 2 MB stack: 20,000 nested `<b>` around a quote marker prints "thread has overflowed its stack" and aborts. 5,000 is fine. The same nesting with no quote marker (100,000 tags) takes 0.2 s, so the older sanitizer path is not the cause. | `quote.rs` |
| S3 | **A leading header inside deep nesting is also very slow.** | Release: 5,000 nested `<span>` before a forwarded header = 6.3 s, 20,000 (260 KB) = 107 s. | `quote.rs` |
| S4 | **The work runs while the one mailbox lock is held.** Every other request waits. | `ensure_body` is called inside `self.mailbox.lock()` when opening a message, a conversation, and for the agent. | `crates/app-runtime/src/lib.rs` (around lines 323, 725 to 740, 828) |
| S5 | **The webview pipeline freezes, then throws, on the same kind of input.** | `prepareMail`: 2,000 nested `<div>` = 1.2 s. 20,000 nested `<div>` (220 KB) = 36.6 s, then `TypeError: a node selected for removal could not be detached ... refusing to sanitize in place` from DOMPurify. 5,000 nested styled `<span>` (175 KB) = 3.6 s, then the same error. | `ui/src/components/mail/content/pipeline.ts`, `sanitize.ts` |
| S6 | **That throw happens during render and nothing catches it.** `prepareMail` runs inside `useMemo` while rendering, and there is no error boundary anywhere in `ui/src`. React unmounts the whole tree on an uncaught render error. I reproduced the throw. I did **not** reproduce the blank screen in the running app. | `ui/src/components/mail/content/mail-content.tsx` lines 98 to 101; `grep ErrorBoundary` finds nothing | |
| S7 | **Plain-text mail makes the link finder take quadratic time.** | The address pattern on `a.a.a.…` with no `@`: 40,000 chars = 0.65 s, 100,000 = 4.1 s, 200,000 = 16.8 s. There is no size cap in `textToHtml`. A pattern with one long word is fast (1 MB in 2 ms), so the slow case is many short dotted words. | `ui/src/components/mail/content/plain-text.ts` lines 3 to 4 |
| S8 | **The webview holds two opener permissions that the app does not use.** The app opens links and files through its own Rust commands, which check the input. The plugin commands have no scope entries, so they deny by default today. One future scope line would let any script in the webview open any URL or file with none of those checks. | `capabilities/main.json` lines 9 and 10. `grep plugin-opener plugin-dialog` finds no use in `ui/src`. | |

### How I think S1 and S2 happen (from reading the code, not profiled)
- `split_node` and `split_children` call `subtree_contains` on every level. Each call walks the
  whole subtree below it, so the cost is depth times size. That fits S1 and S3.
- `split_node` and `is_blank` call themselves once per nesting level. That fits S2.
- **The first task is to confirm this with a profile or a bisect, not to trust this paragraph.**

### What real mail looks like (so the limits are safe)
I measured the 1,414 HTML messages in the local mailbox dump.

| Measure | median | 99th percentile | maximum |
|---|---|---|---|
| Nesting depth | 6 | 40 | 43 |
| Elements | 35 | 859 | 2,209 |
| HTML size | 2.1 KB | 63 KB | 257 KB |

An attack needs about 100 times these numbers.

---

## 2. Decisions

1. **Limits first, not a bigger stack.** A stack overflow cannot be caught, so a larger stack only
   moves the cliff. Reject hostile shapes before the recursive code sees them.
2. **Over the limit, show plain text and say so.** The message is not dropped. Its text is kept,
   its formatting is not, and a small banner tells the reader why.
3. **Two layers.** Rust flattens oversized or too-deep HTML before storing it, so the stored body is
   safe for every reader. The webview also guards itself and has an error boundary, in case Rust
   is bypassed or a different input breaks it.
4. **Starting limits** (to tune in task 1.5, always at least 2 times the real maximum above):

   | Limit | Value | Real maximum |
   |---|---|---|
   | Nesting depth | 128 | 43 |
   | Elements | 10,000 | 2,209 |
   | HTML size for the splitter | 512 KB | 257 KB |
   | Plain-text size for link finding | 100,000 chars | not measured |

5. **Remove the opener and dialog permissions from the main window.** The dialog permissions are
   also unused from the webview (Rust calls the dialog itself), but task 3.1 proves it before they
   go.

---

## 3. Phase 1: native side (`crates/sanitize`, `crates/app-runtime`, `crates/store`)

### 1.1 Profile and confirm the cause
Write a release-mode benchmark for depth 400, 800 and 1,600, and for the S3 shape. Check that time
grows with the square of depth, and name the functions. Keep the benchmark as an ignored test.

### 1.2 Measure the shape once, iteratively
Add `fn shape(input: &str) -> Shape { depth, elements, bytes }` in `crates/sanitize/src/dom.rs`.
It parses once with html5ever (which does not recurse) and walks the tree with an explicit stack,
so the check itself cannot overflow.

### 1.3 Flatten over-limit input
In `sanitize_html` and `sanitize_mail`, when the shape is over a limit:
- render the text with the existing iterative `html_to_plain_text`;
- turn it into paragraphs with the existing `text_to_paragraphs`;
- skip the split, the forwarded-header strip and nested quotes;
- return `simplified: true` in `MailContentParts`.

Store `simplified` in `parts_json` and send it as `MailContent.simplified` to the UI.

### 1.4 Remove the quadratic cost for input under the limits
Replace the per-level `subtree_contains` with an ancestor set built once from the marker upward
(walk parent pointers, store the pointers). `split_node` then costs the depth, not depth times size.
Make `is_blank` and `split_node` iterative, or keep them recursive and rely on the depth limit of
128. Choose one and write the reason in a comment.

### 1.5 Performance budget test
For each probe shape (nested block, nested inline, leading header in nesting, many siblings), build
the largest input the limits allow. Assert that `sanitize_mail` finishes within a generous ceiling
(release 1 s, debug 15 s) and does not abort. If it does not, lower the limits. Do not raise the
ceiling.

### 1.6 Re-sanitize stored bodies
Raise `CURRENT_BODY_VERSION` in `crates/store/src/lib.rs` (4 to 5) so old bodies are rebuilt with
the limits applied on next open.

### 1.7 Do not hold the lock while sanitizing
`fetch_details` fetches over the network, then sanitizes. Run the sanitize step on
`tokio::task::spawn_blocking` with a 4 MB stack (`std::thread::Builder::stack_size`) and release the
mailbox lock before it starts. This is a safety net. Task 1.3 is the real fix. If this change turns
out to need the broader lock rework described in
[mail-sync-and-notifications-plan.md](mail-sync-and-notifications-plan.md) (section 3.1), do only
the part that fits here and leave a note.

---

## 4. Phase 2: webview (`apps/desktop/ui`)

### 2.1 Guard `prepareMail`
Before DOMPurify, scan the string linearly and count tags and nesting with the same limits as
Rust (mirror them in one shared constants file). Over the limit, skip rich rendering and use the
plain-text path. Wrap the whole function in `try/catch` and use the plain-text path on any error.

### 2.2 Error boundary
- Add `MailErrorBoundary` around `MailContent` in `message-card.tsx` and `quoted-history.tsx`. Its
  fallback shows `content.text` as plain paragraphs and a one-line notice.
- Add one boundary at the root of the app so any other render error shows an error screen with a
  "Reload" button, not a blank window.

### 2.3 "Simplified" banner
When `content.simplified` is true, or the webview fell back, show a quiet inline notice above the
content: "This message was too complex to show with its formatting. Showing plain text." Add the
Persian string to `dictionary.ts`.

### 2.4 Fix the plain-text link finder
- Replace the address regex with a linear scan: find each `@`, then expand left and right with
  fixed caps (64 characters local part, 255 domain).
- Cap link finding at 100,000 characters. Past that, only escape and add line breaks.

---

## 5. Phase 3: permissions (`apps/desktop/src-tauri/capabilities/main.json`)

### 3.1 Prove the permissions are unused
Remove `opener:allow-open-url`, `opener:allow-open-path`, `dialog:allow-save` and
`dialog:allow-open`. Build, then run the native smoke test (`apps/desktop/scripts/native-smoke.sh`)
and check by hand: open a link, open an attachment, save an attachment, save all. Rust calls
`app.opener()` and `app.dialog()` directly, so none of these should need the permission. If one
does, put back only that one and write why.

### 3.2 Keep it that way
Add `apps/desktop/scripts/check-capabilities.mjs` in the style of the existing
`check-no-devtools.mjs`. It fails when any window's capability grants an `opener:`, `shell:`,
`fs:` or `http:` permission, and it is run by the UI `check` script and by CI.

---

## 6. Tests

| Area | Test |
|---|---|
| `sanitize` | Over-limit nested block, nested inline (20,000 `<b>`), leading header in nesting, and many siblings all return in time with `simplified = true` and with the text kept. |
| `sanitize` | Normal mail (the existing fixtures and the Outlook, OWA and Gmail shapes) is unchanged and `simplified = false`. |
| `sanitize` | Largest input under the limit passes the performance budget (task 1.5). |
| `sanitize` | `shape` itself does not overflow on 1,000,000 nested tags. |
| `app-runtime` | `simplified` survives storage and reaches `MailContent`. |
| `store` | Raising the body version re-fetches. |
| UI | `prepareMail` on 20,000 nested `<div>` returns plain text and does not throw. |
| UI | A throw inside rendering shows the boundary fallback, and the rest of the window stays up. |
| UI | Plain text of 200,000 `a.a.a.` characters renders in under 1 s. Real addresses and links in normal text are still found. |
| Config | `check-capabilities.mjs` fails on a capability with `opener:allow-open-url` and passes on the fixed file. |

Run the usual gates: `cargo test --locked --workspace -- --test-threads=1`, UI typecheck, UI tests,
then a debug build and relaunch.

---

## 7. Order and size

| Order | Work | Size | Why this order |
|---|---|---|---|
| 1 | 1.1 to 1.3, 1.6 | S | Stops the freeze and the crash. This is the whole urgent fix. |
| 2 | 2.1, 2.2 | S | Stops the blank screen and the webview freeze. |
| 3 | 3.1, 3.2 | XS | Independent and quick. |
| 4 | 1.4, 1.5, 1.7, 2.3, 2.4 | M | Removes the remaining slowness and polishes the notice. |

Phases 1 and 3 do not touch the same files and can be done in parallel.

---

## 8. Risks and what I did not verify

- **The limits could flatten a legitimate message.** The starting numbers are at least 2 times the
  largest real message I could find, but my sample is one mailbox. The banner makes it visible,
  and the "simplified" count should be logged locally so it can be tuned.
- **Timings are from a developer machine** with one CPU and a memory cap, in a test harness. Real
  hardware will differ. The shape of the growth is the evidence, not the exact seconds.
- **I did not run a hostile email end to end through the app window.** I tested the Rust splitter
  and the webview pipeline separately. The webview test fed it raw HTML, not the Rust output. The
  Rust sanitizer keeps nested inline tags, so I expect the webview path to be reachable, but
  confirm it in task 2.1's test using the real Rust output.
- **I did not bisect which function overflows the stack.** Task 1.1 does.
- **Opener permission removal is untested on Windows and macOS.** Check the same four actions there
  before shipping.
