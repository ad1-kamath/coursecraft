# M90c Report: Aurelie's Feedback (Quick Wins)

**Milestone:** M90c (Aurelie's feedback on 0.9.2, items 7–9)
**Plan:** [`docs/testing/m90c-plan.md`](m90c-plan.md)
**Source feedback:** [`docs/user-feedback/0.11.0/feedback-2026-12-11.md`](../user-feedback/0.11.0/feedback-2026-12-11.md) (items 7–9) and `aurelie-slide-size-dialog.png`
**Branch / Worktree:** `target/wt-m90c` (based on `m90b`)
**Implementer / Reviewer:** Briefs by Gemini 4 Neon; implementation by Gemini 4 Hydrogen (`agy`, medium); per-step review and fixes by Gemini 4 Neon.
**Scope:** Live canvas drag preview for property drag fields (`S1`–`S3`), status-bar Preview buttons (`S4`), and the Slide size dialog collapse fix (`S5`).

## What Shipped Per Step (`S1`–`S5`)

| Step | Plan Item | Summary | Review Verdict |
|---|---|---|---|
| **S1** | Item 1 (engine & helper) | Added `Session::preview_slide_commands` in `crates/engine/src/lib.rs` (clones only the target slide via `SlideLoc::find_editable`, validates `SingleSlide` commands, reroutes connectors on success, and restores the original slide without mutating course state, revision, validation cache, or undo/redo history). Created shared `crates/ui-egui/src/drag_preview.rs` (`DragPreviewState`, `DragPhase`, `track_drag_value`, `live_committed_*`, `submit_preview`, `clear_preview_for`, `cancel_active_drag`), wired `DragPreviewState` and `drag_preview_seq` into `ui_state.rs`, `lib.rs` (`sync_drag_preview`, clear on `run`/`run_batch`), and `canvas/mod.rs` (preview slide rendering, overlays, and Escape cancelling an active drag without clearing selection). Review fix wired post-canvas repaint requests (`after_canvas` and on clear/cancel), canvas Escape repaint, `mark_cancelled` on keyboard Escape cancel, non-finite float/clamp guards, and `saturating_add(1)` on pass counters. | `FIXED` |
| **S2** | Item 1 (text, shape, fill, outline, shadow, glow & ribbon) | Wired `drag_preview` across `crates/ui-egui/src/properties/shape_text.rs` (Font size, Spacing, custom line spacing, Space before/after, text box insets, state-extra opacity/frame/rotation, linear/radial gradient & stop controls, shadow/glow opacity/offset/blur/size, outline width & dash length/gap), callers in `properties/mod.rs` and `table_chart.rs` (routing state-edited text previews via `route_text_set_to_state`), and `crates/ui-egui/src/ribbon/mod.rs` (`numbering_menu` Start at, `line_height_menu` Exactly / At least). Fixed `set_color_alpha_percent` and `apply_color_alpha` to extract unmultiplied RGB (`to_srgba_unmultiplied`) so repeated preview/commit calls do not darken RGB channels. Review fix injected `row`/`column` for table-cell live preview, cancelled/restored custom line spacing on Escape, resolved ribbon paragraph targets via `slide.object(obj_id)` filtered to paragraph-supporting kinds with stale popup temp cleanup, cleared preview on invalid/drag-back-to-origin states, and added finiteness guards on state-extra frame fields. | `FIXED` |
| **S3** | Item 1 (remaining numeric fields) | Wired `drag_preview` across all remaining property and contextual drag fields: `properties/mod.rs` (multi-select text size, outline width, opacity, rotation; single-object opacity, text/path outline width, frame X/Y/W/H, timing start/end, rotation; `show_paired_committed_row`), `properties/slide.rs` (motion-path points), `size_panel.rs` (width, height, scale W/H, rotation, state scale, position X/Y), `effect_3d_ui.rs` (tilt, turn, perspective, depth, bevel W/H), `picture_style.rs` (soft edge, reflection size/opacity/gap/blur, brightness, contrast), `properties/table_chart.rs` (outer/inner border widths), `properties/inputs.rs` (dial angles, timer duration/font size, slider/dial/meter min/max/step, scroll-panel content height), `icon_ui.rs` (outline width, background padding), `states.rs` (state scale), and `ribbon/contextual.rs` (spotlight opacity/padding, contextual frame X/Y/W/H, table row height/column width). Review fix restored mixed multi-select text size on Escape, wired `show_dash_controls` preview on multi-select Shape and single Path outlines, guarded `table_size_field` on 1-row/1-column tables against no-op commits, and added document-original change checks across multi-select/path/table/dial/timer/meter/slider/scroll-panel fields so drag-back clears preview without pushing no-op undo entries. | `FIXED` |
| **S4** | Item 2 | Added compact **Preview slide** (`F12`) and **Preview course** (`Shift+F12`) pills next to the slide size pill in `crates/ui-egui/src/status.rs` via `draw_status_pill_enabled` (muted disabled styling, `WidgetInfo::labeled`, shortcut tooltips, and disabled reasons matching `menu::show_preview_menu_items` and `toolbar::preview_slide`), updated `status::show_status_bar` in `lib.rs` to pass `&mut requests`, and documented the buttons in `docs/ui/shell-panels-dialogs.md` and `docs/ui/feature-parity.md`. | `OK` |
| **S5** | Item 3 | Fixed the bottom-up collapse of the Slide size dialog by wrapping `ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), ...)` inside `ui.horizontal(...)` in `dialog.footer` in `crates/ui-egui/src/slide_size_dialog.rs` and applying the same fix to the Import report dialog in `crates/ui-egui/src/status.rs`. Clamped cached `footer_h` in `crates/ui-egui/src/dialog.rs` (`Dialog::show_with_footer`) to `0.0..=(area.height() * 0.4).max(80.0)` with an `is_finite()` guard so a footer cannot collapse `max_body_height`. Added `("File", "Slide size…", "Slide size")` to `a6_9_fixed_footer_dialogs_on_short_screen_reopen_unclipped` in `bughunt_m26_a6_dialogs.rs`, added 20-frame `1024×600` stability and entry-point parity tests, and added the three M90c bullets under `## Unreleased` in `CHANGELOG.md` crediting `"Thanks to Aurelie."`. | `CONCERN` *(code & tests `OK`; `CHANGELOG.md` unstaged by driver)* |

## Test Coverage (`36` `m90c_*` tests; `+36` net CI tests)

| Step | Crate / File | Tests | Coverage |
|---|---|---:|---|
| **S1** | `coursecraft-engine` (`tests.rs`) | 3 | `m90c_s1_preview_slide_commands_returns_mutated_slide_without_touching_session`, `m90c_s1_preview_slide_commands_rejects_invalid_and_non_single_slide_cleanly`, `m90c_s1_preview_slide_commands_works_on_master_slide` |
| **S1** | `coursecraft-ui-egui` (`drag_preview.rs`) | 6 *(2 initial + 4 review fix)* | `m90c_s1_track_drag_value_preview_commit_and_escape_restore`, `m90c_s1_drag_preview_cache_reuses_unchanged_submission`, `m90c_s1_sync_requests_repaint_when_submitted_after_canvas`, `m90c_s1_canvas_escape_requests_repaint_and_preserves_selection`, `m90c_s1_keyboard_escape_cancel_marks_cancelled_this_pass`, `m90c_s1_live_committed_number_rejects_non_finite_values` |
| **S2** | `coursecraft-ui-egui` (`m90c_drag_preview_tests.rs`) | 10 *(5 initial + 5 review fix)* | `m90c_s2_font_size_drag_previews_live_commits_once_and_escape_restores`, `m90c_s2_letter_spacing_drag_previews_live_commits_once_and_escape_restores`, `m90c_s2_text_panel_space_before_live_preview`, `m90c_s2_shadow_blur_and_outline_width_live_preview_and_escape`, `m90c_s2_typing_number_and_arrow_keys_keep_working`, `m90c_s2_table_cell_font_size_drag_previews_live_and_commits_once`, `m90c_s2_custom_line_spacing_escape_restores_without_commit`, `m90c_s2_ribbon_paragraph_preview_mixed_selection_and_layer`, `m90c_s2_ribbon_numbering_escape_discards_temp_value`, `m90c_s2_drag_back_to_original_clears_stale_preview` |
| **S3** | `coursecraft-ui-egui` (`m90c_drag_preview_tests.rs`) | 10 *(6 initial + 4 review fix)* | `m90c_s3_frame_xywh_drag_previews_live_commits_once_and_escape_restores`, `m90c_s3_rotation_and_opacity_drag_previews_live_commits_once_and_escape_restores`, `m90c_s3_size_panel_width_and_scale_live_preview`, `m90c_s3_picture_brightness_and_3d_tilt_live_preview`, `m90c_s3_state_scale_and_multi_select_rotation_live_preview`, `m90c_s3_live_drag_preview_does_zero_full_course_clones` *(fails to compile in `--release`; see below)*, `m90c_s3_multi_select_mixed_text_size_escape_restores_mixed_state`, `m90c_s3_path_dash_length_drag_previews_live_and_escape_restores`, `m90c_s3_contextual_table_size_single_row_does_not_push_noop_undo`, `m90c_s3_drag_back_to_original_clears_preview_and_avoids_noop_commit` |
| **S4** | `coursecraft-ui-egui` (`m90c_status_dialog_tests.rs`) | 4 | `m90c_s4_status_bar_preview_slide_opens_single_slide_preview`, `m90c_s4_status_bar_preview_course_opens_full_course_preview`, `m90c_s4_status_bar_preview_buttons_disabled_in_master_view_and_bank_slide`, `m90c_s4_status_bar_preview_buttons_clean_at_1024x600` |
| **S5** | `coursecraft-ui-egui` (`m90c_status_dialog_tests.rs`, `bughunt_m26_a6_dialogs.rs`) | 3 *(+1 extended)* | `m90c_s5_slide_size_dialog_never_collapses_across_20_frames_at_1024x600`, `m90c_s5_slide_size_dialog_identical_across_entry_points`, `m90c_s5_import_report_dialog_footer_stable_across_20_frames`; extended `a6_9_fixed_footer_dialogs_on_short_screen_reopen_unclipped` with Slide size |

## Driver Gates & Player Build

- **Per-step checks (`s1`–`s5`):** All 5 implementation steps and all 3 Neon review-fix rounds (`s1`–`s3`) passed `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and crate tests on attempt 1 with zero implementation retries.
- **Full gate (`cargo xtask ci` — `layers: ok`, `wasm32-unknown-unknown` checks, 107 test suites):**
  - `g1` (after `S3`): passed on attempt 1 (`7,831 passed; 0 failed; 30 ignored`).
  - `g2` (after `S5`): passed on attempt 1 (`7,838 passed; 0 failed; 30 ignored`).
- **Web player build (`cargo xtask build-player`):**
  - `p1` (after `g2`): passed — `coursecraft-player-b2fcee76166b731_bg.wasm`: `11,061,246 B` raw (`10.55 MiB`), `4,142,758 B` gzip (`3.95 MiB`), byte-identical to M90b `p4`.
- **Release editor perf suite (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90c/perf.log`):** **FAILED TO COMPILE** (`cargo test --release -p coursecraft-ui-egui perf_tests -- --ignored --nocapture --test-threads=1`); recorded in `SKIPPED` as `perf failed`.

