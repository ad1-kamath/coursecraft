# M77 `.story` Quick Gaps and Open Fonts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the cheap `.story` import gaps (oval hotspots, gradients, crops, restart course, caption links, curved motion paths) with the model and runtime features they need, add SRT captions, and give imported `.story` and `.pptx` courses open-licence stand-ins for the fonts they name.

**Architecture:** Model fields first (`coursecraft-course`), then the runtime (`coursecraft-logic`, spec in `docs/spec/triggers.md`), the renderer and the editor, then the importers. Fonts are a new L2 crate `coursecraft-open-fonts` whose table is always compiled and whose bytes sit behind the `bundled` feature, enabled only by the native desktop app and the CLI; the apps call it after an import.

**Tech Stack:** Rust 2024, egui (craft fork), `serde`/`serde_json`, `skrifa` (dev-dependency for the static-font test), the existing `craft-*` libraries; no new runtime dependency.

**Spec:** `docs/superpowers/specs/2026-12-05-m77-story-gaps-open-fonts-design.md` (every value below comes from it; read it first). Binding scope: the owner's M77 decisions of 2026-12-05.

## Global Constraints

- Golden rules in `AGENTS.md`: no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` outside tests; the crate-root `#![deny(clippy::unwrap_used, …)]` block and `[lints] workspace = true` in a new crate; `unsafe_code = "forbid"`.
- L0–L5 build for `wasm32-unknown-unknown`; the new crate is registered in `xtask/src/main.rs` (`LAYERS` as `("open-fonts", 2, false)` and `WASM_CRATES`).
- A runtime change updates `docs/spec/triggers.md` in the same commit; a model change updates `docs/spec/course-model.md`; an editor UI change updates `docs/ui/ribbon.md` or `contextual-tabs.md` (or `panels.md`) and `docs/ui/feature-parity.md` with its summary counts in the same commit. Every new user-facing editor string goes through `tl!`.
- `.story` catalog: a row moved to `mapped` must name code that reads it (`cargo xtask story-catalog --check`); after any catalog edit run `cargo xtask story-catalog` then `cargo xtask story-model` and commit the regenerated `crates/story/src/model/generated/` with it.
- Adding a field to `MotionPath`, a variant to `Action`, `Effect`, `MediaOwner`: fix every struct literal and exhaustive match the compiler reports, in tests too; non-test matches treat `RestartCourse` like `ExitCourse` unless the task says otherwise.
- Clean-room: SCORMCraft (`~/RustroverProjects/scormcraft`, MIT) is read for semantics only. If a piece is ported, add its MIT notice to `ATTRIBUTION.md` in that commit.
- Subagents run focused tests only (`cargo test -p <crate> <filter>`, `cargo xtask layers`, the story xtask checks, a `cargo check --target wasm32-unknown-unknown -p <crate>` where named). Never `cargo xtask ci` or the whole workspace suite; the controller runs `cargo xtask ci` once at the end.
- The `.story` corpus at `/home/luca/Scaricati/Story` is read-only and private: never commit sample files, names or content; tests build their own XML.
- Commit per task: `M77: <what>`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never commit `target/`.

## Review Focus

1. A course saved by 0.8.7 (paths without the new keys, slides without `background_fill`) loads and saves byte-identical. Tests in Tasks 1 and 5.
2. Orient with `reverse` and `auto_reverse`: no 180° flip at the turn, rotation kept after the end, cleared on slide entry, restored after a lightbox. Tests in Task 1.
3. Restart from inside a lightbox, during answer review, in a preview subset, with background audio playing; the LMS bridge writes fresh `suspend_data` and commits. Tests in Task 4.
4. The census regeneration changes generated types the importer uses; the importer must still compile and `story-model --verify` must read every corpus part back unchanged. Task 6.
5. A `.story` crop whose rect does not fit the stored file (already-cropped copy): no crop. Test in Task 7.
6. No font bytes in the web build: `cargo tree` shows `coursecraft-open-fonts` without `bundled` for `wasm32`. Task 10.

---

### Task 1: Curved motion paths in the model and the runtime

**Files:**
- Modify: `crates/course/src/model/objects.rs` (`MotionPath` near line 729), `crates/course/src/validate/objects.rs` (`check_object_motion_paths`, line 2130), every `MotionPath { … }` literal (`crates/pptx/src/timing.rs:500` and `:580`, `crates/engine/src/commands/object_states.rs`, tests in `crates/course`, `crates/logic`, `crates/engine`, `crates/ui-egui`)
- Modify: `crates/logic/src/animation.rs` (`sample_motion_path`, line 279), `crates/logic/src/lib.rs` (`RunningPath` line 732, `PlayerState` `object_offsets` line 941, `Lightbox` `base_object_offsets` line 776, `sample_object` around line 2280), `crates/logic/src/run/mod.rs` (`move_on_path` line 2027, `advance_running_paths` line 3253), `crates/logic/src/run/navigation.rs` (slide entry clears at 144 and 430, lightbox save/restore at 311 and 496)
- Modify docs: `docs/spec/course-model.md` (Animations and Motion Paths), `docs/spec/triggers.md` (Animations › Motion paths)
- Test: `crates/course/src/tests.rs`, `crates/logic/src/bughunt_r2_motion.rs` (or a new `crates/logic/src/m76_path_tests.rs` registered in `lib.rs`)

**Interfaces:**
- Produces in `coursecraft-course`:
  ```rust
  pub struct MotionPath {
      pub id: String,
      pub points: Vec<Point>,
      #[serde(default, skip_serializing_if = "Vec::is_empty")]
      pub controls: Vec<Option<[Point; 2]>>,
      pub duration_ms: u32, pub easing: Easing, pub relative: bool,
      #[serde(default, skip_serializing_if = "is_false")] pub orient: bool,
      #[serde(default, skip_serializing_if = "is_false")] pub reverse: bool,
      #[serde(default, skip_serializing_if = "is_false")] pub auto_reverse: bool,
  }
  pub const MOTION_CURVE_STEPS: usize = 24;
  impl MotionPath {
      pub fn flattened(&self) -> Vec<Point>;          // anchors with each curved segment split in 24 steps
      pub fn segment_controls(&self, i: usize) -> Option<[Point; 2]>; // None when straight or absent
      pub fn run_ms(&self) -> u32;                    // duration_ms, doubled (saturating) with auto_reverse
  }
  ```
  Keep the field order above in the struct (serialisation order of existing keys does not change).
