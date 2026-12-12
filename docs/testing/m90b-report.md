# M90b Report: Tester Feedback on 0.11.0

**Milestone:** M90b (Tester feedback on 0.11.0 from Prism and yudark)
**Plan:** [`docs/testing/m90b-plan.md`](m90b-plan.md)
**Source feedback:** [`docs/user-feedback/0.11.0/feedback-2026-12-11.md`](../user-feedback/0.11.0/feedback-2026-12-11.md)
**Branch / Worktree:** `target/wt-m90b` (based on `m90`)
**Implementer / Reviewer:** Briefs by Gemini 4 Neon; implementation by Gemini 4 Hydrogen (`agy`, medium); per-step review and fixes by Gemini 4 Neon.
**Scope:** Player captions (items 1–3, steps `S1`–`S3`, yudark) and slide masters & layouts (items 4–6, steps `S4`–`S7`, Prism).

## What Shipped Per Step (`S1`–`S7`)

| Step | Plan Item | Summary | Review Verdict |
|---|---|---|---|
| **S1** | Item 1 | Split web DOM captions in `crates/playback/src/lib.rs` into an outer positioned container (`caption_container_css`: centred 80% video width, top/bottom placement, no background/padding/radius) and an inner `span` (`caption_box_css`: `display: inline-block; max-width: 100%`, uniform padding, border radius, font size, colours, sanitized font family) so published captions hug their text and match Preview (`CaptionDom`). | `CONCERN` *(code `OK`; `CHANGELOG.md` unstaged by driver)* |
| **S2** | Item 2 | Stopped hiding DOM `<video>`/`<iframe>` overlays when the caption settings (`Aa`) menu is open (`should_hide_dom_overlays` in `apps/coursecraft-player/src/app.rs` and `layout_videos_with_visibility(..., false)` in `crates/ui-egui/src/preview.rs`); exposed `CaptionMenuView` and `PlayerFrame::pick_caption_menu_choice` in `coursecraft-render`; mirrored the open popup as a DOM `role="menu"` overlay (`#coursecraft_caption_menu`, `z-index: 20`, above video/captions) in `apps/coursecraft-player/src/caption_menu_dom.rs`; updated `docs/spec/triggers.md`. | `CONCERN` *(code `OK`; `CHANGELOG.md` unstaged; wasm32 `cognitive_complexity` note)* |
| **S3** | Item 3 | Swapped `Aa` and `CC` in the player bar (`Aa` to the left of `CC`) across strip layout, `last_chrome`, `strip_width`, keyboard focus order, and access-tree order (`crates/render/src/{player_frame,focus}.rs`); updated English chrome defaults in `crates/course/src/model/types.rs` to distinct labels/tooltips (`"Caption text size"`, `"Captions on/off"`, `"Captions on/off (C)"`); updated `docs/spec/triggers.md`. | `CONCERN` *(code `OK`; `CHANGELOG.md` unstaged by driver)* |
| **S4** | Item 4 (engine) | Added `build_standard_layouts` (9 clean-room layouts: Title Slide, Title and Content, Section Header, Two Content, Comparison, Title Only, Blank, Content with Caption, Picture with Caption) and registered `master.add_standard_layouts` (one-step undo, top-level empty-master validation) in `crates/engine/src/commands/{mod,slide}.rs`; populated the default master and 9 layouts in `Session::new_course_with_size` and `Prefs::blank_course` while leaving `Session::blank` and existing courses on open unchanged; updated `docs/cli.md` and registry golden lock. | `CONCERN` *(code `OK`; `CHANGELOG.md` unstaged by driver)* |
| **S5** | Item 4 (UI) | Added `show_apply_layout_choices` / `ApplyLayoutPick` in `crates/ui-egui/src/slides.rs` to offer `tl!("Add standard layouts")` (`master.add_standard_layouts`) for any top-level master with no layouts inside both ribbon **Apply Layout ▾** (Home & Course Map) and slide right-click menus (Navigator & Course Map), leaving **New Slide ▾** untouched; updated `docs/ui/ribbon.md` and `docs/ui/feature-parity.md`. | `CONCERN` *(code `OK`; `CHANGELOG.md` unstaged by driver)* |
| **S6** | Item 5 | Added `placeholder_prompt_style` and `slide_font_styled` in `crates/ui-egui/src/canvas/overlays.rs` so placeholder prompts draw at the placeholder's own text style size (with zoom scaling and synthetic slant) in a muted colour, clipped to the placeholder box. Review fix added a `!rect.is_finite()` guard and explicit viewport intersection (`painter.clip_rect().intersect(rect)`) to skip offscreen prompt layout/shapes, plus zoom-scale and zoomed-viewport clipping tests. | `FIXED` |
| **S7** | Item 6 | Routed `SlideLoc::Master(_)` edits through full-course snapshots in `crates/engine/src/lib.rs`, added `propagate_master_placeholder_edits` in `crates/engine/src/commands/slide.rs` so master/layout placeholder geometry and formatting changes update existing linked slides (while preserving slide content and explicit per-field overrides), and updated `slide_set_master` to refresh filled placeholders when re-applying a layout. Review fix guarded `sync_text_runs_from_master` so `style.weight` `None -> Some(w)` never clobbers inheriting `run.weight == None` runs or slide overrides, strengthened render/publish background assertions, and added an end-to-end engine → render → publish test. | `FIXED` |

