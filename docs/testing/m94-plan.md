# M94: Trigger and shortcut ergonomics (tutorial gap report)

Source: the tutorial gap report (2026-12-15), built from clean-room behaviour notes of a public
beginner tutorial series about a commercial authoring tool that new CourseCraft users follow.
Four gaps: pasted triggers keep pointing at the object they were copied from, a hover state
change cannot undo itself when the mouse leaves, there is no double-click or click-outside event,
and inserting a text box or a picture has no shortcut.

Clean-room: match behaviour only, never another product's look, layout, icons or coined names.
Our UI names come from `docs/ui/`; "double-click" and "click outside" are generic terms. The
patent watch list (`docs/contributing.md`) has nothing on triggers, events or shortcuts.

**Shortcuts (owner rule):** never change an existing shortcut. Ctrl+K stays Command Search, F12 /
Ctrl+F12 / Shift+F12 stay as they are. Only add new keys for actions that have none. Ctrl+T and
Ctrl+J are free today (checked against `shortcuts.rs` and every registry `shortcut`); on macOS
they are Cmd+T and Cmd+J, as for every other shortcut.

Implementer: Gemini 4 Hydrogen (agy); Neon writes the briefs and reviews. Worktree
`target/wt-m94`, branch `m94` from `main`. **Runs in parallel with M95** (`target/wt-m95`), so:

- M94 owns the trigger **model and runtime** (`crates/course/src/model/triggers.rs`,
  `masters_play.rs`, `crates/logic`), the **Trigger Editor dialog** in
  `crates/ui-egui/src/triggers.rs` (`TriggerFormState`, `EventKindTag`, `ActionTag`,
  `render_event_fields`, `render_action_fields`, `describe_*`, `show_trigger_editor_window`),
  `paste_triggers`, `clipboard.rs`, `shortcuts.rs`, `menu.rs` and `toolbar.rs`.
- **Do not edit** the Triggers panel list (`show_triggers_tab`, `TriggersState`, row selection
  and ordering), `layers.rs`, any `timeline*.rs`, or the `Layer` struct in `types.rs`: M95 is
  changing them. Add new engine commands at the end of their group, and new tests in new files
  (`m94_*_tests.rs`), so the two branches merge cleanly.

Claude verifies, merges into `main` and pushes. No release or tag without the owner. Usual rules:
model first with defaults (old courses load unchanged, defaults omitted when saved), runtime only
in `coursecraft-logic`, `docs/spec/triggers.md` and `docs/spec/course-model.md` updated in the
same commit as the behaviour, every edit an engine command with one undo step, `docs/ui/` status
tables and `feature-parity.md` counts updated, `tl!` for every string, reachable at 1280×720 /
1366×768 / 1536×864, never crash, never break wasm, CHANGELOG `## Unreleased` lines,
`cargo xtask ci` green after every step.

## T1 Paste triggers onto the selected objects

1. A copied trigger's **subject** is the object its event names (`event_object_id`), if any.
2. Pasting triggers (Triggers panel paste, and Ctrl+V when the clipboard holds triggers) while one
   or more objects are selected on the canvas pastes **one copy per selected object**, with every
   reference to the subject (in the event, the actions and the conditions) replaced by that
   object's id. References to any other object stay as they are. All copies are one undo step.
3. No object selected, or a trigger with no subject: paste exactly as today.
4. A copy that would not fit the target object (for example a media-only event onto a shape) is
   skipped with the existing "skipped N that do not fit here" message.
5. Status line names what happened, for example "Pasted 2 triggers onto 3 objects".
6. Tests: single and multi-object paste, subject in event / action / condition all rebound, other
   ids untouched, unfit triggers skipped, one undo step, nothing selected behaves as before.

## T2 Undo a hover state change when the mouse leaves

1. **Model:** `HoverStart` gets `restore_on_end: bool` (default false, omitted when false).
2. **Runtime:** when the hover on that object ends, each object whose state that trigger changed
   goes back to the state it had when the hover began, **unless** something else changed that
   object's state in the meantime (then it is left alone). Keyboard focus counts as hover where
   the spec already says so. Document it in `docs/spec/triggers.md` (Events › Hover).
3. **Editor:** in the Trigger Editor, when the event is "mouse hovers over" and the actions include
   a state change, a checkbox "Restore when the mouse leaves". The trigger's description says so.
4. Tests: restore, no restore when another trigger changed the state, several objects, round trip.

## T3 Double-click and click-outside events

1. **Model:** `Event::DoubleClick { object }` and `Event::ClickOutside { object }`; update every
   exhaustive match (`masters_play.rs`, validation, describe, the CLI listing).
2. **Runtime and players:**
   - Double-click: two clicks on the same object within 500 ms and 8 px (document the numbers).
     The first click still fires `Click` as today. Same in preview, desktop and web players.
   - Click outside: a click anywhere on the slide that does not land on that object (or a child
     of its group), while the object is visible. Clicks on player controls do not count. A click
     on a dialog layer's dimmed area counts as outside for objects on that dialog layer (so "click
     outside to close" works); it still reaches nothing underneath (M97 rule).
   - Document both in `docs/spec/triggers.md`.
3. **Editor:** both appear in the event picker with plain names ("double-clicks", "clicks outside
   of"), the object picker, the live summary and the list description.
4. **Accessibility:** a double-click-only object has no keyboard way in. Trigger Problems (and the
   accessibility check, if it lists events) warns: "Double-click has no keyboard equivalent; add a
   click or key trigger too."
5. Tests: logic for both events (timing window, distance, hidden object, player chrome, dialog
   scrim), round trip, editor picker, problems warning, preview and web player agree.

## T4 Ctrl+T text box, Ctrl+J picture

1. **Ctrl+T** inserts a text box: at the mouse pointer when it is over the canvas, otherwise in
   the centre of the slide, then starts typing in it (as Insert › Text box does).
2. **Ctrl+J** opens the picture picker, as Insert › Picture does.
3. Neither fires while typing in a text box or any text field (the key goes to the field).
4. Shown in the menus, the ribbon tooltips and the keyboard shortcuts sheet (`?`), and in
   `docs/ui/`. No existing shortcut changes.
5. Tests: both shortcuts, pointer placement vs centre, ignored while editing text, the cheat sheet.

## Report

`docs/testing/m94-report.md`: what changed per task, tests added, timings, anything left open.
CHANGELOG `## Unreleased`: one line per user-visible change, thanking nexariusol for the
tutorial feedback that led to it.
