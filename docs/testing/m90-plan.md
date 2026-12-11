# M90: Faster and finished (performance + everyday editor controls)

Two sources, one milestone, released as 0.12.0:

- **Performance:** an outside optimization report of `main` (2026-12-11, static reading only, kept
  outside the repo). Opus checked 2.1, 2.3 and 3.4 in the code: real. Report item 2.4 ("every save
  copies all media") is the headless host and CLI (`crates/control/src/host.rs`), not the desktop
  editor. Everything else is "reported" or "plausible": confirm it in the code first; if it is not
  real, leave it and say why in the task report.
- **Editor controls:** the 🟡 rows of `docs/ui/feature-parity.md` in "Editor shell and panels",
  "Interactivity", "Questions" and "Player, preview, publish" (the M38 leftovers).

Owner decision (2026-12-11): media imports stay at **512 MiB** per file (pushed in 851c771b).

Implementer: the Neon kit (owner decision, 2026-12-11): Neon writes the step briefs, Hydrogen
implements each step, Neon reviews each step and fixes its findings. Worktree `target/wt-m90`,
branch `m90`. Claude only orchestrates: it checks progress, verifies the result, merges and
releases. Each task T1–T6 may become one or more steps; keep a step small enough to review.

Rules for every task:
- Measure before and after. T1 adds the benchmark set; every perf item reports its numbers
  (release build, same machine) in its task report. No number, no claim.
- Behaviour stays the same unless the item says otherwise: performance work must not change what a
  learner sees or what is saved. Runtime changes update `docs/spec/triggers.md`.
- UI work follows `docs/ui/` and updates `ribbon.md` / `contextual-tabs.md` /
  `shell-panels-dialogs.md` and `feature-parity.md` (rows and summary counts) in the same commit.
  Every string through `tl!`.
- Clean-room: dialogs match the capability of commercial tools, never their look, layout or
  wording; our own names. Check the patent watch list in `docs/contributing.md` before building a
  dialog.
- Never crash (no unwrap/expect/panic in non-test code), never break wasm for L0–L5.
- CHANGELOG `## Unreleased` gets one plain line per user-visible change.

## T1 Benchmarks and MP4 export

1. **Benchmark set** (`xtask bench` or `crates/*/benches`, not run by `cargo xtask ci`): MP4 export
   of a sample course with one video slide; open and save of a large project (generate the media;
   don't commit big files); a 50-object slide with an intersection trigger (runtime ticks per
   second); 200-slide edit latency (a common command, median and worst). Write the numbers to
   `docs/performance.md`.
2. **Video decode reuses the stream** (report 2.1, `crates/video/src/lib.rs` `frame_at`): when the
   target is at or after the last returned frame and before the next sync sample, keep calling
   `next_frame()`; seek only for backward or long forward jumps. Tests: same frames as before for a
   forward walk, a backward jump and a jump past a keyframe. Video thumbnails benefit too.
3. **Convert only what is returned** (report 3.3, `decode.rs`, `yuv.rs`): frames skipped before
   the target are not converted to RGBA; when a smaller size is wanted, convert straight to it.
   Integer maths that auto-vectorises. Pixel output within 1 per channel of today's.
4. **One renderer for the whole export** (report 2.2, `crates/render/src/offscreen.rs`,
   `crates/export/src/mp4.rs`): a `Renderer` owned by the exporter keeps the egui context, fonts,
   media cache and textures; and an unchanged frame (same composed items, nothing animating or
   playing) reuses the previous frame's output. Test: the exported frames are byte-identical to
   today's on the sample course.

## T2 Runtime and web player

1. **Intersection triggers check only watched pairs** (report 2.3,
   `crates/logic/src/run/intersections_drag.rs`): the slide cache records the pairs the triggers
   watch; bounds computed once per involved object per tick; no cloned Strings in the loop. Same
   events in the same order (test with the existing intersection tests plus a 50-object slide).
2. **No 60 fps while downloading** (report 3.4, `apps/coursecraft-player/src/app.rs` ~1732):
   remove the `!media_source.is_idle()` wake; fetch callbacks already repaint. Keep a 250 ms
   safety wake. Check the M89 loading-screen and Retry behaviour still works.
3. **Wake only as often as needed** (report 3.6, `crates/logic/src/lib.rs` ~1629): web video wakes
   every 100–250 ms for the seek bar; captions wake at the next cue; Lottie wakes at the file's
   frame rate with its mesh cached per frame. Desktop preview unchanged where the canvas paints the
   video.
4. **Stream web media** (report 3.2, `crates/playback/src/lib.rs` `make_blob_url`,
   `apps/coursecraft-player/src/media.rs`): `<video>`/`<audio>` get the media URL directly and the
   browser streams it. Keep the M89 states apart: failed to load (from the element's `error`
   event, with Retry), blocked autoplay (tap to play), ended. Prefetch becomes `preload`. Integrity:
   check what publish hashes and keep it valid. Test in Chrome and Safari with the local preview.
5. **Smaller, earlier player load** (report 4.16, 4.19): run wasm-opt with the bulk-memory and
   related flags in `xtask build-player`; `<link rel="preload">` for `course.json`; report the
   before/after wasm size. Brotli only if the publish output can carry it without breaking LMS
   packages (say what you found).

## T3 Editor and heavy jobs

1. **Don't draw the editor behind the preview** (report 3.1, `crates/ui-egui/src/lib.rs` ~4645 and
   ~4921): while the preview is open, skip the editor body and paint a flat backdrop (or a texture
   taken when the preview opened).