## Measured Performance vs. Baseline

`docs/testing/m90c-plan.md` sets no separate M90c performance baseline (the prior release baseline is M90b in [`docs/testing/m90b-report.md`](m90b-report.md) and [`docs/performance.md`](../performance.md)).

- **Editor release `perf_tests` (`perf.log`):** **No timing numbers measured.** `coursecraft-ui-egui` (lib test) failed to compile under `--release` with two `E0433` errors in `crates/ui-egui/src/m90c_drag_preview_tests.rs:1173` and `:1177` (`cannot find test_counts in coursecraft_engine`), because `m90c_s3_live_drag_preview_does_zero_full_course_clones` calls `coursecraft_engine::test_counts::full_course_clones()` unconditionally while `coursecraft_engine::test_counts` is gated behind `#[cfg(debug_assertions)]` (`crates/engine/src/lib.rs:25-26`).
- **Web player `.wasm` (`p1-player.log` vs. M90b `p4`):**

| Artifact | M90b Baseline (`p4`) | M90c (`p1`) | Delta |
|---|---:|---:|---|
| `coursecraft-player*_bg.wasm` (raw) | `11,061,246 B` (`10.55 MiB`) | `11,061,246 B` (`10.55 MiB`) | `+0 B` (unchanged) |
| `coursecraft-player*_bg.wasm` (gzip) | `4,142,758 B` (`3.95 MiB`) | `4,142,758 B` (`3.95 MiB`) | `+0 B` (unchanged) |

