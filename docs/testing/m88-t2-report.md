# M88 T2 report: shell (close project, scene combo, flow arrows)

## Built

- **Close project.** `EditorRequest::Close`, File page "Close" entry (enabled on desktop with a course open), File menu "Close" (menu-bar mode), Ctrl+W (desktop only, only with a course open and no dialog or text field focus; Ctrl+W was free). The desktop app routes it through `guard_unsaved(PendingAction::Close)`, so the same Save / Don't Save / Cancel dialog as New and Quit appears. `Editor::close_project(blank)` replaces the course with the preference's blank course and puts the editor back in its existing no-course state (`show_welcome` set, `has_loaded_course` false, File page on Start). (No row in the shortcuts dialog: it has no room for another row at 1440x900.)
- **Scene combo.** `show_scene_combo` in `slides.rs`, a top panel of the Scenes panel. Choosing a scene runs `Editor::select_scene` (first slide selected, list scrolled so the scene header shows too). Mouse wheel over the combo steps one scene per notch (`wheel_scene_step`, 40 points a notch, one step per frame at most, wheel up is previous), clamped by `scene_step`.
- **Slide-flow arrows.** `crates/ui-egui/src/slide_flow.rs`: pure `slide_flow(&Course)`, built on `coursecraft_course::course_map` edges. `slides.rs` draws arrows in the left gutter (lanes assigned so overlapping spans sit side by side) and a link icon with a tooltip at the right end of the title row. View toggle "Flow arrows": ribbon View › Show, the menu-bar View menu, saved as `flow_arrows` in the desktop preferences (`EditorRequest::SetFlowArrows`, default on).

## Choices (the "check first" items)

- The editor already has a no-course state (welcome / File page Start with `has_loaded_course == false`), so no `Option<Course>` threading was needed: the narrow version is exactly the plan's fallback, reusing that state.
- Close is desktop-only (a browser tab cannot "close the project" meaningfully; Ctrl+W would close the tab). The web build ignores `Close` and `SetFlowArrows` persistence.
- The combo is shown only with two or more scenes (nothing to switch to otherwise). `slide_thumbnail_rect` adds the combo height in that case so layout helpers stay correct.
- Arrows kept: `jump_to_slide` (buttons, layers, question feedback Go to, next/previous when conditional) and text slide links. Left out: the player's Next, lightbox, and an unconditional move to the adjacent next slide. A conditional jump to the adjacent slide is branching and is drawn. A scene target resolves to that scene's start slide, so it shows as a link icon.
- Caps: 400 arrows, 400 link targets, 4 per slide, 4 gutter lanes (extra arrows share the last lane).
- Pure view state, so no engine command and no golden-lock change.
- The gutter is the existing 22 px, so arrow lanes can touch the slide number of intermediate rows; cosmetic only.

## Files

New: `crates/ui-egui/src/slide_flow.rs`, `slide_flow_tests.rs`, `m88_t2_tests.rs`. Changed: `slides.rs`, `file_page.rs`, `menu.rs`, `shortcuts.rs`, `requests.rs`, `preferences.rs`, `lib.rs`, `ui_state.rs`, `ribbon/{mod,spec}.rs`, `apps/coursecraft/src/{desktop_app,main,prefs}.rs`; docs: `docs/ui/{feature-parity,ribbon,shell-panels-dialogs}.md` (parity counts recounted: 213 / 26 / 5 / 12), `CHANGELOG.md`.

## Tests

`slide_flow_tests` (adjacent skip, back and skip jumps with lanes, cross-scene and URL links, hostile 900-slide course capped), `m88_t2_tests` (scene_step clamping, wheel notch, select/step scene, combo wheel in the UI, Ctrl+W, File page Close, close_project state), and a desktop test `m88_t2_close_project_asks_first_then_shows_the_start_page`.

## Left out

Close in the web build; wheel handling while the combo popup is open; arrow routing around slide numbers; flow arrows for bank slides and lightbox links.

## Gate

`cargo xtask ci` passes (exit 0). Existing tests that look for a scene title in the Scenes panel (tests.rs scene header rename, u9 long-title truncation) now search below the combo, which shows the current scene title too. A stale `coursecraft-video` test artifact pointing at the T1 worktree path was cleared by touching that crate.