## Test Coverage (`28` `m90b_*` tests; `+25` net CI tests)

| Step | Crate / File | Tests | Coverage |
|---|---|---:|---|
| **S1** | `coursecraft-playback` (`tests.rs`) | 3 *(replaced 3 old `caption_css_*` tests)* | `m90b_1_caption_container_uses_centred_80_percent_area_without_background`, `m90b_1_caption_box_hugs_text_and_matches_preview_metrics`, `m90b_1_caption_css_survives_hostile_numbers_and_font_injection` |
| **S2** | `coursecraft-player` (`tests.rs`), `coursecraft-render` (`player_frame/tests.rs`), `coursecraft-ui-egui` (`preview.rs`) | 4 | `m90b_2_open_caption_menu_keeps_dom_overlays_visible`, `m90b_2_caption_menu_dom_layout_sits_above_video_and_tracks_selection`, `m90b_2_caption_menu_view_exposes_bounded_popup_and_applies_picks`, `m90b_2_preview_video_layout_stays_visible_when_caption_menu_open` |
| **S3** | `coursecraft-course` (`tests.rs`), `coursecraft-render` (`player_frame/tests.rs`, `access/tests.rs`) | 3 | `m90b_3_captions_and_aa_have_distinct_accessible_names_and_tooltips` (course + access), `m90b_3_aa_button_precedes_captions_visually_and_in_focus_order` |
| **S4** | `coursecraft-engine` (`m88_layout_tests.rs`), `coursecraft` (`tests.rs`) | 6 | `m90b_4_new_course_has_default_master_and_nine_standard_layouts`, `m90b_4_new_course_with_size_scales_standard_layouts` (engine + desktop prefs), `m90b_4_add_standard_layouts_adds_nine_layouts_in_one_undo_step`, `m90b_4_add_standard_layouts_refuses_layout_missing_master_and_non_empty_master`, `m90b_4_existing_course_json_without_masters_unchanged_on_open` |
| **S5** | `coursecraft-ui-egui` (`m88_t3_tests.rs`) | 2 | `m90b_4_apply_layout_menu_offers_add_standard_layouts_for_empty_master`, `m90b_4_apply_layout_menu_hides_add_standard_layouts_when_master_has_layouts` |
| **S6** | `coursecraft-ui-egui` (`m41_master_placeholder_tests.rs`) | 3 | `m90b_5_placeholder_prompt_uses_style_size_and_muted_colour`, `m90b_5_title_placeholder_prompt_renders_larger_and_clipped_on_canvas`, `m90b_5_zoomed_placeholder_prompt_stays_clipped_to_canvas_viewport` |
| **S7** | `coursecraft-engine` (`m88_layout_tests.rs`), `coursecraft-render` (`tests.rs`), `coursecraft-publish` (`tests.rs`), `coursecraft-ui-egui` (`m88_t3_tests.rs`) | 7 | `m90b_6_editing_layout_placeholder_updates_existing_slides_keeping_text_and_undoes`, `m90b_6_reapplying_layout_refreshes_filled_placeholders_keeping_text`, `m90b_6_master_weight_edit_preserves_inheriting_runs_and_updates_matching_runs`, `m90b_6_master_background_and_layout_placeholder_reach_render`, `m90b_6_master_background_and_layout_placeholder_reach_publish`, `m90b_6_master_edits_show_after_leaving_master_view`, `m90b_6_master_background_and_layout_placeholder_edit_reach_render_and_publish` |

