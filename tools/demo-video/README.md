# Desktop demo media — local only

This standalone tool renders the desktop browser mock. **Do not publish the captures:** the owner requested local-only work (D8). The pipeline does not write `docs/media/`, modify the project README, or upload anything. The mailbox is synthetic and the assistant is scripted. Native Exchange is a preview and is not exercised by these recordings.

## Run

Use Node ≥22.12, `ffmpeg` with `libx264` and palette filters, `ffprobe`, and Chrome. The validated browser is `/usr/bin/google-chrome` (149.0.7827.114); `DEMO_CHROME=/absolute/path` overrides it. Re-run the capture and rendering probes if the browser changes.

```sh
npm ci                         # from the repository root
cd tools/demo-video
npm ci
npm test
npm run demo:all                # builds the production UI once and renders all local media
npm run demo -- hero-summarize  # renders one GIF, poster, and standalone MP4
npm run demo:capture -- hero-summarize
npm run demo:check              # recheck the newest successful render
```

Each capture or render creates its own `.work/local/<timestamp>/`. Source clips are in `public/clips/` **inside that run**; cue logs and build metadata are under `scenes/`; contact sheets and cue close-ups are under `contacts/`. A successful render moves the checked exports and `manifest.json` to `review/`, with MP4s under `review/mp4` and locally staged README targets under `review/readme`. The `.work/local/latest` pointer changes only after the checks pass. An incomplete render remains in `staging/`. Pre-existing `.work/release/` files are not used by this pipeline.

Start the review with `review/mp4/walkthrough.mp4`, then open the hero loop contact sheet and per-scene cue close-ups under `contacts/`. The checked outputs and file sizes are listed in `review/manifest.json`.

- `--no-build` reuses the app's `dist/`; build after changing UI or fixtures.
- `--seed 917` controls pointer and typing motion. `--keep-work` writes diagnostic JPEGs and capture timestamps.
- `--from-capture .work/local/<timestamp>` reuses an existing tool capture and is useful when adjusting overlays or encoding. If changing scene steps or selectors, make a new capture.
- `npm run sync-assets && npm run demo:studio` previews the motion graphics; the demo compositions need captured timeline props and a matching raw clip. `demo:all` syncs assets automatically into its own public directory.
- Use `npm run probe:capture -- --zoom s4 s1-zoom s3 s5` and `DEMO_PROBE_SOURCE=s1-zoom npm run probe:render` for the measured path in [the plan](../../PLAN-demo-media.md#12-spikes-unverified-until-run--fill-in-results-here). The production preview is bound exclusively to an ephemeral loopback port and capture contexts block requests off-origin.
- To repeat the hero gate, run `demo:capture` twice while the machine is idle, then run `npm run probe:compare -- <first-run> <second-run>`. The hero is held to nine seconds by fitting only its last reader hold after pending compression; a take that cannot keep 850 ms of reader time fails with a recapture message.

## Edit a scene

Edit `scenes/index.mjs`: use role/label/fixture-ID selectors, assert a visible state before cueing it, and add an authored hold for content that must stay on screen. Only the genuine pending state is compressed. Do not use the assistant's `Stop` control or the composer's `Undo` to demonstrate cancellation. Check both the final GIF at roughly 900 pixels wide and the MP4; review the hero loop seam, cursor hits, Persian text, and disclosure.

## Claim-to-source notes

| Media | Source and limit |
| --- | --- |
| Intro, end, summary | [Desktop README](../../apps/desktop/README.md), [`api/mock.ts`](../../apps/desktop/ui/src/api/mock.ts): Exchange preview; mock response is a canned branch, not search or model output. |
| Compose and review | [`composer.tsx`](../../apps/desktop/ui/src/components/composer/composer.tsx), [`approval-dialog.tsx`](../../apps/desktop/ui/src/components/approval/approval-dialog.tsx), [`api/mock.ts`](../../apps/desktop/ui/src/api/mock.ts): browser UI feedback and recorded approval decision, not delivery, recall, or mailbox draft persistence. |
| Language and appearance | [`settings-context.tsx`](../../apps/desktop/ui/src/app/settings-context.tsx), [`tokens.css`](../../apps/desktop/ui/src/styles/tokens.css), [`fonts.css`](../../apps/desktop/ui/src/styles/fonts.css): live dark and Persian RTL, with the bundled font. |
| Architecture | [Desktop README](../../apps/desktop/README.md) and [desktop contract](../../apps/desktop/CONTRACT.md): webview commands route to Rust; the password stays native and comes from the OS keychain; Exchange uses EWS; the optional model connection is loopback-only; a dedicated native approval window gates the proposed assistant write. The browser review is in-page and does not prove that native boundary. |

Before public release, obtain D8 clearance or approved replacements and recapture affected scenes. Have a human review the final encodes, then stage README images and verify the release link before adding it. Nothing in this tool grants publication approval.

## Existing UI observations

- The popup decision does not refresh the main chat card in the browser mock (source observation); the verified capture uses the in-page dialog. The mock records approval but does not insert a mailbox draft. Don't film Deny: its result is mislabeled on the chat card.
- The pending prompt disappears; empty chat shows **Stop**, not “Thinking…”. Mock Stop does not cancel the request. The reader's **Summarize** button opens the panel but does not submit a request. The clips submit prompts explicitly.
- The composer treats `@bluteam.ir` as internal. Recheck the send flow if clearance requires another domain. The Undo action does not recall mail.
- Existing approval and search hints show `⌘` on Linux. Authored badges use Ctrl. The desktop token lint currently flags the unchanged phrase `right-click` in `src/lib/native-menu.ts:2`; run the build and tests separately until that pre-existing failure is addressed.
