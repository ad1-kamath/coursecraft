# M42 plan: animation and timeline depth (editor only)

Owner approved on 2026-12-09. One Sonnet agent implements it on branch `m42` (worktree
`target/wt-m42`, from `main` after 0.9.2), committing per step. Opus reviews and merges.
Nothing is pushed.

Scope decision: **camera zoom is left out** (the ribbon keeps it drawn disabled, with no
milestone). **No runtime change** is planned. If a step seems to need one, stop and report back
instead of touching `coursecraft-logic`.

Read first: `AGENTS.md`, `CLAUDE.md`, `docs/architecture.md`, `docs/roadmap.md` (M42),
`docs/ui/README.md`, `docs/ui/panels.md` (Animation and Transition rows),
`docs/ui/feature-parity.md` rows "Play / stop / zoom in timeline", "Timeline: fit to longest,
reset, align to playhead/cue", "Timing dialog", "Timeline row context menu complete",
"Path options", "Course Map: cards, zoom, fit", "Course Map: collapse scene cards, branch lines";
`docs/ui/ribbon.md` row Animations › Path Options.

What exists (reuse it, don't rebuild it):
- Timeline: `crates/ui-egui/src/timeline.rs` (rows, right-click menus at the
  `context_menu`/`container_context_menu` calls), `timeline_bars.rs`, `timeline_playback.rs`
  (Play/Pause, zoom).
- Cue points: `slide.add_cue`, `slide.set_cue`, `slide.remove_cue`. Slide duration:
  `slide.set_duration`. Show until end and show always are built in `timeline.rs`. Find the
  engine command those use to change an object's start and end, and reuse it.
- Motion path options: `object.update_motion_path` (`relative`, `orient`, `reverse`,
  `auto_reverse`), edited today in the Animate panel's motion path cards (`anim_panel.rs`).
- Settings panels: `panels.rs` (Text, Grid and Guides, Size and Position, Shape Style). Follow
  their pattern.
- Course Map: `course_map.rs`.

Rules for every step:
- No `unwrap`, `expect`, `panic!`, `unreachable!` or `todo!` in non-test code.
- Editing goes through engine commands with ids. A new command updates the registry golden lock
  in `crates/engine/src/tests.rs` (run `cargo test -p coursecraft-engine registry_golden` and
  copy the "left" values) and `docs/cli.md`.
- Every UI string goes through `tl!`. Use our own names and our own look (clean-room).
- Wasm keeps building.
- Each wired control updates `docs/ui/ribbon.md` or `contextual-tabs.md`, its
  `feature-parity.md` row and `panels.md` where relevant. In the last step, recount the
  `feature-parity.md` Summary.
- Add a CHANGELOG line under `## Unreleased` in the existing style.
- Each `mod …tests;` line keeps its own `#[cfg(test)]`.
- Run quick crate checks per step, `cargo xtask ci` after steps 2, 4 and 6, and commit per step.
- Use `CARGO_TARGET_DIR=target/verify-m42`, and
  `export SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.2.sdk`.

## Step 1: timeline Stop and Timing dialog
- **Stop button** next to Play/Pause:
  - It ends playback and returns the playhead to where Play started (0 if Play started from 0).
  - The canvas goes back to its editing view, with no half-played animation.
  - Pause keeps today's behaviour (freeze in place, Play resumes).
  - Stop is disabled while nothing plays and the playhead is already at the start position.
- **Timing dialog**, opened from the timeline right-click menu and from a double-click on a bar's
  timing area if that doesn't conflict with rename:
  - Fields: start (seconds), duration (seconds), and a choice of "Show until end of slide",
    "Show always" or "Custom".
  - Applies to the selected objects; mixed values show as empty.
  - Values are clamped to the slide duration. An option extends the slide when the end passes it,
    as dragging does today.
  - One undo step.
- Tests: Stop restores the start position; the dialog's value math (mixed selection, clamping,
  extend slide); one undo step.