2. **Throttled spinner** (report 3.7): one shared spinner that repaints at about 12 fps; replace the
   19 `Spinner` call sites; worker threads wake the UI when done instead of 50 ms polling where it
   is simple.
3. **Validation off the hot path** (report 3.8, `check_revision` / `refresh_validate_only`): cache
   the installed-font set; measure the per-edit cost on the 200-slide course; if it is still over
   ~5 ms, validate per changed slide plus course-level checks.
4. **Headless save without copies** (report 2.4, `crates/control/src/host.rs` ~381): pass the
   `Arc<[u8]>` through; no `to_vec`.
5. **Kokoro model kept warm** (report 4.3): cache the loaded model and drop it after a few minutes
   idle; measure clip time before/after.
6. **Dependency trims:** unused `log` in `crates/export`; try `candle-*` with
   `default-features = false` (keep only if it builds and narration sounds the same).

## T4 Trigger dialog and Insert Slide / Question dialog

1. **Trigger dialog** (`triggers.rs`; spec row "Trigger" in `shell-panels-dialogs.md`): a form
   with Action, target, When, Object and Conditions, opened from Triggers › New and by editing a
   trigger; the inline editor stays for quick changes. Same commands as today (`trigger.*`).
2. **Insert Slide / Insert Question dialog** (`slides::show_new_slide_popup`,
   `interaction_gallery.rs`, `toolbar::insert_question`): one dialog with filters (type, in use),
   search, sort, a preview pane and multi-select; question tiles for graded, survey and custom.

## T5 Publish and Player Properties dialogs

1. **Publish dialog** (`publish.rs`): a list of outputs on the left (Web, Video, Word, LMS kinds)
   and the chosen one's settings on the right, with property links (Player, Quality, Publish
   scope). Everything that works today keeps working (tracking, Logic Guard, Test course, progress
   and Cancel).
2. **Player Properties** (`course_settings.rs`): its own tab strip (Features, Menu, Resources,
   Glossary, Colours and effects, Text labels, Other) and a live preview of the player chrome.

## T6 Shell polish

1. **Tooltips** on every ribbon control from the registry: name, shortcut, one sentence.
2. **Status bar**: slide n of m, slide size, theme name, zoom % with slider and fit.
3. **Right-click menus** completed: canvas Paste Special, Replace/Export Picture, Show in Media
   Library; timeline Paste Special and Show in Media Library; Scenes panel and Course Map Move to
   Scene ▸ and Preview ▸.
4. **Collapse panels**: the bottom panel collapses to a one-line bar; side panels collapse.
5. **Quick Access customize**: right-click a ribbon button → Add to Quick Access; remove from its
   own menu; saved in preferences.
6. **Slide Properties in the Course Map.**

## End

Neon's per-step reviews and fixes, then a final report; Claude runs the gate in a clean
target dir, builds the player outside the gate, browser-checks the web player (streaming, Retry,
loading), then the 0.12.0 release with the owner's go.
