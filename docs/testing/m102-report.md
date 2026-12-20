# M102 Beginner-Tutorial Fixes Report

**Milestone:** M102 (built, reviewed and gated; pending release)
**Plan:** [`docs/testing/m102-plan.md`](m102-plan.md)
**Scope:** Eight open authoring-UI fixes from `target/m100/gap-report-fullcourse.md` §5 across five disjoint steps (`s1`–`s5`) in `coursecraft-ui-egui` plus UI doc updates (`docs/ui/feature-parity.md` totals verified at `245` ✅ / `7` 🟡 / `4` ⛔ / `12` 🚫/—). Item 8 (Gap #9, default Continue button on generated quiz feedback layers) was already shipped in M100 (`#55`, commit `b860183f`) and omitted from M102. No play-time behaviour in `coursecraft-logic` changed, no existing keyboard shortcuts changed, and no new dependencies were added.

## What Shipped Per Step (`s1`–`s5`)

| Step | Plan Item / Gap | Summary | Review Verdict |
|---|---|---|---|
| **s1** | Item 1 / Gap #3 | Enabled Picture Format ribbon controls (`PictureBrightness`, `PictureContrast`, `PictureRecolor`, `PictureStyles`, `PictureShape`, `PictureBorder`, `PictureEffects`, `PictureZoom`) for multi-selected pictures while keeping `Crop` and `ResetPicture` single-picture. Dispatches one `image.set_style` command (`"objects"`) when all selected pictures share the patch, and one atomic engine batch preserving each picture's unrelated adjustment, border, and frame settings when per-picture patches differ. **No Border** and **Remove style** now check the entire selection rather than only the primary picture. Updated `docs/ui/contextual-tabs.md` and `docs/ui/feature-parity.md`. | `CONCERN` *(fixed; open owner note below)* |
| **s2** | Items 2 & 3 / Gaps #4 & #10 | Split Course Map slide hit areas so double-clicking a slide title starts inline rename in place while double-clicking the thumbnail opens and pins the slide; added `F2` rename in Course Map with uncollapse/scroll-into-view, unified thumbnail+title culling bounds, reserved 28 pt title/editor slots, and minimum-zoom / collapsed-card overlap protection. Added localized **Preview this scene** (`Editor::open_preview_scene`) to `show_preview_menu_items` (`menu.rs`) and ribbon preview menus. Fixed stale UI doc rows in `docs/ui/ribbon.md`, `docs/ui/shell-panels-dialogs.md`, `docs/ui/contextual-tabs.md`, and `docs/ui/feature-parity.md`. | `FIXED` |
| **s3** | Items 4 & 7 / Gaps #22 & #16 | Made `Editor::media_fit_step` layer-aware so placing longer audio or video onto a selected slide layer (`drag_handles.rs`, `media_library.rs`, `question_media.rs`, `record_webcam.rs`, `audio_ai.rs`) auto-extends that layer's duration via `layer.update` in the same undo step without changing the base slide, with four full `tl!` status messages. Changed newly placed regular `PlacementTool::TextBox` objects (click point-text and drag area-text) to start empty and register with `fresh_placeholder`, discarding blank/whitespace-only boxes with zero undo step on click-away, Escape, or `flush_pending_edits()`. Updated three pre-existing initial-buffer assertions (`m37_point_text_ui_tests.rs`, `tests.rs`) and `docs/ui/feature-parity.md`. | `FIXED` |
| **s4** | Item 5 / Gap #8 | Allowed global `Key::C` (shortcut unchanged) to add a cue whenever timeline playback is active and no text field, inline edit, or modal/rename has focus (`shortcuts.rs`). Replaced plain ruler cue diamonds with chronologically sorted, numbered badges (`draw_numbered_cue_marker`, `Color32::WHITE` on `p.accent` for WCAG AA contrast in Light and Dark themes). Added `active_snap_ms` on `TimelineState` to paint a vertical dashed accent snap guide across all tracks (including Transcript and expanded bullet rows) when snapping to a cue or transcript word start, clearing immediately on Shift bypass or pointer release (`timeline.rs`, `timeline_bullets.rs`). Updated `docs/ui/shell-panels-dialogs.md` and `docs/ui/feature-parity.md`. | `FIXED` |
| **s5** | Items 6 & 9 / Gaps #11 & #27 | Added a live clamped `W × H` slide-pixel dimension pill in `draw_crop_overlay` (`canvas/overlays.rs`) while `crop_drag` is active, guarding non-finite dimensions and tight/non-finite clip bounds (`clamp_dimension_pill_origin`). Replaced the read-only course title label in the Publish dialog (`publish.rs`) with an editable single-line `TextEdit` that syncs on revision change, commits via `course.update` in one undo step on blur/Enter/Publish, rejects blank titles inline, reverts on Escape without closing the dialog, and disables while busy. Updated `docs/ui/shell-panels-dialogs.md` and `docs/ui/feature-parity.md`. | `FIXED` |

## Test Coverage (`27` `m102_*` tests)

All 27 new tests live in `coursecraft-ui-egui` and passed in the final workspace gate (`g1`):

| Step | File | Tests | Coverage |
|---|---|---:|---|
| **s1** | `m102_s1_picture_multiselect_tests.rs` | 5 | `m102_s1_picture_controls_enable_for_multiple_pictures_and_disable_for_mixed_selection`, `m102_s1_picture_styles_applies_to_multiple_pictures_in_one_undo_step`, `m102_s1_picture_border_shape_adjust_and_zoom_apply_to_multiple_pictures_in_one_undo`, `m102_s1_property_picks_preserve_each_pictures_other_settings`, `m102_s1_remove_style_and_border_when_only_second_picture_is_styled` |
| **s2** | `m102_s2_map_and_preview_tests.rs` | 7 | `m102_s2_course_map_double_click_title_renames_and_thumbnail_opens_slide`, `m102_s2_course_map_title_hit_target_is_at_least_24px`, `m102_s2_course_map_f2_starts_slide_rename_and_commits_in_one_undo`, `m102_s2_f2_reveals_hidden_slide`, `m102_s2_f2_at_minimum_zoom_and_collapsed_first_slide_unobstructed`, `m102_s2_preview_this_scene_menu_item_previews_only_current_scene_slides`, `m102_s2_preview_this_scene_is_localized_in_menu_and_ribbon` |
| **s3** | `m102_s3_layer_media_and_empty_textbox_tests.rs` | 6 | `m102_s3_audio_placed_on_layer_extends_layer_duration_in_one_undo`, `m102_s3_media_library_and_question_media_extend_layer_not_base_slide`, `m102_s3_timeline_fitted_status_is_fully_localized`, `m102_s3_flush_pending_edits_discards_blank_new_text_box_immediately`, `m102_s3_blank_new_text_box_click_and_drag_auto_discard_with_no_undo_step`, `m102_s3_typed_new_text_box_commits_normally_and_survives_click_away` |
| **s4** | `m102_s4_timeline_cues_and_snap_guide_tests.rs` | 4 | `m102_s4_c_adds_cue_during_playback_without_timeline_focus_and_blocks_in_text_input`, `m102_s4_ruler_cue_markers_paint_sequential_numbers`, `m102_s4_vertical_snap_guide_appears_when_snapping_to_cue_or_transcript_word_and_clears_with_shift`, `m102_s4_bullet_drag_snap_guide_clears_immediately_on_release` |
| **s5** | `m102_s5_crop_readout_and_publish_title_tests.rs` | 5 | `m102_s5_crop_drag_paints_live_pixel_dimensions_and_hides_when_idle`, `m102_s5_publish_dialog_edits_course_title_in_one_undo_and_commits_on_publish`, `m102_s5_publish_dialog_rejects_empty_title_and_accepts_character_by_character_typing`, `m102_s5_publish_dialog_escape_reverts_title_without_closing_dialog`, `m102_s5_dimension_pill_clamp_never_panics_on_tight_or_non_finite_clip` |

## Driver Gates and Perf

- **Per-step checks (`s1`–`s5`):** `s1`, `s3`, `s4`, and `s5` passed `cargo fmt --check`, strict Clippy (`-D warnings`), and `coursecraft-ui-egui` tests on attempt 1. `s2` failed attempt 1 on three UI/UX sweep tests (`m67_s10_course_map_status_pills_and_trigger_rows_have_accessible_names`, `uiux_sweep_scale_2_and_fixtures`, `uiux_sweep_all_surfaces`) and passed on attempt 2. All five post-review fix rounds (`s1`–`s5`) passed on attempt 1, bringing `coursecraft-ui-egui` unit tests from `2,869` to `2,894` passed (`0` failed, `15` ignored).
- **Full gate (`g1` — `cargo xtask ci`):** Passed on attempt 1:
  - `cargo fmt --all --check`: ok
  - `cargo clippy --workspace --all-targets -- -D warnings`: ok
  - `cargo test --workspace`: `112` test suites — **`8,989` passed; `0` failed; `36` ignored** (all `27` `m102_*` tests passed)
  - `layers: ok`, `story-catalog: ok (615 elements)`, `story-model: ok (615 elements in 12 modules)`
  - `cargo check --target wasm32-unknown-unknown` across all 22 wasm crates: ok
- **Web player build (`p1` — `cargo xtask build-player`):** Passed (`wasm-release` finished in `58.65s`, `INFO ✅ success`). Output: `coursecraft-player-e3ac3b6c5529289d_bg.wasm`: **`11,522,092 B` (`10.99 MiB`) raw; `4,324,515 B` (`4.12 MiB`) gzip**.
- **Release editor perf suite (`perf1` — `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m102/perf.log`):** Passed (`13 passed; 0 failed; 0 ignored` in `2.99s`; `neon_bughunt_tests`: `0 passed; 0 failed`).

### Measured Performance vs. Baseline

[`docs/testing/m102-plan.md`](m102-plan.md) does not define a separate numeric performance baseline; the table below compares the real measured M102 release run (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m102/perf.log`) against each test's printed budget and the prior recorded M101 release run ([`docs/testing/m101-report.md`](m101-report.md)). Repeated stages are shown as `median / p95`, one-shot stages as a single duration, and `edit_200_slides` as `median / worst`.

| Stage | Budget | Prior M101 (`perf.log`) | M102 (`perf.log`) | Notes |
|---|---:|---:|---:|---|
| `check spelling, open` | 250 ms | `44.32 ms` | `42.88 ms` | Well under budget |
| `check spelling, ignore step` (20 issues) | 33 ms | `0.56 ms` / `0.75 ms` | `0.57 ms` / `0.80 ms` | Well under budget |
| `idle` (300 slides) | 16 ms | `0.56 ms` / `0.58 ms` | `0.56 ms` / `0.57 ms` | Unchanged |
| `select slide 150` | 33 ms | `0.87 ms` / `1.06 ms` | `0.87 ms` / `1.05 ms` | Unchanged |
| `scroll slide list` | 33 ms | `0.46 ms` / `0.46 ms` | `0.45 ms` / `0.46 ms` | Unchanged |
| `typing in a text field` | 33 ms | `0.67 ms` / `0.68 ms` | `0.66 ms` / `0.68 ms` | Unchanged |
| `first frame` | 500 ms | `11.12 ms` | `11.41 ms` | Well under budget |
| `insert interaction + undo` (8 kinds) | 100 ms | `1.78 ms` / `2.42 ms` | `1.80 ms` / `2.43 ms` | Well under budget |
| `low-end lite 300 slides` | 33 ms | `15.15 ms` / `45.33 ms` | `15.35 ms` / `47.18 ms` | `media 4.4 MiB, undo 0.0 KiB` (median under 33 ms; p95 pre-existing first-visit decode) |
| `command search 300x50` | 16 ms | `1.97 ms` / `2.91 ms` | `1.97 ms` / `2.91 ms` | Unchanged |
| `hover preview 300 slides` | 16 ms | `0.67 ms` / `0.82 ms` | `0.67 ms` / `0.82 ms` | Unchanged |
| `preview_closed_panels` | 16 ms | `0.09 ms` / `0.10 ms` | `0.09 ms` / `0.10 ms` | Unchanged |
| `m90-bench edit_200_slides` | — | `1.14 ms` median / `1.59 ms` worst | `1.16 ms` median / `1.55 ms` worst | Unchanged |
| `type on canvas with spell check` | 33 ms | `0.87 ms` / `0.90 ms` | `0.86 ms` / `0.88 ms` | Unchanged |
| `undo / redo move` (30 cycles) | 33 ms | `3.53 ms` / `3.85 ms` | `3.62 ms` / `3.95 ms` | Well under budget |
| `visit every slide` | 33 ms | `0.55 ms` / `0.93 ms` (`rss 298 -> 299 MB`) | `0.56 ms` / `0.94 ms` (`rss 299 -> 299 MB`) | Unchanged |
| `visit every slide, real pictures` | 33 ms | `0.56 ms` / `0.93 ms` (`rss 301 -> 301 MB`) | `0.56 ms` / `0.94 ms` (`rss 301 -> 301 MB, media 0.2 MiB, 1 decoded pictures`) | Unchanged |

## Skipped Steps and Open Concerns

- **Skipped steps:** None (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m102/SKIPPED` does not exist; all five steps `s1`–`s5` completed and committed). Plan Item 8 (Gap #9, default Continue button on generated Correct/Incorrect quiz feedback layers) was already implemented in M100 (`#55`, commit `b860183f`) and omitted during planning.
- **Open concern from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m102/REVIEW.md`:**
  - **`s1` (`CONCERN`) — Multi-select single-property picture edits vs. single engine command:** For full presets, removals, zoom, and homogeneous multi-picture property edits, the UI dispatches one `image.set_style` command with `"objects"`. However, because `coursecraft-engine`'s `image.set_style` currently replaces nested fields (`adjust`, `outline`, `frame`) wholesale and the `s1` brief restricted changes to `coursecraft-ui-egui`, editing a single nested property across pictures with differing existing settings commits one atomic engine batch containing one `image.set_style` command per picture (preserving each picture's unrelated settings and still undoing in one step). If a strict single `image.set_style` command per pick is desired even for heterogeneous selections, owner approval is needed to add backward-compatible nested-field patching in `coursecraft-engine`.
- **Resolved review findings:** All five steps (`s1`–`s5`) received a `FIX` review pass, and every functional, localization, contrast, hit-testing, Escape-handling, and panic-guard finding was fixed and re-verified (`s2`–`s5` marked `FIXED`, `s1` marked `CONCERN` solely for the engine-scope note above).

## Owner's Manual Checklist

From [`docs/testing/m102-plan.md`](m102-plan.md) §3 (run in the desktop app via `cargo run -p coursecraft`):

- [ ] **Multi-select Picture Styles (`s1`):** Insert two photos on a slide, `Ctrl/Cmd+Click` both, switch to **Picture Tools › Format**: verify Picture Styles, Picture Shape, Picture Border, Picture Effects, Brightness, Contrast, Recolour, and Zoom Picture are enabled (while Crop and Reset Picture stay disabled with tooltip). Pick a Designer frame — both photos update together, and one `Ctrl/Cmd+Z` reverts both. Add a rectangle to the selection — Picture Styles disables cleanly.
- [ ] **Course Map slide rename & `F2` (`s2`):** Open **Course Map**. Double-click a slide's **title** — inline rename opens in place (stays in Course Map), type a new name and press Enter, verify one Undo reverts it. Press `F2` with a slide selected — inline rename opens. Double-click a slide's **thumbnail** — opens and pins the slide in the canvas editor as before.
- [ ] **Preview this scene (`s2`):** Create a 2-scene course, select a slide in Scene 2, open the **Preview ▾** menu (top menu bar and ribbon): click **Preview this scene** and verify only Scene 2's slides appear in Preview.
- [ ] **Layer audio/video auto-extend (`s3`):** Create a slide layer (default 5.0 s), select it, and drop/insert an audio or video clip longer than 5.0 s onto that layer. Verify the layer's timeline lengthens to match the clip in one undo step while the base slide stays at its original duration.
- [ ] **Blank text box auto-discard (`s3`):** Click **Insert › Text Box**, click the canvas (and also try dragging a box), type nothing, and click away — verify the empty box disappears cleanly with nothing added to Undo history. Repeat, type `"Hello"`, click away — verify `"Hello"` stays on the slide.
- [ ] **Timeline `C`, cue numbers, and snap guide (`s4`):** Click the canvas so Timeline is NOT focused, press `Space` to start playback, then press `C` three times while playing — verify cues `1`, `2`, `3` appear immediately with visible numbers on the ruler while audio keeps playing. Drag an object bar (and an expanded bullet row) near cue `2` or near a transcript word on a transcribed clip — verify a crisp vertical dashed snap guide spans across the tracks while snapped and disappears when holding `Shift` or releasing. Focus an inspector text field while paused/playing and type `"c"` — verify it types into the field and does NOT add a cue.
- [ ] **Live crop pixel readout (`s5`):** Select a photo, click **Crop**, drag a corner or edge handle — verify a crisp `W × H` pill updates live while dragging and disappears as soon as you release the handle (test in both Light and Dark themes).
- [ ] **Publish dialog editable title (`s5`):** Open **Publish**, edit the course **Title** field, press Enter (or click **Publish** directly) — verify the course title updates in the window/Course Settings and one `Ctrl/Cmd+Z` reverts it. Clear the title to blank — verify an inline validation message appears and publishing is blocked until a non-empty title is entered.
