# M93: States editing (GitHub #41)

User feedback (nexariusol, GitHub #41, CourseCraft 0.12.2, Windows 11): while learning states from a
public tutorial series about another authoring tool, four differences came up. All four were checked
against `main` on 2026-12-15 and are real. This milestone closes them.

Clean-room: match the *behaviour* an author expects (what happens when you click), never the look,
layout, icons or coined terms of any commercial tool (`docs/contributing.md`, Clean-room rules).
Layout and naming follow `DESIGN.md` and `docs/ui/`. The patent watch list has nothing on object
states. Credit in the CHANGELOG: "Thanks to nexariusol".

Implementer: the Neon kit (Neon briefs and reviews, Hydrogen implements). Worktree `target/wt-m93`,
branch `m93` from `main` (0.13.0). Claude verifies, merges into `main` and pushes. No release or tag
without the owner. Rules as in every milestone: model first with defaults, runtime only in
`coursecraft-logic`/`coursecraft-render` with `docs/spec/triggers.md` (and `course-model.md`)
updated in the same commit, every edit an engine command with one undo step, `docs/ui/` status
tables and `feature-parity.md` counts updated, `tl!` for every string, reachable at 1280×720 /
1366×768 / 1536×864, never crash, never break wasm, CHANGELOG `## Unreleased` lines, `cargo xtask
ci` green after every step.

## T1 Changing a state's wording keeps its formatting (bug, do first)

Report: editing the text of a state (changing the words) made the text lose its **bold**, while the
Bold button still showed as on.

Likely cause (verify with a failing test first): `coursecraft_render::compose::resolve_text_runs`
draws a state's `text` override (when the state has no `runs`) with the base `TextStyle` only, so
formatting kept in the base object's runs (bold, italic, underline, colour, font, size) is dropped;
the toolbar reads the base runs, so it still shows Bold. The inline state edit
(`canvas/inline_edit.rs`, `commit_state_inline_edit`) can also save `text` without `runs`.

1. Reproduce for a text box, a shape with text and a button, with bold set on the whole text and on
   part of it. Write the failing tests first.
2. Fix so a state's new wording keeps the formatting the author sees: saving a state's text always
   saves `runs` (built from the formatting at the caret / the base runs, as the base object's own
   edit does), and drawing a state `text` override without `runs` inherits the first base run's
   formatting instead of the bare style. Old courses that already lost it draw with it again where
   the base has runs.
3. The toolbar's Bold/Italic/Underline in Edit-State Mode show the state's own formatting.
4. Preview, web player and desktop player agree (same render path; add a parity test).

## T2 Edit state works on Normal, and new states can be added while editing

Today "Edit state" is disabled until a custom state is picked ("Select a custom state to edit its
overrides"), so an author cannot enter state editing from the start and build states from there.

1. "Edit state" is enabled for every state card, Normal included. Editing Normal edits the object
   itself (the same commands as outside the mode; the banner names the state).
2. While in Edit-State Mode, clicking another state card switches the state being edited (no need
   to leave the mode); the canvas shows that state at once.
3. While in Edit-State Mode, adding a new state creates it and switches editing to it.
4. Leaving the mode (Done, Esc, selecting another object, changing slide) works as today.
5. Tests for each, through the UI harness.

## T3 One Edit state / Done button where the states are

Today "Edit state" sits at the far end of the States panel header and the matching "Done editing"
is only in a banner above the slide.

1. The States panel's button reads "Edit state" outside the mode and "Done" inside it, in the same
   place, so one click enters and the same spot leaves. Place it at the start of the panel's header
   next to the state cards (our own layout; check it against `DESIGN.md` and the header's
   wide/narrow layouts).
2. Keep the canvas banner and its "Done editing" button.
3. Update `docs/ui/` (panel/contextual tab text and status) and add the strings to the
   localization files as the project does for new strings.
4. Reachability check at the three window sizes.

## T4 A state can change the object's size and position

Today a state can only scale the object evenly about its centre (`StateDef.scale`); it cannot have
its own width, height or position. In Edit-State Mode the resize handles do not change the state.

1. **Model:** `StateDef.frame: Option<Rect>` (slide coordinates, like `Object.frame`; omitted when
   `None` = same as the object). Validation: finite numbers, width and height clamped to the same
   minimum as object frames; invalid values are clamped, never a crash. `course-model.md` updated.
2. **Runtime and drawing:** while the state is the object's resolved look, its `frame` replaces the
   object's frame for layout, drawing, text wrapping (text rewraps to the new width), pointer hits,
   focus rings and accessibility bounds. `scale` still applies on top, about the new frame's centre.
   Motion-path and other runtime offsets add to it as they do to the base frame. State extras stay
   relative to the resolved frame. `state_transition_ms` blends the frame (x, y, w, h) like scale.
   Document all of it in `docs/spec/triggers.md` (States) and remove the line in the accordion
   notes that says states cannot override a frame.
3. **Authoring:** in Edit-State Mode on a custom state, moving or resizing the object with the
   mouse, the arrow keys or the Size panel writes the state's `frame` (an engine command such as
   `object.set_state {frame}`; one undo step per drag) instead of the object's frame. Editing Normal
   moves the object itself. A "Reset size and position" action in the state's menu clears it. The
   Size panel shows the state's values in the mode.
4. CLI/MCP: the new field and command reachable like other state fields (`coursecraft-cli
   commands` lists it).
5. Tests: model round trip and validation; logic/render (hit box, text rewrap, scale on top,
   transition blend, extras follow); editor (drag/resize/arrow/Size panel in the mode writes the
   state frame, undo, reset, Normal edits the base); preview, web and desktop players agree.

## Report

`docs/testing/m93-report.md`: what changed per task, tests added, anything left open. CHANGELOG
`## Unreleased`: one line per user-visible change, "Thanks to nexariusol".
