# Plan: Demo media — motion graphics, product demos and GIFs for the first release

This plan produces the media for the GitHub README, release notes and social posts: a hero loop, short feature GIFs, one full walkthrough MP4, and branded motion graphics (intro, title cards, an architecture animation, an end card).

Everything is **generated from code**, so it can be regenerated when the UI changes. This document is written to be executed by a coding agent that has not seen the conversation that produced it. Section 2 lists the facts that were checked; section 12 lists the facts that were not and must be proven in M0 before dependent work starts.

> Status: the local-only media pipeline is implemented and the M0 selected paths are recorded in §12. D6 keeps existing UI behavior; D8 is not cleared, so final captures, README promotion and publication are blocked (§10).
> Scope: the **desktop app** only (`apps/desktop/ui`, browser mock). The Chrome extension (`legacy/extension`) is being removed and must not appear in any media.

---

## 1. Goals and non-goals

**Goals**
- A hero GIF (6–10 s, looping) and three required feature GIFs for the README, with at most one optional fourth feature GIF. Default to only the required media.
- One 45–60 s walkthrough MP4 for the release page and social posts.
- Branded motion graphics that reuse the app's own tokens and bundled fonts, so regenerating picks up design changes.
- One command regenerates everything (`npm run demo:all`). One scene regenerates alone (`npm run demo -- <scene-id>`).
- Repeatable output: the same scene file and the same mock data produce visually equivalent video (see §5.5 for what "equivalent" means).
- Every claim in the media is true of the current code (§9).

**Non-goals (v1)**
- Recording the native Tauri window. The browser mock is the capture surface.
- Voice-over and music. Captions carry the story.
- Persian captions or Persian narration (decision D5). The Persian **UI** still appears in one scene, because it is a product feature.
- Mobile mockups.
- Automating release uploads or changing the release workflow. The existing workflow builds and uploads unsigned workflow artifacts; it does not publish a GitHub Release.
- Changing product behaviour, except the two small, separately committed items in §6.

---

## 2. Source and tooling snapshot (2026-12-11)

Repo behavior below was read from source unless marked as a runtime result. The host tooling and published versions are a point-in-time snapshot, not minimum requirements; confirm the actual host and chosen pins in M0. If a fact turns out wrong during implementation, fix this file.

### 2.1 Tooling on the dev machine
- `ffmpeg` 6.1.1 with `libx264`, `libx265`, `libvpx-vp9`, and the `palettegen`, `paletteuse`, `tile`, `xfade` filters. `ffprobe` is present. `gifski` and `gifsicle` are **not** installed; they are not needed.
- Google Chrome 149 at `/usr/bin/google-chrome`. Node 24.20 (the repo requires ≥ 22.12). Docker is present.
- The installed Playwright 1.65.2 browser manifest pins Chromium revision **1255** (`159.0.8154.6`); the matching cache entries are present. A cached binary is not proof that it can launch on this host (S4).
- The repo pins exact versions (`.npmrc`: `save-exact=true`). The desktop UI pins `@playwright/test` **1.65.2**, and the root lockfile resolves Playwright **1.65.2**. React in the app is 19.3.1.
- Latest published versions seen on npm today: Remotion packages **4.0.549** (`remotion`, `@remotion/cli`, `@remotion/bundler`, `@remotion/renderer`, `@remotion/media`, `@remotion/transitions`, `@remotion/motion-blur`, `@remotion/fonts`, `@remotion/layout-utils`), `tsx` 4.23.15, `zod` 4.6.7.
- Root `package.json` workspaces are `apps/desktop/ui` and `legacy/extension` only. `tools/*` packages (for example `tools/spike-render`) are standalone with their own `package.json`. This tool follows that pattern.

### 2.2 The app and its mock
- Capture target: `apps/desktop/ui` (Vite 7, React 19). `?mock=1` forces the mock; with no parameter outside Tauri the mock is used anyway (`src/api/client.ts`).
- Capture from a **production build**, not `vite dev`: `build:ui` and `preview:ui` are scripts in `apps/desktop/ui`, not at the root. From the repo root, use `npm run build:ui --workspace apps/desktop/ui`; the preview script binds `127.0.0.1:4173` by default. This avoids StrictMode double effects and dev-only labels (`import.meta.env.DEV` adds text in one place). Rebuild by default; `--no-build` opts into reusing the existing `dist/`.
- **Docked agent panel needs a viewport ≥ 1440 px wide.** `app-shell.tsx` uses `max-width: 1439px` for "medium" (agent becomes an overlay) and `max-width: 1199px` for "narrow". The existing e2e uses 1500×940.
- **The agent panel is open by default** (`usePersistentBool('mailagent:agent-open:v1', true)`). `Mod+KeyJ` toggles it (`global-shortcuts.tsx`); do not press `Ctrl+J` to open an already visible panel.
- The mock generates mail relative to `2026-12-09T10:42:00Z` (`mock-data.ts`), while the UI formats and groups it relative to the browser clock (`i18n/format.ts`, `lib/message-groups.ts`). The fixture date will drift relative to the viewer unless the capture sets a consistent clock (§5.2). Do not assume a literal "3 hours ago" appears in the list; S3 checks the actual labels.
- `mock.ts` line 100 sets the approval expiry to `Date.now() + 15 min` at page load, so the countdown text depends on the browser clock.
- Seeded mail ids usable as selectors (`[data-message-id="…"]`, the same attribute `e2e/smoke.spec.ts` uses): `c-budget` (Q4 budget review, 3 messages, attachment), `c-atlas` (Persian: «به‌روزرسانی اطلس — نسخهٔ فارسی»), `c-meeting` (Atlas launch review invitation), `c-planning`, `c-invoice`, `c-security`, `c-news`. `c-draft` is in Drafts, not Inbox.
- Seeded agent threads: `thread-1` "Unread mail & budget reply" (active by default, ends with a "Waiting for your approval" card), `thread-2`, `thread-3`.

### 2.3 The agent flow in the mock
- `agent_send` (`mock.ts` ~line 416) returns the **whole** reply at once: a reasoning part ("Thought for 3 s"), one tool line ("Searched your mail · local index · 8 results"), then text. If the user text matches `/draft|reply|پاسخ|پیش‌نویس/i` the text is "I can prepare that reply. I will show the exact draft in the approval window before anything is saved." and an approval part is appended; otherwise it is the canned text "Here is what I found. The budget thread is the most relevant: Sara asks two questions and needs an answer by Thursday. The Atlas review and the Contoso invoice are the other items that need action."
- **The reply text is fixed within each of the two branches.** The mock uses the prompt to select a branch, but does not search or generate an answer (see §9).
- While sending, the footer shows **Stop**. The spinner and "Thinking…" (`agent-panel.tsx` lines 194–221, 251–252) are rendered only in the nonempty-thread branch, so after **New chat** a mock delay alone does not make that label appear. The demo can show the genuine footer state without changing the product (PO-2; see §6).
- There is no token streaming in the mock, and `DESIGN.md` §4.5 says streaming text has no per-character animation anyway. Do not fake streaming in post.
- **The user's own message is not shown while sending.** `setThread` only runs with the response, which contains both messages. Text typed into the box vanishes while the pending controls are visible. See PO-2 and D6.
- Empty-thread state (after **New chat**) shows suggestion chips. With no message open the chips are: "Summarize unread", "What needs my reply?", "What’s on my calendar today?", "Find attachments from last week". With a message open they are: "Summarize this", "Draft a reply", "Translate this email", "Find related mail".
- The reader's **Summarize** button opens the agent but neither sends a prompt nor passes a message ID to `agent_send`. The dispatched `mailagent:agent-context` event has no listener; the visible context chip comes from the current route. Do not film the button as if it produced a summary.
- Agent header model chip shows `llama3.3` (local, Ollama) by default. The model menu and Settings → AI list **OpenRouter** too, which the desktop README says the desktop app does not support (see §9). Do not open those.

