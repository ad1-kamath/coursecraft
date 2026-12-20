# Milestone 102 Plan: Nine Beginner-Tutorial Fixes

Audited against `main` at `5bdc308a`, after M100 and M101 parts 1 & 2).
Source list: `target/m100/gap-report-fullcourse.md`, section 5 ("M101: Beginner Tutorial Bugs & High-Impact Friction Fixes", items 1–9; atomic gaps in section 2).

All 8 open items are authoring-UI fixes built on existing `coursecraft-engine` commands (`image.set_style`, `slide.update`, `layer.update`, `slide.add_cue`, `object.add`, `course.update`, plus existing `open_preview_subset`). No play-time behaviour in `coursecraft-logic` changes (so `docs/spec/triggers.md` needs no edits), no existing keyboard shortcut changes, and no new dependencies are added.

---

## 1. Per-item status table (checked against HEAD `5bdc308a`)

| # | Item (gap report §5) | Gap # | Status | Code evidence (HEAD) |
|---|---|---|---|---|
| 1 | Enable Picture Styles (and other `image.set_style` ribbon controls) for multi-selected pictures, dispatching `"objects"` in one undo step | #3 | **Open** | `crates/ui-egui/src/ribbon/contextual.rs:171-183, 407-408, 1181-1187` gate `PictureBrightness`, `PictureContrast`, `PictureRecolor`, `PictureStyles`, `PictureShape`, `PictureBorder`, `PictureEffects`, and `PictureZoom` on `one(editor)` (`"Select one picture"`). `crates/ui-egui/src/picture_style.rs:66-110` (`Target`, `target()`, `set_style()`) only accepts `[id]` and sends `"object"`. Engine `crates/engine/src/commands/object.rs:4045-4060` (`image.set_style`) already supports `"objects"` in one undo step via `object_or_objects_param` (`object.rs:2321-2335`). |
| 2 | Split Course Map slide hit areas so double-clicking a slide title starts inline rename while double-clicking the thumbnail opens the slide, and enable `F2` rename in Course Map | #4 | **Open** | `crates/ui-egui/src/course_map.rs:898-906, 941-945, 999-1003` merges `thumb_rect` and `title_rect` into a single `hit_rect` whose `double_clicked()` always calls `doc_tabs::open_slide`. `crates/ui-egui/src/course_map.rs:1493-1562` (`handle_map_keys`) handles arrows and `Enter` only (no `Key::F2`), while `crates/ui-egui/src/slides.rs:4040-4058` skips `Key::F2` whenever `editor.ui.story_view` is true. |
| 3 | Add "Preview this scene" to `show_preview_menu_items` (`menu.rs`) and fix stale rows in `feature-parity.md:266`, `ribbon.md:127`, `shell-panels-dialogs.md:80`, and `contextual-tabs.md:88-90` | #10 | **Open** | `crates/ui-egui/src/menu.rs:1307-1399` (`show_preview_menu_items`) offers "Preview this slide", "Preview from here", "Preview selected slides", and "Preview whole course", omitting "Preview this scene" (even though `crates/ui-egui/src/slides.rs:2794-2807` already previews a scene via `open_preview_subset`). Stale doc rows remain at `docs/ui/feature-parity.md:275`, `docs/ui/ribbon.md:127`, `docs/ui/shell-panels-dialogs.md:82` (Stop button still marked `⛔` though implemented at `crates/ui-egui/src/timeline.rs:835-844`), and `docs/ui/contextual-tabs.md:90-92` (still claims a new button starts with no built-in states despite M93/M96 default states). |
| 4 | Auto-extend layer duration when longer audio or video is placed on a slide layer | #22 | **Open** | `crates/ui-egui/src/lib.rs:3290-3328` (`media_fit_step`) only checks `slide.duration_ms` and emits `slide.update`. `crates/ui-egui/src/canvas/drag_handles.rs:1010-1015`, `crates/ui-egui/src/media_library.rs:706-718`, and `crates/ui-egui/src/question_media.rs:283-284` skip fitting whenever a layer is selected (`layer.is_none()`), and `crates/ui-egui/src/record_webcam.rs:1061-1070` adds webcam video to `editor.selection.layer` while mistakenly fitting the base slide. Engine `crates/engine/src/commands/layer.rs:84-126` (`layer.update`) already supports `duration_ms`. |
| 5 | Allow `C` (shortcut unchanged) to add a cue whenever timeline playback is active and no text field or modal has focus, paint cue numbers on ruler markers, and draw a vertical snap guide across tracks when snapping to a cue | #8 | **Open** *(checked against M101 part 2)* | `crates/ui-egui/src/shortcuts.rs:1262-1274` still gates `Key::C` on `self.ui.timeline.focused` (unlike `Space` in `crates/ui-egui/src/lib.rs:1371-1379`). `crates/ui-egui/src/timeline.rs:1866-1884` (`draw_cue_marker`) draws a plain unlabeled diamond (`r = 5.5`). M101 part 2 (`crates/ui-egui/src/timeline_transcript.rs:163-204`, `crates/ui-egui/src/timeline.rs:1125-1126, 2735-2745, 4455-4465`, `crates/ui-egui/src/timeline_bullets.rs:277-286`) added transcript word-start snapping (`word_snap_ms`) alongside cue snapping, and none of the drag paths store or draw a vertical snap guide line across tracks. |
| 6 | Show live cropped W × H pixel dimensions while dragging crop handles | #11 | **Open** | `crates/ui-egui/src/canvas/overlays.rs:274-386` (`draw_crop_overlay`) paints the dimmed source, kept outline, and 8 handles without a live size readout when `editor.ui.crop_drag.is_some()` (compare `draw_placement_preview` at `overlays.rs:485-497`). `CropEdit.frame` (`crates/ui-egui/src/crop.rs:106-114`) already tracks the live cropped slide-pixel size. |
| 7 | Auto-discard newly placed text boxes left blank on click-away, matching filled placeholders | #16 | **Open** | `crates/ui-egui/src/canvas/drag_handles.rs:473-483, 945-955, 1029-1037` creates regular `PlacementTool::TextBox` objects (both click point-text and drag area-text) with `"text": "Text"` and does not register them with `editor.ui.fresh_placeholder` (`crates/ui-egui/src/canvas/hit_test.rs:934-968`, `settle_fresh_placeholder`). |
| 8 | Add a default Continue button to generated Correct and Incorrect quiz feedback layers | #9 | **Already done** *(M100 `#55`, commit `b860183f`)* | `crates/course/src/scaffold.rs:620-869` (`make_feedback_card_layer`, used by `add_feedback_layers` and `ensure_feedback_layers`) already creates a `feedback_button` (`ObjectKind::Button`, label `"Continue"`, `default_button_states`) on both `FeedbackKind::Correct` and `FeedbackKind::Incorrect` layers, wired with `Click` → `HideLayer { layer: None }` + `JumpToSlide { target: Next }`, and `crates/engine/src/commands/feedback_layouts.rs:22-64` inherits it. Omitted from M102 steps. |
| 9 | Make the course title editable in the Publish dialog | #27 | **Open** | `crates/ui-egui/src/publish.rs:581-585, 617-621` renders `editor.session.course.title` as a read-only `ui.label(...)`. Engine `crates/engine/src/commands/course.rs:44-55` (`course.update { title }`) already validates and updates the course title in one undo step. |

