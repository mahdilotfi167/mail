# Spec: remaining security and hardening issues

Status: proposal, not started. Written to be split between coding agents.

Scope: attachments and the remote-image proxy (`apps/desktop/src-tauri/src/commands/attachments.rs`,
`crates/app-runtime/src/{attachments,presentation}.rs`), display of names and subjects
(`apps/desktop/ui`), CI and repository hygiene (`.github`, git).

These are the findings from the same audit as
[security-serious-issues-plan.md](security-serious-issues-plan.md) that were below the bar for
"serious", plus two things I found while writing these plans. Do the serious plan first. Nothing
here blocks it.

---

## 0. Corrections to my audit summary

I got three things wrong or incomplete in the audit message. They are fixed here.

1. **The executable warning can be bypassed with a trailing dot (R1).** I said that a look-alike
   name such as `invoice_<RLO>fdp.exe` still triggers the warning, which is true. I did not test
   other names. A name ending in a dot, such as `setup.exe.`, is **not** flagged at all, and
   unflagged files open with no confirmation. On Windows the file system drops trailing dots, so
   this likely runs the program. I measured the app's own extension function. I did not test the
   Windows behaviour, because I have no Windows machine here. **If Windows is a supported target,
   promote R1 to the serious plan.**
2. **The leftover test file is mine, not another author's.** I said `crates/sanitize/tests/zz_poc.rs`
   had an edit I didn't make. The extra lines in the working tree are the probe variants I wrote
   during the audit. What I don't know is how the file came back after I deleted it. It was
   committed in `a38c463` ("fix: ui issues") and was restored in the working tree. It is a normal
   `#[test]` with no `#[ignore]` that calls `env::var("V").unwrap()`, so **CI's
   `cargo test --workspace --all-targets` will fail on it** (R8).
3. **No Rust dependency audit runs anywhere.** I said I had not run one. I have now checked CI:
   the `cargo-deny` step only runs `if hashFiles('deny.toml') != ''`, and there is no `deny.toml`
   in the repository, so the step is silently skipped (R7).

---

## 1. Findings

Severity here means: how bad if it happens, and how easy it is to make happen. "Measured" means I
ran code. "Read" means I read the code and did not run an exploit.

| ID | Finding | Evidence | Severity |
|---|---|---|---|
| R1 | **Trailing dot hides a dangerous extension.** `file_extension("setup.exe.")` returns `None`, so `dangerous_attachment` is false, the warning dialog never shows, and "Open" runs straight away. Also `evil.exe` followed by a space is handled (trimmed), but a dot is not. | Measured on the function's logic: `evil.exe` gives `exe`, `evil.exe.` gives `None`, `evil.exe..` gives `None`. Windows behaviour: not tested. | Medium on Linux and macOS. **High on Windows.** |
| R2 | **The dangerous-type list is short.** It has 34 extensions. Microsoft's blocked list for Outlook has 133 (fetched from their support page). 99 are missing, including `.url`, `.scf`, `.xll`, `.library-ms`, `.settingcontent-ms`, `.theme`, `.chm`, `.msu`, `.cab`, `.application`, `.appref-ms`, `.appx`, `.ws`, `.wsc`, `.py`, `.pst`, `.vhd`, `.vhdx`, `.mht`. Macro Office files (`.docm`, `.xlsm`, `.pptm`) are on neither list. | Measured by comparing the two lists. | Medium |
| R3 | **A reversed-text character in a file name is kept on disk and shown.** `safe_file_name` keeps U+202E, so `invoice_<RLO>fdp.exe` is saved with the override in its name and shows in the UI as `invoice_exe.pdf`. The danger check still looks at the real name, so this is a spoofing problem, not a bypass. | Measured: the override character survives `safe_file_name`. | Low to medium |
| R4 | **The remote-image proxy reads the whole body before it checks the size.** `response.bytes()` buffers everything. The `content_length` check is skipped when the server sends no length. Only the 10 s total timeout bounds it, and reqwest's timeout covers the body. A fast server could send a few hundred MB to a few GB in that time. It only runs after the user chooses "Show pictures", and up to 20 URLs per call. | Read. Not measured. | Medium |
| R5 | **Predictable temp folder.** Opened attachments go to `<temp>/mail-agent-open`. On a shared Linux machine, another user can create that path first, as a folder or a link. The app then writes the user's attachments into a place the other user can read. | Read. Not exploited. | Low to medium (multi-user machines only) |
| R6 | **Names and subjects with direction-control characters are not isolated everywhere.** About 22 places use `bdi()`. A few do not: the reader's "more" menu label (`reader.tsx` line 348), attachment thumbnail captions and dialog titles (`attachment-list.tsx` lines 166 and 220), the attachment `aria-label`s, and reply subjects built with string concatenation (`reader.tsx` lines 193 and 194). A sender can make a subject display reversed or push text out of its place. It cannot run code. | Read. | Low |
| R7 | **No Rust dependency audit.** See section 0, item 3. | Read `ci.yml`. No `deny.toml` anywhere. | Medium (process) |
| R8 | **A broken probe test is committed and CI will fail on it.** Also, tracked files that look accidental: `.playwright-mcp/*` (4 files), `zz-before-focus.png`. | `git ls-files`, section 0 item 2. | Low (but it blocks CI) |
| R9 | **Mock-only `postMessage` uses `'*'` and the listener checks no origin.** The handler only refreshes a list and trusts nothing in the message, so the impact is nil today. It is only used when the app runs against the mock in a browser. | Read (`api/approval.ts` line 17, `approval-dialog.tsx` line 24 to 30). | Informational |