### 2.4 Approval
- The **Review** button calls `openApprovalWindow()` (`api/windows.ts`). In the browser mock it runs `window.open('approval.html', 'mailagent-approval', 'popup,width=560,height=720')`. **If `window.open` returns nothing, `reviewApproval` falls back to the in-page `ApprovalDialog`** (`app-context.tsx` lines 247–250).
- The in-page dialog and the popup render the same `ApprovalSheet`: header "Approval required", warnings, To chips, Subject, Message (badge "Written by the assistant"), attachment tile, collapsible "Agent's explanation", footer with **Deny** (Esc), "Expires in mm:ss", and **Approve and save draft** (the label for `save_draft`).
- The decision buttons are disabled for ~1 s after the sheet appears (`ready` timer). Esc denies; Ctrl/⌘+Enter approves. The footer hint is hard-coded "⌘⏎" even on Linux.
- After approving in the in-page dialog the toast "Approved by you" shows, the dialog closes (when no approvals remain) and the chat card flips to "Approved by you".
- The mock's `approvalDecide` records the decision and removes the seeded approval; it does not save a draft in the mailbox (`mock.ts`). Film approval confirmation only, not a purported new Drafts entry.
- The chat card shows "Approved by you" for **any** decision because `agent-panel.tsx` line 215 only ever produces `'pending'` or `'approved'`. So **do not film Deny**: its result label would be wrong. See PO-3.
- Approval state is stored in `localStorage` key `mailagent:mock-approval-decision:v1`. A decided approval stays decided until storage is cleared. **Use a fresh browser context for every capture.**
- When the popup is used, the main window has no listener that updates the agent card after the decision (listeners exist only in `approval-dialog.tsx` while it is open, and in `approval-app.tsx`, which is the popup). This was found by reading code, not by running it. See PO-1.

### 2.5 Composer
- Press `c` (physical `KeyC`, no modifiers) or `Ctrl+N` to open the composer (`global-shortcuts.tsx`). Assert the dialog or the `Write your message…` field; `[data-composer-open]` is queried by the shortcut guard but is not set by the current composer.
- Selectors the existing e2e test uses: To field placeholder `Type a name or address` then `Enter`; Subject `getByLabel('Subject')`; body `getByPlaceholder('Write your message…')`; **Send** `getByRole('button', { name: 'Send', exact: true })`.
- `preSend` opens a warning dialog with **Send anyway** when the subject is empty, when the body mentions an attachment but none is attached, or when an external recipient is present and `warnExternal` is enabled (PO-4). Use `sara@bluteam.ir` only if cleared under D8, a non-empty subject, and no attachment-related words in the body.
- After Send the toast "Sending… Undo" appears with an **Undo** action. In `composer.tsx` the action callback only emits a "Message sent." toast; it is not evidence that Undo recalls a message. Toasts last 4.2 s and at most 3 are kept.

### 2.6 Settings, theme, language, shortcuts
- `Ctrl+Comma` navigates to `/settings/appearance`. The Appearance page has two segmented controls: Theme (**Light**, **Dark**, **System**) and Language (**English**, **Persian**); each button is a `<button aria-pressed>`.
- Presetting via `localStorage` before load works (the e2e test does it): `mailagent:settings:v1` JSON with `theme`, `language`, `density`, plus the legacy keys `mailagent:theme:v1`, `mailagent:language:v1`, `mailagent:density:v1`. `public/theme-init.js` applies `dark` class, `lang`/`dir` and density before first paint.
- The settings effect sets `html.dark`, `html[dir]` and `html[lang]` from current settings (`app/settings-context.tsx`). End-to-end mirroring, font readiness and mixed-direction rendering after a **live** switch remain unverified (S5).
- Shortcuts (`lib/shortcuts.ts`): `Mod+K` command palette, `Mod+N` / `c` new message, `Mod+Comma` settings, `Mod+Digit1..5` views. `Mod` matches Ctrl **or** Meta. The app displays `Ctrl` on Linux and ⌘ on macOS (`formatShortcut`). **Press Ctrl in captures and show "Ctrl" key badges**: Linux and Windows ship first.
- Command palette: input placeholder `Search commands, folders, people and mail`; typing text appends an "Ask AI: …" action which stores the text in `sessionStorage['mailagent:agent-prompt']` and navigates to `/agent`. From mail, the full panel mounts and reads the prompt. On an already-open `/agent` route, `navigate` does not remount it (`router.tsx`), so the mount effect cannot consume the prompt immediately. S6 tests from mail only; do not make a same-route claim.
- Account switcher: rail button `aria-label="Switch account"` opens a menu of two accounts ("Mina Lotfi", "Mina (Sales)").

### 2.7 Design assets
- Role tokens: `apps/desktop/ui/src/styles/tokens.css` (light `:root`, `.dark`, `:root:lang(fa)`, compact density). Fonts: `src/styles/fonts/` — `Inter-Variable.woff2`, `JetBrainsMono-Variable.woff2`, three `vazirmatn-*.woff2`, each with its licence file. Raw colour values live only in `tokens.css`.
- Motion language (`DESIGN.md` §4.5): durations 120/180/220 ms, easing `cubic-bezier(.2,0,0,1)` in and `cubic-bezier(.4,0,1,1)` out. Media motion should feel related (slightly slower for camera moves, same curves).
- Brand: product name "Mail Agent". App icons exist in `apps/desktop/src-tauri/icons/` (512×512 PNG). Git remote: `https://github.com/mahdilotfi167/mail`. No `LICENSE` file at the repo root today.