---

## 2. Steps (bugs first, 5 disjoint steps)

Step order (`s1` → `s5`) puts bugs and doc-code mismatches first (`s1`–`s3`), keeps `canvas/drag_handles.rs` in one step (`s3`), isolates timeline changes (`s4`), and pairs the two remaining small UI polish items (`s5`) on completely disjoint files.

### Step s1 — Multi-select Picture Styles and Picture Format ribbon controls (Item 1 / Gap #3)
- **Files:**
  - `crates/ui-egui/src/ribbon/contextual.rs`
  - `crates/ui-egui/src/picture_style.rs`
  - `crates/ui-egui/src/picture_gallery.rs` (only if any helper touches `Target.id`, otherwise verify)
  - `crates/ui-egui/src/lib.rs` (register `#[cfg(test)] mod m102_s1_picture_multiselect_tests;`)
  - `crates/ui-egui/src/m102_s1_picture_multiselect_tests.rs` (new)
  - `docs/ui/contextual-tabs.md`, `docs/ui/feature-parity.md`
- **Changes:**
  - Add `selected_images(editor)` in `contextual.rs` returning `Some((slide, images))` when `editor.selection.ids()` is non-empty and **all** selected objects are `ObjectKind::Image`.
  - Enable `PictureBrightness`, `PictureContrast`, `PictureRecolor`, `PictureStyles`, `PictureShape`, `PictureBorder`, `PictureEffects`, and `PictureZoom` whenever `selected_images(editor).is_some()` (disabled reason `"Select one or more pictures"`). Keep `Crop` and `ResetPicture` single-picture (`one(editor)`).
  - Update `selected(editor, ContextOp::PictureZoom)` and `run(editor, ContextOp::PictureZoom, ...)` to inspect/toggle all selected pictures via one `image.set_style` command (`"objects"` when >1, `"object"` when 1).
  - Update `picture_style::Target` to hold `ids: Vec<String>`, `target(editor)` to accept 1+ all-image selections (displaying current values from the first selected picture), and `set_style` to dispatch `"objects": t.ids` when `t.ids.len() > 1` (one undo step).
  - Update `docs/ui/contextual-tabs.md` (`Picture Tools › Format`) and `docs/ui/feature-parity.md` (Picture styles row + verify counts).