## Driver Gates & Player Builds

- **Per-step checks (`s1`–`s7`):** All 7 steps passed `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and crate tests on attempt 1 with zero implementation retries. Neon review fixes on `s6` and `s7` also passed on attempt 1.
- **Full gate (`cargo xtask ci` — `layers: ok`, all 22 `wasm32-unknown-unknown` crates checked, 107 test suites):**
  - `g1` (after `S3`): passed on attempt 1 (`7,784 passed; 0 failed; 30 ignored`).
  - `g2` (after `S7`): passed on attempt 1 (`7,802 passed; 0 failed; 30 ignored`).
- **Web player builds (`cargo xtask build-player`):**
  - `p1` (after `S1`): passed — `coursecraft-player-e367894448a4ab45_bg.wasm`: `11,055,514 B` raw (`10.54 MiB`), `4,140,208 B` gzip (`3.95 MiB`).
  - `p2` (after `S2`): passed — `coursecraft-player-758b862d88e474c7_bg.wasm`: `11,061,243 B` raw (`10.55 MiB`, `+5,729 B` / `+0.1%`), `4,142,745 B` gzip (`3.95 MiB`, `+2,537 B` / `+0.1%`).
  - `p3` (after `S3`): passed — `coursecraft-player-b2fcee76166b731_bg.wasm`: `11,061,246 B` raw (`10.55 MiB`, `+3 B`), `4,142,758 B` gzip (`3.95 MiB`, `+13 B`).
  - `p4` (final, after `g2`): passed — `coursecraft-player-b2fcee76166b731_bg.wasm`: `11,061,246 B` raw (`10.55 MiB`, `+0 B`), `4,142,758 B` gzip (`3.95 MiB`, `+0 B`).
- **Release editor perf suite (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90b/perf.log`):** Passed (`13 passed; 0 failed; 0 ignored` in `2.98s`).

## Measured Performance vs. Baseline