## Skipped Steps & Open Concerns

- **Skipped steps (from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90c/SKIPPED`):**
  - `perf failed` — all five implementation steps (`S1`–`S5`) completed, passed checks, and committed, but the post-gate release perf step failed to compile.
- **Review findings resolved:** `S1`, `S2`, and `S3` review `FIX` findings were fixed by Neon and re-verified `FIXED` with 13 added regression tests. `S4` was `OK`. `S5` code and tests were `OK` (`s5-findings.md` verdict `OK`).
- **Open concerns (from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90c/REVIEW.md` and `perf.log`):**
  1. **Release test build broken (`perf.log` / `SKIPPED` — blocks release perf check):** `m90c_s3_live_drag_preview_does_zero_full_course_clones` (`crates/ui-egui/src/m90c_drag_preview_tests.rs:1155-1184`) references `coursecraft_engine::test_counts::full_course_clones()` without `#[cfg(debug_assertions)]`. Gate the test (or the clone-count assertion) with `#[cfg(debug_assertions)]` and re-run `cargo test --release -p coursecraft-ui-egui perf_tests -- --ignored --nocapture --test-threads=1` before merging/releasing.
  2. **`CHANGELOG.md` left unstaged in the working tree (`S5` `REVIEW.md` `CONCERN`):** The three M90c bullets under `## Unreleased` (crediting `"Thanks to Aurelie."`) are present in `CHANGELOG.md` in the working tree, but were left unstaged/uncommitted outside commit `80cf8806` (skipped by the driver's commit filter). Stage and commit `CHANGELOG.md` before finishing the branch.
  3. **Pre-existing `wasm32` player build warnings (`p1`, `g1`–`g2`):** `coursecraft-playback` emits 15 pre-existing `dead_code` warnings on `wasm32`, and `wasm-bindgen` logs `warning: the target_features custom section is missing, likely due to strip = true` during `cargo xtask build-player` (unchanged from M90/M90b).

## Owner's Manual Verification Checklist

From [`docs/testing/m90c-plan.md`](m90c-plan.md) (items 1–3), `REVIEW.md`, and `perf.log`:

- [ ] **Fix `--release` test build & run perf suite:** Guard `m90c_s3_live_drag_preview_does_zero_full_course_clones` with `#[cfg(debug_assertions)]` (or equivalent), then run `cargo test --release -p coursecraft-ui-egui perf_tests -- --ignored --nocapture --test-threads=1` and verify all release perf budgets pass.
- [ ] **Stage and commit `CHANGELOG.md`:** Verify the three M90c entries under `## Unreleased` credit `"Thanks to Aurelie."` by name only and include `CHANGELOG.md` in the branch before merging.
- [ ] **Live drag preview with one undo step (item 1 — Aurelie):**
  - Drag property fields (font size, letter spacing, Spacing / Space before / Space after in the Text panel, fill/outline/shadow/glow, frame X/Y/W/H, Size panel, rotation, opacity, 3-D and picture effects, table border/size fields, slider/dial/timer/scroll-panel inputs, icon padding, and state scale) and confirm the canvas updates continuously while dragging.
  - Release and press Undo (`Ctrl/Cmd+Z`): confirm a single Undo step reverts the whole drag.
  - Drag a field and press `Escape` before releasing: confirm the original value is restored, no undo entry is added, and the object remains selected.
  - Click into numeric fields to type values and use Up/Down arrow keys: confirm keyboard entry still works normally.
- [ ] **Status bar Preview buttons (item 2 — Aurelie):**
  - Confirm compact **Preview slide** and **Preview course** buttons appear next to the slide size pill in the status bar with tooltips showing `F12` and `Shift+F12`.
  - Click each button and confirm it opens the same single-slide / full-course preview as the Slide tab.
  - Switch to Slide Master view and to a question-bank slide and confirm the buttons disable with clear tooltips, and check the status bar layout at `1024×600`.
- [ ] **Slide size dialog stability (item 3 — Aurelie):**
  - Open **Slide size** from the status bar pill, the Design tab, Course settings, Slide inspector, and menus at `1024×600` (and at normal desktop size).
  - Confirm it opens identically from every entry point, never shrinks from the bottom up or clips content, scrolls its body cleanly when short, and keeps its footer action buttons always visible.