- **Tests (`m102_s1_*`):**
  1. `m102_s1_picture_controls_enable_for_multiple_pictures_and_disable_for_mixed_selection`
  2. `m102_s1_picture_styles_applies_to_multiple_pictures_in_one_undo_step`
  3. `m102_s1_picture_border_shape_adjust_and_zoom_apply_to_multiple_pictures_in_one_undo`
- **Crates to check:** `coursecraft-ui-egui`

### Step s2 — Course Map slide-title rename, Preview this scene, and stale UI docs (Items 2 & 3 / Gaps #4 & #10)
- **Files:**
  - `crates/ui-egui/src/course_map.rs`
  - `crates/ui-egui/src/menu.rs`
  - `crates/ui-egui/src/lib.rs` (add `Editor::open_preview_scene`, register `#[cfg(test)] mod m102_s2_map_and_preview_tests;`)
  - `crates/ui-egui/src/m102_s2_map_and_preview_tests.rs` (new)
  - `docs/ui/ribbon.md`, `docs/ui/shell-panels-dialogs.md`, `docs/ui/contextual-tabs.md`, `docs/ui/feature-parity.md`
- **Changes:**
  - In `course_map.rs`: split `show_map_thumbnail` interaction into `thumb_rect` (click selects, drag reorders, double-click opens & pins slide, right-click opens slide menu) and `title_rect` (click selects, double-click calls `start_map_slide_rename(editor, slide_id)` without leaving Course Map, right-click opens slide menu, pointer hover highlight & cursor matching `show_scene_header`). Record `title_rects: Vec<(String, Rect)>` on `CourseMapState`.
  - In `handle_map_keys`: handle `Key::F2` (`Modifiers::NONE`, no existing shortcut changed) to call `start_map_slide_rename` for the selected slide when it is a scene slide (uncollapsing its scene if it was hidden inside a collapsed scene so the rename box is visible).
  - In `lib.rs` + `menu.rs`: add `Editor::open_preview_scene(&mut self, slide_id: &str) -> Option<String>` using `open_preview_subset` for the current slide's scene, and add `"Preview this scene"` to `show_preview_menu_items` right after `"Preview this slide"` (disabled in Master View, on bank slides, or when no slide is selected).
  - Fix the 4 stale UI doc rows: `docs/ui/ribbon.md:127`, `docs/ui/feature-parity.md:275` (plus recount summary), `docs/ui/shell-panels-dialogs.md:53-55, 82` (Stop button `⛔` → `🟡` + Course Map title rename/`F2`), and `docs/ui/contextual-tabs.md:90-92` (new buttons start with default states).
