# M92b Report: Motion Paths That Don't Drift

**Milestone:** M92b (bug fix shipped with M92 — `T1`–`T3`, steps `S1`–`S5`)
**Plan:** [`docs/testing/m92b-plan.md`](m92b-plan.md)
**Branch / Worktree:** `m92b` (`target/wt-m92b`)
**Implementer / Reviewer:** Briefs by Gemini 4 Neon; implementation by Gemini 4 Hydrogen (`agy`, medium); per-step review and fixes by Gemini 4 Neon.
**Scope:** Bug fix for yudark's report (2026-12-14) of a Relative motion path drifting off the slide on repeated hovers, across 5 steps (`S1`–`S5`): `MotionPathRestart` model and non-drifting per-path home runtime (`T1`: `S1`), `Action::MoveToStart` model, validation, runtime, trigger editor UI, Logic Guard / Why? panel, and engine cleanup (`T2`: `S2`–`S3`), Animate inspector **When started again** control and CLI/engine command support (`T3.1`: `S4`), and preview/web-player parity tests plus UI/spec/changelog docs (`T1.6`, `T2.4`, `T3.2`: `S5`).
**UI contract & clean-room:** `docs/ui/feature-parity.md` updated (`236` ✅ / `7` 🟡 / `4` ⛔ / `12` 🚫/—); `docs/ui/panels.md`, `docs/cli.md`, `docs/spec/course-model.md`, `docs/spec/triggers.md`, and `CHANGELOG.md` (`## Unreleased`, crediting `Thanks to yudark.`) updated.

## What Shipped Per Step (`S1`–`S5`)

| Step | Task | Summary | Review Verdict |
|---|---|---|---|
| **S1** | T1 (path restart rule & non-drifting runtime) | Added `MotionPathRestart` (`Stay` default/omitted on serialize, `StartOver`, legacy `Continue`) on `MotionPath` (`coursecraft-course`, rejecting unknown values); added runtime-only `path_homes` and `finished_paths` to `PlayerState` and `Lightbox` (`coursecraft-logic`, reset on slide/lightbox entry, saved/restored around lightboxes, never in `suspend_data`); updated `start_path`, `start_timeline_paths`, `advance_running_paths`, and `timeline_path_pose` so `Stay` anchors to home and ignores post-end starts (`auto_reverse` + `Stay` reruns from home), `StartOver` always restarts from home, `Continue` keeps legacy behaviour, and chaining a different path still continues from the current pose; updated `docs/spec/course-model.md` and `docs/spec/triggers.md`. Review fix strengthened `m92b_motion_tests.rs` assertions for mid-trip and final `rotation_deg` on both relative and absolute paths and added mid-trip `timeline_path_pose` agreement plus post-revisit `running_paths` / completion-count checks. | `FIXED` |
| **S2** | T2 core (`MoveToStart` model, validation & runtime) | Added `Action::MoveToStart { object, duration_ms, easing }` (default `500` ms, `0` = jump, clamped `0..=60_000`, `Easing::EaseOut`) with object/duration validation and master ID resolution (`coursecraft-course`); added `RunningReturn`, `sample_return_pose`, `wrap_deg_shortest`, `move_to_start`, and `advance_running_returns` (`coursecraft-logic`), clearing `finished_paths` immediately and `path_homes` on arrival, stopping running paths/returns, preserving freeform `object_positions` and unmoved graded drag offsets, emitting no `animation_completes` event, requesting frames via `next_wake_ms_with`, and saving/restoring around lightboxes; wired downstream match arms in `coursecraft-engine` and `coursecraft-ui-egui` and updated `docs/spec/course-model.md` and `docs/spec/triggers.md`. | `OK` |
| **S3** | T2 UI & cleanup (trigger editor, Why? panel, engine) | Wired `ActionTag::MoveToStart` (**Move back to start**, placed right after **Move on path**) in `crates/ui-egui/src/triggers.rs` with Object picker, Duration (`0.0..=60.0` s with `"0 s jumps back immediately"` tooltip), and Easing picker (all `tl!`, sentence case), plain-language trigger summary, and adjusted `combo_popup_height` (`0.85` → `0.90`) for 30 actions; verified Logic Guard and Preview **Why?** panel descriptions and added laptop-size reachability tests (`1280×720`, `1366×768`, `1536×864`). Review fix updated `m92b_t2_engine_deletes_and_duplicates_move_to_start_triggers` to fire from a separate button so `object.delete` genuinely exercises `GoneRefs::action` for `Action::MoveToStart` rather than short-circuiting on `GoneRefs::event`. | `FIXED` |
| **S4** | T3.1 & CLI (engine commands & Animate inspector) | Added optional `restart` parameter to `object.add_motion_path` (default `Stay`) and `object.update_motion_path` (`coursecraft-engine`, updating `REGISTRY`, `r5_01_registry_golden_lock`, and `docs/cli.md`, rejecting invalid values before mutation); added the **When started again** combo (`Stay at the end` / `Start over`, single-step undo) to each motion-path card in `crates/ui-egui/src/properties/slide.rs`, showing legacy `Continue` as `Continue from here (legacy)` with a wrapped note while keeping it unselectable, plus laptop-size reachability tests. | `OK` |
| **S5** | T1.6, T2.4, T3.2 (preview/player parity & docs) | Added preview (`crates/ui-egui/src/preview_window_tests.rs`) and web player (`apps/coursecraft-player/src/tests.rs`) parity tests exercising yudark's Relative `stay` hover-in + `move_to_start` hover-out loop (10 rapid partial/full cycles in preview; 20 fast cycles + `next_wake_ms_with` checks in player), `start_over` + `0` ms jump, and `stay` without return, verifying zero drift between `Player` and `coursecraft_render::compose`; updated `docs/ui/panels.md`, `docs/ui/feature-parity.md`, and `CHANGELOG.md` (`## Unreleased`, `Thanks to yudark.`). Review fix recounted `docs/ui/feature-parity.md` Summary (`Animation, transitions, timeline` `29` → `30`, `Total` `235` → `236`) and reverted an unrelated raw-string delimiter change in untouched `test_course()`. | `FIXED` |

