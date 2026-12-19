# Milestone 101 Plan (Bug Fixes: #56, #57, #58, #59)

Verified against `wt-m101` (release `0.16.0`). Issue `#55` was checked and confirmed expected behaviour (see `answer-55.md`); no step `s5` is needed.

Step order (`s1` → `s2` → `s3` → `s4`) avoids conflicts: `s1` fixes inline selection/focus and inspector/ribbon text routing; `s2` touches only `question_form.rs` and `question.rs`; `s3` fixes OpenType font family parsing and indexing in `crates/media` (verified through publish and picker); `s4` updates closed font labels, truncation, and tooltips in `font_picker.rs`, `ribbon/`, `properties/mod.rs`, and `theme_dialog.rs` after `s1` and `s3`.

---

## Step s1 — `#56`: Selection lost when opening the font menu (and other inline text controls)

### Confirmed in code
1. **Ribbon popups that take focus destroy inline selection on the opening click** (`crates/ui-egui/src/canvas/inline_edit.rs:2591–2662`, `crates/ui-egui/src/font_picker.rs:613–615, 685–687, 988–990`):
   - Frame order (`crates/ui-egui/src/lib.rs:5501–5684`) renders **Ribbon** before **Canvas (`draw_inline_edit`)**.
   - Clicking Ribbon **Font** (`font.family`) opens `font_picker::show_font_list` → `font_list_body`, which calls `search_resp.request_focus()` (`font_picker.rs:614`).
   - Later in the same frame, `draw_inline_edit` runs `edit_builder.show(&mut child)`. Because `edit_id` no longer has focus (`!owns_ime_events`), egui 0.37's `TextEdit::show` collapses `output.state.cursor` from a range `(start..end)` to a single caret `CCursorRange::one(primary)` and stops painting the selection highlight.
   - `inline_edit.rs:2616–2620` checks `!output.response.has_focus() && !clicked_outside && !escaped && !yielded_to_panel` without checking `egui::Popup::is_any_open(ui.ctx())` or whether another widget holds focus. It immediately calls `output.response.request_focus()`, stealing focus back from `font_picker_search`, and then line 2650 sees `output.response.has_focus() == true` and overwrites `editor.ui.inline_edit_selection` with `(None, caret)`.
   - When the user then clicks a font or weight, `text_format::targets` sees `Scope::Caret` instead of `Scope::Range`, so the selected text is never formatted.
   - Same focus/selection destruction hits every other focus-taking Ribbon popup widget: **Font Colour ▾** hex/RGB inputs (`ribbon/mod.rs:2847`), **Numbering ▾** `Start at` (`ribbon/mod.rs:3040`), and **Line Spacing ▾** `Exactly`/`At least` (`ribbon/mod.rs:3129`). In addition, `submit_ribbon_paragraphs_preview` (`ribbon/mod.rs:3187`) omits `"start"` and `"end"` paragraph indices.