- **Tests (`m102_s2_*`):**
  1. `m102_s2_course_map_double_click_title_renames_and_thumbnail_opens_slide`
  2. `m102_s2_course_map_f2_starts_slide_rename_and_commits_in_one_undo`
  3. `m102_s2_preview_this_scene_menu_item_previews_only_current_scene_slides`
- **Crates to check:** `coursecraft-ui-egui`

### Step s3 — Auto-extend layer duration for media and auto-discard blank new text boxes (Items 4 & 7 / Gaps #22 & #16)
- **Files:**
  - `crates/ui-egui/src/lib.rs` (`media_fit_step`, layer-aware fitted status helper, register `#[cfg(test)] mod m102_s3_layer_media_and_empty_textbox_tests;`)
  - `crates/ui-egui/src/canvas/drag_handles.rs`
  - `crates/ui-egui/src/canvas/hit_test.rs`
  - `crates/ui-egui/src/canvas/inline_edit.rs`
  - `crates/ui-egui/src/media_library.rs`
  - `crates/ui-egui/src/question_media.rs`
  - `crates/ui-egui/src/record_webcam.rs`
  - `crates/ui-egui/src/audio_ai.rs`
  - `crates/ui-egui/src/m37_point_text_ui_tests.rs` & `crates/ui-egui/src/tests.rs` (update the 3 pre-existing `"Text"` initial-buffer assertions)
  - `crates/ui-egui/src/m102_s3_layer_media_and_empty_textbox_tests.rs` (new)
  - `docs/ui/feature-parity.md`