## Test Coverage (`30` `m92b_*` tests)

| Step | Crate / File | Tests | Coverage |
|---|---|---:|---|
| **S1** | `coursecraft-course` (`tests.rs`) | 1 | `m92b_t1_motion_path_restart_defaults_omits_and_rejects_unknown` |
| **S1** | `coursecraft-logic` (`m92b_motion_tests.rs`) | 11 | `m92b_t1_stay_ignores_starts_after_end_and_fires_no_completion`, `m92b_t1_start_over_runs_from_home_with_same_end_every_time`, `m92b_t1_mid_trip_restart_returns_to_home_no_drift_relative_and_absolute`, `m92b_t1_twenty_fast_restarts_end_exact_with_zero_drift`, `m92b_t1_chaining_two_different_paths_still_continues`, `m92b_t1_auto_reverse_with_stay_runs_round_trip_every_time`, `m92b_t1_continue_keeps_legacy_behaviour`, `m92b_t1_slide_reentry_resets_home_and_finished_marks`, `m92b_t1_lightbox_round_trip_saves_and_restores_home_and_finished`, `m92b_t1_suspend_data_excludes_path_homes_and_finished_paths`, `m92b_t1_timeline_start_and_timeline_path_pose_follow_restart_rule` |
| **S2** | `coursecraft-course` (`tests.rs`) | 1 | `m92b_t2_move_to_start_defaults_and_validation` |
| **S2** | `coursecraft-logic` (`m92b_motion_tests.rs`) | 6 | `m92b_t2_hover_start_stay_and_hover_end_move_to_start_never_drifts`, `m92b_t2_move_to_start_mid_trip_glides_offset_and_orient_rotation_to_zero`, `m92b_t2_zero_duration_jumps_immediately_and_allows_stay_rerun`, `m92b_t2_fires_no_animation_completes_event`, `m92b_t2_drag_offsets_preserved_unless_moved_by_path`, `m92b_t2_next_wake_ms_and_pause_and_lightbox_and_suspend_for_return` |
| **S3** | `coursecraft-course` (`m51_logic_guard_tests.rs`) | 1 | `m92b_t2_logic_guard_treats_move_to_start_like_move_on_path` |
| **S3** | `coursecraft-engine` (`tests.rs`) | 1 | `m92b_t2_engine_deletes_and_duplicates_move_to_start_triggers` |
| **S3** | `coursecraft-ui-egui` (`tests.rs`) | 2 | `m92b_t2_trigger_editor_move_to_start_round_trip_and_summary`, `m92b_t2_trigger_editor_move_to_start_reachable_at_laptop_sizes` *(also extended `d1_2_all_action_and_event_tags_switch_and_commit_cleanly` in `m27_triggers_states_tests.rs` for `ActionTag::MoveToStart`)* |
| **S3** | `coursecraft-ui-egui` (`m51_why_panel_tests.rs`) | 1 | `m92b_t2_why_panel_describes_move_to_start_trigger` |
| **S4** | `coursecraft-engine` (`tests.rs`) | 1 | `m92b_t3_motion_path_commands_set_restart_undo_and_reject_unknown` *(also updated `r5_01_registry_golden_lock`)* |
| **S4** | `coursecraft-ui-egui` (`u8_inspector_tests.rs`) | 3 | `m92b_t3_animate_inspector_restart_row_picks_and_undoes`, `m92b_t3_animate_inspector_legacy_continue_shows_note_and_cannot_be_picked`, `m92b_t3_animate_inspector_restart_reachable_at_laptop_sizes` |
| **S5** | `coursecraft-ui-egui` (`preview_window_tests.rs`) | 1 | `m92b_t2_preview_hover_path_and_move_to_start_never_drifts` |
| **S5** | `coursecraft-player` (`tests.rs`) | 1 | `m92b_t2_web_player_agrees_with_preview_on_hover_path_and_move_to_start` |

