# M91: Common gaps

The last partly built authoring features that authors reach for every day, from the 🟡 and ⛔ rows
of `docs/ui/feature-parity.md` and the open steps of `docs/ui/panels.md`. Owner decision
(2026-12-14): build all five tasks below with the Neon kit.

Implementer: the Neon kit. Neon writes the step briefs, Hydrogen implements each step, Neon
reviews each step and fixes its findings. Worktree `target/wt-m91`, branch `m91`. Claude only
orchestrates: it checks progress, verifies the result, merges into `main` and pushes. No release
or tag without the owner. Each task may become one or more steps; keep a step small enough to
review (one model change, or one panel, per step).

Rules for every task:
- Model first: a new field gets a default, is omitted when it has the default, rejects unknown
  fields and clamps hostile values on load (`docs/spec/course-model.md` updated). Old courses
  open unchanged and look the same.
- Runtime behaviour lives only in `coursecraft-logic`, and every runtime change updates
  `docs/spec/triggers.md` in the same commit. The editor preview, the desktop player and the web
  player must behave the same (one runtime, one renderer).
- Every edit is an engine command with an id (`coursecraft-engine`), undoable as one step, listed
  by `coursecraft-cli commands` and documented in `docs/cli.md`. UIs only dispatch.
- UI follows `docs/ui/`: update `ribbon.md` / `contextual-tabs.md` / `panels.md` /
  `shell-panels-dialogs.md` and `feature-parity.md` (rows and summary counts) in the same commit.
  Every user-facing string through `tl!`. Controls must stay reachable at 1280×720, 1366×768 and
  1536×864: anything cut off must be inside a scroll area. Add a harness test per new panel or
  dialog that checks its main buttons sit inside the window at those three sizes (see
  `insert_slide_dialog.rs` `footer_stays_on_screen_on_laptop_sizes` and `ai_panel.rs`
  `send_stays_inside_a_short_panel_with_a_long_chat`).
- Accessibility: new player objects are reachable by keyboard and have an accessible name; the
  web player's DOM mirror carries them.
- Clean-room: match the capability of commercial tools, never their look, layout, names or
  wording. Read the patent watch list in `docs/contributing.md` before each task and say in the
  task report that it was checked.
- Never crash (no unwrap/expect/panic in non-test code), never break wasm for L0–L5.
- CHANGELOG `## Unreleased` (create it if missing) gets one plain line per user-visible change.
- `cargo xtask ci` passes at the end of every step.

## T1 Hotspot object

Today hotspots exist only inside hotspot questions and the Hotspot reveal interaction
(`feature-parity.md` row "Buttons, hotspots, markers", 🟡). Authors need a plain clickable area
they can draw anywhere and give triggers to.

1. **Model:** a new object kind `Hotspot` with a shape (rectangle, oval, freeform polygon; reuse the
   existing geometry types such as `HotspotRegion` where they fit), an accessible name, and the
   usual frame, states, visibility and trigger support. Invisible to the learner by default.
2. **Runtime:** it takes clicks, hover and the usual object events exactly like a button with no
   fill (same event order as buttons); hit-testing uses its real shape, not the bounding box. It
   joins the focus order, with a visible focus ring for keyboard users even though it is
   otherwise invisible. Spec in `docs/spec/triggers.md`.
3. **Editor:** Insert › Interactive gets Hotspot (rectangle, oval, freeform) drawn like shapes;
   on the canvas it shows as a translucent hatched area with a label so authors can find it;
   Format inspector rows for its shape and accessible name; it appears in the timeline, layers,
   focus order and Find. Copy, paste, group and duplicate work.
4. **Web and desktop player:** clickable and focusable, drawn nothing (focus ring only).
5. Import: PowerPoint has no equivalent; `.story` stays parked; SCORM import unchanged.
6. Tests: model round trip and hostile values; runtime click inside vs. outside an oval and a
   freeform; keyboard activation; preview and web player agree.

## T2 Audio options

`feature-parity.md` row "Audio options dialog" (🟡). Audio objects have volume, trim, autoplay,
captions and compression today, but no fades and no loop.

1. **Model:** on `Audio` (and `Video` for fades): `fade_in_ms`, `fade_out_ms` (0 = none, clamped to
   the kept clip length) and on `Audio` a `loop` flag (default off), all omitted at their default.
2. **Runtime:** fades ramp the volume linearly from 0 to the object's volume over the first
   `fade_in_ms` of the kept part and back down over its last `fade_out_ms`; a fade composes with
   the learner's mute and the player volume. Loop restarts at the trim start when the clip ends and
   never fires the "media ends" event while looping (spec it either way and test it). Pause,
   resume, seek and slide revisits behave as today. Same in the web player (Web Audio gain ramp) and
   the desktop player.