- Produces in `coursecraft-logic`:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct PathPose { pub offset: (f32, f32), pub rotation_deg: f32 }
  pub fn sample_motion_pose(path: &MotionPath, elapsed_ms: u32, from: (f32, f32), from_rotation: f32, frame: Rect) -> PathPose;
  pub fn sample_motion_path(path: &MotionPath, elapsed_ms: u32, from: (f32, f32), frame: Rect) -> (f32, f32); // = pose offset, kept for callers and tests
  pub fn resting_pose(path: &MotionPath, from: (f32, f32), from_rotation: f32, frame: Rect) -> PathPose;
  impl Player<'_> { pub fn motion_pose(&self, obj: &Object) -> PathPose; } // running path, else resting offset and rotation
  pub struct RunningPath { pub path: MotionPath, pub elapsed_ms: u32, pub from: (f32, f32), #[serde(default)] pub from_rotation: f32 }
  // PlayerState: #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub object_rotations: BTreeMap<String, f32>
  // Lightbox:    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub base_object_rotations: BTreeMap<String, f32>
  ```
- Rules exactly as the spec's "Runtime rules › Motion paths": walk the flattened path by length; `reverse` walks `total − d`; `auto_reverse` leg 2 uses `ease(t − 1)` backwards; orient delta = direction now − direction at the start of travel (direction of travel, so `reverse` adds 180° to both and the delta is unaffected); leg 2 of auto-reverse keeps the forward direction; completion at `run_ms()`; resting offset at the end of travel (the start for auto-reverse) and resting rotation `from_rotation + delta` at that point.

- [ ] **Step 1: Write the failing tests**:
  - course: `motion_path_without_new_keys_round_trips_byte_identical` (the JSON in the course-model example with no new keys: `from_json` then `to_json` equals the input); `motion_path_controls_must_match_segments` (3 points, 1 control entry → error at `motion_paths/0/controls`); `motion_path_control_must_be_finite` (`NaN` control is refused by serde or the validator, and `1e6` errors); `flattened_curve_has_24_steps_per_curve` (2 points, one curved segment → 25 points, first and last equal the anchors); `run_ms_doubles_for_auto_reverse` (60 000 → 120 000).
  - logic: `straight_path_samples_as_before` (polyline path, same offsets as `sample_motion_path` gave before at 0, 250, 500, 1000 ms); `curved_path_passes_the_curve_midpoint` (quarter-circle Bézier from (0,0) to (100,100), linear easing, at half the run the offset is within 1 px of the curve's point at half its length); `reverse_starts_at_the_last_point`; `auto_reverse_returns_and_completes_after_twice_the_duration` (offset at `duration_ms` equals the last point, at `2 × duration_ms` back at the first, `animation_completes` fires once, after the return); `orient_turns_with_the_tangent` (path right then down: rotation 0 at start, 90 at end); `orient_keeps_forward_direction_on_the_way_back` (auto-reverse: rotation never jumps by more than 10° between 16 ms ticks); `orient_rotation_rests_after_the_end_and_clears_on_slide_entry`; `lightbox_restores_path_rotation`; `next_path_starts_from_rested_rotation`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-course motion_path` and `cargo test -p coursecraft-logic path`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the fields, `flattened`, the validator rules (spec "Hostile input"), `sample_motion_pose` on the flattened polyline (keep `point_at_distance`; add the direction of the sub-segment holding the distance, the nearest non-zero one when it has no length), `RunningPath.from_rotation`, `object_rotations` (set on completion, cleared with `object_offsets`, saved and restored with the lightbox), and `Player::motion_pose` used by `sample_object`. Fix every literal and match.
- [ ] **Step 4: Write the docs**: course-model (fields, JSON example, limits), triggers.md (the five rules of the spec's Motion paths section, replacing "travels at constant speed along the polyline").
- [ ] **Step 5: Run** `cargo test -p coursecraft-course motion`, `cargo test -p coursecraft-logic`, `cargo check -p coursecraft-pptx -p coursecraft-engine -p coursecraft-ui-egui --tests`. Expected: PASS.
- [ ] **Step 6: Commit** `M77: curved motion paths with orient, reverse and auto-reverse`.

### Task 2: Curved paths on the canvas, in the renderer and in the Animate panel

**Files:**
- Modify: `crates/render/src/compose.rs` (`sample_base_object`, line 3514: use `Player::motion_pose`, add `rotation_deg`), `crates/ui-egui/src/canvas/overlays.rs` (`draw_motion_paths`, line 1051: dashed line over `flattened()`), `crates/ui-egui/src/canvas/drag_handles.rs` (anchor drag), `crates/engine/src/commands/object_states.rs` (`object_add_motion_path` line 1426, `object_update_motion_path` line 1482), `crates/engine/src/commands/mod.rs` (params strings at lines 1531 and 1542), `crates/ui-egui/src/properties/slide.rs` (motion path card, lines 1086–1224)
- Modify docs: `docs/ui/panels.md` (Animate row), `docs/ui/ribbon.md` (Motion Paths › Path Options note, line 280), `docs/ui/feature-parity.md` (row "Path options", line 208: text names Orient, Reverse, Auto-reverse; stays 🟡 for loop, speed and presets, M59), `docs/cli.md` if it lists the motion path params
- Test: `crates/engine/src/tests.rs`, `crates/render/src/m46_anim_render_tests.rs`, `crates/ui-egui/src/u8_inspector_tests.rs`

**Interfaces:**
- Consumes: Task 1 (`MotionPath::flattened`, `Player::motion_pose`, `PathPose`).
- Produces: `object.add_motion_path` and `object.update_motion_path` take `"controls"?: (Point[2]|null)[], "orient"?: bool, "reverse"?: bool, "auto_reverse"?: bool`. Rule in `object_update_motion_path`: when `points` keeps the count and `controls` is not given, each control moves by its anchor's change (control 0 with the segment's start anchor, control 1 with its end anchor); when the count changes and `controls` is not given, `controls` is cleared. The same bounds as the validator, refused with `bad(C, …)`.
- Inspector: in each path card, after Relative, three checkbox rows **Orient to path**, **Reverse** and **Play back to start** (labels through `tl!`), each dispatching `object.update_motion_path` with its key. No control handles on the canvas.

- [ ] **Step 1: Write the failing tests**: engine `update_motion_path_sets_orient_reverse_auto_reverse` (each flag set and cleared, undo restores); `moving_an_anchor_carries_its_controls` (curved segment, anchor 1 moved by (10, 5) → control 1 moved by (10, 5), control 0 unchanged); `changing_point_count_clears_controls`; `update_motion_path_refuses_bad_controls` (wrong count, non-finite); render `oriented_path_rotates_the_drawn_item` (a course with an oriented path started by `timeline_starts`, after the path ends the composed `DrawItem.rotation` equals the object's rotation + 90); ui `animate_panel_toggles_path_options` (clicking Orient runs `object.update_motion_path` with `orient: true`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-engine motion_path`, `cargo test -p coursecraft-render oriented_path`, `cargo test -p coursecraft-ui-egui path_options`. Expected: FAIL.
- [ ] **Step 3: Implement** the engine params, the renderer rotation (the path rotation adds to `ObjectSample.rotation_deg`, as emphasis rotations do), the flattened dashed line, the anchor-drag rule through the engine, the three inspector rows, and the docs.
- [ ] **Step 4: Run** the same tests. Expected: PASS.
- [ ] **Step 5: Commit** `M77: draw curved paths and edit path options in the Animate panel`.

### Task 3: Curved motion paths from `.story` and PowerPoint

**Files:**
- Modify: `crates/story/src/import/timeline.rs` (`motion_path`, line 199; `is_motion_path` line 190), `crates/pptx/src/timing.rs` (`parse_anim_motion` line 697, `parse_motion_path_grammar` line 758, the two `MotionPath` pushes at 500 and 580)
- Modify docs: `docs/formats/story/catalog/timeline.md` (feature row "Curved, turning, freeform, shape paths" → 🟡 with arcs left out; rows `customPath`, `turnPath`, `shapePath` and their `@orientShape`, `@reverse`, `@autoReverse`, `@relativeStart`, `pts`/`pt` → `mapped`; `arcPath` stays `reported`), `docs/pptx-import.md` (curves kept)
- Test: `crates/story/src/tests.rs` (or the timeline module's tests), `crates/pptx/src/m27_anim_tests.rs`

**Interfaces:**
- Consumes: Task 1 model.
- Produces (story, crate-private): `fn path_geometry(el: &Item) -> Result<(Vec<Point>, Vec<Option<[Point; 2]>>), &'static str>` (the `Err` text goes into the `MotionPath` note), `fn catmull_rom(points: &[Point]) -> Vec<Option<[Point; 2]>>` (control 1 = Pᵢ + (Pᵢ₊₁ − Pᵢ₋₁)/6, control 2 = Pᵢ₊₁ − (Pᵢ₊₂ − Pᵢ)/6, ends repeated), `fn thin(points: Vec<Point>, max: usize) -> Vec<Point>` (evenly spaced, ends kept). Geometry exactly as the spec's mapping table; `turnPath` with k = 0.5523 for the quarter ellipse: `dir` `d`/`u` → controls `(k·dx, 0)`, `(dx, dy − k·dy)`; `l`/`r` → `(0, k·dy)`, `(dx − k·dx, dy)`; circle: four segments T→R→B→L→T with the same k.
- Produces (pptx, crate-private): `fn parse_motion_path_grammar(path: &str) -> Option<(Vec<(f64, f64)>, Vec<Option<[(f64, f64); 2]>>)>`; relative subtraction applies to controls too; over 100 anchors → today's flattened, thinned polyline without controls.
- `linePath` keeps its current mapping (reversed points, the fold into an entrance). A path whose `@rot` is set (not `-1` or `0`) on `turnPath`, `customPath` or `shapePath`, a `shapePath` other than `cir`, and every `arcPath` stay reported.

- [ ] **Step 0: Baseline** (not committed): `cargo xtask story-import /home/luca/Scaricati/Story --write target/m76/story-baseline`.
- [ ] **Step 1: Write the failing tests** (hand-written slide XML, as the existing timeline tests do): `custom_curve_path_becomes_a_smooth_curve` (`pathType="curve"`, three `pt`, `loc` 0,0,300,100 → three anchors relative to the first, two controls, no validation issue); `custom_free_path_is_a_polyline` (`controls` empty); `custom_path_with_500_points_keeps_100`; `turn_path_down_leaves_horizontally` (loc 0,0,−31,47 → anchors (0,0),(−31,47); control 0 has y = 0, control 1 has x = −31); `circle_shape_path_is_four_curves_from_the_top` (loc −17.5,0,17.5,35 → 5 anchors, first (0,0), third (0,35)); `arc_path_is_still_reported`; `orient_reverse_auto_reverse_and_relative_start_map` (flags → `orient`, `reverse`, `auto_reverse`; `relativeStart="false"` → `relative: false`, points = frame origin + offsets); pptx `curve_command_keeps_its_controls` (`M 0 0 C 0.1 0 0.2 0.1 0.2 0.2 E` → 2 anchors, 1 control pair, scaled to the slide); `long_curved_path_falls_back_to_polyline`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-story path` and `cargo test -p coursecraft-pptx motion`. Expected: FAIL.
- [ ] **Step 3: Implement**; update the catalog rows, then `cargo xtask story-catalog` and `cargo xtask story-model`.
- [ ] **Step 4: Run** the same tests, `cargo xtask story-catalog --check`, `cargo xtask story-model --check`; then `cargo run -p coursecraft-cli -- import-story "/home/luca/Scaricati/Story/eLearningLocker_RubeGoldberg.story" -o target/m76/rube` and `… ELHC_278b_Jonathan_Hill.story -o target/m76/elhc` (no validation error, fewer "path" notes). Expected: PASS.
- [ ] **Step 5: Commit** `M77: import curved, turn and circle motion paths; keep PowerPoint curves`.

### Task 4: Restart course

**Files:**
- Modify: `crates/course/src/model/triggers.rs` (`Action`, line 119), `crates/course/src/validate/triggers.rs:283`, `crates/course/src/validate/mod.rs:1294`, `crates/course/src/logic_guard.rs:258` and `:407`, `crates/course/src/audit.rs:257` and `:277`
- Modify: `crates/logic/src/lib.rs` (`Effect`, line 522), `crates/logic/src/run/mod.rs` (action dispatch near 1396), new `crates/logic/src/run/restart.rs` (`fn restart_course`)
- Modify hosts: `crates/lms/src/bridge.rs:722`, `crates/lms/src/lrs.rs:318` and `:352`, `crates/render/src/media_driver.rs:370`, `crates/ui-egui/src/preview.rs:313`, `crates/export/src/mp4.rs:413`, `crates/engine/src/autopilot.rs` (615, 1061, 1091: never take it), `apps/coursecraft-player/src/app.rs:524`, `crates/engine/src/commands/slide.rs:1894`, `crates/engine/src/commands/object.rs:830`, `crates/ui-egui/src/clipboard.rs:262`
- Modify editor: `crates/ui-egui/src/triggers.rs` (`ActionTag::RestartCourse` after `ExitCourse` at line 927, `name()` "Restart course" through `tl!` where the list is drawn, summary at 392, both conversions at 1381 and 1619, the no-target group at 3352)
- Modify importer: `crates/story/src/import/triggers.rs:546` (`DataAction::RestartProject => json!({ "action": "restart_course" })`), `docs/formats/story/catalog/triggers.md` (feature row line 20, field row line 169 → `mapped`)
- Modify docs: `docs/spec/triggers.md` (new section "Restart course" after "Retry and answer review"; rule 5 of Processing order names `restart_course`; Effects list gains `restarted`), `docs/spec/course-model.md:755` (action list), `docs/automation.md` (action list), `docs/ui/feature-parity.md` row 167 (actions list names Restart course)
- Test: new `crates/logic/src/m76_restart_tests.rs`, `crates/lms/src/tests.rs`, `crates/ui-egui/src/m27_triggers_states_tests.rs`, `crates/story/src/tests.rs`

**Interfaces:**
- Produces: `Action::RestartCourse` (serde `restart_course`, no fields); `Effect::Restarted` (serde `restarted`); `Player::restart_course(&mut self, q: &mut Queue, out: &mut Vec<Effect>)` (crate-private) running the spec's four steps; the kept fields are exactly `speed_quarters`, `speed_carry`, `host`, `time_spent`, `slides_tracking_reported`, `draw_seed`.
- LMS bridge: `Effect::Restarted` sets `durable_changed` and `needs_commit`. Media driver: `Effect::Restarted => self.stop_all()`. Web player: clears its ended and review UI state. MP4 export, autopilot: never choose it; a run that meets it stops as for `Exit`.

- [ ] **Step 1: Write the failing tests**: `restart_clears_progress_and_returns_to_start` (visit three slides, set a variable, answer a question, restart → slide 0 entered with `SlideEntered`, `visited` holds only it, variable at its initial value, no answers, `Quiz.Attempts` 0); `restart_keeps_playback_speed_and_time_spent`; `restart_ends_the_event` (a second trigger on the same click does not run); `restart_from_a_lightbox_closes_it_first`; `restart_during_review_leaves_review` (`ReviewChanged { reviewing: false }` before `Restarted`); `restart_stops_background_audio_then_it_starts_again_as_at_launch`; `restart_in_preview_subset_goes_to_the_subset_start`; `restart_keeps_draw_seed`; lms `restart_writes_fresh_suspend_data_and_commits`; ui `trigger_editor_offers_restart_course` (the action list has it; choosing it builds `Action::RestartCourse`); story `restart_project_maps_to_restart_course`; course `restart_course_round_trips` (`{"action":"restart_course"}`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-logic restart`, `cargo test -p coursecraft-lms restart`, `cargo test -p coursecraft-ui-egui restart_course`, `cargo test -p coursecraft-story restart`. Expected: FAIL.
- [ ] **Step 3: Implement** the model, validator and guard arms, `restart_course`, every host arm, the editor entry, the importer mapping and the docs; regenerate the story model after the catalog edit.
- [ ] **Step 4: Run** the same tests, `cargo check --target wasm32-unknown-unknown -p coursecraft-player`, `cargo xtask story-catalog --check`, `cargo xtask story-model --check`. Expected: PASS.
- [ ] **Step 5: Commit** `M77: restart course action`.

### Task 5: Gradient and picture slide backgrounds

**Files:**
- Modify: `crates/course/src/model/types.rs` (`Slide`, after `background` at line 1178), `crates/course/src/lib.rs` (`slide_background_fill` beside `slide_background` at line 415), `crates/course/src/validate/slides.rs` (slide line 22, master line 395; `check_fill_style` in `validate/objects.rs:174` becomes `pub(super)`), `crates/course/src/media.rs` (`MediaOwner::SlideBackground { container: SlideContainer<'a>, slide: &'a Slide }`, visited with role `PictureFill` in `visit_slide_media`), `crates/course/src/diff.rs` (slide field label)
- Modify: `crates/render/src/compose.rs` (`fn background_item(course: &Course, slide: &Slide) -> Option<DrawItem>`, pushed first in `compose_inner` line 3933 and in `compose_authoring_layers_opts` line 4531; lightbox and transition composition use the same functions), `crates/engine/src/commands/slide.rs` (`slide_set_background`, line 450), `crates/engine/src/commands/mod.rs:485` (params), `crates/pptx/src/master_layout.rs` (`extract_slide_background`, line 590: return `(Option<Color>, Option<FillStyle>)`, delete `make_background_shape`), `crates/pptx/src/lib.rs:731` (set `background_fill`)
- Modify docs: `docs/spec/course-model.md` (slide tree line 49 and a "Slide backgrounds" subsection), `docs/spec/triggers.md` (Renderer: draw order), `docs/pptx-import.md`, `docs/ui/ribbon.md:252` (Background Styles note: a colour replaces an imported gradient or picture)
- Test: `crates/course/src/tests.rs`, `crates/render/src/tests.rs`, `crates/engine/src/tests.rs`, `crates/pptx/src/m26_fidelity_tests.rs` (`slide_backgrounds_solid_gradient_picture_and_layout_inherited`, line 79, and `bughunt_m26_a13_pptx.rs:417` change expectations)

**Interfaces:**
- Produces: `Slide.background_fill: Option<FillStyle>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`); `Course::slide_background_fill(&self, slide: &Slide) -> Option<&FillStyle>` (own, else master's when the slide has no own `background`); `slide.set_background {slide, background?: color|null, fill_style?: FillStyle|null}`; the background `DrawItem` is a `Visual::Shape` rectangle over the slide rect with `Hit::None`, not focusable, no accessibility node.

- [ ] **Step 1: Write the failing tests**: `slide_without_background_fill_round_trips`; `background_fill_is_validated_like_a_shape_fill` (11 stops → error under `background_fill`); `picture_background_is_a_media_reference` (`visit_course_media` yields it with `MediaRole::PictureFill`); `slide_colour_hides_master_fill`; render `gradient_background_draws_under_master_objects` (first `DrawItem` is the background, `Hit::None`; master object after it); engine `set_background_colour_clears_fill` and `set_background_fill_only`; pptx `gradient_background_becomes_background_fill` (no `slide-bg` object, `background_fill` linear, two stops).
- [ ] **Step 2: Run** `cargo test -p coursecraft-course background`, `cargo test -p coursecraft-render background`, `cargo test -p coursecraft-engine set_background`, `cargo test -p coursecraft-pptx background`. Expected: FAIL.
- [ ] **Step 3: Implement** the field, helper, validator, media reference, render item, engine params, the PowerPoint change and the docs.
- [ ] **Step 4: Run** the same tests and `cargo check --target wasm32-unknown-unknown -p coursecraft-render`. Expected: PASS.
- [ ] **Step 5: Commit** `M77: gradient and picture slide backgrounds`.

### Task 6: Census refresh and oval hotspots

**Files:**
- Regenerate: `docs/formats/story/schema/census.json`, `census.md` (`cargo xtask story-schema /home/luca/Scaricati/Story`), the catalog `## Fields` sections (`cargo xtask story-catalog`), `crates/story/src/model/generated/` (`cargo xtask story-model`)
- Modify: `docs/formats/story/catalog/objects.md` (feature row "Hotspots" line 17 names `clkAreaOval`; the new `clkAreaOval` element row: meaning "Oval hotspot → clear ellipse that still takes clicks", ✅, `mapped`; move it from `unsorted.md` if the tool put it there), `crates/story/src/import/objects.rs:582` (new arm)
- Modify any importer code the regenerated types break (an attribute whose kinds changed, an enum that gained a variant)
- Test: `crates/story/src/tests.rs`

**Interfaces:**
- Produces: `"clkAreaOval" => json!({ "type": "shape", "shape": "ellipse", "fill": "#00000000" })`; a generated `ClkAreaOval` element.

- [ ] **Step 1: Write the failing test** `oval_hotspot_is_a_clear_ellipse_that_takes_clicks` (a slide with `<clkAreaOval>` and an `OnClick` trigger on it → one `shape` `ellipse` with fill `#00000000`, the trigger kept, no "object" note).
- [ ] **Step 2: Run** `cargo test -p coursecraft-story oval_hotspot`. Expected: FAIL.
- [ ] **Step 3: Regenerate** the census, the catalog and the model (in that order); fix compile fallout; add the arm; set the catalog row; run `cargo xtask story-catalog` and `cargo xtask story-model` again. The census prints counts and vocabulary only; check `git diff --stat` holds no sample name.
- [ ] **Step 4: Run** the test, `cargo test -p coursecraft-story`, `cargo xtask story-catalog --check`, `cargo xtask story-model --check`, `cargo xtask story-model --verify /home/luca/Scaricati/Story` (every part read back unchanged, no unknown element). Expected: PASS.
- [ ] **Step 5: Commit** `M77: refresh the .story census; oval hotspots`.

### Task 7: `.story` gradients and picture crops

**Files:**
- Modify: `crates/story/src/import/objects.rs` (`fill`, line 1087, keeps the first stop; new `gradient`; `shape_kind` line 1136; `image_kind` line 1308), `crates/story/src/import/states.rs` (`apply_normal_state` line 24, `state_overrides` line 130), `crates/story/src/import/slides.rs` (slide `bg` at line 289), `crates/story/src/import/masters.rs` (`with_background` line 39 and `for_layout` line 127 carry a gradient beside the colour), `crates/story/src/import/context.rs` (picture size lookup), `crates/media/src/lib.rs` (`picture_size`)
- Modify docs: `docs/formats/story/catalog/objects.md` (feature row line 19 "A gradient keeps every stop and its angle"; rows `gradFill`, `@angle`, `stops`, `stop@pos`, `crop`, `crop@scaleX`, `crop@scaleY`, `crop › rect` → `mapped`), `docs/formats/story/catalog/slides.md` and `masters.md` (`bg › gradFill` rows)
- Test: `crates/story/src/tests.rs`, `crates/media/src/tests.rs`

**Interfaces:**
- Consumes: Task 5 (`background_fill`).
- Produces: `pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)>` in `coursecraft-media` (header only, upright, `None` for SVG and unreadable); story `pub(crate) fn gradient(bg: Option<&Item>, palette: &Palette) -> Option<(Value, Option<String>)>` (the `fill_style` JSON, and a note when `@type` is not `lin`); `pub(crate) fn crop(el: &Item, size: Option<(u32, u32)>) -> (Option<Value>, bool, bool)` (crop JSON, flip_h, flip_v); `Ctx::picture_size(&self, src: &str) -> Option<(u32, u32)>` read from the copied media bytes before any shrinking.
- Rules exactly as the spec's mapping table (angle as is, unset → 90, stops sorted and thinned to 10, crop tolerance 1.5 px and "smaller than the file" test, flips from negative scales).

- [ ] **Step 1: Write the failing tests**: `gradient_fill_keeps_every_stop_and_angle` (stops 0/50/100 red/yellow/green, angle 0 → `fill_style {type: linear, angle: 0, stops: 3}`, `fill` red); `unset_gradient_angle_is_90`; `twelve_stops_are_thinned_to_ten` (first and last kept); `radial_type_is_linear_with_a_note`; `hover_state_gradient_becomes_state_fill_style`; `slide_gradient_background_becomes_background_fill`; `master_gradient_background_reaches_its_slides`; `crop_inside_the_picture_becomes_crop` (1000×800 PNG header, rect 100,50,600,450 → `{x: 0.1, y: 0.0625, w: 0.5, h: 0.5}`); `crop_that_does_not_fit_means_already_cropped` (rect 0,0,721.3,999.2 on a 400×300 file → no crop); `crop_of_the_whole_picture_is_no_crop`; `negative_scale_mirrors`; media `picture_size_reads_png_and_jpeg_headers`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-story gradient`, `… crop`, `cargo test -p coursecraft-media picture_size`. Expected: FAIL.
- [ ] **Step 3: Implement**; update catalog rows; `cargo xtask story-catalog`, `cargo xtask story-model`.
- [ ] **Step 4: Run** the tests, the two `--check`s, and `cargo run -p coursecraft-cli -- import-story "/home/luca/Scaricati/Story/SL360_Slider_Gradient.story" -o target/m76/gradient` (no validation error). Expected: PASS.
- [ ] **Step 5: Commit** `M77: import .story gradients and picture crops`.

### Task 8: SRT captions and `.story` caption links

**Files:**
- Create: `crates/media/src/srt.rs` (with `#[cfg(test)] mod tests` in `crates/media/src/srt/tests.rs`)
- Modify: `crates/media/src/lib.rs` (module and re-exports next to line 45), `crates/media/src/webvtt.rs` (`CaptionError::NoCues`), `crates/ui-egui/src/lib.rs` (`import_captions`, line 2631), `apps/coursecraft/src/files.rs:821` (filter "Captions (*.vtt, *.srt)"), the web build's captions picker (search `apps/coursecraft/src` for the `.vtt` accept list), `crates/ui-egui/src/ribbon/spec.rs:3048` (tip already says SRT; keep), `crates/story/src/import/objects.rs` (`media_kind`, line 1330), `crates/story/src/import/context.rs` (`media_for` accepts an SRT library entry and converts it)
- Modify docs: `docs/ui/contextual-tabs.md` rows at 122 and 136 (Import Captions takes WebVTT or SRT), `docs/ui/feature-parity.md` row 154 (text), `docs/formats/story/catalog/objects.md` (`sndProps@ccG` line 2025, `ttsPrps@daccG` line 2748, `vidProps@ccG` → `mapped`; feature row for captions), `docs/formats/story/catalog/timeline.md` or `objects.md` media feature row
- Test: `crates/media/src/srt/tests.rs`, `crates/ui-egui/src/tests.rs`, `crates/story/src/tests.rs`

**Interfaces:**
- Produces: `pub fn parse_srt(bytes: &[u8]) -> Result<Vec<Cue>, CaptionError>`, `pub fn tidy_cues(cues: &mut Vec<Cue>, media_end_ms: Option<u64>)`, `pub fn to_webvtt(cues: &[Cue]) -> String` (header `WEBVTT`, blank line, `hh:mm:ss.mmm --> hh:mm:ss.mmm`, text lines, blank line), limits as WebVTT's.
- `Editor::import_captions`: `.srt` (case-insensitive) → `parse_srt`, `tidy_cues(…, None)`, `to_webvtt`, stored as `<stem>.vtt` through `sanitize_media_src`; errors go to `last_error` like today's; `.vtt` unchanged.
- Story: captions GUID = `sndProps@ccG`, else `vidProps@ccG`, else `ttsPrps@daccG`; `cx.media_for(Some(g), slide, "captions")`; the path is kept only when it ends in `.vtt`.

- [ ] **Step 1: Write the failing tests**: `srt_with_bom_and_crlf_parses`; `srt_cue_settings_are_ignored` (`00:00:01,000 --> 00:00:02,000 align:start`); `srt_without_numbers_parses`; `srt_with_no_cue_is_an_error` (`NoCues`); `overlapping_cues_start_when_the_one_before_ends`; `cues_are_cut_at_the_media_end` (end 1 500 → a cue 1 000–3 000 becomes 1 000–1 500, a cue at 2 000 is dropped); `to_webvtt_round_trips_through_parse_webvtt`; `oversized_srt_is_refused`; ui `import_captions_converts_srt_to_vtt` (stored name ends `.vtt`, `object.set_captions` ran); story `sound_captions_link_to_their_vtt` (`sndProps ccG` → `captions: "<name>.vtt"`), `tts_captions_link_through_dacc` (`ttsPrps daccG`), `missing_captions_entry_is_noted_once`.
- [ ] **Step 2: Run** `cargo test -p coursecraft-media srt`, `cargo test -p coursecraft-ui-egui import_captions`, `cargo test -p coursecraft-story captions`. Expected: FAIL.
- [ ] **Step 3: Implement**; catalog rows; `cargo xtask story-catalog`, `cargo xtask story-model`.
- [ ] **Step 4: Run** the tests, the two `--check`s, `cargo check --target wasm32-unknown-unknown -p coursecraft-media`, and `cargo run -p coursecraft-cli -- import-story "/home/luca/Scaricati/Story/Storyline360-TextToSpeech_Soundboard.story" -o target/m76/tts` (audio objects carry `captions`). Expected: PASS.
- [ ] **Step 5: Commit** `M77: SRT captions; link .story captions to their media`.

### Task 9: The `coursecraft-open-fonts` crate and its font files

**Files:**
- Create: `crates/open-fonts/Cargo.toml` (`[features] bundled = []`; dependencies `coursecraft-course`; dev-dependency `skrifa`), `crates/open-fonts/src/lib.rs`, `crates/open-fonts/src/table.rs`, `crates/open-fonts/src/tests.rs`, `crates/open-fonts/fonts/<family-slug>/*.ttf` and `OFL.txt`, `crates/open-fonts/fonts/SOURCES.md` (per file: repository path, commit SHA, SHA-256)
- Modify: `Cargo.toml` (workspace member, `coursecraft-open-fonts` path dependency), `xtask/src/main.rs` (`LAYERS` `("open-fonts", 2, false)`, `WASM_CRATES`), `docs/architecture.md` (L2 row), `ATTRIBUTION.md` (one row per family: path, title, author from its OFL copyright line, `https://github.com/google/fonts` at the commit, "SIL Open Font License 1.1, in `crates/open-fonts/fonts/<slug>/OFL.txt`")

**Downloading (owner-approved; static TTFs, OFL only):**
1. For each family list `ofl/<dir>` of `google/fonts` at `main` (`gh api repos/google/fonts/contents/ofl/<dir>`). Expected dirs: `opensans`, `lato`, `roboto`, `montserrat`, `poppins`, `nunito`, `raleway`, `merriweather`, `sourcesans3`, `carlito`, `gelasio`. Known static at `main`: `ofl/lato/Lato-{Regular,Bold,Italic,BoldItalic}.ttf`, `ofl/poppins/Poppins-{Regular,Bold,Italic,BoldItalic}.ttf`, `ofl/carlito/Carlito-{Regular,Bold,Italic,BoldItalic}.ttf` (verify). The others are likely variable only (`Name[wght].ttf`): find the last commit that has `ofl/<dir>/static/` (`gh api "repos/google/fonts/commits?path=ofl/<dir>/static&per_page=1"`, then the parent of the commit that removed it) and take the static faces from that commit.
2. Liberation Sans, Serif and Mono are not in `google/fonts`. The owner approved (2026-12-05) downloading them from the official Liberation Fonts release, `https://github.com/liberationfonts/liberation-fonts/releases` (latest 2.x TTF tarball); check its `LICENSE` is SIL OFL 1.1 and keep it as `OFL.txt`. No other source.
3. Download through `https://raw.githubusercontent.com/google/fonts/<sha>/<path>` into a fresh scratch folder, check every file is TrueType (`00 01 00 00` or `true`), check each `OFL.txt` is the SIL OFL 1.1 text, then copy into `crates/open-fonts/fonts/<slug>/` with names `regular.ttf`, `bold.ttf`, `italic.ttf`, `bold-italic.ttf`. Record `SOURCES.md`. Expected total under 12 MiB.

**Interfaces:**
- Produces:
  ```rust
  pub struct OpenFamily { pub name: &'static str, pub slug: &'static str, pub faces: &'static [OpenFace] }
  pub struct OpenFace { pub style: coursecraft_course::FontStyle, pub file: &'static str }
  pub enum Match { Same(&'static OpenFamily), StandIn(&'static OpenFamily), None }
  pub const BYTES_AVAILABLE: bool;                         // cfg!(feature = "bundled")
  pub fn families() -> &'static [OpenFamily];
  pub fn find(name: &str) -> Match;                        // steps 2–4 of the spec, name normalised; Inter and Open Sans give None
  pub fn face_bytes(family: &OpenFamily, face: &OpenFace) -> Option<&'static [u8]>; // None without `bundled`
  pub fn licence_text(family: &OpenFamily) -> Option<&'static str>;                  // None without `bundled`
  ```
  The bytes come from one `include_bytes!` table behind `#[cfg(feature = "bundled")]`.

- [ ] **Step 1: Write the failing tests**: `exact_family_matches_ignoring_case_and_spaces` (`"source sans 3"`, `"SourceSans3"` → Same); `weight_word_falls_back_to_base_family` (`"Lato Light"` → Same Lato); `stand_in_table` (Calibri → Carlito, Century Gothic → Montserrat, Arial → Liberation Sans, Georgia → Gelasio, Segoe UI → Open Sans faces; a stand-in row whose family was left out of the download, such as Liberation after a BLOCKED step 2, is removed from the table and its names give `Match::None`); `inter_and_open_sans_are_never_matched`; `unknown_family_has_no_match`; `#[cfg(feature = "bundled")] every_face_is_static_truetype_with_its_licence` (skrifa: no `fvar` axes; `licence_text` contains "SIL OPEN FONT LICENSE Version 1.1"); `without_bundled_no_bytes` (run without the feature).
- [ ] **Step 2: Run** `cargo test -p coursecraft-open-fonts` and `cargo test -p coursecraft-open-fonts --features bundled`. Expected: FAIL to compile.
- [ ] **Step 3: Download** the files as above; **implement** the crate.
- [ ] **Step 4: Run** both test commands, `cargo xtask layers`, `cargo check --target wasm32-unknown-unknown -p coursecraft-open-fonts`. Expected: PASS.
- [ ] **Step 5: Commit** `M77: coursecraft-open-fonts with OFL stand-in families`.

### Task 10: Open fonts on import, reports and licences

**Files:**
- Create: `crates/course/src/fonts_used.rs` (moved from `crates/publish/src/lib.rs` `collect_used_font_weights` line 1131 and its helpers; publish's `collect_used_font_faces` and `collect_used_font_weights` call it and stay public)
- Modify: `crates/open-fonts/src/lib.rs` (`attach`), `crates/story/Cargo.toml` and `crates/story/src/lib.rs` (`ImportReport.fonts`, `summary_text` line 186), `crates/pptx/Cargo.toml` and `crates/pptx/src/lib.rs` (`ImportReport::apply_open_fonts`, summary near line 347), `crates/publish/src/lib.rs` (copy the `OFL.txt` beside a published course font), `apps/coursecraft/Cargo.toml` (plain dependency, plus `[target.'cfg(not(target_arch = "wasm32"))'.dependencies] coursecraft-open-fonts = { workspace = true, features = ["bundled"] }`), `apps/coursecraft-cli/Cargo.toml` (`features = ["bundled"]`), `apps/coursecraft/src/main.rs` (`finish_import_story` line 607, `finish_import_pptx` line 674), `apps/coursecraft-cli/src/lib.rs` (`run_import_story` line 2200, `run_import_pptx` line 2238)
- Modify docs: `docs/spec/course-model.md` (Custom fonts: stand-ins on import and the OFL file), `docs/pptx-import.md`, `docs/formats/story/importer.md` (Fonts), `docs/ui/feature-parity.md` (Import PowerPoint row and a row "Open-licence stand-ins for missing fonts on import" ✅ M77 with counts), `docs/cli.md` (import commands mention the Fonts lines)
- Test: `crates/open-fonts/src/tests.rs`, `crates/course/src/tests.rs`, `crates/story/src/tests.rs`, `crates/pptx/src/tests.rs`, `crates/publish/src/tests.rs`, `apps/coursecraft-cli/src/tests.rs`

**Interfaces:**
- Produces:
  ```rust
  // coursecraft-course
  pub fn used_font_weights(course: &Course) -> Vec<(String, u16, bool)>;
  // coursecraft-open-fonts
  pub struct StandIn { pub family: String, pub open_family: &'static str }
  #[derive(Debug, Clone, Default, PartialEq)]
  pub struct FontsAdded { pub same: Vec<String>, pub stand_ins: Vec<StandIn>, pub without: Vec<String>,
                          pub not_in_this_build: Vec<StandIn>, pub no_room: Vec<String> }
  impl FontsAdded { pub fn is_empty(&self) -> bool; pub fn summary_text(&self) -> String; }
  pub fn attach(course: &mut Course, media: &mut Vec<(String, Vec<u8>)>, is_installed: &dyn Fn(&str) -> bool) -> FontsAdded;
  // coursecraft-story:  ImportReport { …, pub fonts: Option<coursecraft_open_fonts::FontsAdded> }
  // coursecraft-pptx:   impl ImportReport { pub fn apply_open_fonts(&mut self, added: &FontsAdded) } // stood-in families leave missing_fonts
  ```
- `attach`: families from `used_font_weights` in order; the skip and match rules of the spec; faces stored as `fonts/<slug of the author's family>/<regular|bold|italic|bold-italic>.ttf` plus `fonts/<slug>/OFL.txt`, `FontFace { family: <author's family, or the base name after a weight split>, style, weight: None, src }`; stops at `MAX_FONT_FACES`; media names deduplicated against existing media. Summary sentences (plain English, as the importers' notes are): "Fonts: Calibri stands in as Carlito, Century Gothic as Montserrat (open-licence fonts, added under the names the file uses)." / "No open font stands in for: Brush Script MT (shown as Inter)." / "The browser build has no open fonts: Calibri, Century Gothic are shown as Inter. Import in the desktop app or the command line to add them." / "No room for more fonts (40 faces): …".
- Apps: after `import_story` / `import_pptx` (and after `filter_installed_fonts` for PowerPoint), call `attach` with the system font index (`has_family`) on desktop and CLI, `&|_| false` in the web build; store the result in the report; the CLI prints the Fonts lines.
- Publish: when a course font `fonts/<dir>/<file>` is published and the project media hold `fonts/<dir>/OFL.txt`, that file is published at the same path.

- [ ] **Step 1: Write the failing tests**: course `used_font_weights_matches_publish` (the publish crate's existing font tests still pass through the moved code); open-fonts `#[cfg(feature = "bundled")] attach_adds_stand_in_under_the_author_name` (a course using "Century Gothic" → 4 faces with family "Century Gothic", 5 media files under `fonts/century-gothic/`, the course validates, `stand_ins == [Century Gothic → Montserrat]`); `attach_skips_installed_inter_open_sans_and_course_families`; `attach_stops_at_forty_faces` (11 stand-in families → 40 faces, the rest in `no_room`); `without_bundled_reports_not_in_this_build` (no media added); `weight_word_family_is_added_under_its_base_name`; story `story_report_lists_the_fonts_section`; pptx `stood_in_fonts_leave_missing_fonts`; publish `published_package_carries_the_ofl_text_beside_open_fonts`; cli `import_story_prints_the_fonts_lines` (a fixture `.story` using Calibri, run with `bundled`).
- [ ] **Step 2: Run** `cargo test -p coursecraft-open-fonts --features bundled attach`, `cargo test -p coursecraft-publish font`, `cargo test -p coursecraft-story fonts`, `cargo test -p coursecraft-pptx fonts`, `cargo test -p coursecraft-cli import_story_prints`. Expected: FAIL.
- [ ] **Step 3: Implement** the move, `attach`, the report fields, the publish rule, the app wiring and the docs.
- [ ] **Step 4: Run** the same tests; `cargo tree -p coursecraft --target wasm32-unknown-unknown -e features -i coursecraft-open-fonts` shows no `bundled`; `cargo tree -p coursecraft -e features -i coursecraft-open-fonts` (native) shows it; `cargo check --target wasm32-unknown-unknown -p coursecraft`. Expected: PASS.
- [ ] **Step 5: Check by hand**: `cargo run -p coursecraft-cli -- import-pptx "/home/luca/Scaricati/Story/Introduzione_IA_Corso_completo.pptx" -o target/m76/pptx` prints which fonts stood in; open `target/m76/pptx` in the desktop app and see the stand-in drawn.
- [ ] **Step 6: Commit** `M77: open-licence font stand-ins for imported courses`.

### Task 11: Docs, catalog and roadmap

**Files:**
- Modify: `docs/formats/story/importer.md` (Mapping: gradients, backgrounds, crop, oval hotspots, captions, restart, curved paths, fonts; "What is left out": arcs, lightbox, gradient outlines), `docs/formats/story/knowledge-roadmap.md` (the rows these samples closed, with 🟡 for path geometry, the unset gradient angle and the circle direction), `docs/formats/story/catalog/*.md` feature tables (anything still 📝 that this milestone mapped), `docs/roadmap.md` (M77 ✅ with what was built, what was checked and what is left; the M56, M57, M59, M62 and M63 bullets this milestone delivered marked as done there), `CHANGELOG.md` (Unreleased), `docs/ui/feature-parity.md` (recount the summary table)
- No code.

- [ ] **Step 1: Compare the corpus** against the Task 3 baseline: `cargo xtask story-import /home/luca/Scaricati/Story --compare target/m76/story-baseline`. Every changed JSON path is one this milestone meant to change (fill styles, backgrounds, crops, flips, captions, paths, restart actions, hotspots); list anything else to the controller instead of fixing it here.
- [ ] **Step 2: Update** the docs above; recount `feature-parity.md` by area and total.
- [ ] **Step 3: Run** `cargo xtask story-catalog --check` and `cargo xtask story-model --check`. Expected: PASS.
- [ ] **Step 4: Commit** `M77: docs, catalog and roadmap for .story quick gaps and open fonts`.
