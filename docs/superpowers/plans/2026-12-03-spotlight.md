# Spotlight Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Insert › Spotlight: a timeline object that dims the slide with a coloured, semi-transparent veil and leaves holes that follow linked objects or groups (or one drawn shape), with its own reveal/hide effects.

**Architecture:** New `ObjectKind::Spotlight` in `coursecraft-course` with a separate effect registry `SPOTLIGHT_EFFECTS`. `coursecraft-logic` samples each frame into a `SpotlightSample` (veil alpha + hole outlines in slide space, taken from the targets' sampled transforms). `coursecraft-render` turns that into one veil mesh. Engine commands keep targets consistent on delete/ungroup; the egui editor adds the Insert button, a placement tool and a contextual tab.

**Tech Stack:** Rust (workspace crates), egui via `craft-ui`, `tl!` (craft-i18n), `cargo xtask ci`.

**Spec:** `docs/superpowers/specs/2026-12-03-spotlight-design.md`

## Global Constraints

- Golden rules from `AGENTS.md`: no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` outside tests; `unsafe_code = "forbid"`; input-derived numbers are hostile (clamp, never index blindly).
- L0–L5 build for wasm (`cargo xtask wasm`, in `ci`).
- Play-time behaviour lives only in `coursecraft-logic`; editing only in `coursecraft-engine` commands with ids.
- Existing courses serialize byte-identically: every new field is `skip_serializing_if` its default.
- Defaults: entrance `fade` 500 ms, exit `fade` 500 ms, `veil` `#000000`, `opacity` 0.6, `padding` 8, `hole` `match`, `decorative` true.
- Ranges: `opacity` 0..=1, `padding` 0..=200 px (clamp with a validation warning).
- Effects v1: `appear`, `fade`, `grow`, `shrink`; reduced motion plays `grow`/`shrink` as `fade`.
- Each task that changes runtime behaviour updates `docs/spec/triggers.md`; each UI task updates `docs/ui/ribbon.md` or `contextual-tabs.md` **and** `docs/ui/feature-parity.md` with its summary counts.
- Every user-facing string goes through `tl!`.
- Before each commit: `cargo xtask ci` passes. Commit per task on branch `spotlight`; never commit `target/`.

## Review Focus

1. **A target whose id no longer exists, or names a spotlight, or sits on another layer** → that target is skipped (warning), the spotlight still draws; never a panic. Test in Task 1 (validation) and Task 3 (sampling).
2. **A target with zero or negative size, NaN frame, or huge padding** → no hole for it, no NaN in the mesh. Test in Task 3 and Task 4.
3. **Two overlapping targets** → one merged hole, never a "re-veiled" lens where they overlap. Test in Task 4.
4. **Undo of delete / ungroup** restores the original `targets` in one step. Test in Task 5.
5. **Copy/paste or duplicate of a spotlight together with its targets** → the copy links the pasted copies (ids remapped); pasted alone → it keeps the original ids. Test in Task 5.

---

### Task 1: Model, effect registry and validation

**Files:**
- Modify: `crates/course/src/effects.rs` (`SPOTLIGHT_EFFECTS`, `spotlight_effect_def`)
- Modify: `crates/course/src/model/objects.rs` (new `ObjectKind::Spotlight` after `Table`, new `SpotlightHole`)
- Modify: `crates/course/src/model/mod.rs`, `crates/course/src/lib.rs` (re-exports)
- Modify: `crates/course/src/validate/objects.rs` (spotlight rules)
- Modify: every exhaustive `match` on `ObjectKind` that the compiler flags (`strings.rs`, `media.rs`, `validate/slides.rs`, `validate/triggers.rs`, …): spotlight has no text, no media, is not an input
- Create: `crates/course/src/spotlight_tests.rs`
- Modify: `docs/spec/course-model.md`

**Interfaces:**
- Produces:
  ```rust
  // serde tag "type": "spotlight"
  ObjectKind::Spotlight {
      targets: Vec<String>,                 // skip if empty
      hole: SpotlightHole,                  // skip if Match
      shape: Option<ShapeKind>,             // skip if None; standalone only
      adjust: Vec<f32>,                     // skip if empty
      veil: Color,                          // default black, skip if default
      opacity: f32,                         // default 0.6, skip if 0.6
      padding: f32,                         // default 8.0, skip if 8.0
  }
  #[serde(rename_all = "snake_case")]
  pub enum SpotlightHole { #[default] Match, Rectangle, Rounded, Ellipse }
  pub const SPOTLIGHT_MAX_PADDING: f32 = 200.0;
  pub const SPOTLIGHT_DEFAULT_OPACITY: f32 = 0.6;
  pub const SPOTLIGHT_DEFAULT_PADDING: f32 = 8.0;

  // coursecraft-course::effects
  pub struct SpotlightEffectDef { pub id: &'static str, pub entrance_label: &'static str,
      pub exit_label: &'static str, pub default_duration_ms: u32 }
  pub static SPOTLIGHT_EFFECTS: &[SpotlightEffectDef];
  // appear ("Appear"/"Disappear", 1), fade ("Fade in"/"Fade out", 500),
  // grow ("Grow"/"Open", 500), shrink ("Close in"/"Close", 500)
  pub fn spotlight_effect_def(id: &str) -> Option<&'static SpotlightEffectDef>;
  ```

- [ ] **Step 1: Write failing tests** in `spotlight_tests.rs`:
  - `spotlight_round_trips_with_defaults_omitted`: `{"type":"spotlight","targets":["a"]}` deserializes with `opacity == 0.6`, `padding == 8.0`, `hole == Match`; re-serializing emits no `opacity`, `padding`, `hole`, `veil`, `shape`, `adjust` keys.
  - `standalone_spotlight_without_shape_is_error`: `targets` empty and `shape` None → one error on `shape`.
  - `spotlight_target_that_is_spotlight_is_error`, `spotlight_unknown_target_warns`, `spotlight_target_on_other_layer_warns`, `spotlight_target_in_scroll_panel_warns`: each yields exactly one diagnostic of the stated severity on `targets[0]`.
  - `spotlight_group_target_is_valid`: a target equal to a `slide.groups` id on the same layer gives no diagnostic.
  - `spotlight_out_of_range_numbers_warn`: `opacity: 1.5`, `padding: 500` → two warnings.
  - `spotlight_entrance_uses_spotlight_registry`: entrance `wipe` on a spotlight → error; `grow` → ok; `sequence: by_letter` → error.
- [ ] **Step 2:** `cargo test -p coursecraft-course spotlight` → fails to compile (no variant).
- [ ] **Step 3:** Add the variant, `SpotlightHole`, constants, re-exports and the validation rules above; fix each flagged `match` arm. Add the registry; validation of a spotlight's `entrance`/`exit` checks ids with `spotlight_effect_def`.
- [ ] **Step 4:** `cargo test -p coursecraft-course spotlight` → PASS; `cargo test -p coursecraft-course` → existing tests still pass (example courses byte-identical).
- [ ] **Step 5:** Document the variant in `docs/spec/course-model.md`; `cargo xtask ci`; commit `Spotlight: model, registry and validation`.

### Task 2: Spotlight effect samples

**Files:**
- Create: `crates/logic/src/spotlight.rs` (effect samples now, frame sampling in Task 3)
- Modify: `crates/logic/src/lib.rs` (`pub mod spotlight;` + re-exports)
- Test: `crates/logic/src/spotlight.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `SPOTLIGHT_EFFECTS` (Task 1).
- Produces:
  ```rust
  // coursecraft-logic::spotlight
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub struct SpotlightEffectSample {
      pub veil_alpha: f32,    // 0..=1
      pub hole_scale: f32,    // multiplier on the resting hole, 0..=1
      pub toward_cover: f32,  // 0 = resting size, 1 = big enough to uncover the whole slide
  }
  pub const AT_REST: SpotlightEffectSample = SpotlightEffectSample { veil_alpha: 1.0, hole_scale: 1.0, toward_cover: 0.0 };
  pub enum SpotlightPhase { Entrance, Exit }
  /// `t` in 0..=1 after easing; unknown ids play as fade.
  pub fn sample_spotlight_effect(id: &str, phase: SpotlightPhase, t: f32, reduced: bool)
      -> SpotlightEffectSample;
  /// Scale at which a hole centred at `centre` with half-extent `half` covers the slide.
  pub fn hole_scale_to_cover(centre: (f32, f32), half: (f32, f32), slide: Size) -> f32;
  ```
  Final hole scale (Task 3) = `lerp(hole_scale, hole_scale_to_cover(..), toward_cover)`.
  Entrance at t: `appear` → `AT_REST` for t>0, alpha 0 at t=0; `fade` → alpha t; `grow` → hole_scale t; `shrink` → toward_cover 1−t.
  Exit at t: `appear` → alpha 0 for t>0; `fade` → alpha 1−t; `grow` → toward_cover t; `shrink` → hole_scale 1−min(t/0.8, 1), alpha 1 until t=0.8 then linear to 0 at t=1.
  Every entrance at t=1 and exit at t=0 is `AT_REST`.

- [ ] **Step 1: Failing tests:** `registry_and_samples_match` (every `SPOTLIGHT_EFFECTS` id has a non-fallback sample and vice versa, mirroring the existing `EFFECTS` table test in `logic::effects`); `entrance_ends_at_rest` / `exit_starts_at_rest` for every id → `AT_REST`; `reduced_motion_grow_is_fade` (grow entrance at t=0.5, reduced → alpha 0.5, hole_scale 1, toward_cover 0); `unknown_id_plays_fade`; `shrink_exit_fades_last_fifth` (t=0.9 → alpha 0.5, hole_scale 0); `hole_scale_to_cover_corner` (centre (0,0), half (10,10), slide 100×100 → ≥ 10·√2).
- [ ] **Step 2:** `cargo test -p coursecraft-logic spotlight` → FAIL.
- [ ] **Step 3:** Implement the functions above.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** `cargo xtask ci`; commit `Spotlight: effect samples`.

### Task 3: Runtime sampling and spec

**Files:**
- Modify: `crates/logic/src/spotlight.rs`, `crates/logic/src/lib.rs` (`Player` method next to `sample_object`/`sample_group`, ~line 2234)
- Test: `crates/logic/src/spotlight_tests.rs` (new, `#[cfg(test)]` module)
- Modify: `docs/spec/triggers.md` (new "Spotlight" section)

**Interfaces:**
- Consumes: Task 1 model, Task 2 `sample_spotlight_effect`, `SpotlightEffectSample`, `hole_scale_to_cover`; existing `Player::sample_object(&str) -> Option<ObjectSample>`, `Player::sample_group(&str) -> Option<ObjectSample>`.
- Produces:
  ```rust
  pub enum HoleOutline { Shape { kind: ShapeKind, adjust: Vec<f32> }, Rectangle, Rounded, Ellipse }
  pub struct SpotlightHoleSample {
      pub outline: HoleOutline,
      pub frame: Rect,          // resting frame grown by padding
      pub offset: (f32, f32), pub scale: (f32, f32), pub rotation_deg: f32, // target's sample + effect scale
      pub weight: f32,          // target opacity 0..=1 (1 = fully open)
  }
  pub struct SpotlightSample { pub veil: Color, pub veil_alpha: f32, pub holes: Vec<SpotlightHoleSample> }
  impl Player<'_> { pub fn sample_spotlight(&self, object_id: &str) -> Option<SpotlightSample>; }
  ```
  `None` when the spotlight itself is not visible (same rules as `sample_object`). `veil_alpha` = `opacity` × `Object.opacity` × effect alpha. Linked holes: object target → its `frame` + `sample_object`; group target → union of the members' **sampled** bounds (each member's frame moved/scaled/rotated by its `sample_object`; hidden members left out), then the group's `sample_group` transform applied about that union's centre (as the renderer applies group transforms). `Match` on a shape target → `HoleOutline::Shape`, on a group or non-shape → `Rectangle`. Skipped: missing/spotlight/cross-layer/scroll-panel targets, targets whose sample is `None`, frames with w or h ≤ 0 or non-finite. Standalone → one hole from `shape`/`adjust` on the spotlight's own `frame`, weight 1.