3. **Editor:** this is the Audio section of the **Media** settings panel (T3 step 1): volume, fade
   in, fade out, loop, autoplay, trim (reuse the existing trim editor), captions and compression,
   with Audio Options ↘ in the Audio contextual tab opening it. Video gets the same fade rows in
   its section.
4. Tests: fade gain at 0, half and full fade time; loop restart without an end event; a fade longer
   than the kept clip clamps; the editor preview's audio follows the same rule.

## T3 The remaining settings panels

`docs/ui/panels.md` › Order of work, steps 3, 4, 6 and 7, and the launchers still drawn disabled
with "the <name> panel" reasons. Follow `panels.md` Rules 1–10 (every ↘ opens a panel, one panel
many launchers, ↘ only reveals, panels close and come back, open by themselves for the work in
hand). Reuse the inspector rows rather than drawing a second copy of each control.

1. **Media** (Picture, Video, Audio sections): Picture (scale %, reset to original size, numeric
   crop, compression), Video (volume, fades from T2, trim, playback and controls, captions,
   compression), Audio (T2). Video Options ↘ and Audio Options ↘ switched on.
2. **Table**: cell margins, merge and split, banded rows, border presets, from the Table Tools
   groups' ↘. Whatever the table model cannot express yet stays drawn disabled with its reason;
   list those rows in the report rather than growing the model in this step.
3. **Accessibility**: alt text and accessible name, hidden from screen readers, focus order and tab
   order (reuse `alt_text.rs` and the focus-order window's logic), and a contrast check of the
   selection's text against what is behind it.
4. **Slide Properties**, **Theme** and **Course and Player** as panels (today the Slide inspector,
   `theme_dialog.rs` and `course_settings.rs`): move their bodies into panels with Design ›
   Background, Design › Options, Slides › Slide, Design › Themes and Design › Setup ↘ launchers.
   The old windows stay reachable from their current menu items until every control is in the
   panel, then open the panel instead.
5. **Triggers, Variables and Question** ↘ launchers (`panels.md` step 4 "Still to do").
6. **Contextual launchers** of Size and Position and Shape Style (step 3 "Still to do") with button
   and picture fills.

## T4 Text: caps, underline styles, tab stops, columns

The Text panel draws these disabled today (`panels.md` step 2). Each is a character or paragraph
property that the editor, the export renderers, the desktop player and the web player must draw
identically (`coursecraft-render` text layout, and the web player's text path if separate).

1. **Caps:** All caps and Small caps on a run (display only; the stored text keeps its case, so
   search, translation and screen readers get the real text). Small caps use the font's `smcp`
   feature when present, else scaled capitals.
2. **Underline styles:** single (today), double, dotted, dashed, thick and wavy, with an optional
   underline colour.
3. **Tab stops:** per paragraph, left / centre / right / decimal stops at given positions plus a
   default interval; the Tab key in the text editor inserts a tab; text after a tab aligns to the
   next stop. PowerPoint import maps its tab stops.
4. **Columns:** a text box can flow into 1–3 columns with a gap; autofit and overflow work per
   box as today. PowerPoint import maps its column count and spacing.
5. Tests: layout positions for each tab kind and a decimal stop; columns break at the right line;
   caps keep the stored text; underline styles render (snapshot or geometry test); PowerPoint import
   of a deck with tabs and columns (add a small fixture, no large files).

## T5 Variables table fits a narrow panel

Today the Variables table (`crates/ui-egui/src/variables.rs`, `egui::Grid` "variables_grid")
scrolls sideways so the Actions column (duplicate, copy reference, delete) can be reached in a
narrow bottom panel. Make it fit instead:

1. Give the columns proportional widths with sensible minimums; the Name column truncates with an
   ellipsis and a hover tooltip; the Actions buttons stay visible at the row's right edge.
2. Below a width where the five columns cannot fit, show the row's actions in a "⋯" menu at the
   right of the row instead of three buttons.
3. Keep the sideways scroll only as the last resort. Same treatment for the Built-in tab's table.
4. Test: at 1280×720, 1366×768 and 1536×864 with the bottom panel at its default size, every row's
   delete control is inside the panel without scrolling.

## Done when

- All five tasks built, each with its report (`docs/testing/m91-t<N>-report.md`), Neon's review
  findings fixed, `cargo xtask ci` green on the branch.
- `feature-parity.md` rows updated (Buttons/hotspots/markers ✅, Audio options dialog ✅, the
  settings-panels row, the Text settings row) with the summary counts; `panels.md` steps 2, 3, 4,
  6 and 7 marked.
- `docs/testing/m91-report.md` sums up what was built, what stayed disabled and why, and anything
  the owner must decide.
