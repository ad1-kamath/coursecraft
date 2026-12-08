# M84 Report — Merge Designer Frames (`m83a3`), PR #31 & Release Documentation

**Milestone:** M84 (done on branch `m84`, pending owner verification and release)  
**Plan:** [`docs/testing/m84-plan.md`](m84-plan.md) (branch `m84` starting from `m83` `27b18dcd`, merging `m83a3` `2c9a97c9` and PR #31 `dfd650ae` by Luca)  
**Scope:** 3 plan steps (`Step 1`–`Step 3`) executed across 4 driver steps (`s1`–`s4`): merge `m83a3` (designer frames, Picture Styles gallery, soft-edge jaggies fix, six frame look fixes, PowerPoint picture import) into `m84` (`s1`), merge PR #31 (Storyline-published SCORM slide rebuild, timeline cursor fix, motion path fixes, `.story` audio import fix) into `m84` (`s2`), rename PR #31's milestone labels and doc files from `M83` to `M84` and credit Luca in `CHANGELOG.md` (`s3`), and update the release documentation (`docs/ui/feature-parity.md` Summary recount, `docs/roadmap.md` M83/M84 sections, `docs/testing/m83-report.md`, and `docs/spec/triggers.md` verification) (`s4`). Implemented by Gemini 4 Hydrogen (`gemini-4-hydrogen-medium`), reviewed (with fixer passes on `s1`, `s3`, and `s4`) by Gemini 4 Neon.

## What Shipped Per Step (`s1`–`s4`)

| Step | Plan Step | Status | Summary | Review Verdict |
|---|---|---|---|---|
| **s1** | Step 1 (merge `m83a3` into `m84`) | **Done** | **Merged `m83a3` (`2c9a97c9`) into `m84` via `--no-ff` merge commit `64a0fce7` while keeping all of M83 tracks A1–A2, B, and C.** Resolved all 11 conflicting files (39 dual-touched files across `course`, `engine`, `render`, `pptx`, `ui-egui`, `docs`, and `CHANGELOG.md`): preserved both `frame: Option<PictureFrame>` and `zoomable: bool` on `ObjectKind::Image` (`crates/course/src/model/objects.rs`) and all model re-exports (`crates/course/src/lib.rs`, `model/mod.rs`); merged `image_set_style` (`crates/engine/src/commands/object.rs`) to accept, validate, apply, and undo both `frame` and `zoomable` alongside `adjust`, `shape`, `outline`, `shadow`, `glow`, `reflection`, and `soft_edge`; kept `m83a3`'s PPTX picture import (`crates/pptx/src/pictures.rs`), frame composition (`crates/render/src/compose.rs`), and both zoom and Picture Styles gallery tests (`crates/ui-egui/src/ribbon/picture_style_tests.rs`); updated `docs/automation.md`, `docs/cli.md`, `docs/spec/course-model.md`, and `CHANGELOG.md`; added `m84_s1_image_set_style_frame_and_zoomable_undo` in `crates/engine/src/m83_picture_style_tests.rs`. | `FIXED` *(First review caught `"zoomable"?: bool` missing from `"image.set_style"` in `REGISTRY`; Hydrogen's 2 fix tries failed checks and were dropped; Neon fixer appended `, "zoomable"?: bool` in `crates/engine/src/commands/mod.rs`, updated `r5_01_registry_golden_lock` to `30_252` bytes / FNV-1a `14_516_994_922_806_510_465`, and asserted both `"frame"` and `"zoomable"` in `crate::registry()` inside `m84_s1_image_set_style_frame_and_zoomable_undo`. Logged owner note for missing Picture Styles bullet in `CHANGELOG.md`.)* |
| **s2** | Step 2 part 1 (merge `pr31` into `m84`) | **Done** | **Merged PR #31 (`dfd650ae`, by Luca) into `m84` via `--no-ff` merge commit `3cc4fd0d` (`719bd1c9` + `dfd650ae`).** Brought in the Storyline-published SCORM slide rebuild (`crates/scorm-import/src/published/`, `crates/scorm-import/tests/published_corpus.rs`, `xtask published-schema`, `docs/formats/storyline-published/`), timeline playhead/cursor fixes, `MotionPath.start_ms` and animation preview past playhead, and `.story` triggered-audio import fix without losing any M83 feature or test across all 21 dual-touched files. Resolved conflicts in `CHANGELOG.md` and `crates/engine/src/tests.rs` (updating `r5_01_registry_golden_lock` to `30_293` bytes / FNV-1a `10_123_718_627_359_961_548` for PR #31's `start_ms` params) and staged root files (`CHANGELOG.md`, `AGENTS.md`, `ATTRIBUTION.md`). Deferred PR #31's `M83`→`M84` renames and Luca credit to `s3` as planned. | `CONCERN` *(Step `s2` merge itself was `OK` with nothing for Hydrogen to fix; logged one pre-existing PR #31 owner concern in `crates/logic/src/lib.rs` `clock_next_wake` — see Open Concerns)* |
| **s3** | Step 2 part 2 (rename PR #31 labels `M83`→`M84` & credit Luca) | **Done** | **Renamed PR #31's milestone labels and doc files from `M83` to `M84` and credited Luca.** Renamed `docs/superpowers/plans/2026-12-07-m83-storyline-published-import.md` → `2026-12-07-m84-storyline-published-import.md`, `docs/superpowers/specs/2026-12-07-m83-storyline-published-import-design.md` → `2026-12-07-m84-storyline-published-import-design.md`, and `docs/testing/m83-report.md` → `docs/testing/m84-pr31-report.md`. Updated `M83`→`M84` references and links across `AGENTS.md`, `ATTRIBUTION.md`, `docs/roadmap.md`, `docs/formats/scorm/importer.md`, `docs/formats/storyline-published/*`, and doc/module comments in `crates/scorm-import/src/published/*` (leaving test function names and M83 picture/button/bullet references untouched). Added `Thanks to Luca.` to the PR #31 SCORM bullet under `## Unreleased` in `CHANGELOG.md`. | `FIXED` *(First review caught `M80, M83` left on `docs/ui/feature-parity.md` line 40 for `Import a SCORM package`; Hydrogen's 2 fix tries failed checks and were dropped; Neon fixer changed line 40 to `M80, M84` without altering the Summary table or M83 track C rows)* |
| **s4** | Step 3 (release docs) | **Done** | **Finished release documentation across feature parity, roadmap, M83 report, and triggers spec.** Recounted all 12 area tables in `docs/ui/feature-parity.md` and updated `## Summary` (**Shapes, pictures and buttons**: `28 | 2 | 1 | 0`; **Total**: `171 | 36 | 34 | 12`). Added `## M83 Pictures, buttons, and bullets and numbering ✅`, updated `## M84 Rebuild slides from published Storyline packages ✅`, and updated M40/M70 notes in `docs/roadmap.md`. Created `docs/testing/m83-report.md` summarising tracks A1–A4, B, and C, left-out items, and 42 measured per-filter test counts across 6 crates. Verified `docs/spec/triggers.md` (`## Zoom picture` and `## Animations` › **Motion paths**) matches `coursecraft-logic` and `coursecraft-render`. | `FIXED` *(First review caught 3 accuracy issues: false "state icon colour override(s)" claim in `docs/roadmap.md` and `docs/testing/m83-report.md`, pre-M83 M40 items attributed to M83 in `docs/roadmap.md`, and `Reset picture` row in `docs/ui/feature-parity.md` omitting reflection/soft edges/frames. Hydrogen's 2 fix tries failed checks and were dropped; Neon fixer resolved all three and carried forward the owner note on `CHANGELOG.md`.)* |

## Test Coverage (`M84-01`, 1 New Merge Test + Updated Lock & Merged Suites)

Because M84 is a merge-and-release-docs milestone, it adds 1 focused cross-branch integration test for the `m83a3` + track C overlap, updates the command-registry golden lock across both merges, and verifies all merged suites from `m83` (tracks A1–A2, B, C), `m83a3` (tracks A3–A4), and PR #31 together.

| ID | Step | Crate / File | Coverage |
|---|---|---|---|
| `M84-01` | s1 *(+review)* | `coursecraft-engine` (`src/m83_picture_style_tests.rs`) | `m84_s1_image_set_style_frame_and_zoomable_undo`: verifies `crate::registry()` documents both `"frame"` and `"zoomable"` on `"image.set_style"`, sets `frame` (`GalleryMat`) and `zoomable: true` together in one command, and verifies one `edit.undo` restores both to `frame: None` and `zoomable: false` |

**Existing tests updated & merged suites verified:**
- `s1` & `s2` (`crates/engine/src/tests.rs`): `r5_01_registry_golden_lock` updated for `image.set_style` (`frame` + `zoomable`: `30_252` bytes, FNV-1a `14_516_994_922_806_510_465`) and PR #31's `start_ms` motion-path parameters (`30_293` bytes, FNV-1a `10_123_718_627_359_961_548`).
- `s1` (`m83a3` merged with `m83` tracks A1–A2, B, C): all 21 `m83a3` tests (`coursecraft-render` frames & soft-edge tests, `coursecraft-ui-egui` Picture Styles gallery tests, `coursecraft-pptx` 5 `m83a4_picture_tests`) and all M83 track C tests (`zoom`, `button_icon`, `button_set`) run and pass together.
- `s2` (PR #31 merged): `coursecraft-scorm-import` passes all `289` unit tests, and `crates/scorm-import/tests/published_corpus.rs` compiles cleanly (`1 ignored` by default, gated on `COURSECRAFT_PUBLISHED_SAMPLES`).

## Driver Gates & Web Player Builds

All 4 steps (`s1`–`s4`) ran in `CARGO_TARGET_DIR = /Users/aditya/Documents/Claude Projects/ScormCraft/target/ct-m84` with per-step `fmt` + `clippy --all-targets -- -D warnings` + `test`, three `wasm-release` web player builds (`p1`–`p3`), one full workspace CI gate (`g1`, passed on the first attempt), and the release editor perf suite (`perf`):

- **Per-step checks (`s1`–`s4`):**
  - `s1` (`s1-check1.log` → `s1-neonfix-check.log`, 11 affected crates): **5,480 passed; 0 failed; 22 ignored**; `fmt` and `clippy` clean (0 warnings). *(Inside the macOS agent sandbox, 2 `coursecraft` autosave tests hit sandbox-blocked `/bin/ps`; the driver's unsandboxed check passed all 289 `coursecraft` tests with 0 failures.)*
  - `s2` (`s2-check1.log`, 10 affected crates): **5,708 passed; 0 failed; 24 ignored** (including `published_corpus` compiling cleanly with 1 ignored); `fmt` and `clippy` clean (0 warnings).
  - `s3` (`s3-check1.log` → `s3-neonfix-check.log`, `coursecraft-scorm-import` + `coursecraft-cli`): **454 passed; 0 failed; 2 ignored** (`289` + `165`); `fmt` and `clippy` clean (0 warnings).
  - `s4` (`s4-check1.log` → `s4-neonfix-check.log`, `coursecraft-logic` + `coursecraft-cli`): **711 passed; 0 failed; 1 ignored**; `fmt` and `clippy` clean (0 warnings).
- **Web player builds (`cargo xtask build-player`, `trunk build --release`):**
  - `p1` (`p1-player.log`, after `s1`): **passed** (`2m 30s` `wasm-release` compile, `✅ success`; 15 pre-existing `dead_code` warnings in `coursecraft-playback`).
  - `p2` (`p2-player.log`, after `s2`): **passed** (`1m 39s` `wasm-release` compile, `✅ success`; same 15 pre-existing warnings).
  - `p3` (`p3-player.log`, after `g1`): **passed** (`0.46s` incremental `wasm-release` compile, `✅ success`; same 15 pre-existing warnings).
- **Full workspace CI gate `g1` (`g1-1.log`, after `s4`):** **passed on attempt 1**
  - `cargo fmt --all --check`: passed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 warnings (`1m 21s`).
  - `cargo test --workspace`: **6,879 passed; 0 failed; 26 ignored** (`4m 03s` build).
  - `cargo xtask layers`: `layers: ok`.
  - `cargo check --target wasm32-unknown-unknown` (22 wasm crates): passed (`1m 12s`; 15 pre-existing `dead_code` warnings in `coursecraft-playback`).
- **Release editor perf suite (`perf` — `perf.log`, after `p3`):**
  - `release` profile build (`4m 21s`) into `ct-m84/release`; `coursecraft-ui-egui` `perf_tests`: **12 passed; 0 failed; 0 ignored** (`2,132` filtered out) in `2.87s` (`neon_bughunt_tests`: `0 passed; 0 failed; 5 filtered out`).

## Measured Performance (`perf.log`) vs. Baseline

`docs/testing/m84-plan.md` does not define an M84-specific numeric baseline. The real numbers measured in `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m84/perf.log` are compared below against each stage's budget and the recorded `docs/performance.md` baseline (where recorded). *(Only the `coursecraft-ui-egui` release `perf_tests` suite ran in `perf.log`; `coursecraft-cli` `big_course` was not part of the M84 gate.)*

| Stage (`perf.log`) | Budget | `docs/performance.md` Baseline (median / p95) | Measured (`perf.log`) | Note |
|---|---|---|---|---|
| `check spelling, open` | `250 ms` | `31 ms` | `38.37 ms` | Pass |
| `check spelling, ignore step` | `33 ms` | `9.5 / 10.0 ms` | `0.49 / 0.64 ms` | Pass (`20 issues`) |
| `idle` (300-slide course) | `16 ms` | `2.1 / 2.2 ms` | `0.47 / 0.48 ms` | Pass |
| `select slide 150` | `33 ms` | `2.1 / 2.1 ms` | `0.74 / 0.93 ms` | Pass |
| `scroll slide list` | `33 ms` | `1.9 / 2.1 ms` | `0.38 / 0.38 ms` | Pass |
| `typing in a text field` | `33 ms` | `2.0 / 2.0 ms` | `0.57 / 0.58 ms` | Pass |
| `first frame` | `500 ms` | `13 ms` | `10.00 ms` | Pass |
| `insert interaction + undo` | `100 ms` | `2.0 / 2.2 ms` | `1.64 / 2.17 ms` | Pass (`8 kinds`) |
| `low-end lite 300 slides` | `33 ms` | — | `15.90 / 49.47 ms` | Test `ok` (median under budget; p95 `49.47 ms` over `33 ms` display budget; `media 4.4 MiB, undo 0.0 KiB`) |
| `command search 300x50` | `16 ms` | — | `1.83 / 2.77 ms` | Pass |
| `hover preview 300 slides` | `16 ms` | — | `0.57 / 0.60 ms` | Pass |
| `preview_closed_panels` | `16 ms` | — | `0.53 / 0.55 ms` | Pass |
| `type on canvas with spell check` | `33 ms` | `0.42 / 0.44 ms` | `0.80 / 0.83 ms` | Pass |
| `undo / redo move` | `33 ms` | `8.2 / 8.7 ms` (M33 target `≤ 6.5 / 7.5 ms`) | `3.70 / 3.99 ms` | Pass (`30 cycles`) |
| `visit every slide` | `33 ms` | `1.9 / 1.9 ms` | `0.47 / 0.83 ms` | Pass (`rss 292 -> 293 MB`) |
| `visit every slide, real pictures` | `33 ms` | `4.2 / 7.0 ms` | `0.47 / 0.84 ms` | Pass (`rss 295 -> 295 MB, media 0.2 MiB, 1 decoded pictures`) |

## Skipped Steps & Open Concerns

- **Skipped steps (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m84/SKIPPED`):**
  - File does **not exist** — zero steps were skipped (`s1`–`s4`, `p1`–`p3`, `g1`, and `perf` all ran and passed).
- **Open concerns from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m84/REVIEW.md` and driver logs:**
  1. **Pre-existing PR #31 bug in `clock_next_wake` for timeline motion paths (`REVIEW.md` `CONCERN` on `s2`, `crates/logic/src/lib.rs` lines 2805–2966, commit `b3c4cab2`):** `clock_next_wake` does not check `obj.motion_paths` for `MotionPath.start_ms`. On a slide without a seekbar (`has_seekbar == false`) and no earlier timed event, `Player::next_wake_ms()` can sleep past `start_ms` (including `start_ms: Some(0)`, where `Player::start()` leaves `running_paths` empty until the first `tick(dt)` and `next_wake_ms()` returns `Some(duration_ms)` instead of `Some(0)`). Recommend a small follow-up fix in `clock_next_wake` plus a `coursecraft-logic` unit test covering `start_ms: Some(0)` and `start_ms: Some(1000)` on a seekbar-less slide.
  2. **Missing `CHANGELOG.md` bullet for Picture Styles / designer frames (`REVIEW.md` owner note carried from `s1` through `s4`):** `m83a3` itself omitted a `CHANGELOG.md` bullet for the Picture Styles gallery and 18 designer frames (only PowerPoint picture import was listed), and adding it was outside `s4`'s brief. Add a concise bullet under `## Unreleased` in `CHANGELOG.md` before release.
  3. **Closed review findings (`s1`, `s3`, `s4`):** Each of `s1`, `s3`, and `s4` received `Verdict: FIX` on first review; Hydrogen's two automated fix retries failed checks and were dropped on all three steps, and Neon's fixer pass resolved every finding (`Verdict: FIXED`) and passed crate checks before proceeding.
  4. **Ignored private-corpus test (`crates/scorm-import/tests/published_corpus.rs`):** Compiled cleanly in `s2` and `g1` (`1 ignored`), but could not execute against real published Storyline zips because `COURSECRAFT_PUBLISHED_SAMPLES` is unset in the driver environment.
  5. **Pre-existing `wasm32-unknown-unknown` compiler warnings:** `g1-1.log` and `p1`–`p3` emit the same 15 pre-existing `dead_code` warnings in `coursecraft-playback`.
  6. **`low-end lite 300 slides` p95 in `perf.log`:** The test passed (`ok`) with `median 15.90 ms`, while `p95` measured `49.47 ms` (above the `33 ms` display budget; consistent with prior `m83a3` `49.75 ms` and `m79` `49.81 ms`).

## Owner Manual Verification Checklist

Combining the verification and release items in `docs/testing/m84-plan.md` and `docs/testing/m83-plan.md` ("Merge and finish") with the open concerns above:

- [ ] **Run `published_corpus` against the private Storyline-published samples:** run `COURSECRAFT_PUBLISHED_SAMPLES=/path/to/zips cargo test -p coursecraft-scorm-import --test published_corpus -- --ignored --nocapture` on `m84` and verify both owner packages rebuild cleanly with 0 validation errors.
- [ ] **Add the missing Picture Styles / designer frames bullet to `CHANGELOG.md` (`## Unreleased`):** cover the 18 designer frames, 12 Classic styles, frame options (colour, accent, thickness, Remove style), and Reset Picture clearing frames alongside the existing M83 and PR #31 bullets.
- [ ] **Decide on / land the `clock_next_wake` follow-up (`crates/logic/src/lib.rs`):** fix `next_wake_ms()` for timeline-started motion paths (`MotionPath.start_ms`) on seekbar-less slides (or defer explicitly as a post-release fix).
- [ ] **Web-editor visual pass of the Picture Styles gallery, framed pictures, and combined M83 features (`m83-plan.md` "Merge and finish"):** open **Picture Tools › Format › Picture Styles**, check Designer (18) and Classic (12) tiles, hover preview, Frame colour, Accent colour, Thickness, Remove style, and Reset Picture; verify a framed picture with **Zoom Picture** enabled opens and closes cleanly in Preview/player; spot-check bullets & numbering, button icons, and button sets.
- [ ] **Spot-check PR #31 fixes in the app:** test timeline cursor scrubbing/playback, timeline-started motion paths, `.story` triggered-audio import, and importing a Storyline-published SCORM `.zip` via **File › Import › SCORM Package…**.
- [ ] **Final verify, push, and release (`m84-plan.md`):** confirm nothing unexpected is left uncommitted, review the `--no-ff` merge history on `m84`, run any final fresh-target check if needed, push, and cut the release.