## Step 2: timeline menu commands and a complete right-click menu
- **Fit to longest:** set the slide (or layer) duration to the end of its longest-running object
  or media. One undo step.
- **Reset timing:** the selected objects start at 0 and show until the end of the slide.
- **Align to playhead:** the selected objects start at the playhead, keeping their duration.
- **Align to cue point ▸:** a list of the slide's cue points by time and name. The selected
  objects start at the chosen cue point.
- If a new engine command is needed (for example `slide.fit_duration`), add it with tests,
  `docs/cli.md` and the golden lock. Otherwise reuse the existing timing command.
- The **right-click menu** of object rows and bars is complete and grouped with separators:
  - Timing…, Align to Playhead, Align to Cue Point ▸, Reset Timing, Show Until End, Show Always.
  - Bring Forward, Send Backward (restack).
  - Rename, Hide/Show, Lock/Unlock.
  - Cut, Copy, Paste, Duplicate, Delete.
  - Keep each entry only where the feature already exists elsewhere.
- The **empty track area menu:** Fit to Longest, Add Cue Point at Playhead, Remove All Cue Points
  (with a confirm).
- Tests: each command's math, including hostile values (negative times, cue points past the end)
  and the slide, layer and master cases; menus list the entries (harness test like the existing
  timeline tests).

## Step 3: Path Options button in the ribbon
- Animations › Path Options (LS): enabled when the selected object has a motion path, with
  checked rows Relative, Orient to Path, Reverse and Play Back to Start. Each row runs
  `object.update_motion_path`.
- With several paths on the object, the rows act on the path selected in the Animate panel (or
  the first one).
- Otherwise disabled with its reason ("Select an object with a motion path").
- Tests: enabled state and the command each row sends.

## Step 4: Course Map zoom, fit, collapsed scenes and branch lines
- **Zoom:** Ctrl/⌘+wheel and pinch, zoom buttons, and Fit (the whole map in view). The zoom level
  is kept per course in the editor state, not in `course.json`.
- **Collapse:**
  - Each scene card has a collapse arrow. A collapsed scene shows its title, its slide count and
    the first slide's thumbnail.
  - Collapse All and Expand All are in the map's right-click menu.
  - The state lives in the editor state.
- **Branch lines:**
  - Arrows between scene cards where a trigger in one scene jumps to a slide or scene in another
    (`jump_to_slide`, `jump_to_scene`, and the course's next and previous where they cross a
    scene edge).
  - Computed from the triggers on each frame only when the course has changed (cache by the
    course revision).
  - Drawn under the cards, with arrowheads, and highlighted for the hovered scene.
  - A View toggle shows or hides them.
- Tests: the branch list from a small course (cross-scene jumps only, no duplicates, hostile ids
  ignored); zoom clamping; fit math.

## Step 5: Animation and Transition settings panels
- **Animation panel** (↘ on Animations › Entrance, Exit, Emphasis, Motion, Advanced). It holds
  the selection's:
  - entrance, exit and emphasis, with effect, options, duration in seconds, easing and sequence;
  - motion paths, with orientation, relative, reverse, play back and duration.
  - Reuse the Animate inspector's cards and builders. Don't duplicate them.
- **Transition panel** (↘ on Transitions › Timing). It holds the slide's transition: effect,
  options, duration, and Apply to All.
  - Per-layer transitions need a runtime change and are left out (note it in `panels.md`).
- Both panels open by themselves for the work in hand like the existing settings panels, dock
  and float, and appear in View › Panels.
- Tests: the panels open from their launchers and send the same commands as the inspector.

## Step 6: docs, recount, gate
- Update `docs/roadmap.md` M42 to ✅ with "Built" lines.
- Update the `feature-parity.md` rows and recount the Summary, and update `panels.md` and the
  `ribbon.md` status cells.
- Run `cargo xtask ci` clean.
- Write `docs/testing/m42-report.md` (what was built, tests added, anything left out and why).
- Commit.
