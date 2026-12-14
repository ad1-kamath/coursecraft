# Milestone 91 — T3 Remaining Settings Panels & Launchers Report

## Summary (s6–s10)

- **Media panel (`s6`, `media_panel.rs`, `properties/media.rs`):** Unified `Panel::Media` (`Family::Settings`) with sections `Picture`, `Video`, and `Audio`, opened from `Picture Tools › Adjust ↘`, `Video Tools › Options ↘`, and `Audio Tools › Options ↘`.
- **Table panel (`s7`, `table_panel.rs`, `properties/table_chart.rs`):** `Panel::Table` (`Family::Settings`) with `Style`, `Layout`, and `Borders` sections (banded rows, style presets, row/column size and distribute, cell margins and vertical alignment, merge right/down, split cell, border presets, pen colour & width), opened from `Table Tools` ↘ launchers, `Format › Table ↘`, and auto-revealed when editing a table cell (`panels::wanted`).
- **Accessibility panel (`s8`, `a11y_panel.rs`, `alt_text.rs`, `focus_order.rs`):** `Panel::Accessibility` (`Family::Settings`) with `Object`, `Focus order`, and `Contrast` sections (alt text, accessible name, description, decorative flag, slide tab/focus order, WCAG AA contrast check), opened from the object context menu `Accessibility…` and `Format › Accessibility ↘`.
- **Slide Properties, Theme, and Course & Player panels (`s9`, `properties/slide.rs`, `theme_dialog.rs`, `course_settings.rs`):** Dockable `Panel::SlideProperties`, `Panel::Theme`, and `Panel::CoursePlayer` (`Family::Settings`), opened from `Design › Background ↘`, `Slides › Slide ↘`, `Slide inspector ↘`, `Design › Themes ↘`, `Design › Theme Options ↘`, `Design › Setup ↘`, and the status bar theme pill.
- **Triggers, Variables, Question, States & Shape Style (`s10`, `ribbon/spec.rs`, `triggers.rs`, `panels.rs`, `properties/mod.rs`, `properties/shape_text.rs`, `properties/media.rs`, `picture_gallery.rs`, `menu.rs`):**
  - Wired `Insert › Interactive Objects ↘` to `Panel::Triggers`, `Slides › Questions ↘` to `Panel::Question`, added `Insert › Interactive Objects › Variables` and a `Variables` header button in `Triggers` to open `Panel::Variables`, and updated `panels::wanted` to reveal `Panel::States` on entering Edit-State Mode.
  - Extended `Panel::ShapeStyle` (`shape_style_sections`) to support `ObjectKind::Button` (shared `button_fill_rows` with picture fills and state edits, `shape_outline_rows`, effects) and `ObjectKind::Image` (`frame_picker_row`, `image_shape_row`, `picture_style::adjust_rows`, `shape_outline_rows`, effects), and wired `handle_image_actions` in `show_shape_style_panel` so picture-fill picking works from the Shape Style panel.
  - Wired `Button Styles ↘`, `Button Fill`, `Button Border`, and `Picture Styles ↘` to `Panel::ShapeStyle`, and added `Size and Position…` to `show_object_row_menu`.

## Controls intentionally kept disabled

- **Media › Picture › Compression:** disabled because per-picture compression is not supported yet (`Course settings › Output quality` controls export quality).
- **Media › Video › Player controls:** disabled because a per-video control bar toggle is not in the course model yet.
- **Table › Style › Total row, First column, Last column, Banded columns:** disabled because those table style flags are not in the table model yet.

## Tests added (T3)

- `crates/course/src/audit/tests.rs`:
  - `m91_t3_contrast_check_pass_fail_large_text_and_unknown_backdrop`
  - `m91_t3_contrast_check_table_style_empty_cells_and_opacity`
  - `m91_t3_contrast_check_button_fill_style_hide_base_layer_and_marker_runs`
- `crates/ui-egui/src/a11y_panel.rs`:
  - `m91_t3_a11y_panel_edits_alt_text_decorative_and_focus_order`
  - `m91_t3_a11y_panel_hotspot_name_state_lock_and_launchers`
  - `m91_t3_a11y_panel_shows_contrast_pass_and_fail`
  - `m91_t3_a11y_panel_reachable_on_laptop_sizes`
- `crates/ui-egui/src/panels_tests.rs`:
  - `m91_t2_media_panel_audio_fades_loop_and_preview_agreement`
  - `m91_t2_media_fade_and_crop_drag_commit_single_undo_and_type_then_enter`
  - `m91_t3_media_panel_picture_single_reset_crop_and_locked_guard`
  - `m91_t3_media_panel_picture_numeric_crop_and_video_fades`
  - `m91_t3_media_panel_reachable_on_laptop_sizes`
  - `m91_t3_table_panel_banded_rows_margins_borders_and_merge_split`
  - `m91_t3_table_panel_opens_when_editing_table_cell`
  - `m91_t3_table_panel_reachable_on_laptop_sizes`
  - `m91_t3_table_panel_switching_cells_does_not_overwrite_new_cell_margins`
  - `m91_t3_table_panel_disabled_in_edit_state_mode`
  - `m91_t3_table_panel_covered_cell_targets_merge_owner`
  - `m91_t3_table_panel_pen_and_style_color_normalize_short_and_padded_hex`
  - `m91_t3_slide_properties_theme_and_course_panels_dispatch_commands`
  - `m91_t3_slide_theme_course_panels_reachable_on_laptop_sizes`
  - `m91_t3_theme_panel_close_clears_confirm_reset`
  - `m91_t3_slide_inspector_launcher_opens_slide_properties_in_docked_and_undocked_ribbon`
  - `m91_t3_triggers_variables_question_launchers_reveal_panels`
  - `m91_t3_shape_style_panel_edits_button_picture_and_picture_fill`
  - `m91_t3_shape_style_and_size_panels_reachable_on_laptop_sizes`

## Patent watch list check

Checked `docs/contributing.md` patent watch list (SCORM undefined LMS data elements, Docebo automatic course from documents, Assima screen recording/simulation, Adobe adaptive content/knowledge tracing, Via LA / Access Advance video codec pools). T3 settings panels, launchers, and Shape Style extensions do not touch any listed area; no conflict.
