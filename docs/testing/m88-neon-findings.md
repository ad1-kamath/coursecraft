Verdict: FIX

## Findings

1. **Tiny positive `perspective` overflows `focal` to `+inf`, producing `NaN` vertices across 3-D meshes**
   - **Severity:** crash
   - **Task:** T5
   - **File & function:** `crates/render/src/paint/three_d.rs:79, 114-120, 176-186, 339-345` (`Projection3d::new`, `Projection3d::flatten`, `project_mesh`, `side_mesh`)
   - **What is wrong:** `Projection3d::new` computes `let focal = (effect.perspective > 0.0).then(|| extent * (150.0 / effect.perspective));` without checking finiteness. A hostile course file with `"effect_3d": { "rot_x": 20, "perspective": 1e-38 }` (or a very large rect with small `perspective`) passes `deserialize_perspective` and `check_effect_3d` (valid finite `f32` in `0.0..=100.0`), overflows `150.0 / effect.perspective` to `f32::INFINITY`, and then `flatten` evaluates `d / (d - p[2]).max(d * 0.2)` = `Inf / Inf = NaN`. Every projected vertex in `project_mesh` becomes `Pos2(NaN, NaN)` and is passed straight to `egui::Painter`; `side_mesh` also evaluates `normal[2] * Inf = NaN` when `normal[2] == 0.0`.
   - **Fix:** Guard `focal` in `Projection3d::new` with `.filter(|d| d.is_finite() && *d > 0.0)` (falling back to orthographic `None` when the focal distance overflows) and skip/guard non-finite vertex positions in `project_mesh`.
   - **Test that would catch it:** Unit test in `crates/render/src/paint/three_d.rs` calling `Projection3d::new` with `rot_x: 20.0, perspective: 1e-38` (and with a `1e37`-wide rect and `perspective: 1.0`), asserting `project()` and `project_mesh()` return only finite `Pos2` coordinates.

2. **Web player `<video>` DOM overlay covers the canvas-drawn caption menu (`Aa` popup)**
   - **Severity:** bug
   - **Task:** T7
   - **File & function:** `apps/coursecraft-player/src/app.rs:1758-1764` (`should_hide_dom_overlays`), `crates/render/src/player_frame/caption_menu.rs:115-128, 174-178` (`menu_rect`, `draw_caption_menu`), `crates/playback/src/lib.rs:2408-2411` (`WebBackend::play`)
   - **What is wrong:** On wasm (published web player and Preview in browser), HTML `<video>` (`z-index: 10`) and its caption box (`z-index: 11`) are DOM overlays rendered above the egui `<canvas>`. The `Aa` caption menu popup (`270 px` tall) is painted on the `<canvas>` extending ~276 px upward from the bottom control strip into the slide area, while `should_hide_dom_overlays` only checks `frame.awaiting_start || ended || frame.drawer_open()`. On any slide with a full-slide or lower-slide video (the primary video-caption scenario), the opaque `<video>` covers the caption menu so the learner cannot see the options.
   - **Fix:** Expose `PlayerFrame::caption_menu_open(&self) -> bool` (or a combined `popup_open()` check) and include it in `should_hide_dom_overlays` so DOM overlays hide while the menu is open (or render the caption menu as a DOM overlay above `z-index: 11` on wasm so the video remains visible underneath).
   - **Test that would catch it:** Unit test in `apps/coursecraft-player/src/app.rs` opening the caption menu on `PlayerFrame` and asserting `should_hide_dom_overlays(&player, &frame, false)` is `true` (or verifying DOM overlay occlusion is prevented while `caption_menu_open` is set).