`docs/testing/m90b-plan.md` sets no separate M90b perf baseline (M90b is a bug-fix/UX branch on top of `m90`); the table below compares the final M90b release run (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90b/perf.log` and `p4-player.log`) against the M90 final baseline (`docs/testing/m90-report.md` and `docs/performance.md`).

| Stage | Budget | M90 Final Baseline | M90b (`perf.log` / `p4`) | Notes |
|---|---:|---:|---:|---|
| `check spelling, open` | 250 ms | `39.70 ms` | `42.60 ms` | Well under budget |
| `check spelling, ignore step` (20 issues) | 33 ms | `0.55 ms` / `0.72 ms` | `0.55 ms` / `0.73 ms` | Unchanged |
| `idle` (300 slides) | 16 ms | `0.54 ms` / `0.55 ms` | `0.54 ms` / `0.55 ms` | Unchanged |
| `select slide 150` | 33 ms | `0.82 ms` / `1.02 ms` | `0.82 ms` / `1.02 ms` | Unchanged |
| `scroll slide list` | 33 ms | `0.45 ms` / `0.46 ms` | `0.45 ms` / `0.46 ms` | Unchanged |
| `typing in a text field` | 33 ms | `0.65 ms` / `0.67 ms` | `0.66 ms` / `0.66 ms` | Unchanged |
| `first frame` | 500 ms | `10.70 ms` | `10.23 ms` | Well under budget |
| `insert interaction + undo` (8 kinds) | 100 ms | `1.67 ms` / `2.28 ms` | `1.68 ms` / `2.27 ms` | Unchanged |
| `low-end lite 300 slides` | 33 ms | `16.04 ms` / `50.58 ms` | `16.06 ms` / `50.06 ms` | `media 4.4 MiB, undo 0.0 KiB` (median under 33 ms; p95 pre-existing first-visit decode) |
| `command search 300x50` | 16 ms | `1.88 ms` / `2.82 ms` | `1.90 ms` / `2.85 ms` | Well under budget |
| `hover preview 300 slides` | 16 ms | `0.65 ms` / `0.79 ms` | `0.65 ms` / `0.80 ms` | Unchanged |
| `preview_closed_panels` | 16 ms | `0.09 ms` / `0.09 ms` *(M90 plan baseline: `0.59 / 0.62 ms`)* | `0.09 ms` / `0.10 ms` | Holds M90 gain |
| `m90-bench edit_200_slides` | — | `1.13 ms` median / `1.48 ms` worst *(M90 plan baseline: `1.68 / 2.82 ms`)* | `1.14 ms` median / `1.51 ms` worst | Holds M90 gain |
| `type on canvas with spell check` | 33 ms | `0.85 ms` / `0.87 ms` | `0.85 ms` / `0.87 ms` | Unchanged |
| `undo / redo move` (30 cycles) | 33 ms | `3.34 ms` / `3.66 ms` | `3.38 ms` / `3.68 ms` | Well under budget |
| `visit every slide` | 33 ms | `0.55 ms` / `0.89 ms` (`rss 296 -> 296 MB`) | `0.55 ms` / `0.89 ms` (`rss 295 -> 295 MB`) | Unchanged |
| `visit every slide, real pictures` | 33 ms | `0.55 ms` / `0.90 ms` (`rss 298 -> 298 MB`) | `0.55 ms` / `0.90 ms` (`rss 297 -> 297 MB, media 0.2 MiB, 1 decoded pictures`) | Unchanged |
| Web player `.wasm` (`coursecraft-player*_bg.wasm`) | — | `11,054,478 B` raw (`10.54 MiB`) / `4,139,706 B` gz (`3.95 MiB`) *(M90 `p4`)* | `11,061,246 B` raw (`10.55 MiB`) / `4,142,758 B` gz (`3.95 MiB`) *(M90b `p4`)* | `+6,768 B` raw (`+0.06%`), `+3,052 B` gz (`+0.07%`), mainly from DOM caption menu in `S2` |

## Skipped Steps & Open Concerns

- **Skipped steps:** None (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90b/SKIPPED` does not exist; all 7 steps `S1`–`S7` completed, passed checks on attempt 1, and committed).
- **Review findings resolved:** `S1`–`S5` had no code fixes (`Verdict: OK` in `s*-findings.md`; marked `CONCERN` in `REVIEW.md` for the driver's `CHANGELOG.md` staging omission). `S6` and `S7` review `FIX` findings were fixed and re-verified `FIXED` with regression tests.
- **Open concerns (from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m90b/REVIEW.md`):**
  1. **`CHANGELOG.md` left unstaged in the working tree (`S1`–`S7`):** All M90b `## Unreleased` bullets (crediting `"Thanks to yudark."` and `"Thanks to Prism."`) are present in `CHANGELOG.md`, but the driver's `commit_step` did not stage `CHANGELOG.md`, so those lines are not yet committed. Stage and commit `CHANGELOG.md` before merging/releasing.
  2. **`Playing::show_ui` `wasm32` `cognitive_complexity` (`S2`):** On `wasm32-unknown-unknown`, `Playing::show_ui` in `apps/coursecraft-player/src/app.rs` is at `cognitive_complexity` `30/25` (was `29/25` pre-existing; `cargo xtask ci` runs `cargo check`, not `clippy`, on `wasm32`, and pre-existing `type_complexity` on `lifecycle.rs:150` remains untouched).
  3. **Ribbon `text.style_range` no-op on empty master placeholders (`S7` follow-up):** Pre-existing gap outside `S7`: ribbon/inspector Font controls dispatch `text.style_range`, which edits `runs` and returns empty runs when `text` is `""` (`apply_style_to_range_with_base`). Editing font/size/colour via those controls on an empty standard-layout placeholder in Slide Master view does not update `placeholder.style` (unlike `object.update` or `text.set_paragraph`). Worth a follow-up so ribbon font formatting on empty master placeholders also updates `style` and propagates.
  4. **Pre-existing `wasm32` player build warnings (`p1`–`p4`, `g1`–`g2`):** `coursecraft-playback` emits 15 pre-existing `dead_code` warnings on `wasm32`, and `wasm-bindgen` logs `warning: the target_features custom section is missing, likely due to strip = true` during `cargo xtask build-player` (unchanged from M90).

## Owner's Manual Verification Checklist

From [`docs/testing/m90b-plan.md`](m90b-plan.md) (items 1–6) and `REVIEW.md`:

- [ ] **Stage and commit `CHANGELOG.md`:** Verify the six M90b bullets under `## Unreleased` (crediting `"Thanks to Prism."` and `"Thanks to yudark."` by name only) and include them in the branch before merging.
- [ ] **Published caption box width (item 1 — yudark):** Publish a course with a video slide and WebVTT captions (local preview and published web/LMS package) and open it in Chrome and Safari. Confirm the caption background hugs its text tightly (centred, max 80% video width) rather than stretching across the video, and matches editor Preview across course caption styles and learner size/box choices (`Small`–`Extra large`, `Course default` / `Solid` / `None`).
- [ ] **Caption settings menu over live video (item 2 — yudark):** On the same video slide in Chrome, Safari, and editor Preview, open the `Aa` caption settings menu while the video is playing. Confirm the video remains visible underneath (no black screen), clicking size/box options updates captions cleanly without hiding the video, and closing the menu restores normal interaction.
- [ ] **Swapped `Aa` and `CC` buttons & labels (item 3 — yudark):** In both the published player and editor Preview, confirm `Aa` appears to the left of `CC`, tooltips read `"Caption text size"` and `"Captions on/off (C)"`, Tab focus visits `Aa` before `CC`, and a screen reader announces `"Caption text size"` then `"Captions on/off"`.
- [ ] **Predefined layouts & Add standard layouts (item 4 — Prism):**
  - Create a new course and open **Home › Apply Layout ▾** (and a slide right-click menu): confirm all 9 standard layouts (`Title Slide`, `Title and Content`, `Section Header`, `Two Content`, `Comparison`, `Title Only`, `Blank`, `Content with Caption`, `Picture with Caption`) are present.
  - Open an existing course whose master has no layouts: confirm it is unchanged on open, **Apply Layout ▾** offers **Add standard layouts**, clicking adds all 9 layouts, and a single Undo removes all 9.
- [ ] **Readable placeholder prompt text (item 5 — Prism):** On a Title Slide / Title and Content slide with unfilled placeholders, confirm `"Click to add title"` draws at heading size in a muted colour, stays clipped inside the placeholder box, and remains clipped to the canvas viewport when zoomed in (`200%`) and scrolled.
- [ ] **Master and layout edits reach existing slides (item 6 — Prism):** Fill a title placeholder on an existing slide, enter Slide Master view, change the parent master background and move/resize the layout's title placeholder, then return to Normal view. Confirm the existing slide shows the new master background and placeholder frame while keeping its typed text, re-applying the layout refreshes it cleanly, and both Preview and published output reflect the changes.