### Checked and fine (not repeated from the audit)
EWS request building escapes every email-supplied value. Search is parameterised. The approval
window cannot call mailbox commands. Approvals are bound to a hash of the exact action. `npm audit`
reports 0 vulnerabilities for production dependencies.

---

## 2. Decisions

1. **Judge a file by its normalised name, not the raw one.** Strip trailing dots and spaces,
   take the last extension and the one before it, and compare case-insensitively.
2. **Use Microsoft's list as the base.** Add the macro Office types. Keep `.sys` (it is on our list
   and not theirs). Put the list in one data file so it can be updated without code changes.
3. **Dangerous means "confirm", and a few types mean "refuse to open".** Opening is still allowed
   after the confirm for the common script and shortcut types. Saving is never blocked.
4. **Clean file names for disk and for display.** Remove direction-control and other invisible
   characters from names before saving and before showing them.
5. **Stream and cap in the proxy.** Read in chunks, stop at the cap, then check the type.
6. **A private, random temp folder** created by the OS facility for it, with owner-only access.

---

## 3. Work

### R1 and R2: the dangerous-type check (`crates/app-runtime/src/presentation.rs`)

- Write `fn normalized_extensions(name: &str) -> Vec<String>`. It removes control and
  direction-control characters, trims spaces and dots from the end, lowercases, and returns the last
  extension and, when present, the one before it (so `report.pdf.exe` is judged on `exe`).
- `dangerous_attachment` returns true if any of those is in the blocked set.
- Move the set to `crates/app-runtime/src/blocked_extensions.rs` as a sorted array with a comment
  naming the source and the date it was copied: Microsoft's "Blocked attachments in Outlook" page,
  plus `docm xlsm pptm dotm xlam sys`.
- Also compute the check on the extension from the content type: `application/x-msdownload`,
  `application/x-msdos-program`, `application/hta`, `application/x-sh`. A friendly name with a
  dangerous content type is flagged.
- Do the same check again in the Rust `open_attachment` command. It already calls
  `dangerous_attachment`, so only the function changes. The UI flag then cannot disagree with it.

**Tests**
- `setup.exe.`, `setup.exe..`, `setup.exe. `, `SETUP.EXE`, `setup.exe` followed by a tab, and a name
  with U+202E in it are all dangerous.
- `report.pdf`, `photo.jpeg`, `notes.txt` and `archive.zip` are not.
- A property test over the whole blocked set: each extension, bare and with each trailing variant,
  is flagged.
- `open_attachment` returns the error for a trailing-dot name when `confirmed_dangerous` is false.

### R3 and R6: names (`attachments.rs`, UI)

- `safe_file_name` also removes the characters in `strip_unsafe_format_chars` (already in
  `crates/sanitize`) and U+202A to U+202E, U+2066 to U+2069, and trailing dots and spaces. Windows
  also rejects reserved names (`CON`, `NUL`, `COM1` and so on), so prefix those with an underscore.