2. **Inspector / Text Panel paragraph controls ignore `props.inline_selection`** (`crates/ui-egui/src/properties/shape_text.rs:3601–3634, 2306–2312`):
   - `show_paragraph_controls` checks `if cursor_range.is_some()` (the inspector's `"Text content"` `TextEdit` only) to decide `para_start..para_end` and `link_range`. When editing on the canvas, `cursor_range` is `None`, so **Bullets**, **Numbering**, **Indent**, **Line spacing**, **Space before/after**, **Link**, and **Tab stops** always target `(0, paragraph_count(current_text))` (every paragraph of stale stored text) instead of the selected line(s). Also, line 3616 maps caret-only `inline_range: None` to `(0, 0)` instead of `(*inline_cursor, *inline_cursor)`.
   - In `show_text_panel` (`shape_text.rs:455–510`), `props.open_bullets` (set by the `Bullet…` button at line 3675) is never checked (only `lib.rs:5148` checks it for `inspector_body`), so `Bullet…` does nothing in the auto-opened `Panel::Text`.
3. **Dirty `inline_edit.buffer` and live runs/paragraphs not consistently read or flushed in Format Inspector / Text Panel** (`crates/ui-egui/src/properties/mod.rs:3869`, `crates/ui-egui/src/properties/shape_text.rs:480–509, 680–780, 2708–2712, 2865–3152`):
   - When the user types two lines (`"Line 1\nLine 2"`), selects line 2, and uses the Format Inspector (or Text Panel), `show_properties_panel` never flushes `edit.buffer` before running `text.style_range` / `text.set_paragraphs`; `show_text_panel` flushes without `live_runs`/`live_paragraphs` and reads stale stored `text`/`runs`/`paragraphs` in `text_panel_sections`; `font_pick_action` (`shape_text.rs:2708–2712`) emits `AddSystemFont` instead of `AddWeightedSystemFont` for weighted picks and omits any dirty `text.set` flush step.
   - At `TextStyleTarget::Caret(pos)` in `show_text_controls`, picking a family without weight, Font size, Spacing, or Colour falls through with `char_range = (0, 0)` and styles the whole object instead of updating `pending_caret_style`.
4. **Zoomed-in `panel_right` and wide popup overlap** (`crates/ui-egui/src/canvas/inline_edit.rs:1717–1741, 2591–2610`):
   - `panel_right = ui.max_rect().max.x` is the scrollable content right edge rather than the visible canvas edge (`ui.clip_rect().max.x`), so when zoomed in, clicks in the right panel have `pos.x < panel_right` and commit/close `inline_edit`.
   - `update_inline_edit_panel_yield` sets `inline_edit_yielded_to_panel = true` even when clicking inside a Foreground/Tooltip ribbon popup (like `Bullets ▾`) that extends past `panel_right`.

### Fix design
1. **`crates/ui-egui/src/canvas/inline_edit.rs`**:
   - Read `let had_focus_before = ui.memory(|m| m.has_focus(edit_id));` before `edit_builder.show(&mut child)`.
   - Read `let popup_open = egui::Popup::is_any_open(ui.ctx());`, `let window_open = editor.ui.insert_text.any_window_open();`, and `let another_focused = ui.ctx().memory(|m| m.focused().is_some_and(|id| id != edit_id));`.
   - Guard `button_enter` and `escaped` with `!popup_open`.
   - Use `let panel_right = ui.clip_rect().max.x;`. In `update_inline_edit_panel_yield`, ignore presses on `Order::Foreground | Order::Tooltip` layers (`!in_popup`).
   - Only reclaim focus (`should_reclaim`) when `!output.response.has_focus() && !clicked_outside && !escaped && !yielded_to_panel && !popup_open && !another_focused && !window_open`.
   - When `!had_focus_before && should_reclaim && !edit.just_entered`, restore `output.state.cursor` from `editor.ui.inline_edit_selection` (when matching `(edit.slide, edit.object)` and `Some((start, end))` with `start < end`, clamped to `buffer.chars().count()`) and call `output.state.store(ui.ctx(), edit_id)`.
   - Only overwrite `editor.ui.inline_edit_selection` from `cursor_range` when `edit.just_entered || had_focus_before || (output.response.has_focus() && !should_reclaim)`. Never overwrite it on frames where `TextEdit` did not hold focus during `show()`.
   - When `!had_focus_before && !output.response.has_focus()`, if `editor.ui.inline_edit_selection` matches `(edit.slide, edit.object)` with `Some((start, end))` (`start < end`), paint a translucent inactive selection highlight over the matching galley char range (`ui.visuals().selection.bg_fill.gamma_multiply(0.55)`) so the selected text stays visibly highlighted while any ribbon popup or inspector panel is used.
2. **`crates/ui-egui/src/properties/mod.rs` & `crates/ui-egui/src/properties/shape_text.rs`**:
   - Add one shared helper called in `finish()` (`properties/mod.rs:3869`) to prepend the dirty `inline_edit` `text.set` step (including matching `live_runs` and `live_paragraphs`, mirroring `text_format.rs:1168–1200`) into the same batch (`editor.run_batch`, one undo step) whenever `actions_to_run` formats the inline-edited object (and also when `editor.pending_requests` has an `AddSystemFont`/`AddWeightedSystemFont` targeting it), updating `edit.original = buf` after a successful run. Remove the duplicate partial flush in `show_text_panel`.
   - Handle `editor.ui.properties.open_bullets` in `finish()` (or `show_text_panel`) so `Bullet…` works in both Format Inspector and `Panel::Text`.
   - When `inline_edit` targets the currently inspected `(slide_id, obj_id)`, pass the live `&edit.buffer`, `&edit.live_runs`, `&edit.live_paragraphs` into `show_text_controls` and `show_paragraph_controls` (in both `text_panel_sections` and `show_format_tab`).
   - In `show_paragraph_controls` (`shape_text.rs:3601–3634`) and `show_tab_stops_rows` (`shape_text.rs:2306`), treat a matching `props.inline_selection` as an active range/cursor (`inline_range.unwrap_or((*inline_cursor, *inline_cursor))`), so Bullets, Numbering, Indent, Line Spacing, Space Before/After, Link, and Tab stops apply only to the selected paragraph(s) (or caret paragraph).
   - In `font_pick_action` (`shape_text.rs:2708–2712`), emit `AddWeightedSystemFont { family, weight, steps }` when `weight` is `Some(w)`, and handle `TextStyleTarget::Caret(pos)` in `show_text_controls` for family-only font picks, Font size, Spacing, and Colour via `set_pending` instead of styling `(0, 0)`.
3. **`crates/ui-egui/src/ribbon/mod.rs`**:
   - In `submit_ribbon_paragraphs_preview` (`ribbon/mod.rs:3187`), include `"start"` and `"end"` from `editor.ui.inline_edit_selection` + live buffer when inline editing `obj_id`.

### Tests
- `m101_56_ribbon_font_dropdown_keeps_two_line_selection_and_applies_weight_in_one_undo`: real inline edit on title, type two lines, select line 2, click Ribbon Font dropdown (verify selection survives and popup search has focus), pick a weight (e.g. `Inter SemiBold`), verify only line 2 got weight 600, line 1 stayed unchanged, and one undo reverts it.
- `m101_56_ribbon_bullets_and_colour_keep_two_line_selection`: real two-line inline selection, apply Bullets / bullet style via Ribbon `Bullets ▾` and Font Colour via `Colour ▾`, verify only line 2 gets bullets/colour in one undo step each and selection stays intact across operations.
- `m101_56_inspector_and_text_panel_apply_font_weight_and_bullets_to_selected_line_only`: real two-line inline edit (`edit.buffer != edit.original`), select line 2, apply Weight, Bullets, and `Bullet…` from Format Inspector / `Panel::Text`, verify only line 2 changes in one undo step.
- `m101_56_ribbon_size_highlight_case_and_zoomed_panel_keep_selection`: verify Size, Highlight, Change Case, and clicking right panel at 150% zoom keep inline edit and selection intact and apply to selected range only.

---

## Step s2 — `#57`: Question form view: controls too narrow

### Confirmed in code
1. **Choice text fields collapse to ~72 px** (`crates/ui-egui/src/question_form.rs:605–705`):
   - `choices_grid` puts `TextEdit::singleline(&mut c.text).desired_width(360.0)` directly in column 2 of an `egui::Grid` whose header is `"Choice text"` (~72 px).
   - In egui 0.37, `Grid` gives non-last columns `available_width = prev_col_width` (~72 px), and `TextEdit::singleline` caps itself to `desired_width.min(available_width)` because `clip_text = true` and `min_size = 0`, locking the field at ~72 px at every resolution.
   - Same `egui::Grid` collapse hits `picture_cell` Alt text (`question_form.rs:1485`) and `media_list` feedback Alt text (`question_form.rs:1347`), collapsing them to ~24 px.
   - `choices_grid` also hardcodes `.num_columns(7)` even when fewer columns exist and renders an empty column when `!marks` (`Likert`), wasting ~50 px.
2. **`Add ▾` button wraps onto two lines at every resolution** (`crates/ui-egui/src/question_form.rs:928–947, 1266, 1428–1431`):
   - `feedback_grid` column 3 has header `"Media"` (~44 px). `feedback_media_cell` enters `ui.vertical(...)`, which changes `ui.wrap_mode()` to `TextWrapMode::Wrap` with max width ~44 px.
   - `insert_menus` calls `ui.menu_button(format!("{} ▾", tl!("Add")), ...)` without disabling wrapping, so `"Add ▾"` (~58 px in English, wider in translations) wraps to `"Add"` / `"▾"` on every frame.
3. **Other narrow / capped fields and clipping controls**:
   - `feedback_grid` `text_cell` (`question_form.rs:1034`) clamps to `(clip_rect.width() * 0.28).clamp(160.0, 320.0)` (~203 px at 1280×720, hard-capped at 320 px on wide screens).
   - `question.rs` delegated editors cap fields at 320–360 px even in full-canvas Form View: `show_fill_in` (`question.rs:1590`), `show_word_bank` distractors (`question.rs:1853`), `show_sequence` (`question.rs:2046`), `show_pairs` (`question.rs:2219`).
   - `Feedback` and `Score` combos (`question_form.rs:1176, 1221`) lack `.truncate()`. Form header and feedback-layer button rows use `ui.horizontal` instead of wrapping gracefully if narrow.

### Fix design
1. **No-wrap buttons (`crates/ui-egui/src/question_form.rs`)**:
   - Add a small helper (e.g. `no_wrap_scope` or `menu_button_no_wrap`) setting `ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend)` for `feedback_media_cell`, `insert_menus` (`Add ▾`, `Media ▾`, `Audio ▾`), and `picture_cell` (`Add picture…`), so no Form View button ever wraps its label in English or long translations.
   - Add `.truncate()` to `Feedback` and `Score` combos (`question_form.rs:1176, 1221`), and use `ui.horizontal_wrapped` on the feedback-layer action row (`question_form.rs:462`) so long translated buttons never clip.
2. **Responsive widths in `choices_grid` and `feedback_grid` (`crates/ui-egui/src/question_form.rs`)**:
   - Compute `let avail_w = ui.available_width();` before each grid; set `.min_col_width(0.0)` and exact `num_columns` (omitting the empty `marks == false` column for `Likert`).
   - In `choices_grid`: compute `choice_text_w` from `avail_w` minus the estimated width of the actually visible sibling columns (letter, `Correct` if `marks`, `Picture` — accounting for whether any row has a picture attached and measuring the translated `"Add picture…"` label width, `Feedback layer` if `by_choice`, `Points` if `with_points`, reorder/remove buttons if `list_edit`, plus gaps), clamped to `.max(180.0)` (no artificial 360 px ceiling). Render the choice `TextEdit::singleline` inside `ui.vertical(|ui| { ui.set_width(choice_text_w); ui.add(TextEdit::singleline(&mut c.text).font(body_font).desired_width(choice_text_w)...) }).inner` so `egui::Grid` honours the full computed width.
   - In `picture_cell` and `media_list` (feedback rows): when media is attached, stack file name + Remove button on row 1 and the Alt text `TextEdit` (with explicit `ui.set_width(140.0)`) on row 2 inside `ui.vertical` so Alt text never collapses to 24 px and the row never blows the grid off the right edge. For base-layer `media_list`, give Alt text responsive width from `avail_w` (`.max(180.0)`).
   - In `feedback_grid`: compute `feedback_text_w` dynamically from `avail_w` minus the sibling columns (including measured `"Add ▾"` button width and compact combo widths on narrow viewports), with sensible minimum (`160.0`) and no artificial `320.0` cap, so Feedback text grows on wider viewports while all 6 columns fit inside 1280×720 without right-edge clipping.
3. **Remove artificial upper caps in `crates/ui-egui/src/question.rs`**:
   - In `show_fill_in` (`1590`), `show_word_bank` (`1853`), `show_sequence` (`2046`), and `show_pairs` (`2219`), replace `.clamp(min, 320.0/360.0)` with `.max(min)` so fields expand to use available width in Form View while still being naturally bounded by `ui.available_width()` in the narrow inspector.

### Tests
- `m101_57_choice_fields_take_available_width_across_resolutions`: render Multiple Choice (and Multiple Choice with `by_choice` + `PerAnswer` points) in Form View at `1280×720`, `1366×768`, and `1536×864`; assert choice text width ≥ 260 px on standard MC at 1280×720 (≥ 180 px with all optional columns), strictly widens from 1280×720 → 1366×768 → 1536×864, and every row control fits inside the canvas right edge.
- `m101_57_buttons_never_wrap_at_all_resolutions_and_long_translations`: render Form View at `1280×720`, `1366×768`, `1536×864`, and with `pseudo` locale (and a long German/Spanish-length label test); assert `feedback_media_menu_rects` (`Add ▾`), `media_menu_rect`, `audio_menu_rect`, and `choice_picture_add_rects` all have single-line height (`<= 34.0` px) and fit within the canvas clip rect.
- `m101_57_attached_media_alt_and_other_question_kinds_use_available_width`: attach choice picture + feedback picture, assert alt-text rects are ≥ 120 px wide (not collapsed to 24 px); render Fill-in / Sequence / Matching / Word Bank at `1536×864` and assert their answer fields exceed the old 320/360 px cap.

---

## Step s3 — `#58`: "Aptos Display" missing from the font lists

### Confirmed in code
1. **`extract_font_info` ignores Name ID 21/22 (WWS) and non-weight sub-families** (`crates/media/src/font.rs:199–266`):
   - Lines 207–218 unconditionally choose Name ID 16 (`"Aptos"`) over Name ID 1 (`"Aptos Display"`) and never read Name ID 21 (`StringId::WWS_FAMILY_NAME`) or Name ID 22 (`StringId::WWS_SUBFAMILY_NAME`).
   - Microsoft's `Aptos-Display*.ttf` files use `ID 1 = "Aptos Display"`, `ID 2 = "Regular"/"Bold"/"Italic"/"Bold Italic"`, `ID 16 = "Aptos"`, `ID 17 = "Display"/"Display Bold"/…` (and `ID 21 = "Aptos Display"`, `ID 22 = "Regular"/"Bold"/…` under the WWS model, or omitting ID 21/22 in some builds).
   - `extract_font_info` therefore parses `Aptos-Display*.ttf` as `family = "Aptos"` with weights 400/700 and `face_family = Some("Aptos Display")`.
2. **`collect_family_aliases` conflates ID 16 and ID 1** (`crates/media/src/font.rs:182–197`):
   - Always collects localized strings for both `[16, 1]`. If `family` is resolved as `"Aptos Display"`, collecting ID 16 (`"Aptos"`) as an alias would map `"aptos"` to `"Aptos Display"` in `SystemFontIndex::lookup`.
3. **`SystemFontIndex::from_folders` merges and drops/clobbers faces by `(weight, italic)`** (`crates/media/src/system_fonts.rs:193–232`):
   - All `Aptos-Display*.ttf` files merge into `"Aptos"`. Because `collect_files` sorts alphabetically, `Aptos-Bold.ttf` drops `Aptos-Display-Bold.ttf` (same `(700, false)`), while `Aptos-Display.ttf` sorts before `Aptos.ttf` and silently clobbers regular `Aptos.ttf` (`(400, false)`)!
   - `face_weights["aptos display"]` gets populated with `700` from `Aptos-Display-Bold-Italic.ttf`, mis-resolving `"Aptos Display"` weight 400 to `Aptos-Bold.ttf`.
   - Because `apps/coursecraft/src/desktop_app.rs` (`install_system_fonts`), `font_picker.rs`, `theme_dialog.rs`, `Editor::import_font`, `crates/render/src/font.rs` (`install_course_fonts`), and `crates/publish/src/lib.rs` (`auto_embed_fonts_with_media`) all flow through `font_info`/`font_collection_info` and `SystemFontIndex`, fixing the family resolution in `crates/media/src/font.rs` fixes every font list, Theme Fonts, import, and publishing at once.

### Fix design
1. **`crates/media/src/font.rs`**:
   - Add pure helpers `is_weight_or_slope_only(s: &str) -> bool` and `strip_trailing_weight_and_slope(name: &str) -> String` using the standard OpenType weight/slope words (`thin`, `hairline`, `extralight`, `ultralight`, `extra`, `ultra`, `light`, `regular`, `normal`, `book`, `roman`, `medium`, `semibold`, `demibold`, `semi`, `demi`, `bold`, `extrabold`, `ultrabold`, `black`, `heavy`, `italic`, `oblique`, `slanted`), never stripping a name to empty.
   - Update family/subfamily resolution in `extract_font_info` (returning both `FontInfo` and which alias IDs apply via an internal helper so `font_collection_info` uses the exact same decision):
     1. **Name ID 21 (`WWS_FAMILY_NAME`) present and non-empty**: use `family = clean_name(id21)` and `subfamily = read(22).or_else(|| read(2)).or_else(|| read(17))`. Include ID 16 in aliases ONLY if `id16` equals `family` (case-insensitively); otherwise collect aliases from `[21]` plus any `ID 1` whose stripped base equals `family` (never `ID 16`!).
     2. **Name ID 21 absent, both `ID 16` and `ID 1` present**: compute `id1_base = strip_trailing_weight_and_slope(&id1)`. If `!id1_base.is_empty() && !id1_base.eq_ignore_ascii_case(&id16)` AND (`id17` has a non-weight/non-slope word, OR `id17` is absent and `id1_base` starts with `id16` followed by a space/hyphen): use `family = id1_base`, `subfamily = read(2).or(id17)`, and collect aliases from `[1]` only (never `ID 16`!).
     3. **Fallback (standard families and weight-only legacy families like `Montserrat ExtraBold`)**: use `read(16).or_else(|| read(1))`, `subfamily = read(17).or_else(|| read(2))`, aliases from `[16, 1]` — preserving M100 `#51` grouping identically.
   - In `resolve_weight` fallback (`crates/media/src/font.rs:248`), check `[read(22), read(17), read(2), legacy_family.clone()]`.
   - Keep `face_family` as `legacy_family` when it differs from `family` (case-insensitively), so `Aptos-Display.ttf` (`ID 1 == family`) has `face_family: None`, while `Aptos-Display-SemiBold.ttf` (`ID 1 == "Aptos Display SemiBold"`) keeps `face_family: Some("Aptos Display SemiBold")` for legacy weight lookup.
   - Update doc comments on `font_info` / `font_info_at`.
2. **`crates/media/src/system_fonts.rs`**:
   - Verify no alias overwrites another family's canonical `name` in `lookup` after sorting (insert canonical `family.name.to_lowercase()` for all families in a first pass, then `family.aliases` with `entry(...).or_insert(idx)` in a second pass so no alias can ever shadow a real family name!).

### Tests
- `crates/media/src/tests.rs`:
  - `m101_58_aptos_display_with_wws_names_indexes_separately_from_aptos`: synthesize `Aptos` (300/400/600/700/800/900 + italic) and `Aptos Display` (400/700 + italic + 600 SemiBold) with ID 16=`"Aptos"`, ID 17=`"Display*"`, ID 21=`"Aptos Display"`, ID 22=`"Regular"/"Bold"/…` via `test_font::weighted_font`; assert both `"Aptos"` and `"Aptos Display"` exist in `index.families()`, have their exact weights, resolve to their own `.ttf` files (no clobbering), and `"Aptos"` does not alias `"Aptos Display"`.
  - `m101_58_aptos_display_without_wws_names_and_narrow_index_separately`: same without Name ID 21/22 (only ID 1/2/16/17), plus `Aptos Narrow`, plus `Montserrat` with weight-only legacy ID 1 (`Montserrat ExtraBold`, `Montserrat Thin` at weight 250); assert `"Aptos Display"` and `"Aptos Narrow"` are distinct families while `"Montserrat"` still groups all its weights under `"Montserrat"`.
- `crates/publish/src/tests.rs`:
  - `m101_58_publish_embeds_aptos_display_faces`: course using `"Aptos Display"` on slide text and as Theme heading font (plus `"Aptos"` as body font) publishes with `Aptos-Display*.ttf` embedded separately from `Aptos.ttf` (verify embedded bytes match the Display fixture, not Aptos Regular).
- `crates/ui-egui/src/font_picker_tests.rs`:
  - `m101_58_aptos_display_appears_in_ribbon_inspector_theme_fonts_and_search`: populate `SystemFontIndex` / `system_fonts` with synthesized `Aptos` + `Aptos Display` (with weights), assert `"Aptos Display"` appears in Ribbon Font picker, Format Inspector Font picker, Theme Fonts dialog, and font picker search (`"display"` / `"aptos display"`), with its weights available.

---

## Step s4 — `#59`: Show the weight with the font name

### Confirmed in code
1. **Shared `font_picker::show_font_picker` → `combo_button`** (`crates/ui-egui/src/font_picker.rs:129–187, 454–513`):
   - Used by Format Inspector (`properties/shape_text.rs:2850`), Text Panel (`shape_text.rs`), Table Cell (`properties/table_chart.rs:92`), Multi-select Format Inspector (`properties/mod.rs:4623`), Create New Theme Fonts dialog (`theme_dialog.rs:174`), and Theme Panel / Theme Window Typography (`theme_dialog.rs:537`).
   - Always passes raw family `shown_font` (ignoring `current_weight`) to `combo_button`.
   - `combo_button` already truncates with `'…'` via `LayoutJob`, but does **not** attach `.on_hover_text(...)` when `galley.elided` is `true`.
   - In Multi-select Format Inspector (`properties/mod.rs:4623–4643`), when `props.multi_font_mixed` is `true`, `shown_font` is `tl!("Mixed")` while `multi_weight` can still be `Some(600)` — must NOT become `"Mixed SemiBold"`.
2. **Ribbon Home › Font combo** (`crates/ui-egui/src/ribbon/mod.rs:2437, 2483–2490, 2597–2611`; `crates/ui-egui/src/ribbon/widgets.rs:454–489`):
   - `combo_text` ignores `st.weight` and returns `displayed_font(family)` only.
   - `widgets::combo_field` renders via `painter.text(...)` with **no `TextWrapping` or `'…'` truncation**, so long names run into the right chevron at width `128.0`.
   - Hover tooltip at `ribbon/mod.rs:2483–2490` only shows `tooltip(label, shortcut, help, &state)` and does not show the full truncated font name.
3. **Existing weight names**: `PICKER_WEIGHT_NAMES` (`font_picker.rs:189–199`: `Thin`, `ExtraLight`, `Light`, `Regular`, `Medium`, `SemiBold`, `Bold`, `ExtraBold`, `Black`) with `craft_i18n::fmt(tl!("{family} {weight}"), ...)`.

### Fix design
1. **`crates/ui-egui/src/font_picker.rs`**:
   - Add `pub(crate) fn displayed_font_with_weight(family: &str, weight: Option<u16>) -> String`:
     - If `family.is_empty()` return `String::new()`.
     - Run `displayed_font(family)`. If `weight` is `None` or `Some(400)` or not in `PICKER_WEIGHT_NAMES`, return `family.to_owned()`.
     - Avoid doubling if `family` already ends with `" {weight_name}"` (case-insensitive).
     - Otherwise format with `craft_i18n::fmt(tl!("{family} {weight}"), &[("family", family), ("weight", tl!(weight_name))])`.
   - In `show_font_picker`: compute `button_label` via `displayed_font_with_weight(shown_font, current_weight)` when `include_weights && !shown_font.is_empty() && shown_font != tl!("Mixed")`, else `shown_font.to_owned()`. Pass `&button_label` ONLY to `combo_button`; keep passing raw `shown_font` to `preview_font_for_row` and `font_list_body` so row matching/highlighting still works.
   - In `combo_button`: capture `let elided = galley.elided;` before painting, and if `elided`, attach `response = response.on_hover_text(shown_font);` (keeping exact available width — never widening the button).
2. **`crates/ui-egui/src/properties/mod.rs`**:
   - In multi-select text (`properties/mod.rs:4634`), pass `if props.multi_font_mixed { None } else { multi_weight }` to `show_font_picker`.
3. **`crates/ui-egui/src/ribbon/mod.rs` & `crates/ui-egui/src/ribbon/widgets.rs`**:
   - In `combo_text` (`ribbon/mod.rs:2597`): for `Action::Text(spec::TextOp::Font)`, call `displayed_font_with_weight(family, st.weight)` (still returns `""` when `st.font` is `None` for mixed family; returns `"Inter"` when `st.weight` is `None` for mixed weight or `Some(400)` for Regular).
   - Keep `Kind::Combo { width: 128.0 }` in `ribbon/spec.rs:950` unchanged!
   - In `widgets::combo_field` (`ribbon/widgets.rs:454`): render the label using `LayoutJob::single_section` with `TextWrapping { max_width: (rect.width() - 22.0).max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') }`. Expose whether it elided (e.g. via a tiny `combo_field_elided` helper or `(Response, bool)` returned to `ribbon/mod.rs`).
   - In `ribbon/mod.rs:2483–2490`: when `combo_field` elided a non-empty value, prepend `"{value}\n"` to `tip` so hovering a truncated Ribbon Font box shows the full `"Family Weight"` name.
4. **Update existing tests that select `COURSE_JSON`'s `title` (`bold: true` → weight 700, now showing `"Inter Bold"` instead of `"Inter"`)**:
   - `crates/ui-egui/src/text_format_ribbon_tests.rs:285, 332`
   - `crates/ui-egui/src/tests.rs:6086, 6112, 6154`
   - `crates/ui-egui/src/font_picker_tests.rs:107, 133`
5. **Docs**: update `docs/ui/ribbon.md` (`font.family` row) and `docs/ui/panels.md` (shared font picker note).

### Tests
- `m101_59_closed_font_controls_show_family_and_weight`: verify Regular (400 / `None`) shows `"Inter"`, SemiBold (600) shows `"Inter SemiBold"`, ExtraBold (800) shows `"Montserrat ExtraBold"` across Ribbon Font box, Format Inspector, Text Panel, Create New Theme Fonts dialog, and Theme Panel, while the separate `Weight` combo remains present in Format Inspector / Text Panel.
- `m101_59_mixed_selections_keep_mixed_state`: verify mixed family + uniform SemiBold weight shows blank in Ribbon and `"Mixed"` in Format Inspector (never `"Mixed SemiBold"`), and uniform family + mixed weights shows `"Inter"` in the font box and `"Mixed"` in the Weight combo.
- `m101_59_long_font_weight_truncates_without_widening_and_shows_hover_tooltip_at_1280x720`: at `1280×720`, set a long family name + `ExtraBold`, assert Ribbon Font box width stays `<= 128.0` and Format Inspector / Theme Fonts stay within their panel bounds, text elides with `'…'`, and hovering shows the full `"<Family> ExtraBold"` tooltip.

---

## Reviewer notes

Check every step against `_rules.md`, `_common.md`, and these milestone-specific invariants:

1. **General (all steps)**:
   - Zero `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` in non-test code; `unsafe_code = "forbid"`; wasm compatibility intact for `coursecraft-media`, `coursecraft-render`, `coursecraft-publish`.
   - Every new test is named `m101_<issue>_<what>` and genuinely fails if the fix is reverted (no tautological assertions).
   - No existing keyboard shortcuts changed or blocked.
   - `CHANGELOG.md` has one clear bullet per issue under `## Unreleased` › `### Fixes` ending `(#NN). Thanks to nexariusol.`.
2. **s1 (`#56`)**:
   - Verify the test uses a **real two-line inline edit** (not just bypassing UI clicks via direct `text_format::apply`) and drives clicks on Ribbon Font dropdown, Bullets, Colour, and Format/Text panel controls.
   - Verify opening the Font dropdown keeps keyboard focus on the font search input (typing filters fonts) while keeping `inline_edit_selection` intact and visibly highlighted on canvas, and closing/picking restores the exact selection in `TextEdit`.
   - Verify clicking inside the `TextEdit` itself while unfocused does NOT restore the stale old selection over the user's new caret position.
   - Verify dirty `edit.buffer` + formatting applies in **one undo step** (both from Ribbon and from Format/Text Inspector, including system font picks), and `live_runs`/`live_paragraphs` are not wiped on flush.
   - Verify `show_paragraph_controls` handles both selection range AND caret-only (`None` range → caret's paragraph, not paragraph 0 or all paragraphs).
3. **s2 (`#57`)**:
   - Verify choice text fields, feedback text fields, and alt-text fields do NOT collapse inside `egui::Grid` and actually grow from 1280×720 → 1366×768 → 1536×864.
   - Verify `Add ▾` (and every other Form View button) renders on ONE line (height `<= 34.0` px) at 1280×720, 1366×768, 1536×864, AND with long translated labels (e.g. pseudo locale).
   - Verify no right-edge clipping at 1280×720 even when `by_choice` + `PerAnswer` points + attached pictures are active, and that removing upper caps in `question.rs` does not overflow the 320 px right inspector.
4. **s3 (`#58`)**:
   - Verify **both** WWS (`ID 21`/`22` present) AND non-WWS (`ID 21`/`22` absent, `ID 16`=`"Aptos"`, `ID 17`=`"Display*"`, `ID 1`=`"Aptos Display"`) variants index `"Aptos Display"` separately with its weights, without clobbering `"Aptos"` regular/bold faces.
   - Verify `"Aptos"` is NOT added as an alias of `"Aptos Display"` (and vice versa), and canonical family names can never be shadowed by aliases in `SystemFontIndex::lookup`.
   - Verify M100 `#51` regression tests still pass (`Montserrat Thin` at weight 250, `Montserrat ExtraBold`, etc. still group under `"Montserrat"`).
   - Verify no font file was downloaded; tests synthesize sfnt tables via `crates/media/src/test_font.rs`.
   - Verify publishing embeds the actual `Aptos-Display*.ttf` face bytes (not `Aptos.ttf`).
5. **s4 (`#59`)**:
   - Verify `Family Weight` shows for all non-400 weights (`Thin`..`Black`) and plain `Family` for Regular (`400` / `None`), across Ribbon, Format Inspector, Text Panel, Create New Theme Fonts dialog, and Theme Panel.
   - Verify the separate `Weight` dropdown stays intact where it exists (Format Inspector, Text Panel).
   - Verify mixed family + uniform weight NEVER displays `"Mixed SemiBold"` or `" SemiBold"`, and raw family name (not `"Family Weight"`) is still passed to `font_list_body` so current-row highlighting inside the open popup still works.
   - Verify Ribbon Font combo stays `128.0` px wide, truncates with `'…'` before the chevron, and hovering a truncated Ribbon or Inspector/Theme Fonts control shows the full `"Family Weight"` name at `1280×720`.
   - Verify any updated existing tests are strictly the `bold: true` (`"Inter Bold"`) / `"Montserrat ExtraBold"` sites documented in the plan and still assert the full original behaviour.
