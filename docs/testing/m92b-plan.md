# M92b: Motion paths that don't drift (bug fix, part of M92)

User feedback (yudark, 2026-12-14, with a screen recording): a box with a **Relative** motion path
started on hover moves further on every hover and ends up off the slide. **Play back to start**
does not help when the hover starts the path again before the trip has finished.

Cause: `docs/spec/triggers.md`, Motion paths — "Starting a path on an object already moving
replaces the running path, starting from the current interpolated offset", and a Relative path
adds its points to where the object is now. Every new start, mid-trip or after the end, begins
from a new place, so the object drifts.

Owner decision (2026-12-14): this is a **bug fix shipped with M92 in 0.13.0**, not a new
milestone. The current behaviour ("continue from here") is wrong as a default: keep it in the code,
but never show it in the UI.

Implementer: the Neon kit (Neon briefs and reviews, Hydrogen implements). Worktree
`target/wt-m92b`, branch `m92b` from `main` (which has M91 and M92). Claude verifies, merges into
`main` and pushes. No release or tag without the owner. The M92 plan's rules apply here too
(model first with defaults, runtime only in `coursecraft-logic` with `docs/spec/triggers.md`
updated in the same commit, every edit an engine command, `docs/ui/` status tables, `tl!` for
every string, reachability at 1280×720 / 1366×768 / 1536×864, clean-room wording and the patent
watch list, never crash, never break wasm, CHANGELOG `## Unreleased` lines, `cargo xtask ci`
green after every step).

## T1 Path restart rule

1. **Model:** on `MotionPath`, a `restart` setting with three values:
   - `stay` (**default**, omitted when default): a start always begins from the path's **home**
     (see below). When the path has finished, the object stays where the path ended, and further
     starts of this path are ignored until the object is moved back (T2) or the slide is entered
     again. A start while the path is still running begins again from home.
   - `start_over`: every start, mid-trip or after the end, begins again from home and runs the
     whole path.
   - `continue` (legacy, hidden from the UI, kept for courses and scripts that set it): today's
     behaviour, starting from the current interpolated offset and rotation.
   Old courses have no field, so they get `stay`: this is the intended bug fix. Unknown values are
   rejected on load like every other enum.
2. **Home:** the offset and rotation the object had at the moment this path first started on
   this slide visit (or lightbox / layer show, following the existing reset rules for
   `object_offsets`). Runtime-only, kept per object and path, reset on slide entry with the other
   motion state, saved and restored with the base slide around a lightbox like `object_offsets`,
   never written to `suspend_data`.
3. **Chaining is unchanged:** a *different* path started on the same object still begins where the
   object is now (path B after path A continues from A's end). Only a path starting *again*
   uses its home. The timeline-start rules (`start_ms`) and the editor's `timeline_path_pose`
   follow the same rule so the editor and the player agree.
4. **Play back to start** (`auto_reverse`) paths end at their home already; with `stay` they
   behave like `start_over` (each start runs the round trip from home), so hover bounce effects keep
   working.
5. `animation_completes` fires once per finished run, as today; an ignored start fires nothing.
6. Tests: repeated starts after the end (stay: no movement; start_over: same end point every
   time); a restart mid-trip goes back to home, never drifts, for Relative and absolute paths; 20
   fast restarts end exactly at home or at the path end (no accumulated offset); chaining two
   different paths still continues; auto-reverse with `stay`; `continue` keeps today's
   behaviour; slide re-entry and a lightbox round trip reset/restore home; preview and web player
   agree.

## T2 "Move back to start" trigger action

1. **Model and runtime:** a new action `move_to_start { object, duration_ms, easing }`
   (duration default 500 ms, `0` = jump; clamped like path durations). It glides the object from
   where it is now to its resting place before any path on this slide visit moved it (offset 0 and
   the path rotation cleared), stopping any running path on it, and clears the "finished"
   mark of every path on that object so a `stay` path can run again. Drag-and-drop offsets are not
   touched by it unless the object is a draggable that was moved by a path (spec the rule
   precisely). It fires `animation_completes { object, path: None }` when it arrives? Decide and
   spec it; do not invent a new event name if an existing one fits.
2. Validation: the object must exist on the slide (master and layer rules as for `move_on_path`).
3. **Trigger editor:** "Move back to start" in the action list next to "Move on path", with the
   object picker, duration and easing; plain-language summary in the trigger list. Logic Guard /
   Why? panel describe it like the other animation actions.
4. Tests: hover start runs a `stay` path, hover end moves back, repeated hovers always end exactly
   at the original spot; moving back mid-trip; `0` duration jumps; preview and web player agree.

## T3 Editor UI and docs

1. In the Animate inspector's motion path card, a **When started again** row: "Stay at the end"
   (default) and "Start over". The legacy `continue` value, if a course has it, shows as the
   current choice with a short note but cannot be picked. Dispatches the existing motion path
   command (extend it with `restart`), one undo step.
2. `docs/spec/course-model.md`, `docs/spec/triggers.md`, `docs/cli.md`, `docs/ui/` tables and
   `feature-parity.md` updated; CHANGELOG `## Unreleased`: a fix line crediting the reporter as
   "Thanks to yudark" (name only) and a line for the new action.
3. A short report `docs/testing/m92b-report.md` (what changed, tests, gate results, owner's manual
   checklist: rebuild yudark's hover case and hover fast and repeatedly in preview and the web
   player).

## Done when

- T1–T3 built, Neon's review findings fixed, `cargo xtask ci` green, the web player builds.
- yudark's case works with two plain triggers (hover starts → Move on path; hover ends → Move back
  to start) and never drifts.
