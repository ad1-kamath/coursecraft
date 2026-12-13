# Milestone 91 — T1 Hotspot Object Report

## Summary

Implemented standalone `Hotspot` objects (`ObjectKind::Hotspot`) across the model, runtime, renderer, players, engine commands, and editor UI:

- **Model & validation (`coursecraft-course`):** `ObjectKind::Hotspot` with `HotspotObjectShape` (`rect`, `oval`, `freeform`), normalized polygon `points`, and accessible `label`; clamping/validation on load and `docs/spec/course-model.md` updated.
- **Runtime, renderer & players (`coursecraft-logic`, `coursecraft-render`, `coursecraft-player`):** real-shape hit-testing (rect, ellipse, winding-number polygon), invisible to learners at play time except keyboard focus ring, accessible name in the web player DOM mirror, and `docs/spec/triggers.md` updated.
- **Engine (`coursecraft-engine`):** `object.add` and `object.set_hotspot` (undoable, with validation and `docs/cli.md` updated).
- **Editor UI (`coursecraft-ui-egui`):**
  - Ribbon `Insert › Interactive › Hotspot` split button with Rectangle, Oval, and Freeform menu items (`UiAction::HotspotRect`, `HotspotOval`, `HotspotFreeform`).
  - Canvas drag/click placement for Rectangle and Oval, and multi-vertex `DrawSession` placement for Freeform (Backspace removes last vertex, click near start / double-click / Enter finishes with >= 3 vertices, Esc cancels).
  - Format inspector rows for Shape and Accessible name (`object.set_hotspot`), plus timeline icon/preview text, layers, focus order, Find, and clipboard/group/duplicate support.
  - Updated `docs/ui/ribbon.md`, `docs/ui/feature-parity.md` (Interactivity and Total counts), and `CHANGELOG.md`.

## Tests added

- `coursecraft-course`: round-trip, defaults, and hostile-value clamping tests (`crates/course/src/m91_hotspot_tests.rs`).
- `coursecraft-engine`: `object.add`, `object.set_hotspot` (+ undo), duplicate, paste, group, and find tests (`crates/engine/src/m91_hotspot_tests.rs`).
- `coursecraft-render`: real-shape hit-testing inside/outside oval and freeform, keyboard activation, accessibility DOM mirror (`crates/render/src/m91_hotspot_tests.rs`).
- `coursecraft-ui-egui`:
  - `m91_t1_insert_hotspot_rect_oval_and_freeform_via_canvas`
  - `m91_t1_format_inspector_edits_hotspot_shape_and_accessible_name`
  - `m91_t1_hotspot_in_timeline_layers_focus_order_find_and_clipboard`

## Patent watch list check

Checked `docs/contributing.md` › Patent watch list (SCORM data-model elements, screen recording/software simulation, and video codecs): standalone Hotspot objects do not touch any listed area and have no conflict.