- [ ] **Step 1: Failing tests** (build a one-slide course in code, step the clock):
  - `hole_follows_motion_path`: target with a motion path; at 50 % of the path the hole's `frame.centre + offset` equals the target's sampled centre (±0.01).
  - `hidden_target_gives_no_hole`, `target_outside_timing_gives_no_hole`.
  - `fading_target_weights_hole`: target fade entrance at 50 % → `weight ≈ 0.5`.
  - `group_target_one_hole_follows_group_emphasis`: group with 3 members and a Spin emphasis → exactly one hole, `rotation_deg` equals the group sample's.
  - `standalone_uses_own_shape`, `padding_grows_frame` (padding 8 → frame grown 8 on each side).
  - `zero_size_target_skipped`, `nan_frame_target_skipped`, `missing_target_skipped`.
  - `entrance_shrink_starts_covering_slide` (t=0 → hole `scale` ≥ `hole_scale_to_cover`).
  - `spotlight_not_visible_before_start`.
- [ ] **Step 2:** `cargo test -p coursecraft-logic spotlight` → FAIL.
- [ ] **Step 3:** Implement `sample_spotlight`; compute each hole's final scale with `hole_scale_to_cover` as in Task 2.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Write the Spotlight section of `docs/spec/triggers.md` (visibility, following, opacity weight, groups, skipped targets, click pass-through, effects, reduced motion). `cargo xtask ci`; commit `Spotlight: runtime sampling`.