- Add `displayName(value)` in `ui/src/i18n/direction.ts`: it removes the direction-control
  characters and then isolates the result. Use it in the places listed for R6. Add a lint rule or a
  small test that fails when a JSX expression of `subject`, `from.name` or `attachment.name` is
  rendered without it, for the files under `components/mail`.
- For reply subjects, build the string, then pass the final value through the same cleaning.

**Tests**
- A name with U+202E is saved without it, and the UI shows the cleaned name.
- `CON.txt` is saved as `_CON.txt`.
- The listed UI components render a subject containing U+202E without the character in the DOM.

### R4: the proxy (`crates/app-runtime/src/attachments.rs`)

- Replace `response.bytes()` with a loop over `response.chunk()`. Stop with "too large" the moment
  the running total passes the cap, and drop the data.
- Cap the total across one call too (for example 20 MB), not only per image.
- Keep the existing guards: no redirects, pinned address, image type by content.

**Tests** (use a local test server, loopback allowed only in the test)
- A server with no `Content-Length` that streams 50 MB: the call stops near the cap and the
  process memory does not grow past it. Assert on bytes read, not on memory.
- A server that sends a valid small image: still returned.
- A server that sends a real image header and then keeps going past the cap: rejected.

### R5: temp folder (`commands/attachments.rs`)

- Create a random folder per run with `tempfile::Builder::new().prefix("mail-agent-").tempdir_in(...)`
  using the app's cache directory (`app.path().app_cache_dir()`) and not the shared temp directory.
  On Unix create it mode 0700 from the start (not chmod after).
- Open files with `create_new` so an existing link is never followed.
- Remove the folder on exit and clean old ones at startup.
- `tempfile` needs adding to `Cargo.toml`. That needs network once.

**Tests**
- The folder is not under the shared temp directory, has mode 0700 and a random name.
- A pre-existing link with the target name is not followed (Unix only).

### R7: dependency audit in CI

- Add `deny.toml` at the repository root with `[advisories]` set to fail on vulnerabilities and on
  yanked crates, and `[licenses]` and `[bans]` with the project's current choices. Run
  `cargo deny check` locally first and write down every existing finding. Do not silence a finding
  without a comment saying why and when to look again.
- The existing CI step will then start running with no workflow change. Remove the
  `if: hashFiles('deny.toml') != ''` condition once the file exists, so a deleted file fails CI.
- Add `npm audit --omit=dev --audit-level=high` to the UI job.

### R8: repository hygiene

- Delete `crates/sanitize/tests/zz_poc.rs`. If a performance probe is wanted, the serious plan
  adds a proper one (task 1.1 and 1.5).
- Delete the tracked `.playwright-mcp/*` and `zz-before-focus.png`, and add `.playwright-mcp/` and
  `zz-*` to `.gitignore`.
- Check that CI is green on a clean checkout before and after.

### R9: the mock-only message

- Post to `window.location.origin` and ignore messages whose `event.origin` is not the same. This
  is two lines. Do it for tidiness, not urgency.

---

## 4. Order and size

| Order | Work | Size |
|---|---|---|
| 1 | R8 (delete the test file; unblocks CI) | XS |
| 2 | R1, R2 (check and list) | S |
| 3 | R4 (proxy streaming) | S |
| 4 | R3, R6 (names) | S |
| 5 | R7 (`deny.toml`, may find real advisories) | S to M |
| 6 | R5 (temp folder) | S |
| 7 | R9 | XS |

R1 and R2 move to the front, ahead of everything in this plan, if Windows is a supported target.

---

## 5. Risks and what I did not verify

- **Windows behaviour of R1** is from my knowledge of how Windows handles trailing dots, not from a
  test. Test `setup.exe.` on Windows before and after the fix.
- **R2 may flag files people open daily** (`.url`, `.py`). The confirm dialog is a speed bump and
  not a block, so I think the cost is fine, but it is a product decision.
- **R4's memory growth was not measured.** The argument is that the total timeout is the only bound
  and that `bytes()` buffers. The test in R4 settles it.
- **R7 may find existing advisories** in the locked dependency tree. That work could be larger
  than the estimate. I did not run `cargo deny` because it is not installed here and the build is
  offline.
- **Items I did not look at:** the agent's model calls and local-model settings (`crates/llm`), the
  OS keychain code (`crates/secrets`), and the SQLCipher key handling. The audit covered email
  rendering and the paths that handle email-supplied values. It was not a full review of the whole
  application.