## Driver Gates & Player Builds

- **Per-step checks (`s1`–`s5`):** All 5 implementation steps and all 3 Neon review-fix rounds (`s1`, `s3`, `s5`) passed `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and crate test suites on attempt 1 with zero retries.
- **Full gate (`cargo xtask ci` — `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `layers: ok`, `story-catalog`/`story-model`, `wasm32-unknown-unknown` check across 22 crates):**
  - `g1` (after `S3`): passed on attempt 1 (`107` test suites: `8,101 passed; 0 failed; 30 ignored`; `layers: ok`; `story-catalog: ok (615 elements)`; `story-model: ok (615 elements in 12 modules)`; `wasm32-unknown-unknown` check clean).
  - `g2` (after `S5`): passed on attempt 1 (`107` test suites: `8,107 passed; 0 failed; 30 ignored`, `+30` over M92's `8,077`; `layers: ok`; `story-catalog: ok (615 elements)`; `story-model: ok (615 elements in 12 modules)`; `wasm32-unknown-unknown` check clean).
- **Web player builds (`cargo xtask build-player`):**
  - `p1` (after `S2`): clean `wasm-release` build (`3m 33s`, `INFO ✅ success`), emitting `coursecraft-player-78e30003f8ac07cd_bg.wasm`: `11,211,460 B` raw (`10.69 MiB`), `4,199,116 B` gzip (`4.00 MiB`).
  - `p2` (after `g2`): incremental `wasm-release` build (`0.47s`, `INFO ✅ success`; `S3`–`S5` made no non-test changes to web player production crates), `wasm-opt` verified `coursecraft-player-78e30003f8ac07cd_bg.wasm`: `11,211,460 B` raw (`10.69 MiB`), `4,199,116 B` gzip (`4.00 MiB`) (`+0 B, +0.0%`).
- **Release editor perf suite (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m92b/perf.log`):** Passed (`13 passed; 0 failed; 0 ignored` in `3.09s`; `neon_bughunt_tests`: `0 passed; 0 failed`).

## Measured Performance vs. Baseline

[`docs/testing/m92b-plan.md`](m92b-plan.md) does not define a separate M92b performance baseline; the table below compares the real measured M92b release run (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m92b/perf.log`) against the prior recorded M92 baseline ([`docs/testing/m92-report.md`](m92-report.md)).

| Stage | Budget | Prior Baseline (M92 `perf.log`) | M92b (`perf.log`) | Notes |
|---|---:|---:|---:|---|
| `check spelling, open` | 250 ms | `65.49 ms` | `64.46 ms` | Well under budget |
| `check spelling, ignore step` (20 issues) | 33 ms | `0.55 ms` / `0.75 ms` | `0.56 ms` / `0.84 ms` | Well under budget |
| `idle` (300 slides) | 16 ms | `0.55 ms` / `0.59 ms` | `0.55 ms` / `0.56 ms` | Unchanged |
| `select slide 150` | 33 ms | `0.85 ms` / `1.04 ms` | `0.84 ms` / `1.03 ms` | Unchanged |
| `scroll slide list` | 33 ms | `0.46 ms` / `0.47 ms` | `0.46 ms` / `0.47 ms` | Unchanged |
| `typing in a text field` | 33 ms | `0.67 ms` / `0.70 ms` | `0.67 ms` / `0.68 ms` | Unchanged |
| `first frame` | 500 ms | `10.50 ms` | `10.86 ms` | Well under budget |
| `insert interaction + undo` (8 kinds) | 100 ms | `1.73 ms` / `4.00 ms` | `1.73 ms` / `3.56 ms` | Median unchanged; well under budget |
| `low-end lite 300 slides` | 33 ms | `15.95 ms` / `49.81 ms` | `16.39 ms` / `51.60 ms` | `media 4.4 MiB, undo 0.0 KiB` (median under 33 ms; p95 pre-existing first-visit decode) |
| `command search 300x50` | 16 ms | `1.95 ms` / `2.88 ms` | `1.96 ms` / `2.93 ms` | Unchanged |
| `hover preview 300 slides` | 16 ms | `0.67 ms` / `0.84 ms` | `0.66 ms` / `0.82 ms` | Unchanged |
| `preview_closed_panels` | 16 ms | `0.09 ms` / `0.09 ms` *(M90 plan baseline: `0.59 / 0.62 ms`)* | `0.09 ms` / `0.09 ms` | Holds M90 gain |
| `m90-bench edit_200_slides` | — | `1.13 ms` median / `2.27 ms` worst *(M90 plan baseline: `1.68 / 2.82 ms`)* | `1.15 ms` median / `2.29 ms` worst | Median holds M90 gain |
| `type on canvas with spell check` | 33 ms | `0.85 ms` / `0.87 ms` | `0.86 ms` / `0.88 ms` | Unchanged |
| `undo / redo move` (30 cycles) | 33 ms | `3.35 ms` / `3.68 ms` | `3.43 ms` / `3.75 ms` | Well under budget |
| `visit every slide` | 33 ms | `0.56 ms` / `0.91 ms` (`rss 298 -> 298 MB`) | `0.56 ms` / `0.91 ms` (`rss 297 -> 297 MB`) | Unchanged |
| `visit every slide, real pictures` | 33 ms | `0.56 ms` / `0.91 ms` (`rss 300 -> 300 MB, media 0.2 MiB, 1 decoded pictures`) | `0.56 ms` / `0.92 ms` (`rss 299 -> 299 MB, media 0.2 MiB, 1 decoded pictures`) | Unchanged |
| Web player `.wasm` (`coursecraft-player*_bg.wasm`) | — | `11,140,887 B` raw (`10.62 MiB`) / `4,173,389 B` gz (`3.98 MiB`) *(M91/M92 cached)* | `11,211,460 B` raw (`10.69 MiB`) / `4,199,116 B` gz (`4.00 MiB`) *(M92b `p1`/`p2`, clean build)* | `+70,573 B` raw / `+25,727 B` gz over M91 binary (includes both M92 and M92b player code) |

## Skipped Steps & Open Concerns

- **Skipped steps:** None (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m92b/SKIPPED` does not exist; all 5 steps `S1`–`S5` completed and committed).
- **Review findings (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m92b/REVIEW.md`):**
  - 3 steps (`S1`, `S3`, `S5`) received a Neon `FIX` pass and every finding was fixed and re-verified `FIXED`.
  - 2 steps (`S2`, `S4`) received `OK` on first review with no fixes needed.
  - **Zero open `FIX` or `CONCERN` items remain in `REVIEW.md`.**

## Owner's Manual Verification Checklist

From [`docs/testing/m92b-plan.md`](m92b-plan.md) (`T1`–`T3`):

- [ ] **Rebuild yudark's hover case in Preview and the web player:** Create a box with a **Relative** motion path and two plain triggers — `Hover starts` → **Move on path** and `Hover ends` → **Move back to start** — and hover in and out rapidly and repeatedly (both mid-trip and after finishing) in editor Preview and in a published web package; confirm the box returns cleanly to its exact starting spot every time and never drifts off the slide.
- [ ] **Check `When started again` options in the Animate inspector:** Verify the motion path card shows **When started again** with **Stay at the end** (default) and **Start over** (single-step Undo, reachable at `1280×720`, `1366×768`, and `1536×864`). Confirm **Stay at the end** ignores repeat starts after completion, **Start over** reruns from home each time, and a **Play back to start** (`auto_reverse`) path with **Stay at the end** still bounces on every hover.
- [ ] **Check legacy `continue` hiding:** Open a course whose `course.json` sets `"restart": "continue"` on a motion path and confirm the Animate inspector shows `Continue from here (legacy)` with its explanatory note, does not offer `Continue` in the dropdown, and preserves legacy continue-from-here playback until changed.
- [ ] **Check Move back to start in the Trigger editor:** Confirm **Move back to start** appears right after **Move on path** with Object, Duration (`0 s` jumps immediately), and Easing controls (reachable at laptop sizes), reads cleanly in the Triggers list and Preview **Why?** panel, deletes cleanly when its target object is deleted, and remaps when the slide is duplicated.
- [ ] **Changelog sign-off:** Review the two M92b entries in `CHANGELOG.md` (`## Unreleased`, including `Thanks to yudark.`) before merging and releasing.