### 2.8 External facts (documentation read today)
- **Playwright 1.65.2 has `page.screencast`** (confirmed in the installed `types.d.ts`; see also the [current API reference](https://playwright.dev/docs/api/class-screencast)): `start({ path?, onFrame?, size?, quality?, fps? })`, `stop()`, plus `showActions`, `showChapter`, `showOverlay`. `onFrame` delivers `{ data: Buffer (JPEG), timestamp (ms since Unix epoch), viewportWidth, viewportHeight }`. `size` is an upper bound, not a resolution guarantee; `fps` applies to the `path` recording, not the callback or the number of unique frames. Use Chromium. Do not use the baked overlay methods; Remotion draws the overlays.
- `page.clock.install({ time })` installs fake timers and **time keeps flowing naturally** afterwards; `pauseAt`, `runFor`, `fastForward`, `resume` give manual control. It fakes `Date`, `setTimeout`, `setInterval`, `requestAnimationFrame`, `performance`. `setFixedTime` leaves timers running but freezes `Date.now()`, so it is not an equivalent fallback for the date-based approval countdown. See [Clock](https://playwright.dev/docs/clock).
- `page.mouse.move(x, y, { steps })` emits real intermediate `mousemove` events (hover states fire). `context.on('page')` fires for popups.
- Remotion 4.0.549 is the proposed pin. `<Video>` from `@remotion/media` is the preferred decoder; `<OffthreadVideo>` is the fallback. See [media timing](https://www.remotion.dev/docs/timing) for `trimBefore + (frame - from) * playbackRate`, and the [Video reference](https://www.remotion.dev/docs/media/video) for source duration vs. timeline duration. `calculateMetadata()` can derive duration from props. `bundle({ entryPoint, publicDir })` + `selectComposition` + `renderMedia` is the Node render path; pass `inputProps` to **both** selecting and rendering. `staticFile()` only accepts names inside the public directory. Verify the pinned APIs, local font loading, renderer browser and Linux dependencies in S7. Encode GIFs with ffmpeg.
- **GitHub media limits** ([Attaching files](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/attaching-files)): 10 MB for images and GIFs; 10 MB for videos in repositories on a free plan, 100 MB on a paid plan; supported video types `.mp4`, `.mov`, `.webm`, with **H.264 recommended** for compatibility. These are attachment limits, not limits for images committed to the repo or for release assets. The release media budgets in §5.8 are project policy.

---

## 3. Product observations found while preparing (not media work)

Report these to the owner in the final summary. Fix none of them as part of this plan except where §6 says so.

| # | Observation | Effect on media |
|---|---|---|
| PO-1 | With the popup approval window in the mock, nothing in the main window listens for the decision, so the agent card keeps saying "Waiting for your approval". Found by reading the code; not run. The native app may behave differently. | Use the in-page dialog path (D7). |
| PO-2 | The user's message disappears while sending (the thread is only set when the reply arrives). In an empty thread, the spinner and "Thinking…" label are also absent; the footer still shows **Stop**. | After New chat, test and film the actual pending control. See D6. |
| PO-3 | Denying leaves the chat card reading "Approved by you" (`agent-panel.tsx` line 215 never yields `'denied'`). | Never film Deny. |
| PO-4 | The composer hard-codes `@bluteam.ir` as the "internal" domain for the external-recipient warning (`composer.tsx` line 139). | The existing scene uses that domain to avoid the warning. If D8 requires a different domain, replan and verify the compose flow; don't change production warning policy for a clip. |
| PO-5 | The approval sheet's Approve hint is a hard-coded "⌘⏎" even on Linux. The inbox search field also hard-codes "⌘K". | Existing UI hints may appear as-is. Authored badges use Ctrl. |
| PO-6 | The composer shows an Undo action, but the callback only emits a toast; it does not use the send response to undo the operation. | Show compose/send UI feedback, not cancellation or recall. |
| PO-7 | Mock `agent_stop` returns success without cancelling a pending `agent_send`. | Assert the pending control is visible, but do not click it or demonstrate cancellation. |
| PO-8 | The reader's Summarize action opens the panel but does not submit a summary request or attach a message ID to the send payload. | Use the explicit prompt in the hero, not the reader button. |

---

## 4. Approach: capture raw, then direct in post

Playwright's own video has no cursor, no zoom and a soft encode. Polished product videos need those, so capture and presentation are two separate stages joined by a data file.

```
scene.ts ──▶ capture (Playwright, Chrome) ──▶ raw.mp4        clean frames, constant 30 fps, no cursor
                                          └─▶ events.json    pointer path, clicks, typing, keys, element boxes, cues
                                                       │
                       timeline.ts (pure, unit-tested) ◀┘  → timeline.json: speed segments, camera keyframes, captions
                                                       │
                         Remotion composition  ◀───────┘  video + camera + cursor + overlays + cards
                                  │
                                  ▼
                      master.mp4 (H.264)  ──ffmpeg──▶  GIF / WebM / poster / contact sheet
```

**Why the camera is a post-production transform.** Zooms can be re-aimed and retimed without re-recording. Request DSF 2 and measure the actual decoded capture; a 1440×900 CSS viewport only yields a 2880×1800 source if the capture backend preserves that resolution.

**Sharp-zoom budget.** If the layout fits the window at `fitScale` output pixels per CSS pixel, and the decoded source has `sourceScale` pixels per CSS pixel (the smaller ratio across the two axes), avoid upscaling beyond `fitScale × z ≤ sourceScale`. The post zoom cap is `min(1.8, sourceScale / fitScale)`. For DSF‑2 pixels at `fitScale ≈ 1.06`, the cap is 1.8. If the measured source cannot support even the base view at 1×, use a validated alternative layout/capture path instead of claiming native sharpness. S1 and M2 must check actual glyph legibility; this formula is not a quality guarantee.

**README legibility.** GitHub renders README images at roughly 830–900 px wide (estimate; check in M5). A full 1440-px window at that width shrinks 14-px UI text to about 8 px. So **GIFs must live mostly in zoomed shots**, with full-window establishing shots kept short (≤ 1.5 s). The GIF layout is "bleed" (the window fills the frame, no background margin) so no pixels are wasted on a backdrop.

**Why Remotion for post.** Scenes are React and can import the app's tokens and fonts; the camera is a plain function of the frame number. Licence: confirmed acceptable by the owner (D1).

---

## 5. Components

### 5.1 Layout

```
tools/demo-video/
├─ package.json            # standalone, own package-lock.json, exact versions, "type": "module"
├─ tsconfig.json
├─ remotion.config.ts
├─ vitest.config.ts
├─ README.md               # how to run, how to add a scene, troubleshooting
├─ scenes/                 # one file per demo (capture steps + captions)
│  ├─ hero-summarize.ts
│  ├─ compose-send.ts
│  ├─ approval.ts
│  ├─ appearance-rtl-dark.ts
│  ├─ palette-ask.ts        # stretch, gated by S6
│  └─ accounts.ts           # stretch
├─ src/
│  ├─ capture/
│  │  ├─ session.ts         # preview server, browser launch, context options, clock, frame capture
│  │  ├─ director.ts        # d.click / d.type / d.press / d.hover / d.cue / d.camera / d.wait
│  │  ├─ pointer.ts         # eased Bézier path generator (pure, seeded)
│  │  ├─ typing.ts          # per-character delay generator (pure, seeded)
│  │  ├─ frames.ts          # JPEG frames + timestamps → constant-fps mp4 via ffmpeg
│  │  └─ events.ts          # zod schema for events.json
│  ├─ timeline/
│  │  ├─ build.ts           # events + scene captions → timeline.json
│  │  ├─ camera.ts          # keyframes: zoom, pan, hold, release (pure)
│  │  ├─ speed.ts           # idle compression into constant-rate segments (pure)
│  │  └─ map-time.ts        # source ms → output frame (pure)
│  ├─ remotion/
│  │  ├─ index.ts, Root.tsx # registers compositions
│  │  ├─ theme.ts           # imports the app's tokens.css, loads fonts (see §5.6)
│  │  ├─ compositions/      # Demo (framed + bleed), Intro, FeatureTitle, Architecture, EndCard, Walkthrough
│  │  └─ components/        # Camera, Cursor, Ripple, KeyBadge, Caption, WindowFrame, Backdrop
│  └─ render/
│     ├─ render.ts          # bundle once, renderMedia per composition
│     ├─ encode.ts          # ffmpeg: master → gif/webm/poster
│     ├─ check.ts           # ffprobe + size budgets + blank-frame check
│     └─ contact-sheet.ts   # tiled frames + close-ups per cue
├─ public/                  # generated and ignored: clips/ (raw MP4s), fonts/, brand/
└─ .work/                   # git-ignored intermediates (frames, logs, capture manifests)
```

Outputs: `docs/media/` (committed: GIFs, posters, stills) and GitHub release assets (MP4s). Ensure the root `.gitignore` covers `/tools/demo-video/.work/`, `/tools/demo-video/public/clips/`, and generated bundled assets such as `/tools/demo-video/public/fonts/`; the existing generic rule covers `node_modules/`.

Do **not** add this package to the root `workspaces`. Root `npm ci` installs the app dependencies; a second `npm ci` inside `tools/demo-video` installs the optional media dependencies. Resolve the repo root from the tool's location, not the caller's working directory.

### 5.2 Capture session (`src/capture/session.ts`)

1. Build and serve the app: build once per batch (§2.2); skip the build with `--no-build` only when `dist/` exists. Start a loopback-only preview owned by the run, use strict port binding (or an explicitly allocated free port), and fail rather than connecting to a pre-existing server. Wait for the owned preview to respond. Close it in `finally` and on SIGINT/SIGTERM; verify its process and listening socket are gone without killing unrelated servers.
2. Launch Chromium via the standalone tool's direct `playwright` **1.65.2** dependency. Start S4 with the project machine's headless `channel: 'chrome'` path and check bundled Chromium as the reproducible alternative. Select one proven capture browser for all release scenes; re-run timing and legibility gates if it changes.
3. Fresh context per capture: `viewport` (default **1440×900**; overrides for bleed scenes must remain 16:10 and ≥1440 px wide), `deviceScaleFactor: 2`, `locale: 'en-US'`, `timezoneId: 'UTC'`, `colorScheme: 'light'`, `reducedMotion: 'no-preference'`.
4. `page.clock.install({ time: new Date('2026-12-09T10:45:00Z') })` before navigation. Time then flows normally. S3 verifies the representative labels and date groups for that UTC start time.
5. Init scripts (via `context.addInitScript`, scoped to the preview origin): the scene's `localStorage` presets (§2.6), `mailagent:mock-agent-delay-ms` (§6), and, for scenes that film approval, `window.open = () => null` so the in-page dialog is used (D7, PO-1).
6. Open `/?mock=1#/mail/f-inbox` at the owned preview origin. Before recording, wait for the intended inbox layout, the scene's localized ready locator, and `document.fonts.ready`. Confirm the mock is active; run without a real mailbox, provider, credentials, or persistent browser profile. Block/report unexpected non-preview network traffic so a change in the app cannot pull remote content into a capture.
7. Start `page.screencast.start({ onFrame, size: { width: 2880, height: 1800 }, quality: 95 })` (maximum sizes follow the viewport × DSF). Measure the decoded JPEG dimensions, not the callback's viewport metadata, and record those dimensions alongside the CSS viewport and DPR. Record each JPEG with its presentation timestamp, independent of the fake page clock. `frames.ts` resamples to **constant 30 fps** H.264 (`yuv420p`, CRF ≤ 14, `-g 30`): at each output time select the latest available source frame at or before that time; hold through static spans and through an explicit end timestamp. Wait for the first usable frame before scene actions; verify frame count/duration for sparse input and for the final hold.
8. Use a monotonic Node clock for events and an epoch anchor to align it to browser presentation timestamps. In S1 compare logged marker actions to the first frames that show their visual changes; callback arrival latency is diagnostic, not the clock offset. If calibration is needed, use disposable start/end markers outside the exported content and verify the residual error after alignment. Normalize events to the same start as the raw clip.
9. On finish, stop the screencast and drain pending writes, then close the context. Put `raw.mp4` in `public/clips/<scene-id>/`; keep `events.json`, `capture.json` and source-frame diagnostics in `.work/<scene-id>/`. Record the build hash, seed, clock start, browser executable/version, Playwright and ffmpeg versions, capture settings and owned preview port. The renderer only receives raw media and normalized presentation props, not capture logs.

**Spike S1 decides this stage's final design** (see §12). A 60 fps `path` encode may duplicate frames; it is not evidence that motion was captured at 60 fps. Any fallback must meet measured sharpness and sync checks. If DOM zoom changes layout or target coordinates, treat it as a different capture path and revalidate the scene and overlays.

### 5.3 Director (`src/capture/director.ts`)

Scenes call a small API instead of raw Playwright. Each call performs the action **and** logs it.

```ts
export default defineScene({
  id: 'hero-summarize',
  viewport: { width: 1440, height: 900 },
  presets: {},                                   // localStorage presets, e.g. dark/fa
  agentDelayMs: 1400,
  async run(d) {
    const assistant = d.page.getByRole('complementary', { name: 'Assistant' });
    await d.cue('ready');
    await d.click(assistant.getByRole('button', { name: 'New chat', exact: true }));
    await d.cue('empty', assistant.getByRole('heading', { name: 'Ask about your mail' }));
    await d.type(assistant.getByPlaceholder('Ask about your mail…'), 'Summarize unread');
    await d.click(assistant.getByRole('button', { name: 'Send', exact: true }));
    await d.waitIdle('pending', assistant.getByRole('button', { name: 'Stop', exact: true }));
    await d.cue('answer', assistant.getByText(/budget thread is the most relevant/));
    await d.click(d.page.locator('[data-message-id="c-budget"]'));
  },
  captions: [ { at: 'ready', text: 'Ask your mail', ms: 2200 }, /* … */ ],
});
```

- **Pointer.** Headless Chrome shows no cursor. Generate an eased Bézier path (seeded jitter and slight overshoot); send and timestamp each point using `page.mouse.move` so hover states fire for real. Aim for ~60 Hz without assuming round-trip timings; log actual dispatch times. Scroll into view before measuring a stable box; then use a coordinate click after verifying the point hits the target or its descendant. Do not let a locator auto-scroll after recording the box. Verify focus before typing.
- **Cursor shape.** While moving and at each click, the director samples `getComputedStyle(document.elementFromPoint(x, y)).cursor` and logs `default | pointer | text`. Remotion draws the matching sprite (arrow, hand, I-beam). Nothing is guessed from element type.
- **Typing.** Type one character at a time with seeded variable delay (about 55–95 ms, longer after spaces and punctuation). Give the same seed predictable pacing, and log the actual start/end rather than scheduled times. Preflight each scene's typing and required holds against its target. Record physical shortcut events separately so Remotion can show key badges.
- **Selectors.** Roles, labels, placeholders, and `data-message-id`, as `e2e/smoke.spec.ts` does. Never CSS class names.
- **Cues and idle.** `d.cue(name, locatorOrBox?)` marks a moment and optionally a region. For `d.waitIdle(reason, locator)`, first assert the state is visible, then wait for it to disappear; log that visible interval as compressible. In an empty chat use the visible **Stop** button (§2.3); separately assert the next expected UI state. An authored `d.wait(ms)` is a visible hold, not an idle interval.
- **Camera hints.** `d.camera(locatorOrBox, { zoom?, hold? })` sets an explicit target; otherwise the camera aims at the box of the element being clicked or typed into, expanded by 80 CSS px and padded to a region (for example the whole agent panel while typing in it).
- **Events** (`events.json`, validated by zod): versioned envelope with scene ID, seed, viewport, clip duration and events: `{ t, kind: 'move', x, y, cursor }`, `{ t, kind: 'click', x, y, box }`, `{ t, kind: 'type', box, text, tEnd }`, `{ t, kind: 'key', combo }`, `{ t, kind: 'cue', name, box? }`, `{ t, kind: 'camera', box, zoom?, holdMs? }`, `{ t, kind: 'idle', reason, tEnd }`. Coordinates and boxes are CSS pixels; `t` and `tEnd` are milliseconds relative to the normalized raw clip start. Reject missing or duplicate referenced cues and out-of-range events.
- A scene's total real duration must be logged; fail the capture loudly with the scene id and step name if any wait exceeds 10 s.

### 5.4 Timeline (`src/timeline/`) — pure functions, unit-tested

- **`speed.ts`** turns the log into contiguous, half-open segments on the 30-fps source grid. Store integer source and output frame boundaries and the effective `rate = sourceFrameCount / outputFrameCount`; derive all four bounds once. Outside explicitly marked compressible spans keep 1×. Keep at least 0.8 s of the observed pending span when available, and never exceed 4×. Protect authored holds and visible state changes from compression.
- **`map-time.ts`** uses that same segment table to map event timestamps to output frames. Quantize once at the overlay boundary, define end-of-clip behavior, and ensure the first output frame of a new segment selects its first source frame. Verify exact boundaries, final duration, no output gaps or overlaps, and that cursor/click and content agree across a speed change.
- **`camera.ts`** turns click/type/camera-hint targets into keyframes:
  - fit the viewport into the layout's window first. The sharpness cap is per layout and based on measured source pixels (§4). Aim to fill 55% of the visible width or height with the padded target, taking the smaller axis scale. Clamp the requested zoom so that the padded target still fits when possible; allow an establishing shot at 1×, even if a normal focus would prefer at least 1.25×. No stretching;
  - schedule easing in output time: lead in about 450 ms, hold through the action, release over about 600 ms. Targets less than 1.2 s apart pan or merge rather than releasing and immediately re-zooming;
  - clamp the crop on every evaluated frame, including between keyframes. Use one CSS-to-output coordinate mapping for the clip and every pointer sample, with overlays clipped to the window;
  - easing `Easing.bezier(0.2, 0, 0, 1)`;
  - **Invariants to unit-test:** `z ≤ zoomCap`; crop within bounds; keyframes monotonic in time; no two zoom keyframes closer than 200 ms.
- **`build.ts`** writes `.work/<scene-id>/timeline.json` (segments, camera keyframes, cursor samples, key badges and captions mapped to output time). The renderer validates it and passes it as composition props.

### 5.5 Determinism

"Equivalent" means: same layout, text (except flowing clock digits), visible action order, camera targets and captions, and final duration within ±100 ms. It does **not** mean byte-identical. In M1 compare normalized cue/action order, key names, input text and target boxes across two captures, and report raw timing differences. In M2 compare mapped cue timing, total duration and contact sheets. Use explicit holds and tune compression if machine load makes timing inconsistent; comparing only the JSON structure is not enough.
- Fixed viewport, DSF, locale, timezone, fresh context, fixed clock start (§5.2), seeded pointer and typing jitter, bundled fonts (no system fonts).
- Only the synthetic mock data is ever on screen.

### 5.6 Post-production (`src/remotion/`)

- **Setup.** Start M0 with the snapshot pins, not whatever is newest at install time. Pin `remotion`, `@remotion/cli`, `@remotion/bundler`, `@remotion/renderer`, `@remotion/media`, `@remotion/transitions`, `@remotion/fonts` to the same exact version (proposed: 4.0.549). `@remotion/motion-blur` is optional (see below). Use matching React and React DOM pins and Playwright **1.65.2**. If the proposed versions cannot install together, record the tested replacements and why in §12 before freezing the standalone lockfile.
- **Assets sync.** Copy the app icon to `public/brand/icon.png` and the bundled fonts and licence files to `public/fonts/`. Reuse the family names and weight ranges in `apps/desktop/ui/src/styles/fonts.css`; if Vazirmatn is used in post overlays, preserve the three `unicode-range` declarations rather than registering the subsets as interchangeable faces. Use local assets only and wait for the fonts before rendering. Colours come from the app's `tokens.css`: import it (or inject its text into a `<style>` at bundle time if the bundler does not accept the CSS import; verify in S7). **No raw hex values in this tool** except the ones inside `tokens.css`.
- **Compositions** (all 30 fps):
  | ID | Size | Purpose |
  |---|---|---|
  | `Demo-framed` | 1920×1080 | Scene video inside a window frame on a backdrop. For the MP4 walkthrough. |
  | `Demo-bleed` | 1280×800 (16:10) | Window fills the frame. For GIFs (legible, no wasted margin). |
  | `Intro`, `FeatureTitle`, `EndCard` | 1920×1080 | Motion graphics. |
  | `Architecture` | 1920×1080 | Animated diagram (§5.7). |
  | `Walkthrough` | 1920×1080 | `TransitionSeries` of shared scene components with fades. |
- **`Video`** from `@remotion/media` plays `public/clips/<id>/raw.mp4`. Place each segment in an unretimed outer sequence at `outStart` for `outEnd - outStart` frames. Set the media's `trimBefore` and source duration from `srcStart` and `srcEnd`, and apply `playbackRate` only once, on the media. Check the first and last rendered frames of adjacent segments in S7. If the selected source or retiming path fails there, try `OffthreadVideo` and repeat the same check.
- **`Camera`** applies keyframes with `scale` and `translate` CSS properties and `transform-origin: 0 0`. Optional motion blur (`@remotion/motion-blur` `Trail`/`CameraMotionBlur`) is a **stretch** in M2: it multiplies decode work. Keep it only if render time stays reasonable and the result is clearly better.
- **`Cursor`** draws a vector arrow, hand or I-beam along the logged path, with a press-scale and a ripple on click. Colours and shadow are from tokens. Project the cursor tip through the camera mapping, then draw the sprite in output space at a constant size. Test alignment at 1× and at the cap.
- **`KeyBadge`** shows pressed shortcuts for ~1.2 s near the bottom of the window, as `Ctrl` `K` caps.
- **`Caption`** is a short English sentence-case line in Inter, 1.8–2.6 s each. Default to the bottom safe area; allow top placement or a nonoverlapping cue when filming a bottom toast or approval footer. Check caption bounds against the transformed action bounds on each overlapping frame. Keep the demo disclosure clear of those regions too.
- **`WindowFrame` and `Backdrop`** (D4): neutral rounded window (radius from `--radius-sheet`), soft shadow, restrained gradient from role tokens; **no traffic-light buttons**. Apply the scene theme deliberately in post rather than allowing OS preference to change it.
- **Motion principles.** One easing family across the whole video. Camera 450–600 ms, UI-like overlays 180–220 ms. Start the camera before a captioned cue, or move the caption after the camera settles. Respect the app's motion language (`DESIGN.md` §4.5).
- **Transitions.** Use `TransitionSeries` with opaque scene surfaces and a single fade family. Reuse shared scene components, not `<Composition>` registrations, inside the walkthrough. Compute sequence offsets and total frames in a pure function. Keep title text readable during the fade rather than animating it separately inside the overlap.

### 5.7 Motion graphics content

All text and claims must pass §9. Re-read `apps/desktop/README.md`, `apps/desktop/CONTRACT.md` and the relevant implementation; use `PLAN-platform.md` §1 for context, not as evidence that planned features shipped. Keep a claim-to-source list for the intro, feature titles, diagram, captions and end card in the tool README.

- **`Intro` (≈3 s):** app icon (`public/brand/icon.png` from the desktop app), "Mail Agent", one line: *"A desktop assistant for Exchange mail."* Short fade and slide. A **Preview** pill and a visible *Synthetic mailbox · Scripted assistant* label.
- **`FeatureTitle` (≈1.5 s each):** a number or icon and a short title. Titles: *Ask your mail*, *Compose and review*, *Language and appearance*. Use *Keyboard first* only if the optional palette scene is published separately.
- **`Architecture` (≈12 s).** Label this diagram *Native desktop architecture · Exchange preview* to distinguish it from the captured browser mock. Lanes: **Desktop UI (webview)** · **Rust core** · **Exchange (EWS)** · **Local model (loopback, optional)**. Animations, each tied to a documented fact:
  1. The UI sends a command to the core ("every mailbox, calendar, agent and settings operation is forwarded to the Rust runtime"; no mailbox logic in the shell).
  2. Show the core obtaining the Exchange password from the **OS keychain**, never from the webview, before animating a mailbox **read** over EWS.
  3. Show the **optional local OpenAI-compatible model on loopback** separately from the Exchange connection.
  4. Show a proposed assistant **write** stopping at the dedicated native approval window. Only after the user approves may the diagram show the write reaching Exchange. The in-page browser mock is not evidence of this native trust boundary.
  Do **not** draw cloud providers (OpenRouter and similar). The desktop README states it does not provide cloud-provider setup. Export a still (`docs/media/architecture.png`) as well as the video.
- **`EndCard` (≈3 s):** *"Mail Agent — preview"*, the repository URL (`github.com/mahdilotfi167/mail`), and the line *"Demo uses a synthetic mailbox and a scripted assistant."*

### 5.8 Export (`src/render/`)

| Output | Spec | Destination |
|---|---|---|
| Render master | 1920×1080 framed or 1280×800 bleed, 30 fps; quality-first intermediate, not published | `.work/masters/` |
| Release MP4 | 1920×1080, 30 fps, H.264 `yuv420p`, `+faststart`, no audio | `.work/release/walkthrough.mp4`, `.work/release/architecture.mp4`, and `.work/release/<scene-id>.mp4` for each required scene |
| GIF | from `Demo-bleed`; width ≤ 1000 px; target 12–15 fps; ffmpeg two-pass `palettegen` + `paletteuse`; tune `dither` and `max_colors` per scene | `docs/media/<scene-id>.gif` for the four required scenes |
| Poster / architecture still | PNG from a predetermined master frame, not the palette-quantized GIF; diagram still shows every lane and label | `docs/media/<scene-id>.png`, `docs/media/architecture.png` |
| WebM | VP9, optional, for a future project site | optional |
| Contact sheet | tiled frames (`tile` filter) plus a close-up per cue | `.work/` only |

**Budgets** (decimal MB, checked by `check.ts`): hero GIF ≤ 4 MB, each feature GIF ≤ 3 MB, `docs/media/` total ≤ 15 MB, walkthrough MP4 ≤ 10 MB. These are project budgets, not release-upload constraints. Plan GIF and PNG sizes together; hitting every per-file ceiling can leave too little room for posters. Tune GIF output in a fixed order (frame rate within 12–15 fps, width, then palette/dither), checking glyph legibility after each change. For the release encode, start with a quality-based pass; at 57 s, 10 MB allows ~1.4 Mbps before overhead. If the walkthrough exceeds budget, use a duration-based two-pass encode with headroom and inspect text and motion again. If it is not legible, ask the owner to approve a larger release budget rather than silently degrading quality or exceeding the cap. A stretch GIF must fit the total budget without compromising required assets.

Write `.work/release/manifest.json` only after a successful batch check. Record the source revision or dirty-build status, capture/render versions and seed, and each required asset's relative path, dimensions, bytes, and type-specific metadata (frame count and duration, encode settings or poster frame). Stage outputs in `.work/` and promote only checked files. Until D8 is resolved, point all README-targeted output at `.work/`, not `docs/media/`. Keep MP4s out of git and commit reviewed README media only at release time in a dedicated commit. A local regeneration does not publish or upload anything.

---

## 6. Changes outside `tools/demo-video/` (small, separate commits)

1. **Required (D3): mock-only agent delay.** In `apps/desktop/ui/src/api/mock.ts`, at the start of `case 'agent_send'`, before mutating any thread: read `localStorage['mailagent:mock-agent-delay-ms']`; if it is a finite number > 0, await a timeout of `min(value, 10000)` ms. An absent, invalid or unreadable key keeps the existing no-delay path. Test the default and opt-in behavior with fake timers and restore storage after the test. The pending cue is **Stop** for an empty thread (§2.3); verify it in M1. Run `npm run check` in `apps/desktop/ui` (typecheck, token lint, vitest, build).
2. **Optional, only with owner approval (D6): optimistic user message** in `agent-panel.tsx`: show the user's message immediately while sending (PO-2). Make it a separate product commit with a test in `tests/user-flow.test.tsx`; recapture agent scenes if implemented after their first capture. **Default without approval:** keep the delay short (1.0–1.4 s), hold the typed prompt long enough to read, and cut promptly to the answer after showing the genuine pending state. Never add a fake user bubble in post.
3. Keep the existing working-tree `.gitignore` rules for `/tools/demo-video/.work/`, `/tools/demo-video/public/clips/`, and `/tools/demo-video/public/fonts/`. Add a rule for generated `/tools/demo-video/public/brand/` at implementation time.

Do not change any other product code. If a scene needs one more hook, add it to this list and ask the owner first.

---

## 7. Scenes

Common to all: viewport 1440×900 unless stated; Chrome; clock 2026-12-09T10:45Z; fresh context; Ctrl instead of ⌘; English UI unless stated. All durations are targets of the final video, after idle compression.

### 7.1 `hero-summarize` — GIF loop + MP4, ≈ 9 s
Story: ask for an unread summary in the scripted demo, show the sample answer, then open the budget thread it mentions.
1. Establishing shot of the inbox with the agent panel docked (≤ 1.5 s). Caption: *Ask your mail*.
2. Click the assistant's **New chat** button and wait for its empty state. The empty state shows the suggestion chips.
3. Camera zooms into the agent panel. Type **"Summarize unread"** into the textarea (placeholder `Ask about your mail…`). Click the assistant's **Send**. Do not substitute "What needs my reply?": the mock's `/reply/i` matcher would take the draft-and-approval branch instead.
4. Brief visible pending state (**Stop**, 1.4 s mock delay before compression), then the sample answer (reasoning line, scripted "Searched your mail" tool line, text). Camera on the answer. Caption: *Review a sample summary.* Do not read the fictional tool result as evidence that the mock performed a search.
5. Zoom out; click `[data-message-id="c-budget"]`; the reader opens on "Q4 budget review". Hold 1 s. For the GIF only, use a six-master-frame dissolve back to the opening inbox; include it in the loop duration and inspect two consecutive loops after encoding.
Assertions before moving on: **Stop** appears then disappears; the answer text matches `/budget thread is the most relevant/` and does not take the draft branch.

### 7.2 `compose-send` — GIF + MP4, ≈ 9 s
1. Press `c`. `Ctrl+N` is the alternative. Key badge: `C`. The composer dialog opens with To focused. Caption: *Write*.
2. Type `sara@bluteam.ir` in `Type a name or address`; press Enter (chip appears). Camera on the header fields.
3. Subject: **"Budget follow-up"**. Body (placeholder `Write your message…`): **"Hi Sara, I’ll send the sheet Thursday."** (no "attach" words). Dry-run the seeded typing plus required holds against the 9 s target; shorten fixture copy or remove slack before cutting the toast.
4. Click **Send** (exact name). Assert the composer closes and the "Sending… Undo" toast appears; hold ~1.5 s. Caption: *Send from the composer.* Do not activate Undo or claim that this capture proves undo or mail delivery (PO-6).

### 7.3 `approval` — GIF + MP4, ≈ 12 s
Preconditions: `window.open` stubbed to `null` (§5.2, D7). Keep a readable *Browser mock · In-page review* label on the review shot or integrated into the standalone demo disclosure. Native approval uses a dedicated window.
1. **New chat**; type **"Draft a reply to Sara about the budget"** (matches the mock's draft pattern); Send.
2. After the genuine pending state the assistant says it can prepare the reply, and a **Waiting for your approval — Review** card appears. Caption: *Review a proposed draft.* The content is the seeded approval fixture, not a draft generated from the prompt.
3. Click **Review**. The dialog "Approval required" opens, over a dimmed app. Camera on the sheet: warnings, recipient chips, subject, body labelled "Written by the assistant", attachment.
4. Wait until **Approve and save draft** is enabled (≈ 1 s), open **Agent's explanation**, hold. Caption: *You see the exact draft.*
5. Click **Approve and save draft**. Assert the dialog closes and "Approved by you" appears on the card; confirm the toast separately. This demonstrates the review decision in the mock, not persistence of a new draft. Do **not** film Deny (PO-3).

### 7.4 `appearance-rtl-dark` — GIF + MP4, ≈ 9 s
1. Press `Ctrl+Comma` (or use the Settings rail button if S4 requires a click); assert Settings → Appearance. Click **Dark**: the whole app switches. Caption: *Light and dark.*
2. Click **Persian**: the layout mirrors (RTL). Caption: *Persian uses a right-to-left layout.* If S5 fails, record two named takes with fresh contexts (English/light settings and Persian/dark inbox), each with its own raw clip and timeline; hard-cut the takes in one scene composition and check the combined duration. Do not depict a successful live toggle in that fallback.
3. If filming the live switch, use `Ctrl+1` (physical `Digit1`) or the Mail rail button to return to mail. In either path, assert the inbox route and `[data-message-id="c-atlas"]` before clicking. Camera on the reader header and the list row, showing mixed-direction text. Verify the Persian font is loaded before the close-up.
Do **not** open Settings → Accounts (it shows a server URL) or Settings → AI (it lists cloud providers). Appearance only.

### 7.5 `palette-ask` — stretch GIF, ≈ 7 s (only if S6 passes)
`Ctrl+K`, type **"Summarize unread"**, choose the "Ask AI: …" row with Enter, the visible agent opens and shows one scripted answer. Key badge `Ctrl K`.

### 7.6 `accounts` — stretch GIF, ≈ 6 s
Click **Switch account** in the rail and choose the approved second fixture account. Assert the selected identity and, if showing a different inbox, select that account's Inbox explicitly and verify changed rows; the switch handler does not itself navigate. Only include this if D8 covers the second account and it adds something the other scenes lack.

### 7.7 `architecture` — MP4 + PNG, ≈ 12 s
See §5.7.

### 7.8 `walkthrough` — MP4, 45–60 s
`Intro` (3 s) → `FeatureTitle` *Ask your mail* → `hero-summarize` (≈ 9 s) → `FeatureTitle` *Compose and review* → `compose-send` (≈ 9 s) → `approval` (≈ 12 s) → `FeatureTitle` *Language and appearance* → `appearance-rtl-dark` (≈ 9 s) → `Architecture` (≈ 12 s) → `EndCard` (3 s). Use the **framed** layout without GIF-specific loop edits. The nominal shots add up to 61.5 s; nine 15-frame fades at 30 fps overlap by 4.5 s, yielding **57 s**. Compute the final frame count from actual shot durations minus actual overlaps ([TransitionSeries](https://www.remotion.dev/docs/transitions/transitionseries)); assert 45–60 s and keep transitions clear of semantic beats and captions. Trim expendable holds if necessary, not the disclaimer, approval decision or RTL reveal.

---

## 8. Milestones

Treat the exit checks as handoff gates, not just a checklist at the end. Update §12 before starting work that depends on a spike: record a pass, an evidenced fallback, or a blocker. An optional scene can be dropped without blocking the release.

**Execution handoffs.** The coordinator owns this plan, the milestone gates and the release manifest. In M0, the capture owner establishes S4 and produces the S1 fixture; the scene owner checks UI flows in separate fresh contexts. The rendering owner can prepare a bare composition in parallel, then takes the capture fixture for S7. Reuse an owned production preview within a run and keep other browser/render jobs idle during timing measurements. After M0, define the scene/event/timeline contracts at the M1–M2 handoff. After M2, scene authors may work in parallel on separate files, while the rendering owner handles shared presentation code. Assign a single owner to each shared file, the final assembly and README. At each handoff, provide the exact command, inputs, artifact paths, checks performed and any blocker. No intermediate media goes into git or a shared artifact before the review in §9.

### M0 — Spikes and decisions (up to 1 day, excluding host setup blockers)
Run the applicable spikes in §12: first S4, then S1/S3/S5/S6, then S7 on the capture fixture. S2 is skipped by decision. Ask the owner about D8 and offer the D6 choice. Write each result under §12 with the command, versions, observations/metrics, artifact paths, and any selected fallback. Keep probe code and artifacts in the tool; this is not the time for product changes.
**Exit:** the ~5 s S1 capture and 10 s S7 render probe exist on the chosen host or documented container; §12 identifies the approved paths and any optional scene dropped. If a required path is still blocked, stop dependent work. Do not mark an unrun spike passed.

### M1 — Capture engine (1 day)
`session.ts`, `director.ts`, `pointer.ts`, `typing.ts`, `frames.ts`, `events.ts`; the §6 item 1 mock hook; unit tests for the pure modules (seeded determinism, path endpoints, typing delay bounds, schema); `hero-summarize` captured.
**Exit:** `npm run demo:capture -- hero-summarize` runs twice with equivalent logs (§5.5), a constant-30-fps `raw.mp4` with legible text at the zoom validated in S1, and no surviving owned preview process or socket. Check decoded dimensions and frame count against the capture manifest, and recheck the real mock delay and resulting state order.

### M2 — Presentation layer (1–2 days)
`timeline/*` with its invariant tests; `Camera`, `Cursor`, `Ripple`, `KeyBadge`, `Caption`, `WindowFrame`, `Backdrop`, `theme.ts`, `sync-assets`; `Demo-framed` and `Demo-bleed`; `render.ts`, `encode.ts`, `check.ts`, `contact-sheet.ts`.
**Exit:** `hero-summarize` renders as a `Demo-framed` 1080p MP4 and a `Demo-bleed` GIF within budget. The cursor lands on its targets while zoomed; important text is legible in the encoded GIF at a 900 px preview width; `check.ts` passes and the final-output contact sheet has been reviewed (§11).

### M3 — Remaining scenes (2 days)
`compose-send`, `approval`, `appearance-rtl-dark`; stretch scenes if their spikes allow.
**Exit:** every non-stretch scene renders to MP4 and GIF within budget; contact sheets reviewed; Persian text in the RTL scene is correctly shaped and the layout is mirrored.

### M4 — Motion graphics and walkthrough (1–2 days)
`Intro`, `FeatureTitle`, `Architecture`, `EndCard`, `Walkthrough`.
**Exit:** one command builds the checked README assets, `.work/release/` assets and manifest; all media copy passes §9 and the tool README records its sources (§5.7).

### M5 — README and release assets (½ day)
Rewrite `README.md` for the desktop app (it currently describes the Chrome extension). Suggested order: title and one-line description; **Preview** status line; hero GIF with the demo disclaimer; "What it does" with the feature GIFs; "How it works" with `architecture.png`; install and build (from `apps/desktop/README.md`); safety and privacy (only what the docs state); plain link to the walkthrough on the release; licence line **only if** a licence file exists (there is none today: ask the owner). Keep links to still-existing docs; keep a single legacy-extension pointer only while `legacy/extension` still exists in the tree. Use `<picture>` with `prefers-color-scheme` only if dark variants were rendered. After D8 and human clearance, verify GIF playback, legibility and alternative text on GitHub in a draft branch or fork. Do not rely on inline MP4 playback; the release owner attaches the approved MP4s manually and verifies the link before it goes live. If no release exists yet, record that handoff rather than merging a dead link or publishing without approval.
**Exit:** README renders on GitHub with media and no broken links; sizes are within budget; the human review in §11 is complete; the release owner has the checked asset list and knows which link to add or verify.

---

## 9. Honesty rules (hard requirements)

- **The mailbox is synthetic and the assistant is scripted.** The mock chooses a fixture branch from the prompt (§2.3); it does not search the mailbox or generate an answer. The README caption and end card must say *"Demo uses a synthetic mailbox and a scripted assistant."* Keep a readable *Scripted demo* label on standalone agent clips so the disclosure travels with the clip. Do not imply a model produced the text, and do not claim response times, accuracy or search quality.
- **Preview status.** The desktop README labels production Exchange a preview. This browser demo provides no live Exchange verification; do not use the legacy OWA verification doc as evidence for native EWS. The README and intro say **Preview**.
- **Only what exists today.** The desktop README says the desktop app does not provide cloud-provider setup and supports an optional **local** OpenAI-compatible model on loopback. The mock UI still lists OpenRouter in the model menu and Settings → AI. **Never open those two surfaces on camera and never draw a cloud provider in the architecture.**
- **No Deny scene, no Settings → Accounts, no server URLs.** (PO-3 and the server field.)
- **Review every visible identity.** D8 covers sender, account, contact and recipient names and addresses, organisations, attachment names and message text, including seeded fixtures outside `mock-data.ts`, overlays and stills. Ask the owner at M0; unresolved D8 permits local-only spikes and prototypes, not any public-facing captures or external sharing. Before the final captures, obtain confirmation that the visible data is fictional or approved, or use approved replacement fixtures and recapture every affected scene, including the hero. Recheck PO-4 if the compose recipient changes; do not broaden product policy to make a demo work.
- **No secrets or server hostnames.** No API keys, tokens or real server hostnames on screen. Avoid Settings → Accounts and simulated connection-error banners; both can expose a mock account's server string. Visible email addresses and their domains are separately subject to D8.
- **Shortcuts honesty.** Authored captions and badges say **Ctrl**, not ⌘. The approval sheet's hard-coded hint is existing UI, not an instruction added by post (PO-5).
- **No performance claims** from a mock.
- A human review gate before the media commit, GitHub preview branch/fork, draft upload or any other external sharing. Review the final encoded outputs, not just screenshots of their source frames.

---

## 10. Decisions

| # | Decision | Status |
|---|---|---|
| D1 | Remotion licence | **Resolved:** the owner confirmed no licence problem. Use Remotion. |
| D2 | Where media lives | **Resolved:** GIFs and posters committed in `docs/media/`; MP4s attached to the GitHub release. |
| D3 | Mock agent delay hook | **Resolved: yes.** Implement per §6 item 1. |
| D4 | Window frame | **Resolved:** neutral rounded frame, no traffic-light buttons. |
| D5 | Caption language | **Resolved:** English only for v1. |
| D6 | Optimistic user message in the agent panel (PO-2) | **Decided: keep the current UI.** Use the §6 item 2 editing fallback. |
| D7 | Film in-page review in the browser mock instead of recording the popup | **Decided:** use the browser mock's fallback (PO-1), validate it in M0, and disclose it in the clip and its README caption. The native app uses a dedicated approval window; its main window cannot decide. If the in-page path fails S3, block the approval deliverable and ask the owner to approve a revised shot or a separately scoped popup capture. |
| D8 | Clear all on-screen mock identities and content for publication | **Not cleared; owner requested local-only work.** Before final captures, get approval or approved replacements and recheck all affected scenes. No media commit, GitHub preview or upload (§9). |
| D9 | Hotkey labels | **Decided:** show `Ctrl` (Linux and Windows first). |

---

## 11. Agent workflow and quality gates

1. Add or edit `scenes/<id>.ts`; run `npm run demo -- <id>`.
2. **Agent review:** `contact-sheet.ts` writes contact sheets from the final encodes, with evenly spaced samples and close-ups at cue frames. Check layout, crop, text at GIF display width, cursor alignment, caption placement, and absence of secrets or excluded surfaces (§9).
3. `check.ts` applies checks by artifact type: for MP4s, dimensions, constant 30 fps, `h264`/`yuv420p`, no audio, and duration; for GIFs, format, dimensions, frame delays, total duration and looping; for PNGs, dimensions and a decodable, non-empty image. Enforce scene duration within ±10% of its target and the walkthrough's separate 45–60 s bound. Check file-size budgets against the manifest and sample for unexpected blank or uniform frames; explicitly identify any intentional transition fade frames. Capture-specific checks run separately: expected event/cue sequence, non-empty pointer path where required, no unexpected `pageerror`/`console.error`, and no surviving owned preview process or socket.
4. Unit tests (`npm test` in the tool): pointer path (endpoints, seeded determinism), typing delays (bounds, determinism), frame resampling (static gaps, equal/out-of-order inputs, tail hold and 60 s without drift), `speed.ts` (segment boundaries, max rate), `map-time.ts`, `camera.ts` (the invariants in §5.4), `events.ts` schema.
5. A human watches the final walkthrough, every standalone clip and GIF, and reviews the posters and diagram before external sharing or the media commit (§9). Review at README display width as well as native size; check the first-to-last GIF loop seam and verify that the disclaimer survives standalone sharing.
6. The final report from the implementing agent lists: what was built and checked, spike outcomes and fallbacks, final file sizes and manifest path, product observations (§3), owner decisions (D6, D8), and any publication work still outstanding. Do not equate render completion with release approval or upload.

---

## 12. Spikes (unverified until run) — fill in results here

| # | Question | Pass criteria | Fallback |
|---|---|---|---|
| S1 | Does the capture path produce sharp frames and an event log that aligns with them? | Produce a ~5 s scroll-and-hold fixture with `events.json`. Report decoded JPEG dimensions, median/p95 frame gaps and distinct frame count during active scroll, plus CFR duration and a 1.8× crop. Aim for ≥30 distinct frames/s during continuous motion and ≤1 frame of sync error after calibration (§5.2). | Try `screencast.start({ path })`, then `recordVideo` at DSF 1 with validated framing/DOM zoom. Compare actual motion and legibility; if neither path meets the criteria, record the blocker or get explicit agreement on a measured lower target before M1. |
| S2 | Is the **popup** path needed? | Popup spike skipped (D7). Verify the in-page fallback under S3 and finish the approval scene assertions in M3. | n/a |
| S3 | Does the installed clock produce expected inbox dates while approval and pending-state timers advance? Does in-page approval work end to end? | Confirm UTC, advancing `Date.now()`, and representative group headings and list times. Open the seeded `thread-1` approval in-page with the stub. Log the initial countdown, two tick deltas and enabled decision controls; approve and verify the toast, dialog close and chat card flip with no unexpected page/console errors. Before the §6 hook exists, probe a timed wait only in the spike harness; retest the real hook in M1. | Use a validated flowing clock or real time with relative date claims omitted. A frozen `Date.now()` is not acceptable for the countdown. If in-page review itself fails, use the D7 blocker path. |
| S4 | Which Chromium executable works headless with the pinned Playwright here? | Record executable/channel and actual version; load the production mock, receive and decode a frame, and close cleanly. Test normal and failure cleanup of the owned preview. Verify each shortcut used on camera changes the intended app state; use visible controls without key badges if a shortcut is intercepted. | Try the matching Playwright Chromium with its host dependencies, or record a reproducible container setup. The earlier `tools/spike-render` README documents missing host libraries for bundled browsers on its run; retest rather than assuming the same result. |
| S5 | Does switching Theme and Language in Settings → Appearance update `html.dark`, `html[dir]` and `html[lang]` live? | No reload; assert selected buttons and root attributes, check a mirrored landmark and loaded font, then use the keyboard shortcut to return to the inbox and inspect the Persian thread. | Preset via `localStorage` and cut between fresh English/light and Persian/dark captures without implying a live transition. |
| S6 | Does the palette "Ask AI: …" flow send the prompt exactly once and show the answer? | Start on the mail route in a fresh production mock. Confirm Enter targets the intended row (or choose it directly if the keyboard path is ambiguous). Count one new send and one new user/assistant pair in the visible `/agent` panel, not just removal of the storage key or a matching seeded message. | Drop `palette-ask` if delivery is missing or duplicated; don't show a keyboard path that didn't pass. |
| S7 | Can the pinned rendering stack decode the S1 fixture with accurate frame selection, load tokens and local fonts, and render on the target host? | Render a 300-frame 1080p probe using the S1 clip, a numbered CFR fixture at 1× and a faster rate, and one 15-frame fade. Check numeric frame identity across speed boundaries, overlap duration, computed token values and local font loading. Record browser path, render time, and peak memory if available; flag a 10 s render taking more than 5 min for fallback or owner review. | Try `OffthreadVideo` for decode/timing, injected source CSS for bundling, or a tested browser/container for host dependencies. Re-run the same acceptance checks. |

Results (to be filled by the implementing agent):

- S1 — **Pass with a measured fallback.** On Chrome 149 the proposed DSF-2 callback delivered only 1440×900 JPEGs (58.3 distinct frames/s, median/p95 16.7/26.0 ms, 150 CFR frames, 1-frame marker residual). The 60 fps path file declared 2880×1800 but its callback still delivered 1440×900; the path's nominal grid alone is not evidence of high-resolution motion. Instead use a 2880×1800 native viewport at DPR 1 and a capture-only root CSS zoom of 2. Record and replay director coordinates in the 1440×900 logical space (divide measured boxes by 2, multiply dispatch points by 2). The normalized assistant and list bounds matched the unzoomed probe; S3–S5 were re-run at zoom. Two runs yielded 34.9 and 39.2 distinct frames/s; selected run median/p95 24.2/35.6 ms, 150 frames at 30 fps over 5.000 s, with a static tail and ≤1 frame of error at both decoded markers. The 900-pixel-wide 1.8× crop was inspected and the seeded subject and time glyphs were legible. Recheck selector regions, cursor and timing in actual scenes. Commands: `npm run probe:capture -- --no-build s1-path s1-zoom` and `npm run probe:capture -- --no-build --zoom s4 s1-zoom s3 s5`. Artifacts: `tools/demo-video/.work/m0/s1-zoom/{raw.mp4,events.json,metrics.json,crop-1.8x-900.png}`.
- S2 — **Skipped by D7.** In-page fallback verified under S3.
- S3 — **Pass.** UTC, Today/Yesterday and list times 7:42 AM, 8:42 AM, 5:42 AM verified. The in-page dialog (not a heading selector) initially disabled the decision, displayed 15:00 → 14:59 → 14:58, then enabled approval. The dialog closed and both the chat confirmation and toast appeared. The installed clock advanced 2.18 s during the test without page or console errors. This verifies timers, not the unimplemented mock delay; retest the real pending state in M1. Evidence: `tools/demo-video/.work/m0/capture-zoom-s4-s1-zoom-s3-s5.json`.
- S4 — **Pass.** Select `/usr/bin/google-chrome` 149.0.7827.114 (Playwright 1.65.2, Node 24.20.0, ffmpeg 6.1.1); bundled Chromium 159.0.8154.6 launched too but is not the selected path. Built the production mock with `npm run probe:capture`; preview binds an ephemeral loopback port in the capture process. Normal, deliberate failure and SIGTERM cleanup verified (no remaining listener). `KeyC`, `Control+Comma`, `Control+Digit1` and composer close/send feedback passed at selected zoom.
- S5 — **Pass.** At the selected zoom the account rail moved from x=13 to x=2797, `html` switched to dark/RTL/`fa` without reload, the Vazirmatn Arabic face loaded, and `Ctrl+1` returned to Inbox before the Atlas reader opened. Evidence: `.work/m0/s5-rtl.png` and capture JSON above.
- S6 — **Not run; dropped for v1.** Only required media is in scope.
- S7 — **Pass.** `DEMO_PROBE_SOURCE=s1-zoom /usr/bin/time -v npm run probe:render`: Remotion 4.0.549 with `@remotion/media` and `/usr/bin/google-chrome` rendered the 2880×1800 test capture and numbered fixture into 300 frames at 1920×1080 with a 15-frame fade. 121 decoded frame identities matched, including frames 73–77 mapping to 73, 74, 75, 77, 79. Both bundled fonts loaded; the production token computed to a 20 px sheet radius. Render and checks took 30.05 s (35.29 s full command; GNU time max RSS 1,101,976 KiB, not aggregate process-tree memory). Artifacts: `tools/demo-video/.work/m0/s7/{probe.mp4,media-contact.png,results.json}`. Keep the tested dependency pins and `@remotion/media` decoder.

Local implementation notes:

- `npm run demo:all` built the app, captured the four required scenes and passed export checks for 20 local artifacts; `npm run demo:check` verified them again. The latest walkthrough was 57.9 s (9,410,482 bytes); the README-targeted files totaled 13,586,105 bytes. The local manifest is `tools/demo-video/.work/local/2026-12-11T11-35-59.161Z/review/manifest.json`. Contact sheets and cue close-ups are under that run's `contacts/`. The hero dissolve, mixed-direction reader, approval footer before the decision, and all architecture labels were checked in decoded output. Human playback review, D8 clearance and final captures are still required.
- The hero requires a visible `Stop` control and the scripted response in that order. Two seeded runs at `.work/local/2026-12-11T11-26-53.525Z` and `.work/local/2026-12-11T11-27-11.327Z` agreed on authored action/cue order, text and target boxes (0 px drift). After fitting only the final reader hold, both timeline durations were 9 s. Cues differed by up to 300 ms; the browser is not frame-locked. Reproduce with `npm run probe:compare -- <first-run> <second-run>`.
- The desktop UI typechecks, builds, and passes its 102 tests. The full `check` script stops on an existing token-lint false positive in `lib/native-menu.ts:2` (`right-click`). This is outside the product-change scope and was left untouched.

---

## 13. Risks

| Risk | Mitigation |
|---|---|
| Screencast frames are soft, low frame rate, or out of sync with the event log | S1; sync marker; fallbacks in §12 |
| A 2880×1800 source is heavy for Remotion's headless browser | S7; use the tested source size and CRF/GOP settings from §5.2; test `OffthreadVideo` before reducing capture resolution |
| Frozen or fake clock breaks timers | The clock is installed, not paused (time flows); S3 |
| GIFs exceed budget or show banding | Fewer frames and colours, narrower width, tuned dither, shorter loop; link the MP4 |
| README text unreadable at display width | Bleed layout, zoom-led shots (§4), review at actual display size in M5 |
| Remotion and browser download weight for contributors | Standalone tool, not in root workspaces, documented as optional |
| UI changes break selectors | Roles/labels/placeholders only; failing steps name the scene and the step |
| Mock reply text mistaken for real AI output | §9; caption on the end card and in the README |
| Mock identities or fixture content are not cleared for release | D8 before final captures; prototypes stay local; no publication until resolved |
| Large binaries bloat git history | Commit media only at release time in one commit; budgets in §5.8 |
| Chrome updates change rendering between runs | Record browser version in `capture.json`; re-capture only when scenes change |

---

## 14. Commands (target)

From the repository root:

```sh
npm ci                                  # app dependencies
cd tools/demo-video
npm ci                                  # standalone media dependencies
npm run sync-assets                     # copy app fonts and the icon into public/
npm run demo:capture -- hero-summarize  # build app, serve it, capture raw.mp4 + events.json
npm run demo -- hero-summarize          # capture + timeline + render + gif + checks → docs/media/
npm run demo:all                        # every scene, the architecture video and the walkthrough
npm run demo:studio                     # Remotion Studio for live preview
npm run demo:check                      # ffprobe, size budgets, blank-frame check, contact sheets
npm test                                # unit tests for the pure modules
```

Flags: `--no-build` (reuse `apps/desktop/ui/dist`), `--keep-work` (keep `.work/` frames), `--seed <n>` (pointer and typing jitter).

---

## 15. Definition of done

- `docs/media/` contains: hero GIF, 3 feature GIFs (compose, approval, appearance), `architecture.png`, posters; all within budget.
- `.work/release/` holds checked walkthrough, architecture and required scene MP4s (not committed) with their manifest. Actual upload is handed off to the release owner.
- `npm run demo:all` works from a clean checkout after both installs and asset sync (§14), and leaves no capture-owned process running.
- `README.md` describes the desktop app, embeds the media, states **Preview** and the synthetic/scripted nature of the demo, and contains no claim that §9 forbids.
- Tool unit tests and `npm run check` in `apps/desktop/ui` pass.
- §12 results are filled in. D6 keeps the existing UI with the editing fallback documented. D8 must be resolved for release; if unresolved, report publication as blocked, not done.
- Product changes are limited to the commits in §6.