- **Changes:**
  - Extend `Editor::media_fit_step(&self, slide_id: &str, layer_id: Option<&str>, kind: MediaKind, src: &str)` so `Some(lid)` compares against `layer.duration_ms` and emits `("layer.update", { "slide": slide_id, "layer": lid, "duration_ms": needed })`, while `None` keeps `slide.update`. Update the status helper to say `"Layer lengthened to …"` when on a layer.
  - Wire all 5 media placement callers (`drag_handles.rs`, `media_library.rs`, `question_media.rs`, `record_webcam.rs`, `audio_ai.rs`) to pass the target layer so placing longer audio/video onto a layer extends that layer in the same `run_batch` (one undo step) without modifying the base slide duration.
  - Change regular `PlacementTool::TextBox` creation (`placement_kind_and_size` and `place_object` non-state-extra paths; keep `StateExtraKind::Text` unchanged and keep `point_text_click_frame`'s `"Text"` height probe) to start with `"text": ""`, register `editor.ui.fresh_placeholder = Some((slide_id, id, editor.session.undo_len()))`, skip `text.set` in `commit_inline_edit` when a fresh text box has only whitespace, and check `text.trim().is_empty()` in `settle_fresh_placeholder` so leaving a newly placed text box empty/whitespace-only discards it via `undo_discard()` with zero undo step left behind.
  - Update `docs/ui/feature-parity.md` notes and verify counts.
- **Tests (`m102_s3_*`):**
  1. `m102_s3_audio_placed_on_layer_extends_layer_duration_in_one_undo`
  2. `m102_s3_media_library_and_question_media_extend_layer_not_base_slide`
  3. `m102_s3_blank_new_text_box_click_and_drag_auto_discard_with_no_undo_step`
  4. `m102_s3_typed_new_text_box_commits_normally_and_survives_click_away`
- **Crates to check:** `coursecraft-ui-egui`

### Step s4 — Global `C` cue key during playback, numbered ruler cues, and vertical snap guide (Item 5 / Gap #8)
- **Files:**
  - `crates/ui-egui/src/shortcuts.rs`
  - `crates/ui-egui/src/timeline.rs`
  - `crates/ui-egui/src/timeline_bullets.rs`
  - `crates/ui-egui/src/lib.rs` (register `#[cfg(test)] mod m102_s4_timeline_cues_and_snap_guide_tests;`)
  - `crates/ui-egui/src/m102_s4_timeline_cues_and_snap_guide_tests.rs` (new)
  - `docs/ui/shell-panels-dialogs.md`, `docs/ui/feature-parity.md`
- **Changes:**
  - In `shortcuts.rs` (`handle_canvas_keys`): keep `Key::C` (`Modifiers::NONE`) unchanged; allow it when `!keys_blocked && self.preview.is_none() && self.timeline_visible() && (self.ui.timeline.focused || self.timeline_playback.is_playing())` and no timeline modal/rename (`timing_dialog`, `pending_clear_cues`, `pending_delete_cue`, `cue_rename`, `slide_cue_rename`) is open (already guarded against text focus by `!egui_wants_keyboard_input() && !focused().is_some()`).
  - In `timeline.rs` (`render_slide_cue_markers`): paint each slide/layer cue marker on the ruler as a readable numbered marker (`draw_numbered_cue_marker`) showing its 1-based chronological index (`1`, `2`, `3`, …) inside a 16+ px badge fitting cleanly inside `TIME_RULER_HEIGHT` (22 px) with high-contrast label ink (`p.accent_text` on `p.accent`, inverted when selected). Keep compact `draw_cue_marker` for video-bar cues.
  - In `timeline.rs` & `timeline_bullets.rs`: add `pub active_snap_ms: Option<u32>` (and `#[cfg(test)] pub snap_guide_x: Option<f32>`) on `TimelineState`, cleared each frame before drag handling and set whenever a drag snaps to a cue OR M101 part 2 transcript word start (`handle_active_drag`, `bullets::handle_drag`, slide cue drag, video cue drag — never when Shift bypasses snap or no drag is active). Paint a vertical dashed accent snap guide from `ruler_rect.min.y` to `row_area.max.y` over all tracks (including the Transcript word strip and expanded bullet rows) when `active_snap_ms` is `Some`.
  - Update `docs/ui/shell-panels-dialogs.md:79` and `docs/ui/feature-parity.md:213` (verify counts).
- **Tests (`m102_s4_*`):**
  1. `m102_s4_c_adds_cue_during_playback_without_timeline_focus_and_blocks_in_text_input`
  2. `m102_s4_ruler_cue_markers_paint_sequential_numbers`
  3. `m102_s4_vertical_snap_guide_appears_when_snapping_to_cue_or_transcript_word_and_clears_with_shift`
- **Crates to check:** `coursecraft-ui-egui`

### Step s5 — Live crop W × H pixel readout and editable course title in Publish dialog (Items 6 & 9 / Gaps #11 & #27)
- **Files:**
  - `crates/ui-egui/src/canvas/overlays.rs`
  - `crates/ui-egui/src/publish.rs`
  - `crates/ui-egui/src/lib.rs` (register `#[cfg(test)] mod m102_s5_crop_readout_and_publish_title_tests;`)
  - `crates/ui-egui/src/m102_s5_crop_readout_and_publish_title_tests.rs` (new)
  - `docs/ui/shell-panels-dialogs.md`, `docs/ui/feature-parity.md`
- **Changes:**
  - In `canvas/overlays.rs`: extract/share a high-contrast dimension pill helper (`format!("{w:.0} × {h:.0}")`, `p.text` on `p.raised` with `1.0` `p.border` stroke, clamped inside `painter.clip_rect()`) and paint it in `draw_crop_overlay` while `editor.ui.crop_drag.is_some()`, reading live slide-pixel dimensions from `session.edit.frame` and anchoring to `Rect::from_points(&kept_quad)`.
  - In `publish.rs`: add `title_buf`, `title_synced_rev`, and `title_error` to `PublishState`. Replace the read-only course title label in the idle right pane with a labeled single-line `TextEdit` (`tl!("Title")`) that syncs from `editor.session.course.title` on revision change, commits via `course.update { title }` (one undo step) on blur, Enter, and before any Publish/Export action, rejects empty/whitespace-only titles with an inline error (`tl!("Course title cannot be empty.")`) without running an invalid command, reverts on Escape while focused, and disables while busy. Keep the success screen title informational.
  - Update `docs/ui/shell-panels-dialogs.md:187` and `docs/ui/feature-parity.md:120, 283` (verify counts).
- **Tests (`m102_s5_*`):**
  1. `m102_s5_crop_drag_paints_live_pixel_dimensions_and_hides_when_idle`
  2. `m102_s5_publish_dialog_edits_course_title_in_one_undo_and_commits_on_publish`
  3. `m102_s5_publish_dialog_rejects_empty_title_and_accepts_character_by_character_typing`
- **Crates to check:** `coursecraft-ui-egui`

---

## 3. Owner's manual checklist (after M102 completes)

Run in the desktop app (`cargo run -p coursecraft`):

1. **Multi-select Picture Styles (s1):** Insert two photos on a slide, `Ctrl/Cmd+Click` both, switch to **Picture Tools › Format**: verify Picture Styles, Picture Shape, Picture Border, Picture Effects, Brightness, Contrast, Recolour, and Zoom Picture are enabled (while Crop and Reset Picture stay disabled with tooltip). Pick a Designer frame — both photos update together, and one `Ctrl/Cmd+Z` reverts both. Add a rectangle to the selection — Picture Styles disables cleanly.
2. **Course Map slide rename & `F2` (s2):** Open **Course Map**. Double-click a slide's **title** — inline rename opens in place (stays in Course Map), type a new name and press Enter, verify one Undo reverts it. Press `F2` with a slide selected — inline rename opens. Double-click a slide's **thumbnail** — opens and pins the slide in the canvas editor as before.
3. **Preview this scene (s2):** Create a 2-scene course, select a slide in Scene 2, open the **Preview ▾** menu (top menu bar and ribbon): click **Preview this scene** and verify only Scene 2's slides appear in Preview.
4. **Layer audio/video auto-extend (s3):** Create a slide layer (default 5.0 s), select it, and drop/insert an audio or video clip longer than 5.0 s onto that layer. Verify the layer's timeline lengthens to match the clip in one undo step while the base slide stays at its original duration.
5. **Blank text box auto-discard (s3):** Click **Insert › Text Box**, click the canvas (and also try dragging a box), type nothing, and click away — verify the empty box disappears cleanly with nothing added to Undo history. Repeat, type `"Hello"`, click away — verify `"Hello"` stays on the slide.
6. **Timeline `C`, cue numbers, and snap guide (s4):** Click the canvas so Timeline is NOT focused, press `Space` to start playback, then press `C` three times while playing — verify cues `1`, `2`, `3` appear immediately with visible numbers on the ruler while audio keeps playing. Drag an object bar (and an expanded bullet row) near cue `2` or near a transcript word on a transcribed clip — verify a crisp vertical dashed snap guide spans across the tracks while snapped and disappears when holding `Shift` or releasing. Focus an inspector text field while paused/playing and type `"c"` — verify it types into the field and does NOT add a cue.
7. **Live crop pixel readout (s5):** Select a photo, click **Crop**, drag a corner or edge handle — verify a crisp `W × H` pill updates live while dragging and disappears as soon as you release the handle (test in both Light and Dark themes).
8. **Publish dialog editable title (s5):** Open **Publish**, edit the course **Title** field, press Enter (or click **Publish** directly) — verify the course title updates in the window/Course Settings and one `Ctrl/Cmd+Z` reverts it. Clear the title to blank — verify an inline validation message appears and publishing is blocked until a non-empty title is entered.