### Task 4: Rendering the veil

**Files:**
- Modify: `crates/render/src/compose.rs` (`Visual::Spotlight`, emitted in `compose_inner` at the object's z position with `Hit::None`)
- Create: `crates/render/src/spotlight.rs` (contours + mesh)
- Modify: `crates/render/src/paint/mod.rs` (paint arm), `crates/render/src/sequence.rs` and other `match &item.visual` sites the compiler flags
- Test: `crates/render/src/spotlight_tests.rs` (pixel tests, same harness as the M46 phase 2 pixel tests)

**Interfaces:**
- Consumes: `SpotlightSample` (Task 3), `shape_contours_adjusted(kind, w, h, adjust)`, `fill_contours(contours, color, ppp) -> Mesh`.
- Produces:
  ```rust
  Visual::Spotlight { sample: coursecraft_logic::spotlight::SpotlightSample, slide: egui::Rect }
  pub fn hole_contour(hole: &SpotlightHoleSample) -> Vec<Pt>;   // slide space, transformed
  pub fn veil_mesh(sample: &SpotlightSample, slide: egui::Rect, ppp: f32) -> Mesh;
  ```
  Union rule: holes are unioned before the even-odd fill so overlaps never cancel (choice of algorithm is the builder's; a polygon-union or a coverage approach both meet the tests). Each hole with `weight < 1` is filled again inside the union at alpha `veil_alpha × (1 − weight)`. `Rounded` uses corner radius `min(w,h) × 0.15`.

- [ ] **Step 1: Failing pixel tests:** `veil_dims_outside_hole` (pixel outside = blend of background and black at 0.6; inside = background); `veil_colour_and_opacity_apply`; `overlapping_holes_merge` (the overlap pixel equals background); `half_weight_hole_half_dimmed`; `hole_follows_moving_target` (two clocks, hole pixel moves); `entrance_end_pixel_identical_to_rest` for each of the 4 effects; `degenerate_hole_no_nan` (mesh vertices all finite, huge padding 200 on a 1×1 target); `objects_above_spotlight_not_dimmed`.
- [ ] **Step 2:** `cargo test -p coursecraft-render spotlight` → FAIL.
- [ ] **Step 3:** Implement `Visual::Spotlight`, `hole_contour`, `veil_mesh`, paint arm. The spotlight item is never hit-tested at play time (clicks pass through).
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** `cargo xtask ci` (includes wasm); commit `Spotlight: render the veil`.

### Task 5: Engine commands

**Files:**
- Modify: `crates/engine/src/commands/object.rs` (`object.add` spotlight, frame = union of targets), new `crates/engine/src/commands/spotlight.rs`
- Modify: `crates/engine/src/commands/mod.rs` (register `spotlight.set_targets`, `spotlight.set_style` next to `object.group`)
- Modify: `crates/engine/src/commands/object_states.rs` (`object_delete` ~line 829: prune targets), `object.rs` `object_ungroup` (expand group target), `object.set_animation` (registry switch), `animation.effects` (add `"spotlight"` list), paste/duplicate id remap
- Test: `crates/engine/src/spotlight_tests.rs`; update `m27_all_commands_undo_tests.rs` (new commands undo)
- Modify: `docs/cli.md` (new commands)

**Interfaces:**
- Consumes: Task 1 model and registry.
- Produces (params JSON, as in the registry's `params` strings):
  - `object.add` `{"slide": id, "layer"?: id, "object": {"type":"spotlight", "targets"?: id[], "shape"?: kind, "veil"?, "opacity"?, "padding"?, "hole"?}, "frame"?: rect}` → `{"id": id}`; linked: `frame` = union of targets at rest, timing start = earliest target `start_ms`, end None, entrance/exit `fade` 500; standalone needs `shape` and `frame`.
  - `spotlight.set_targets` `{"slide": id, "object": id, "targets": id[]}` (refuses spotlight, cross-layer and scroll-panel targets with a message naming the id; empty list allowed only if `shape` set or then set to `rounded_rectangle` on the current frame).
  - `spotlight.set_style` `{"slide": id, "object": id, "veil"?: color, "opacity"?: f32, "padding"?: f32, "hole"?: hole}` (clamps).
  - Both `mutates: true`, `scope: UndoScope::SingleSlide`, `slide_validation: true`.

- [ ] **Step 1: Failing tests:** `add_linked_spotlight_sets_frame_and_timing`; `add_standalone_requires_shape`; `set_targets_refuses_spotlight_target`; `set_style_clamps`; `delete_target_prunes_and_undo_restores` (one undo step restores object and `targets`); `delete_last_target_makes_standalone_rounded`; `ungroup_expands_group_target_and_undo_restores`; `set_animation_spotlight_registry` (`wipe` on a spotlight → error; `shrink` on a shape → error, since `shrink` is a spotlight-only id; `grow` on a spotlight → ok); `animation_effects_lists_spotlight`; `paste_with_targets_remaps_ids`, `paste_alone_keeps_ids`; `move_target_updates_spotlight_frame`.
- [ ] **Step 2:** `cargo test -p coursecraft-engine spotlight` → FAIL.
- [ ] **Step 3:** Implement; keep each composite change (delete + prune, ungroup + expand) inside the same command so undo is one step.
- [ ] **Step 4:** Tests PASS, `m27_all_commands_undo_tests` PASS.
- [ ] **Step 5:** Update `docs/cli.md`; `cargo xtask ci`; commit `Spotlight: engine commands`.

### Task 6: Insert › Spotlight and canvas behaviour

**Files:**
- Modify: `crates/ui-egui/src/ribbon/spec.rs` (`insert.spotlight` after `insert.marker`, ~line 1513; `UiAction::Spotlight`)
- Modify: `crates/ui-egui/src/ui_state.rs` (`PlacementTool::Spotlight(ShapeKind)`), `crates/ui-egui/src/toolbar.rs` (`insert_spotlight`), `crates/ui-egui/src/shape_gallery.rs` (open with draw tools hidden, pick arms `PlacementTool::Spotlight`), `crates/ui-egui/src/canvas/drag_handles.rs` (~lines 408 and 743: spotlight object JSON), canvas hit-testing (veil not hit-testable; dashed hole outlines hit-test to the spotlight), `crates/ui-egui/src/timeline_bars.rs` (row and strips)
- Test: `crates/ui-egui/src/spotlight_ui_tests.rs`
- Modify: `docs/ui/ribbon.md` (Insert row), `docs/ui/feature-parity.md` (+ summary counts)

**Interfaces:**
- Consumes: Task 5 commands.
- Produces: `pub fn insert_spotlight(editor: &mut Editor, requests: &mut Vec<EditorRequest>)` — with a non-empty selection dispatches `object.add` with `targets` = selected object ids, but a selected group's members are replaced by the group id; with none, opens the shape gallery in spotlight mode.

- [ ] **Step 1: Failing tests** (existing editor harness `h.editor`): `insert_with_selection_links_selected`; `insert_with_group_selected_links_group_id`; `insert_without_selection_arms_gallery`; `placing_spotlight_shape_creates_standalone` (drag 100×80 → spotlight with `shape` and frame 100×80, no shape object added); `click_on_veil_selects_object_below`; `click_on_hole_outline_selects_spotlight`; `ribbon_spotlight_button_enabled`.
- [ ] **Step 2:** `cargo test -p coursecraft-ui-egui spotlight` → FAIL.
- [ ] **Step 3:** Implement; label via `tl!("Spotlight")`, tooltip `tl!("Dim the slide around the selected objects, or draw a spotlight shape.")`.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Update `ribbon.md` and `feature-parity.md` (+ counts); `cargo xtask ci`; commit `Spotlight: Insert button and canvas`.

### Task 7: Spotlight Tools › Format

**Files:**
- Modify: `crates/ui-egui/src/ribbon/spec.rs` (`Context::Spotlight`, caption `"Spotlight Tools"`), `crates/ui-egui/src/ribbon/contextual.rs` (tab content), gallery tiles in `crates/ui-egui/src/ribbon/effect_art.rs` drawn by running `sample_spotlight_effect`
- Test: `crates/ui-egui/src/ribbon/contextual_tests.rs` (add cases)
- Modify: `docs/ui/contextual-tabs.md` (new section), `docs/ui/feature-parity.md` (+ counts)

**Interfaces:**
- Consumes: Task 1 registry, Task 2 samples, Task 5 commands.

Groups and controls (all dispatch commands): **Targets** — Link selected (`spotlight.set_targets` with current + newly selected), Unlink (`spotlight.set_targets` with `[]`), list of linked names; **Veil** — Colour, Opacity 0–100 %, Padding; **Hole** — Match object / Rectangle / Rounded / Ellipse (linked), Change shape ▾ (standalone); **Reveal** and **Hide** — gallery from `SPOTLIGHT_EFFECTS`, Duration (s), Easing, ▶ Preview (`object.set_animation`).

- [ ] **Step 1: Failing tests:** `spotlight_selected_shows_spotlight_tools`; `opacity_slider_dispatches_set_style`; `reveal_gallery_lists_four_effects`; `link_selected_disabled_with_reason_for_scroll_panel_target`; `hole_choice_hidden_for_standalone`.
- [ ] **Step 2:** `cargo test -p coursecraft-ui-egui contextual` → FAIL.
- [ ] **Step 3:** Implement; every string via `tl!`.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Update `contextual-tabs.md`, `feature-parity.md` (+ counts); `cargo xtask ci`; commit `Spotlight: contextual tab`.

### Task 8: Roadmap, example and final gate

**Files:**
- Modify: `docs/roadmap.md` (new milestone entry for Spotlight, number = next free)
- Create: `examples/spotlight/course.json` + `examples/spotlight/pass.inputs.json` (one linked, one group, one standalone spotlight)

- [ ] **Step 1:** `cargo run -p coursecraft-cli -- validate examples/spotlight/course.json` → no errors.
- [ ] **Step 2:** `cargo run -p coursecraft-cli -- simulate examples/spotlight/course.json examples/spotlight/pass.inputs.json` → completes.
- [ ] **Step 3:** Run the app (`run` skill) and screenshot each of the three spotlights mid-entrance; attach to the final report.
- [ ] **Step 4:** `cargo xtask ci` → PASS; commit `Spotlight: roadmap and example`.
