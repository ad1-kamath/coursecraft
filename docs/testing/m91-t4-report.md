# Milestone 91 — T4 Report: Text formatting (caps, underline styles, tab stops, columns)

## Summary (s11–s13)

T4 closes the remaining Font, Paragraph, and Text Box gaps in the Text settings panel, renderers, players, engine, and PowerPoint importer:

1. **Model & validation (`coursecraft-course`):**
   - Added `TextCaps` (`None`, `AllCaps`, `SmallCaps`), `UnderlineStyle` (`Single`, `Double`, `Dotted`, `Dashed`, `Thick`, `Wavy`), `underline_color`, `columns` (`1..=3`), and `column_gap` on `TextStyle` / `TextRun` / `TextRunPatch`.
   - Added `TabStopKind` (`Left`, `Center`, `Right`, `Decimal`), `TabStop`, `tab_stops`, and `default_tab_stop` on `Paragraph`, with hostile-value clamping and `skip_serializing_if` defaults so existing `course.json` files load unchanged.

2. **Engine (`coursecraft-engine`):**
   - Extended `text.style_range` (`caps`, `underline_style`, `underline_color`), `text.set_paragraph` (`columns`, `column_gap`), `text.set_paragraphs` (`tab_stops`, `default_tab_stop`), `text.clear_formatting`, and `text_style.*` commands, all undoable as single steps.

3. **Layout & rendering (`coursecraft-render`, `coursecraft-media`):**
   - Display-only `AllCaps` and `SmallCaps` transformation while keeping stored plain text untouched for search, translation, and screen readers. Small caps use the font's OpenType `smcp` feature when present in the face, falling back to scaled capitals (`~0.78×` font size) when `smcp` glyphs are unencoded in `epaint` / the font face.
   - Six underline styles (`Single`, `Double`, `Dotted`, `Dashed`, `Thick`, `Wavy`) with optional `underline_color` drawn consistently across editor, export renderers, desktop player, and web player.
   - Per-paragraph tab stops (`Left`, `Center`, `Right`, `Decimal`) and `default_tab_stop` interval, plus 1–3 column flow with `column_gap`.

4. **Editor UI & PowerPoint import (`coursecraft-ui-egui`, `coursecraft-pptx`):**
   - Replaced all four disabled rows in `Panel::Text` (`Caps`, `Underline`, `Tab stops`, `Columns`), extended `text_format.rs` (`TextState` / `Change`) and `state_text_route.rs` for Edit-State Mode routing, and added a `↘` launcher on the Format inspector's Text section header.
   - Enabled `Tab` key insertion (`'\t'`) in inline text/shape editing while keeping `Tab`/`Shift+Tab` table cell navigation unchanged.
   - Extended `coursecraft-pptx` (`crates/pptx/src/text.rs`) to import `@cap`, `@u`, `<a:uFill>`, `<a:tabLst>` / `<a:tab>`, `@defTabSz`, `@numCol`, and `@spcCol`.

## Tests added (s11–s13)

- `coursecraft-course`: `m91_t4_text_caps_underline_tabs_columns_round_trip_and_compat`
- `coursecraft-engine`: `m91_t4_text_commands_caps_underline_tabs_columns_and_undo`
- `coursecraft-media`: `m91_t4_smcp_info_and_measured_caps_tabs_columns`
- `coursecraft-render`:
  - `m91_t4_tab_stops_left_center_right_decimal_and_default_interval`
  - `m91_t4_columns_flow_break_at_right_line_and_autofit`
  - `m91_t4_caps_transform_display_only_and_preserve_stored_text_and_access`
  - `m91_t4_underline_styles_and_color_emit_distinct_geometry`
  - `m91_t4_underline_hostile_origin_and_non_finite_width_stay_bounded_and_finite`
  - `m91_t4_tab_stops_unsorted_hostile_and_right_aligned`
  - `m91_t4_columns_space_before_no_false_overflow_and_wrapped_link_underline_split`
- `coursecraft-pptx`: `m91_t4_pptx_import_tabs_columns_caps_and_underlines`
- `coursecraft-ui-egui`:
  - `m91_t4_text_panel_edits_caps_underline_tabs_and_columns`
  - `m91_t4_text_panel_edit_state_routing_and_button_disabled`
  - `m91_t4_text_panel_mixed_runs_and_pending_caret_style`
  - `m91_t4_inline_text_editor_tab_key_inserts_tab`
  - `m91_t4_text_panel_reachable_on_laptop_sizes`

## Patent watch check

Checked `docs/contributing.md` patent watch list (SCORM data-model elements, automatic course from documents, screen recording/software simulation, learner classification/adaptive content, video codecs): T4 touches only standard text formatting, layout, UI controls, and PPTX text import, with no overlap or conflict.
