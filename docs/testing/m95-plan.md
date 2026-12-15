# M95: Triggers panel and Layers panel productivity (tutorial gap report)

Source: the tutorial gap report (2026-12-15), built from clean-room behaviour notes of a public
beginner tutorial series about a commercial authoring tool that new CourseCraft users follow.
Gaps: the Triggers panel can only change one trigger at a time and only through the full editor,
triggers cannot be dragged into order, layers cannot be copied to another slide or edited
together, and a layer can hide either all of the base slide's objects or none of them.

Clean-room: match behaviour only, never another product's look, layout, icons or coined names.
Our UI names come from `docs/ui/`. The patent watch list (`docs/contributing.md`) has nothing on
panels, lists or layers.

**Shortcuts (owner rule):** never change an existing shortcut. Delete / Backspace in the Triggers
list and Shift+click / Ctrl+click selection follow the list conventions the editor already uses
elsewhere (slides list, objects); add no new global keys.

Implementer: Gemini 4 Hydrogen (agy); Neon writes the briefs and reviews. Worktree
`target/wt-m95`, branch `m95` from `main`, own build folder. **Runs in parallel with M94**
(`target/wt-m94`), so:

- M95 owns the **Triggers panel list** in `crates/ui-egui/src/triggers.rs` (`show_triggers_tab`,
  `TriggersState`, row selection, ordering, grouping), `layers.rs`, every `timeline*.rs`, the
  `Layer` struct in `crates/course/src/model/types.rs`, and the layer-visibility code in
  `crates/logic` and `crates/render`.
- **Do not edit** the trigger model enums (`crates/course/src/model/triggers.rs`),
  `masters_play.rs`, the Trigger Editor dialog (`TriggerFormState`, `EventKindTag`, `ActionTag`,
  `render_event_fields`, `render_action_fields`, `describe_*`, `show_trigger_editor_window`),
  `paste_triggers`, `shortcuts.rs` or `menu.rs`: M94 is changing them. Calling those functions is
  fine; changing their signatures is not. If `clipboard.rs` needs a layer hook, add new functions
  at the end of the file and leave existing ones alone. Add new engine commands at the end of
  their group, and new tests in new files (`m95_*_tests.rs`), so the two branches merge cleanly.

Claude verifies, merges into `main` and pushes. No release or tag without the owner. Usual rules:
model first with defaults (old courses load unchanged, defaults omitted when saved), runtime only
in `coursecraft-logic`, `docs/spec/triggers.md` and `docs/spec/course-model.md` updated in the
same commit as the behaviour, every edit an engine command with one undo step, `docs/ui/` status
tables and `feature-parity.md` counts updated, `tl!` for every string, reachable at 1280×720 /
1366×768 / 1536×864, never crash, never break wasm, CHANGELOG `## Unreleased` lines,
`cargo xtask ci` green after every step.

## T1 Select several triggers

1. In the Triggers list: click selects one row, Shift+click selects a range, Ctrl/Cmd+click adds
   or removes a row. Selected rows are highlighted; the editor's focus ring still shows.
2. Delete or Backspace while the list has keyboard focus deletes the selected triggers in one undo
   step, after the same confirmation rule single delete uses today.
3. Copy copies every selected trigger (paste itself is M94's and stays as it is).
4. Keyboard: arrow keys move the selection; Shift+arrow extends it. Screen readers hear the
   selected count.
5. Tests: range and toggle selection, delete many with one undo, copy many, keyboard selection.

## T2 Drag triggers into order

1. Drag a trigger row (or several selected rows) up or down within the same owner (slide, layer or
   master) to change the order triggers run in, using `trigger.move` (one undo step per drop).
2. A drop line shows where the rows will land; dropping outside the owner cancels.
3. Keyboard alternative for the same move, using the existing move up / move down actions.
4. Tests: single and multi-row moves, order kept in the course file, undo, no move across owners.

## T3 Change a value right in the list

1. In a trigger row, the main values (target object, state, layer, slide, variable and value) are
   clickable. A click opens a small picker anchored to that value; choosing changes the trigger in
   one undo step without opening the full Trigger Editor.
2. Reuse the existing pickers' data (the same object, state and layer lists the editor shows).
   Invalid choices are not offered.
3. Tests: each value kind, undo, a value that no longer exists is shown as missing, not crashing.

## T4 Group triggers by event

1. A view option in the Triggers panel: group by object (today) or by event, which puts triggers
   that share the same event (for example "when Button 1 is clicked") under one header.
2. View only: run order and the course file do not change. The choice is remembered for the
   session.
3. Tests: grouping, headers, order unchanged.

## T5 Copy layers between slides, and edit several layers at once

1. **Copy and paste layers:** Copy on a layer, then Paste on another slide's layers list, creates
   a copy with new ids for the layer, its objects and its triggers, in one undo step. Triggers or
   settings that point at objects not on the new slide are kept and flagged in Trigger Problems,
   and a status line says how many ("2 triggers point at objects not on this slide").
2. **Several layers:** Shift+click and Ctrl/Cmd+click select several layers. Layer settings then
   change all of them at once in one undo step; a setting that differs between them shows as mixed
   (an indeterminate checkbox or an empty field) until it is changed.
3. Tests: paste on another slide, ids all new, flags for missing objects, undo; multi-layer edit,
   mixed values, undo.

## T6 Hide chosen base objects on a layer

1. **Model:** on `Layer`, `hidden_base_objects: Vec<String>` (default empty, omitted when empty),
   next to the existing hide-all switch. Ids must name base-slide objects; unknown ids give a
   warning and are ignored.
2. **Runtime:** while the layer is visible, the listed base objects are not drawn and take no input
   or focus. With several layers visible, their lists add up. The hide-all switch still wins when
   on. Document it in `docs/spec/triggers.md` (Layers).
3. **Editor:** while editing a layer, the Timeline lists the base objects with a "hide while this
   layer shows" toggle each, and the canvas shows them as they will look.
4. Tests: hidden objects, no clicks or focus on them, several layers, hide-all wins, round trip,
   preview and web player agree.

## Report

`docs/testing/m95-report.md`: what changed per task, tests added, timings, anything left open.
CHANGELOG `## Unreleased`: one line per user-visible change, thanking nexariusol for the
tutorial feedback that led to it.
