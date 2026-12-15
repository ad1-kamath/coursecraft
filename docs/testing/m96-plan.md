# M96: State and group polish (tutorial gap report)

Source: the tutorial gap report (2026-12-15, `target/tutorial-gaps/gap-report.md`, not committed),
built from clean-room behaviour notes of a public beginner tutorial series about a commercial
authoring tool that new CourseCraft users follow (see GitHub #41, closed by M93). Owner order:
M96, M97, M94, M95. M93 (state editing, state size and position) is merged; build on it.

Clean-room: match behaviour only, never another product's look, layout, icons or coined names.
Use our names from `docs/ui/` (for example "button set", "Edit-State Mode", "States panel").
The patent watch list has nothing on object states or groups.

Implementer: the Neon kit (Neon briefs and reviews, Hydrogen implements). Worktree
`target/wt-m96`, branch `m96` from `main`. Claude verifies, merges into `main` and pushes. No
release or tag without the owner. Usual rules: model first with defaults (old courses load and
play unchanged), runtime only in `coursecraft-logic` / drawing in `coursecraft-render` with
`docs/spec/triggers.md` and `docs/spec/course-model.md` updated in the same commit, every edit an
engine command with one undo step, `docs/ui/` status tables and `feature-parity.md` counts
updated, `tl!` for every string, reachable at 1280×720 / 1366×768 / 1536×864, never crash, never
break wasm, CHANGELOG `## Unreleased` lines, `cargo xtask ci` green after every step. Do not
touch the dialog-layer or slider code M97 is adding in parallel (`Layer.presentation`, slider
`handle_size`).

## T1 Regroup

Today, after Ungroup there is no way back except reselecting every member and grouping again.
1. Ungroup remembers the group on each former member (saved in the course: an optional field on
   the object naming the former group, omitted when empty; documented in `course-model.md`).
2. "Regroup" (context menu on any former member, and the Arrange group in the ribbon, enabled only
   when it applies) groups again every former member that still exists on the same slide and
   layer, with the former group's name. One undo step. Members that were deleted or moved to
   another slide or layer are skipped. Grouping or ungrouping again replaces the memory.
3. Engine command and CLI/MCP reachability; tests (round trip, partial members, undo).

## T2 New buttons start with the usual states

Today a newly inserted button has only Normal; authors add Hover, Down, Visited and Disabled with
the one-click chips.
1. A button inserted from the editor (Insert › Button and the button gallery) starts with Hover,
   Down, Visited and Disabled states. Their looks come from the course theme (for example a
   slightly lighter fill on hover, darker when pressed, a muted fill and text when disabled,
   a visited look close to Normal); document the rules. Existing buttons and buttons created by
   scripts with explicit `states` are unchanged.
2. The one-click chips stay for objects without those states.
3. Tests: insert adds the four states with theme looks; undo removes the button in one step;
   scripted `object.add` with explicit states is unchanged.

## T3 Joining a button set adds a Selected state

Today a button set enforces "one selected at a time" but does not add a Selected state to members
that lack one, so nothing visible happens.
1. Adding objects to a button set (`object.set_button_set`) adds a theme-derived Selected state to
   each member that has none, in the same undo step. Removing from a set leaves the state.
2. Tests, and the spec line in `triggers.md` (button sets).

## T4 Hover a state card to preview it

1. Outside Edit-State Mode, hovering a state card in the States panel shows that state on the
   canvas while the pointer is on the card; leaving the card returns to the current preview.
   Clicking keeps today's behaviour. No undo entry, no course change.
2. Tests through the UI harness.

## T5 Dimming toggle while editing a state

Today everything else on the slide is always dimmed in Edit-State Mode, which makes picking a
colour from another object with the eyedropper hard.
1. The Edit-State Mode banner gets a "Dim other objects" toggle (on by default, remembered for the
   editor session). Off draws the other objects normally; they stay non-editable.
2. The eyedropper samples the undimmed colours either way (check and fix if it samples the dimmed
   pixels today).
3. Tests.

## T6 Add states from pictures

1. On a picture object, "Add states from pictures…" (States panel and the picture's context menu)
   picks several image files at once; each becomes a state whose picture is that file, named after
   the file name without extension (cleaned up, made unique against existing states). One undo
   step for the whole batch. Media is added to the project like any inserted picture.
2. If a file name matches a built-in state name (hover, down, visited, selected, disabled), the
   state gets that name and so its automatic behaviour; document it.
3. Web build: same flow through the browser's multi-file picker if the editor already supports
   picking pictures there; otherwise the control is drawn disabled with its reason.
4. Tests (names, uniqueness, undo, media added).

## T7 Built-in states are clear

1. State cards for built-in states (hover, down, visited, selected, disabled and the
   drag-and-drop ones) show a small marker that they react automatically; custom states don't.
2. Renaming a built-in state to a custom name asks first: "This state will no longer change
   automatically" with Rename / Cancel. Renaming a custom state to a built-in name says it will now
   react automatically (no blocking prompt needed). Check today's runtime matches this and
   document it.
3. Tests.

## T8 Drag-over state

1. A new built-in state for drop targets: while a dragged object is held over a drop target, the
   target shows its drag-over state (if it has one); it returns when the drag leaves or is dropped,
   before the existing drop-correct / drop-incorrect states apply. Name it in our own words (for
   example "drag over"), document it with the other built-in states in `triggers.md`, and add it
   to the one-click chips for drop targets.
2. Runtime in `coursecraft-logic`, preview and web player agree; tests (enter, leave, drop, two
   targets, keyboard drag if supported).

## Report

`docs/testing/m96-report.md`: what changed per task, tests added, anything left open. CHANGELOG
`## Unreleased`: one line per user-visible change.