3. **Web player LRU media protection omits parent master media and parent picture backgrounds on layout slides**
   - **Severity:** bug
   - **Task:** T1
   - **File & function:** `apps/coursecraft-player/src/media.rs:247-279` (`collect_slide_media_srcs`)
   - **What is wrong:** `collect_slide_media_srcs` looks up only `course.master(master_id)` (the slide's direct layout) and never follows the parent master link. Images, Lotties, captions, and picture fills on a parent master are omitted from the active slide's protected LRU set and can be evicted while displayed. In addition, when `slide.hide_master_graphics` or `layout.hide_master_graphics` is `true` (or when the layout has no `background_fill` of its own), a parent master's picture `background_fill` still draws via `slide_background_fill` but is not protected.
   - **Fix:** Iterate `course.slide_masters(slide)` calling `visit_slide_media(master, &mut collect)` for visible masters, and separately push `course.slide_background_fill(slide).and_then(FillStyle::picture_src)` whenever `include_role(MediaRole::PictureFill)`.
   - **Test that would catch it:** Unit test in `apps/coursecraft-player/src/media.rs` with a parent master holding an image and a picture `background_fill`, a layout under it (tested with `hide_master_graphics: false` and `true`), and a slide using the layout; assert `slide_media_srcs` includes the parent image (when unhidden) and parent picture background (when not overridden).

4. **`master.duplicate_layout` (and `slide.duplicate`) creates object and group ID collisions with the parent master**
   - **Severity:** bug
   - **Task:** T1, T3
   - **File & function:** `crates/engine/src/commands/slide.rs:835-869` (`master_duplicate_layout`), `crates/engine/src/commands/slide.rs:3417-3451` (`copy_slide`)
   - **What is wrong:** `copy_slide` seeds its `taken` ID set with `slide.local_ids()` only, omitting `master_link_ids` (the parent master's IDs for a layout, or the master/layout chain's IDs for a slide). When parent master `m1` has `shape1` (or group `grp-1`) and layout `l1` under `m1` has `shape2` (assigned by `object.add`, which avoids `master_link_ids`), `master.duplicate_layout {layout: "l1"}` assigns `shape1` (or `grp-1`) to the copy `l2` — immediately creating a parent/layout ID clash, emitting a validation warning (`both have an object or group "shape1"`), and causing `Player::sample_master_object` / `sample_master_group` to mix up animations between `m1` and `l2`. The same gap affects `slide.duplicate` when a slide uses a master or layout.
   - **Fix:** Seed `taken` in `copy_slide` with `master_link_ids(course, self_slide)` (or pass extra reserved IDs from the caller so `master_duplicate_layout` avoids its parent's IDs and `slide_duplicate` avoids its master/layout chain's IDs).
   - **Test that would catch it:** Engine test in `crates/engine/src/m88_layout_tests.rs` adding `shape1` on parent master `m1` and `shape2` on layout `l1`, running `master.duplicate_layout {layout: "l1"}`, and asserting the duplicate's object ID is not `"shape1"` and `s.course.validate()` has zero warnings.

5. **Ribbon `Shape Effect ▾` and `Button Effects ▾` stay enabled in Edit State mode and silently mutate the base (`normal`) object**
   - **Severity:** bug
   - **Task:** T4, T5
   - **File & function:** `crates/ui-egui/src/ribbon/spec.rs:1168-1175, 2786, 2861-2868, 2969-2976`; `crates/ui-egui/src/ribbon/mod.rs:763` (`ui_available`); `crates/ui-egui/src/shape_effects.rs:77-224` (`effects_menu`)
   - **What is wrong:** `SHAPE_EFFECT` is `Action::Ui(UiAction::PanelAt(Panel::ShapeStyle, None))`, which `ui_available` unconditionally enables (`Ok(())`). Unlike `PictureEffects` (gated via `ContextOp::PictureEffects`, returning `Err(STATE)` during Edit State mode) and unlike the Format inspector (which hides Reflection/Soft Edge/3-D rows while `state_ctx_ref.is_some()`), `drawing.effect`, `drawing_fmt.effect`, and `button_fmt.effects` remain enabled while `editor.ui.editing_state.is_some()`. Picking Shadow, Glow, Reflection, Soft Edges, or 3-D from the ribbon menu dispatches `object.set_shadow`, `object.set_glow`, or `object.set_effects` directly on the base object — silently mutating `normal` while the author believes they are editing a state such as `hover`.
   - **Fix:** Gate `ShapeEffects` availability through a dedicated action/availability check that disables the control during Edit State mode (matching `PictureEffects`), or route Shadow/Glow through `object.patch_state` while disabling Reflection/Soft Edges/3-D during state editing.
   - **Test that would catch it:** UI test in `crates/ui-egui/src/ribbon/m88_shape_effects_tests.rs` entering Edit State mode (`hover`) on a shape or button and asserting the `Shape Effect` / `Button Effects` ribbon control is disabled (or cannot mutate the base object's `reflection`/`soft_edge`/`effect_3d`).

6. **PowerPoint import bakes the first slide's layout `clrMapOvr` into the shared slide master**
   - **Severity:** bug
   - **Task:** T3
   - **File & function:** `crates/pptx/src/master_chain.rs:67-69, 135-186` (`MasterChain::link`, `MasterChain::ensure_part`), `crates/pptx/src/master_layout.rs:341-381` (`PlaceholderResolver::resolve_palette`)
   - **What is wrong:** `MasterChain::link` loops `for path in [master_path, layout_path]` and calls `self.ensure_part(path, layout_path, ...)`, which passes `layout_path` into `resolver.resolve_palette(params.entries, layout_path, &no_slide)` and `SlideContext.layout_path`. `resolve_palette` applies `master_tree`'s `clrMap` and then `layout_tree`'s `clrMapOvr`. If Slide 1 uses a layout with `<p:clrMapOvr>` (e.g. a dark title layout) and Slide 2 uses a normal light layout under the same master, `master1` is built and cached on Slide 1 with Layout 1's overridden colour map permanently baked into every master shape.
   - **Fix:** When importing `master_path`, resolve the palette using `master_path` alone (theme + `master_tree`'s `clrMap`, without any layout `clrMapOvr`) and pass `layout_path: None` into `SlideContext`.
   - **Test that would catch it:** PPTX import test in `crates/pptx/src/m88_layout_tests.rs` with one master containing a scheme-coloured shape (`bg1`/`tx1`), Slide 1 on a layout whose `<p:clrMapOvr>` swaps `bg1`/`tx1`, and Slide 2 on a plain layout; assert `master1`'s shape keeps the master's palette rather than Layout 1's override.

7. **PowerPoint import `prefix_ids` omits `object.group`, causing cross-part group ID collisions**
   - **Severity:** bug
   - **Task:** T3
   - **File & function:** `crates/pptx/src/master_chain.rs:227-239` (`prefix_ids`), `crates/pptx/src/master_layout.rs:865-895` (`process_group_children`)
   - **What is wrong:** `process_non_placeholder_children` delegates `<p:grpSp>` to `process_group_children`, which sets `obj.group = Some("pptx_grp_<spid>")`. `prefix_ids` prefixes `object.id` and connector glues (`start_glue`/`end_glue`), but does not prefix `object.group`. Because OOXML `cNvPr/@id` starts from `2` independently in each XML part, grouped shapes on a master, its layout, and slides can all receive `"pptx_grp_4"`, colliding across master/layout/slide namespaces and triggering `check_layout_links` warnings.
   - **Fix:** Prefix `object.group` in `prefix_ids` alongside `object.id` (clamping to the 128-character ID limit if needed).
   - **Test that would catch it:** PPTX import test in `crates/pptx/src/m88_layout_tests.rs` with a `<p:grpSp>` carrying `id="4"` on both the slide master and a slide layout, asserting their `object.group` IDs are distinct (`m1_...` vs `l1_...`) and `course.validate()` emits no warnings.

8. **Placeholder vs non-placeholder ID collision between parent and layout breaks play-time rendering and click-to-fill**
   - **Severity:** bug
   - **Task:** T1, T3
   - **File & function:** `crates/logic/src/lib.rs:2660-2686` (`Player::find_master_object`, `sample_master_object`), `crates/engine/src/commands/slide.rs:1287-1305` (`slide_fill_placeholder`), `crates/course/src/lib.rs:502-517` (`Course::slide_placeholders`)
   - **What is wrong:**
     - If a parent master has a non-placeholder object `"x"` and its layout has a placeholder `"x"` (`check_layout_links` skips placeholders so validation gives no warning), `Player::find_master_object` returns the layout's placeholder first and `sample_master_object` returns `None` because `obj.is_placeholder()` is true — silently dropping the parent's visible object at play time while authoring still draws it.
     - Conversely, if a parent master has a placeholder `"p"` and its layout has a non-placeholder `"p"`, `Course::slide_placeholders` returns the parent's placeholder (so the canvas renders a click-to-fill hint), but clicking it runs `slide.fill_placeholder`, which finds the layout's non-placeholder first and fails with `"object \"p\" on master ... is not a placeholder"`.
   - **Fix:** Filter `!o.is_placeholder()` in `Player::find_master_object`, and make `slide_fill_placeholder` and `Course::slide_placeholders` agree (either both filter `o.is_placeholder()` or both treat a layout non-placeholder of the same ID as shadowing the parent placeholder).
   - **Test that would catch it:** Logic test in `crates/logic/src/m88_layout_tests.rs` where parent has non-placeholder `"x"` and layout has placeholder `"x"` (asserting `sample_master_object("x").is_some()`), and an engine/course test where parent has placeholder `"p"` and layout has non-placeholder `"p"` (asserting `slide_placeholders` and `slide.fill_placeholder` are consistent).

9. **`slide.reset_to_master` omits `reflection`/`soft_edge`/`effect_3d` on shapes and buttons, and Format Painter (`object.apply_style`) omits button `outline` and all new effects (contradicting T5/T6 reports)**
   - **Severity:** bug
   - **Task:** T1, T4, T5, T6
   - **File & function:** `crates/engine/src/commands/slide.rs:1605-1688` (`reset_object_to_master`), `crates/engine/src/commands/object.rs:2257-2401` (`look_of`, `apply_look`)
   - **What is wrong:**
     - In `reset_object_to_master`, `ObjectKind::Image` resets `reflection`, `soft_edge`, and `effect_3d`, while `ObjectKind::Shape` (`:1606-1628`) and `ObjectKind::Button` (`:1630-1652`) ignore all three via `..`, so `slide.reset_to_master` fails to reset effects on shapes and buttons.
     - Both T5 ("Format painter (`slide.rs`) copies a picture's `effect_3d`") and T6 ("The format painter copies a button's border") mistook `reset_object_to_master` in `slide.rs` for the Format Painter (`object.apply_style` / `look_of` + `apply_look` in `crates/engine/src/commands/object.rs`). `look_of` / `apply_look` never copies button `outline` (even button-to-button) and never copies `reflection`, `soft_edge`, or `effect_3d` on shapes, buttons, or images.
   - **Fix:** Copy `reflection`, `soft_edge`, and `effect_3d` in the `Shape` and `Button` arms of `reset_object_to_master` (`slide.rs`). In `look_of` / `apply_look` (`object.rs`), carry `reflection`, `soft_edge`, `effect_3d`, and button `outline` (taking care with button-to-shape expectations in `apply_style_button_to_shape_shares_fill_only_and_rejects_bad_ids` if a button has no border).
   - **Test that would catch it:** Engine tests resetting a shape and button to a master with `reflection`/`soft_edge`/`effect_3d`, and calling `object.apply_style` between two buttons (asserting `outline`, `reflection`, `soft_edge`, `effect_3d` copy and clear) and between shapes/images with `effect_3d`.

10. **`slide.fill_placeholder` and `slide.reset_to_master` ignore `layout.hide_master_graphics`**
    - **Severity:** bug
    - **Task:** T1, T3
    - **File & function:** `crates/engine/src/commands/slide.rs:1287-1299` (`slide_fill_placeholder`), `crates/engine/src/commands/slide.rs:1810-1834` (`slide_reset_to_master`)
    - **What is wrong:** Both commands walk `s.course.master_chain(&master_id)` directly instead of honouring `layout.hide_master_graphics` (unlike `Course::slide_placeholders` and `slide.add_with_layout`). `slide.fill_placeholder` therefore allows filling a hidden parent placeholder that is never shown on that layout, and `slide.reset_to_master` (which clears `slide.hide_master_graphics` while keeping `layout.hide_master_graphics = true`) resets objects against the hidden parent master.
    - **Fix:** Use `s.course.slide_masters(slide)` in `slide_fill_placeholder` and `s.course.slide_masters_with(Some(&master_id), false)` in `slide_reset_to_master`.
    - **Test that would catch it:** Engine test in `crates/engine/src/m88_layout_tests.rs` where layout `l1` sets `hide_master_graphics: true` over parent `m1` containing a placeholder and styled object; assert `slide.fill_placeholder` rejects the hidden parent placeholder and `slide.reset_to_master` does not reset against `m1`.

11. **`slide.add_with_layout` fails when the `after` slide uses a master with a video cue past 5000 ms**
    - **Severity:** bug
    - **Task:** T3
    - **File & function:** `crates/engine/src/commands/slide.rs:2518-2525` (`slide_add_with_layout`), calling `slide_add` (`:300-343`)
    - **What is wrong:** `slide_add_with_layout` calls `slide_add(s, &params)?` before assigning `slide.master = Some(layout)`. Because `slide_add` inherits the `after` slide's `master` with a 5000 ms duration and runs `keep_valid(s, was_valid)?`, inserting a new slide on a clean layout *after* a 10-second slide whose master has a video cue at 8000 ms fails validation inside `slide_add` before `layout` is ever set.
    - **Fix:** Set the new slide's `master` to `Some(layout)` (instead of inheriting `after`'s master) before running `keep_valid`.
    - **Test that would catch it:** Engine test in `crates/engine/src/m88_layout_tests.rs` with slide `s1` (`duration_ms: 10000`) on a master having a video cue at `8000 ms`, calling `slide.add_with_layout { layout: "clean_layout", after: "s1" }` and asserting it succeeds.

12. **`deserialize_effect_3d` fails to drop inert `Effect3d`, and `Bevel` maps non-finite numbers to `8.0` instead of `0`/none**
    - **Severity:** bug
    - **Task:** T5
    - **File & function:** `crates/course/src/model/objects.rs:811-822, 837-843, 940-946` (`deserialize_bevel_size`, `Bevel::sanitised`, `deserialize_effect_3d`)
    - **What is wrong:**
      - `deserialize_effect_3d` returns `Ok(value.map(|e| e.sanitised()))` without `.filter(|e| !e.is_inert())`. Loading `"effect_3d": {}` or `"effect_3d": {"bevel": {"width": 0, "height": 0}}` produces `Some(Effect3d::default())` instead of `None` (contradicting the T5 report claim "a flat bevel and an all-flat look load as none") and re-serializes `"effect_3d": {}`.
      - `deserialize_bevel_size` and `Bevel::sanitised` pass `default_bevel_size()` (`8.0`) as the non-finite fallback to `finite_clamp`. A hostile JSON number overflowing `f32` (`1e100`) or an in-code `NaN` becomes an `8.0 px` bevel instead of `0.0`/none (contradicting plan T5 "non-finite maps to none" and `Effect3d`'s doc comment).
    - **Fix:** Add `.filter(|e| !e.is_inert())` in `deserialize_effect_3d`, and use `0.0` as the non-finite fallback in `deserialize_bevel_size` and `Bevel::sanitised` (keeping `default_bevel_size()` for omitted JSON fields only).
    - **Test that would catch it:** Course test in `crates/course/src/m88_effect_3d_tests.rs` loading `"effect_3d": {}`, `"effect_3d": {"bevel": {"width": 0, "height": 0}}`, and `Bevel { width: f32::NAN, height: f32::INFINITY, .. }.sanitised()`, asserting `None` and `is_flat()`.

13. **Open caption menu lets `ArrowLeft`/`ArrowRight` navigate slides and `M` open the drawer; screen-reader users get no menu-open state or highlighted-row announcement**
    - **Severity:** bug
    - **Task:** T7
    - **File & function:** `crates/render/src/player_frame.rs:1267-1294, 1309-1388` (`PlayerFrame::handle_keyboard`), `crates/render/src/access.rs:386-393, 2857-2871` (`dom_key_action`, `target_node`)
    - **What is wrong:**
      - While `self.caption_menu_open` is `true`, `handle_keyboard` only consumes `ArrowUp`, `ArrowDown`, `Enter`, `Space`, and `Escape`. Pressing `ArrowLeft` or `ArrowRight` falls through to slide navigation (`Input::Previous` / `Input::Next`), jumping slides while the menu is open; pressing `M` opens the outline drawer over the open menu.
      - For screen readers, `ChromeButton::CaptionStyle` exposes only the currently saved choice (`"Medium, Course default"`) with no `aria-expanded` state and no live-region or value update announcing the highlighted row as `ArrowUp`/`ArrowDown` moves `caption_menu_cursor` across the 7 choices. A blind learner cannot know which option is highlighted before pressing Enter/Space.
    - **Fix:** While `self.caption_menu_open` is `true`, consume/suppress `ArrowLeft`, `ArrowRight`, and `M` in `handle_keyboard`. Expose menu open state (`expanded`) and update the accessible value or live announcement with the highlighted choice's chrome label whenever `caption_menu_open` is `true` and `caption_menu_cursor` changes.
    - **Test that would catch it:** Render test in `crates/render/src/player_frame/tests.rs` pressing `ArrowRight` and `M` with the caption menu open (asserting no slide navigation and `drawer_open == false`), and an `access/tests.rs` test asserting the focused `CaptionStyle` node reports the opened state and updates to name the highlighted row as `ArrowDown` moves the cursor.

14. **`player.caption_style.font` is omitted from publish auto-embed, font-in-use tracking, and validation**
    - **Severity:** bug
    - **Task:** T7
    - **File & function:** `crates/course/src/fonts_used.rs:10-52` (`used_font_weights`), `crates/ui-egui/src/lib.rs:3199-3231` (`Editor::font_family_in_use`), `crates/course/src/validate/mod.rs:387-390` (`Course::validate`)
    - **What is wrong:** `used_font_weights` (used by publish auto-embed and open-font stand-ins) and `Editor::font_family_in_use` (used by the Fonts window when checking whether an embedded font is safe to remove) omit `course.player.caption_style.font`. A font chosen for captions is therefore skipped by publish auto-embedding and treated as unused in the Fonts window. `Course::validate` also omits validating `player.caption_style` fields when constructed in code.
    - **Fix:** Include `course.player.caption_style.font` (weight `400`, italic `false`) in `used_font_weights` and `Editor::font_family_in_use`, and validate `player.caption_style` in `Course::validate`.
    - **Test that would catch it:** Unit test in `crates/course/src/fonts_used.rs` setting `course.player.caption_style.font = Some("Georgia".into())` and asserting `used_font_weights(&course)` contains `("Georgia".to_owned(), 400, false)`.

15. **Missing plan item: native desktop player does not persist learner `CaptionPrefs`**
    - **Severity:** bug
    - **Task:** T7
    - **File & function:** `docs/testing/m88-plan.md:165-167`, `apps/coursecraft-player/src/caption_prefs.rs:1-41`, `apps/coursecraft-player/src/app.rs:271, 319, 1558-1565`
    - **What is wrong:** Plan T7 requires learner caption preferences to be "kept in browser storage for the web player (per course id) and in the native player's prefs, never sent to the LMS." In `apps/coursecraft-player`, `caption_prefs::load` and `save` are compiled only for `target_arch = "wasm32"`, so the standalone native player loses the learner's caption choice on every restart (noted under "Left out" in the T7 report).
    - **Fix:** Add native file-backed persistence in `apps/coursecraft-player/src/caption_prefs.rs` (storing a small per-course-id map in the player's local preferences directory, ignoring I/O errors and never writing to the course or LMS) and call `load`/`save` in native `Playing::new` and `update`.
    - **Test that would catch it:** Native unit test in `apps/coursecraft-player/src/caption_prefs.rs` saving `CaptionPrefs` for two course IDs to a temp prefs path, reloading them, and verifying saving `CaptionPrefs::default()` removes the entry.

16. **Scene combo mouse-wheel handler ignores popup/modal occlusion and switches scenes behind open dialogs or menus**
    - **Severity:** bug
    - **Task:** T2
    - **File & function:** `crates/ui-egui/src/slides.rs:920-933` (`show_scene_combo`)
    - **What is wrong:** `show_scene_combo` checks `ui.rect_contains_pointer(resp.rect) && combo.inner.is_none()` and reads raw wheel events via `ui.input(|i| i.raw.events)`. Because `rect_contains_pointer` ignores egui layer/popup/modal occlusion, scrolling a ribbon dropdown menu, context menu, or modal dialog positioned over the top-left of the Scenes panel switches scenes underneath it.
    - **Fix:** Replace `ui.rect_contains_pointer(resp.rect)` with `resp.hovered() && !editor.modal_dialog_open() && !egui::Popup::is_any_open(ui.ctx())`.
    - **Test that would catch it:** UI test in `crates/ui-egui/src/m88_t2_tests.rs` opening a modal dialog over the scene combo rect, scrolling at the combo position, and asserting the selected scene stays unchanged.

17. **3-D rendering defects: reflection draws over extruded bottom sides, `effect_margin` clips combined 3-D + reflection and small extruded shapes, and bevels overshoot acute shapes / mismatch image `dest_rect`**
    - **Severity:** bug
    - **Task:** T5
    - **File & function:** `crates/render/src/paint/three_d.rs:80, 94-98, 371-467, 472-495` (`Projection3d::new`, `bevel_mesh`, `paint`); `crates/render/src/paint/mod.rs:422-450, 1916-1922, 2005-2016` (`effect_margin`, `paint_single_item`)
    - **What is wrong:**
      - `three_d::paint` (`:481-488`) paints `sides` before `reflection`, so when an object tilts back (`rot_x > 0`, e.g. Lean Back / Table Top) with `depth > 0` and a reflection, the reflection overwrites the visible extruded bottom face instead of sitting behind it.
      - `effect_margin` (`paint/mod.rs:444-449`) takes `reflection.max(three_d)` instead of combining them and underestimates extruded overhang on small tilted shapes (e.g. `20×20` with `depth: 200`, `rot_x/y: 80`, `perspective: 100` projects ~233 px overhang vs margin 213 px), clipping rotated/grouped objects.
      - For unmasked `Visual::Image` (`paint/mod.rs:1916-1922, 2005-2016`), `Projection3d::new` uses `screen_rect` while `paint_rect_picture` paints into aspect-fitted `dest_rect`, so `bevel.width` is bounded by `screen_rect` instead of `dest_rect` (and projection centers around `screen_rect`, not `dest_rect`). On acute/narrow shapes (`Star5`, `Triangle`, narrow arrows), unclipped mitre offsets (`k` up to `2.0 * bevel.width`) protrude outside the shape silhouette.
    - **Fix:** Paint `reflection` before `sides` in `three_d::paint`; sum `reflection` and `three_d` (with perspective margin) in `effect_margin`; build `fx` for unmasked images from `dest_rect`; clamp bevel inset per edge/contour or clip bevel geometry to the face silhouette.
    - **Test that would catch it:** Render pixel tests in `crates/render/src/m88_effect_3d_render_tests.rs` verifying: (a) `rot_x: 45, depth: 20` + reflection does not paint reflection pixels over the extruded bottom face; (b) a rotated/grouped 3-D + reflection shape is not clipped; (c) a wide/tall aspect-fitted image with bevel and an acute `Star5` with max bevel do not paint bevel pixels outside the shape silhouette.

18. **PowerPoint import drops theme-coloured `extrusionClr` (`a:schemeClr`), turns overflowing EMU values into `0`/`8`, and drops preset-only 3-D cameras**
    - **Severity:** bug
    - **Task:** T4, T5
    - **File & function:** `crates/pptx/src/pictures.rs:235-317` (`extract_picture_effects`, `extract_effect_3d`)
    - **What is wrong:**
      - `extract_effect_3d` (`:296-301`) parses `extrusionClr` only from `<a:srgbClr>`, ignoring `<a:schemeClr>` (PowerPoint's default for theme-coloured extrusions) even though `resolve_first_color_child(node, cx.theme)` is already used in the same file.
      - Both functions cast `(finite(v) * layout.scale) as f32` before clamping. Large finite `f64` attributes (e.g. `extrusionH="1e50"`, `softEdge rad="1e50"`) overflow `f32` to `f32::INFINITY`, which `sanitised()` / `clamp_soft_edge` turns into `0.0` (or `8.0` for bevel) instead of clamping to the upper cap (`200.0` / `60.0` / `50.0`).
      - `<a:camera prst="isometricLeftDown"/>` without an explicit `<a:rot>` child produces `rot_x = rot_y = 0` and is dropped; `legacyOblique*` does not match `starts_with("oblique")` and gets `perspective = 35.0` instead of `0.0`.
    - **Fix:** Pass `theme` to `extract_effect_3d` and resolve `extrusionClr` via `resolve_first_color_child`; clamp scaled `f64` values to the upper cap before casting `as f32`; map common PowerPoint `camera@prst` default rotations when `<a:rot>` is absent and include `"legacyOblique"` in `flat_camera`.
    - **Test that would catch it:** PPTX tests in `crates/pptx/src/m83a4_picture_tests.rs` with `<a:extrusionClr><a:schemeClr val="accent1"/></a:extrusionClr>`, `extrusionH="1e50"` (asserting `depth == 200.0`, not `0.0`), and `prst="legacyObliqueTopLeft"` (asserting `perspective == 0.0`).

19. **Master delete confirmation dialog misses question bank slides**
    - **Severity:** bug
    - **Task:** T3
    - **File & function:** `crates/ui-egui/src/slides.rs:1907-1922` (`slides_using_master`)
    - **What is wrong:** `slides_using_master` counts `course.slides().chain(course.templates.iter())`, omitting `course.banks.iter().flat_map(|b| b.slides.iter())`, whereas `master.delete` clears `master` on bank slides too (`crates/engine/src/commands/slide.rs:912-919`). Deleting a master or layout used only by bank slides bypasses the confirmation dialog and silently clears those links.
    - **Fix:** Chain `course.banks.iter().flat_map(|b| b.slides.iter())` in `slides_using_master`.
    - **Test that would catch it:** UI test in `crates/ui-egui/src/m88_t3_tests.rs` assigning a layout only to a bank slide, calling `request_master_delete`, and asserting `editor.ui.pending_delete_master` is `Some(...)`.

20. **Authoring timeline scrubbing can mis-apply layout animations to parent master objects**
    - **Severity:** bug
    - **Task:** T3
    - **File & function:** `crates/ui-egui/src/canvas/mod.rs:844-855, 1025-1039, 1446-1519` (`timeline_animated_items`)
    - **What is wrong:** `timeline_animated_items` takes only `slide.master` (one `Option<&Slide>`), while `items` begins with `[parent master items..., layout items..., slide items...]`. If a parent master object shares the same kind and frame as the layout's first emitted object (`item_matches_master_object`), timeline scrubbing animates the parent object using the layout object's timing/animation (or hides it if the layout object starts hidden).
    - **Fix:** Pass `course.slide_masters(slide)` (`&[&Slide]`) into `timeline_animated_items` and advance through each master's emitted objects in order.
    - **Test that would catch it:** Unit test in `crates/ui-egui/src/m88_t3_tests.rs` scrubbing a slide whose parent master and layout each have an object with identical kind/frame and distinct entrance times, asserting each animates at its own time.

21. **Editor Preview passes `caption_prefs` to `MediaDriver` before `frame.show()` (1-frame stale on wasm Preview)**
    - **Severity:** bug
    - **Task:** T7
    - **File & function:** `crates/ui-egui/src/preview.rs:1852, 1882, 2477`
    - **What is wrong:** `media_driver.set_caption_prefs(frame.caption_prefs())` is called at line 1852 *before* `frame.show(...)` (line 1882) processes clicks/keys in the `Aa` caption menu, while `layout_videos` runs *after* at line 2477. Changing caption size/background on a paused video in the wasm editor Preview leaves the DOM caption box stale until another repaint happens.
    - **Fix:** Move `media_driver.set_caption_prefs(frame.caption_prefs())` to immediately after `frame.show(...)` (before `layout_videos`), matching `apps/coursecraft-player/src/app.rs:1558-1564`.
    - **Test that would catch it:** Preview harness test clicking a caption size option during a single frame and asserting `media_driver` receives the updated `CaptionPrefs` during that same frame's layout pass.

22. **`docs/pptx-import.md` still lists 3-D picture effects as skipped and omits M88 T4/T5 shape/picture imports**
    - **Severity:** doc
    - **Task:** T4, T5
    - **File & function:** `docs/pptx-import.md:26, 29, 60`
    - **What is wrong:** Line 60 under "What is Skipped" still states that `a:scene3d` and `a:sp3d` on pictures are left out and recorded as `"3D picture effect left out"`, contradicting M88 T5 (`crates/pptx/src/pictures.rs:269-317`). Lines 26 and 29 also omit M88 T4 (`a:reflection`, `a:softEdge` on shapes) and M88 T5 (`a:scene3d`, `a:sp3d` on shapes and pictures).
    - **Fix:** Remove 3-D effects from "What is Skipped" (keeping only the note for unmappable 3-D elements) and document shape reflection/soft-edge and picture/shape 3-D import under "What is Imported".
    - **Test that would catch it:** Documentation parity review against `crates/pptx/src/pictures.rs` and `crates/pptx/src/shapes.rs`.

23. **Weak/missing tests for T4 and T5 (ribbon menu test bypasses UI; Lite mode and rotated/flipped/grouped 3-D untested)**
    - **Severity:** test
    - **Task:** T4, T5
    - **File & function:** `crates/ui-egui/src/ribbon/m88_shape_effects_tests.rs:103-124` (`the_ribbon_menu_shares_its_pick_across_a_shape_and_a_text_box`); `crates/render/src/m88_effect_3d_render_tests.rs`; `crates/ui-egui/src/ribbon/picture_style_tests.rs:298`
    - **What is wrong:**
      - `the_ribbon_menu_shares_its_pick_across_a_shape_and_a_text_box` never opens or clicks the ribbon menu; it directly invokes `h.editor.run("object.set_shadow", ...)` and `h.editor.run("object.set_effects", ...)` with hardcoded target lists, so `shape_effects::effects_menu` target splitting is not actually tested.
      - No render test verifies Lite performance mode (`PaintQuality { projected_3d: false }`) draws 3-D objects flat, nor tests 3-D combined with `rotation`, `flip_h`/`flip_v`, or grouped objects (`paint_group_run`).
      - `picture_style_tests.rs:298` asserts `effect_3d: None` after Reset Picture without ever setting a non-`None` `effect_3d` beforehand.
    - **Fix:** Drive the ribbon menu UI in `the_ribbon_menu_shares_its_pick_across_a_shape_and_a_text_box`; add render pixel tests for Lite mode flat drawing and rotated/flipped/grouped 3-D objects; set a non-`None` `effect_3d` before running Reset Picture in `picture_style_tests.rs`.
    - **Test that would catch it:** The updated tests will fail if Lite mode ignores `projected_3d`, if `shape_effects` mis-routes mixed selections, or if Reset Picture fails to clear `effect_3d`.

24. **Minor UI edge cases in Selection Group, Course settings captions, and caption menu focus ring**
    - **Severity:** minor
    - **Task:** T6, T7
    - **File & function:**
      - `crates/ui-egui/src/selection_group.rs:140-158` vs `crates/engine/src/commands/object.rs:3781` (`selection_group::menu`, `object_set_button_set`): `TextEdit::char_limit(64)` counts Unicode characters while `object.set_button_set` caps at 64 UTF-8 bytes, so a 30-character multi-byte group name passes the input, fails inside `object.set_button_set`, and still clears the input and closes the menu without assigning the group.
      - `crates/ui-egui/src/course_settings.rs:737, 762-766, 779, 825-834` (`show_caption_settings`, `caption_hex`): releasing a `DragValue` drag or blurring a colour field without changing its value still commits `course.set_player` (pushing a no-op undo step); invalid colour input stays in the buffer after blur; `caption_hex` strips bytes `7..9` of any 9-byte string without verifying they are hex digits (`"#FFCC00ZZ"` returns `Some("#FFCC00")`).
      - `crates/render/src/player_frame/caption_menu.rs:167, 204-211, 232-235` (`draw_caption_menu`): draws the blue keyboard focus outline on `cursor` even in pointer mode, and clicking a row does not move `cursor`, leaving the blue ring on the old row while the accent fill moves.
    - **Fix:** Check `clean.len() <= MAX_NAME` before closing/clearing in `selection_group::menu` (or check `editor.run(...).is_some()`); skip no-op `course.set_player` commits (and set `s.skip_undo = true` on no-op in `course_set_player`), validate all 8 hex digits in `caption_hex`, and reset invalid colour text on blur; only paint the keyboard focus ring in `draw_caption_menu` when in keyboard mode and update `cursor` on click.
    - **Test that would catch it:** Unit tests for a 30-char multi-byte selection group name, `caption_hex("#FFCC00ZZ") == None`, no-op `course.set_player` leaving `undo_len()` unchanged, and clicking a row in `draw_caption_menu` not leaving a stale focus ring.

---

## Checked and Found Fine

- **Panic / safety rules across M88:** No `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!`/`unsafe` in any M88 non-test code. Cycle, self-link, missing-parent, and deep-chain handling in `Course::layout_parent`, `master_chain`, `master_layers`, `slide_masters`, `master.delete` (monotone fixed-point set), and `unused_master_ids` all terminate cleanly.
- **T1 model, play, publish, XLIFF, offscreen & thumbnails:** Draw order (parent -> layout -> slide), background and fill fallback (`slide -> layout -> parent -> theme`), `hide_master_graphics` on layout and slide in `for_play` and `compose`, `kept_master_triggers`, `slide_submits_results`, `check_layout_links` warning on `/masters/<i>/master`, `publish` media collection (`visit_course_media`), XLIFF export (`master/{id}/...`), offscreen rendering, and `ThumbnailCache` invalidation across the parent/layout chain all work cleanly.
- **T2 Close project, scene combo & slide-flow arrows:** `Editor::close_project` delegates to `replace_course` + `set_media(Vec::new())` and resets `UiState` per-project fields, selection, undo history, preview, media caches, and File page state cleanly; desktop `guard_unsaved(PendingAction::Close)` reuses Save / Don't Save / Cancel properly; `Ctrl+W` is desktop-only and blocked on the start page, in dialogs, and in text fields; `slide_flow` is pure, bounded (`MAX_FLOW_ARROWS = 400`, `MAX_FLOW_LINKS = 400`, `MAX_LINKS_PER_SLIDE = 4`, `MAX_FLOW_LANES = 4`), handles off-screen arrow spans via pre-clip `flow_rects`, and persists `flow_arrows` in desktop prefs.
- **T4/T5/T6 engine commands, inline edit & wasm cleanliness:** `object.set_effects`, `image.set_style`, `button.set_outline`, `object.set_button_set`, `master.add_layout`, `master.duplicate_layout`, `master.update`, `slide.add_with_layout`, and `course.set_player` all live in `coursecraft-engine`, are registered in the command registry with matching `docs/cli.md` schemas, and undo/redo in a single step; `canvas/inline_edit.rs` preserves `reflection`, `soft_edge`, `effect_3d`, and button `outline`; `three_d.rs` uses pure `f32` egui meshes with bounded subdivision (`MAX_SPLIT_DEPTH = 5`, `MAX_TRIANGLES = 20_000`, `MAX_EDGES = 4096`) and is wasm-clean.
- **T6 button borders, built-in states & selection groups:** `Visual::Button` resolves per-state outlines (override, `clear_outline`, inherit, hover, down, disabled suppression), renders with proper `outline_margin`, and edits base vs per-state cleanly from both `Button Border ▾` and the Format inspector; built-in button states (`normal`, `hover`, `down`, `selected`, `visited`, `disabled`, `hidden`) match `docs/spec/triggers.md` and have genuine logic and render tests; `Selection Group ▸` works on buttons and Selected-state objects, blocks cross-layer and master selections with reasons, and commits in one undo step.
- **T7 model, CSS safety, web persistence & chrome strings:** `CaptionStyle` omits defaults on save, rejects unknown fields, normalizes colours, and clamps hostile values; `resolve_caption_style` bounds font sizes safely (`10..=200 px`, `<= 25%` of slide height, safe on `NaN`/`Inf`/`<= 0`); `WebBackend::layout_video` applies styles via `set_property` (no `cssText`/`innerHTML` injection); `apps/coursecraft-player/src/caption_prefs.rs` handles unavailable `localStorage` without panicking, uses `coursecraft:captions:<id>`, removes default entries, and never sends prefs to an LMS; all 10 new player chrome labels use `CHROME_STRINGS`.
- **Docs parity counts, localization & clean-room:** Recounted every table in `docs/ui/feature-parity.md` — all 12 area rows and the total (`221 ✅, 21 🟡, 4 ⛔, 12 🚫/—`) match exactly; `docs/ui/ribbon.md`, `contextual-tabs.md`, `shell-panels-dialogs.md`, `docs/spec/course-model.md`, `docs/cli.md`, and `CHANGELOG.md` align with the code; new M88 editor UI strings go through `tl!` in UK English; all 3-D, reflection, soft-edge, and caption preset names are CourseCraft's own clean-room names.
