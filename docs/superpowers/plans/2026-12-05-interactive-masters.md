# Interactive Slide Masters Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Slide masters carry triggers, states and interactive objects; every slide using a master plays them; the editor edits them in Master view; the `.story` importer keeps them on the master.

**Architecture:** Approach A from the design. `Course::for_play()` (in `coursecraft-course`) returns a play-ready course where, for every master that has play content, the master's triggers are prepended to each using slide's triggers and the master's *playing* objects (and their groups) are inserted at the bottom of the slide's base objects. Master objects that do not play stay on the master and draw exactly as today. `coursecraft-logic` and the renderer run unchanged code on the resolved course; `Player` refuses an unresolved course, so no host can skip resolution.

**Tech Stack:** Rust (workspace crates `course` L0, `logic`, `engine`, `render`, `ui-egui`, `story`), serde_json, egui, craft-i18n `tl!`.

**Spec:** `docs/superpowers/specs/2026-12-05-interactive-masters-design.md`

## Global Constraints

- No `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!` in non-test code; `unsafe_code = "forbid"`.
- Every edit is an engine command; play-time behaviour only in `coursecraft-logic` (resolution is a pure model transform in `coursecraft-course`).
- `cargo xtask layers` green; wasm builds for L0–L5 stay green.
- A course with no master triggers and no playing master objects plays, simulates and publishes byte-identically (`for_play` returns `Cow::Borrowed`).
- Runtime behaviour changes update `docs/spec/triggers.md` in the same commit; editor UI changes update `docs/ui/` status tables and `feature-parity.md` summary counts in the same commit.
- User-facing strings go through `tl!`; product name "CourseCraft".
- Work only in worktree `.claude/worktrees/interactive-masters`, branch `feat/interactive-masters`. Subagents run focused tests only; the controller runs `cargo xtask ci` at the end of each task before committing.
- Do not add a field to `Course`, `Slide` or `Object` (hundreds of struct literals; avoided by design).

## Decision taken while planning (refines the design's "left to the builder")

- **Which master objects move to the slide:** an object *plays* when any of: it has `states`, `motion_paths`, or a non-`None` `initial_state` other than `"hidden"`; its kind is `Audio`, `Video`, `Lottie`, `Button`, `Marker`, or `kind.input_kind().is_some()`; it is a member of an interactive group; any master trigger names it (event object or action target, use the existing trigger-reference walker in `coursecraft-course`, e.g. the one `slide.object references` / rename uses). Closure: if one member of a group plays, the whole group and all its members move. Everything else stays on the master.
- **Consequence:** moved objects are base-layer objects of the slide, so a visible `hide_base_objects` layer hides them and `prevent_base_clicks` blocks them. Non-playing master objects keep today's rule (drawn under a `hide_base_objects` layer). This is what imported courses already do today with per-slide copies, so no imported course regresses. `triggers.md` states it.
- **Where resolution runs:** hosts call `course.for_play()` and pass the result to `Player`; `Player` constructors return `Err` with a clear issue when `course.masters_need_play()` is true. Chosen over making `Player` own a `Cow` because `Player<'c>` stores `Vec<&'c Slide>` and `SlideCache<'c>` (self-reference refactor of ~60 sites) and has ~800 constructor calls in tests.

## Review Focus

1. A master trigger with a condition on a course variable (the `.story` case: `OnStart` → set `Title` if `Section == 1`) must set the variable on every slide using the master, in order before the slide's own `timeline_starts` triggers. → Task 3 test `master_timeline_trigger_runs_before_slide_triggers_on_every_slide`.
2. Revisiting a slide resets master object states (per-slide instances), and `revisit: resume` keeps them. → Task 3 test `master_object_state_is_per_slide_and_follows_revisit`.
3. Suspend/resume (SCORM) on a slide whose master object changed state restores that state. → Task 3 test `suspend_resume_keeps_master_object_state`.
4. A drawn bank slide naming a master gets the master triggers. → Task 1 test `bank_slides_are_resolved_too`.
5. A master object id equal to an object id on a slide using the master is a validation error (otherwise resolution would make duplicate ids). → Task 2 test `master_id_clash_with_using_slide_is_an_error`.

---

### Task 1: `Course::for_play` resolution

**Files:**
- Create: `crates/course/src/model/masters_play.rs` (declare in `crates/course/src/model/mod.rs`)
- Test: `crates/course/src/model/masters_play_tests.rs`

**Interfaces:**
- Produces:
  - `impl Course { pub fn masters_need_play(&self) -> bool }`: true when any master has non-empty `triggers` or at least one playing object.
  - `impl Course { pub fn for_play(&self) -> std::borrow::Cow<'_, Course> }`: `Borrowed` when `!masters_need_play()`; otherwise `Owned` with, for each scene slide and bank slide naming an existing master that needs play: master triggers cloned and inserted at index 0 of `slide.triggers` (master order kept); playing objects cloned and inserted into `slide.objects` at index `usize::from(first object is a full-slide background)` (reuse the background test the story importer uses, or `0` if `coursecraft-course` has none; check `crates/course` for an existing helper first); groups containing moved objects cloned and appended to `slide.groups`. Each resolved master keeps its background and non-playing objects and groups, and its `triggers` are cleared. Idempotent: `c.for_play().for_play()` returns `Borrowed`.
  - `impl Slide { pub fn master_playing_objects(&self) -> BTreeSet<&str> }` (on a master): the ids that move, per the rule above.

- [ ] **Step 1: Write failing tests**
  - `no_master_play_content_borrows`: `hello-course` (`examples/hello-course/course.json`) and a course with a master holding a plain text box → `matches!(c.for_play(), Cow::Borrowed(_))`.
  - `master_triggers_prepend_to_each_using_slide`: master `m1` with trigger T (`timeline_starts`, `set_variable`), slides s1 (master m1, own trigger U) and s2 (no master) → s1.triggers == [T, U], s2 unchanged; resolved master triggers empty.
  - `playing_master_objects_move_static_ones_stay`: master with text `t` (static) and button `b` → s1 objects start with `b` (after a background object if present), master keeps only `t`.
  - `group_member_closure_moves_whole_group`: non-interactive group {`a` with states, `c` static} → both move, group appended to slide.groups.
  - `bank_slides_are_resolved_too`: bank slide naming m1 gets T.
  - `resolution_is_idempotent`.
- [ ] **Step 2:** `cargo test -p coursecraft-course masters_play` → FAIL (not defined).
- [ ] **Step 3:** Implement in `masters_play.rs`.
- [ ] **Step 4:** `cargo test -p coursecraft-course masters_play` → PASS.
- [ ] **Step 5:** Commit `M76: Course::for_play resolves interactive masters into slides`.

### Task 2: Validation accepts interactive masters, rejects id clashes

**Files:**
- Modify: `crates/course/src/validate/slides.rs:336-` (`check_master`), `crates/course/src/validate/mod.rs:792` (`check_masters_and_templates`)
- Modify: `docs/spec/course-model.md` § "Slide masters and templates" (lines ~529-546)
- Test: `crates/course/src/tests.rs` (existing `bad_master_trigger` case at ~5887 flips to valid; update fixtures at 2331/2395/5699/6024/8765 only if they assert the old error)

**Interfaces:**
- Consumes: `Slide::master_playing_objects` (Task 1).

- [ ] **Step 1: Write failing tests**
  - `master_with_triggers_states_media_and_interactive_group_is_valid`: no errors.
  - `master_with_layers_question_or_draw_is_still_an_error` (three cases, same messages as today).
  - `master_trigger_naming_unknown_object_is_an_error`: master trigger `click` on `"nope"` → error at `/masters/0/triggers/0/...` (same message the slide checker gives).
  - `master_id_clash_with_using_slide_is_an_error`: master object `x`, scene slide using master has object `x` → error naming master id, slide id and `x`. Same for a bank slide, and for a group or layer id clash.
  - `master_id_clash_with_slide_not_using_master_is_fine`.
- [ ] **Step 2:** `cargo test -p coursecraft-course master_` → new tests FAIL.
- [ ] **Step 3:** In `check_master`, drop the triggers/states/media/interactive-group errors; validate master triggers by running the same trigger checks `check_slide` runs for base-layer triggers, scoped to the master's objects (extract the shared part of `check_slide` into a helper if it is not already one; do not run question/layer/draw/next-rule checks). Add the clash check in `check_masters_and_templates` over scenes and banks. Keep the `initial_state: "hidden"` behaviour.
- [ ] **Step 4:** `cargo test -p coursecraft-course` → PASS.
- [ ] **Step 5:** Update `course-model.md` (what a master may hold, the id rule, the plays rule from this plan). Commit `M76: validation allows triggers, states and interactive objects on masters`.

### Task 3: Runtime plays resolved masters; all hosts resolve

**Files:**
- Modify: `crates/logic/src/lib.rs` (`init_with_subset`, `resume_with_subset`, `resume_trusted` and any other validating constructor: refuse when `course.masters_need_play()`)
- Modify every non-test host: `crates/control/src/host.rs`, `crates/render/src/view.rs`, `crates/render/src/offscreen.rs`, `crates/render/src/snapshot.rs`, `crates/render/src/media_driver.rs`, `crates/ui-egui/src/preview.rs`, `crates/engine/src/pretend_lms.rs`, `crates/engine/src/autopilot.rs`, `apps/coursecraft-player/src/{app,lms,web_resume}.rs`, `apps/coursecraft-cli/src/lib.rs`, `crates/export/src/mp4.rs`. Find them with `grep -rln "Player::\(new\|resume\|with_draw_seed\|with_preview_subset\|resume_trusted\)" crates apps --include=*.rs | grep -v -E "tests?\.rs$|_tests|/tests/|bughunt"`.
- Modify: `docs/spec/triggers.md` § Model and § Slide masters.
- Test: `crates/logic/src/m76_master_triggers_tests.rs` (register in `lib.rs` under `#[cfg(test)]`), plus one render test in `crates/render/src/m76_master_click_tests.rs`.

**Interfaces:**
- Consumes: `Course::for_play`, `Course::masters_need_play` (Task 1).
- Produces: `Player` constructors return `Err(vec![Issue { severity: Error, path: "/masters", message: "course masters must be resolved with Course::for_play before playing" }])` (exact message free, must mention `for_play`) on an unresolved course.

- [ ] **Step 1: Write failing tests** (build each course, then `let play = c.for_play(); Player::new(&play)`; drive with the existing test helpers in `crates/logic/src/tests.rs`):
  - `unresolved_course_is_refused`: `Player::new(&c)` on a course with a master trigger → `Err` mentioning `for_play`.
  - `master_timeline_trigger_runs_before_slide_triggers_on_every_slide`: master `timeline_starts` → `set_variable Title = "Indice"` if `Section == 1`; slide own `timeline_starts` → `set_variable Title = "Own"`. Section=1: after entering s1 Title == "Own" (master ran first); s2 (master, no own trigger) Title == "Indice"; s3 (no master) Title unchanged. Section=0: master does nothing.
  - `master_button_click_navigates`: master button `next_btn` with master trigger `click next_btn → next_slide`; clicking on s1 moves to s2, on s2 moves to s3.
  - `master_object_state_is_per_slide_and_follows_revisit`: master trigger sets `icon` to state `done` on click; revisit with `revisit: reset` → `normal`; with `revisit: resume` → `done`.
  - `suspend_resume_keeps_master_object_state`: save state after change, `Player::resume(&play, state)` → state `done`.
  - render `master_button_is_clickable_and_hidden_by_hide_base_layer`: hit test finds `next_btn`; with a visible `hide_base_objects` layer it is not drawn; a static master text still is.
- [ ] **Step 2:** `cargo test -p coursecraft-logic m76_` and `cargo test -p coursecraft-render m76_` → FAIL.
- [ ] **Step 3:** Add the guard in the `Player` constructors; update each host to hold the resolved course for as long as its `Player` lives (owned hosts: store `Course` from `for_play().into_owned()` next to the authored one; borrowed short-lived hosts: `let play = course.for_play();`). The editor preview must resolve the course it plays, not the authored one in the session.
- [ ] **Step 4:** Tests PASS; then `cargo test -p coursecraft-logic -p coursecraft-render -p coursecraft-ui-egui -p coursecraft-engine -p coursecraft-cli` PASS (existing tests unaffected: their courses borrow).
- [ ] **Step 5:** `triggers.md`: owners are base layer, layer, and the slide's master (resolved into the base layer before play: master triggers first, playing master objects at the bottom of the base layer with per-slide state, so `hide_base_objects` and `prevent_base_clicks` apply to them; other master objects keep today's rules). Remove "add no triggers / emit no events" for playing objects. Commit `M76: play master triggers and interactive master objects`.

### Task 4: Engine commands allow states and triggers on masters

**Files:**
- Modify: `crates/engine/src/commands/object_states.rs:40-43` (remove `refuse_master_states` and its 11 calls)
- Modify: trigger and object-id-allocating commands in `crates/engine/src/commands/` so a new or renamed object/group id on a master avoids ids of slides using it, and on a slide avoids ids of its master (find the id allocator used by `object.add`/`object.paste`/`object.duplicate`/`object.rename`).
- Test: `crates/engine/src/m76_master_commands_tests.rs`

- [ ] **Step 1: Write failing tests**
  - `state_add_on_master_object_succeeds` (and undo restores).
  - `trigger_add_on_master_succeeds_and_targets_master_objects` (`trigger.add` with the master id as slide).
  - `object_add_on_master_skips_ids_used_by_using_slides`: slide using m1 has `button_1`; adding a button to m1 gets an id ≠ `button_1`.
  - `object_rename_to_clashing_id_is_refused` (both directions).
  - `slide_set_master_refuses_when_ids_clash`: refuses with a message naming the clashing id.
- [ ] **Step 2:** `cargo test -p coursecraft-engine m76_` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS, plus `cargo test -p coursecraft-engine`.
- [ ] **Step 5:** Commit `M76: engine edits states and triggers on masters`.

### Task 5: Editor: Triggers and States panels in Master view

**Files:**
- Modify: `crates/ui-egui/src/timeline.rs:3789-3815` (remove the "Slide masters have no triggers." placeholder and the States hiding in Master view), wherever the Triggers panel picks the edited slide so it uses the master in Master view, and the target pickers (master objects only, no layer actions).
- Modify tests that assert the old behaviour: `crates/ui-egui/src/panels_tests.rs:364`, `dock_tests.rs:261-274`, `m29_states_tab_tests.rs:96`.
- Modify: `docs/ui/contextual-tabs.md` or `docs/ui/panels.md` (whichever lists the Triggers/States panels in Master view), `docs/ui/feature-parity.md` row + summary counts.
- Test: `crates/ui-egui/src/m76_master_panels_tests.rs`

- [ ] **Step 1: Write failing tests** (use the harness in `panels_tests.rs`):
  - `master_view_shows_triggers_panel_and_adds_a_trigger`: enter Master view, add a trigger via the panel → `course.masters[0].triggers.len() == 1`.
  - `master_view_states_tab_is_available`.
  - `master_trigger_target_list_has_only_master_objects`.
- [ ] **Step 2:** `cargo test -p coursecraft-ui-egui m76_` → FAIL.
- [ ] **Step 3:** Implement; new strings through `tl!`.
- [ ] **Step 4:** PASS, plus `cargo test -p coursecraft-ui-egui`.
- [ ] **Step 5:** Update `docs/ui` tables. Commit `M76: edit master triggers and states in Master view`.

### Task 6: `.story` importer keeps triggers and interactive objects on the master

**Files:**
- Modify: `crates/story/src/import/masters.rs` (`MasterParts`: drop `per_slide`, `per_slide_groups`, `per_slide_triggers`; `convert` keeps all objects and interactive groups on the master and converts the master's then the layout's own triggers onto it, plus object-owned triggers of master objects; `plays` goes away), `crates/story/src/import/slides.rs:204-217` (no `inherited` splice), `place_on_slide` sets only `master`.
- Modify: `docs/formats/story/` master notes.
- Test: existing tests in `crates/story` that assert per-slide copies are updated; new `crates/story/src/m76_master_import_tests.rs` with small synthetic `.story` fixtures built the way existing story tests build them.

- [ ] **Step 1: Write failing tests**
  - `master_on_start_set_variable_stays_on_master`: master `OnStart`/`adjustVar` with a `varG` condition → master has one `timeline_starts` `set_variable` trigger with the condition; slides have none from the master.
  - `layout_back_next_buttons_stay_on_master`: buttons and their click triggers on the master; slides have no copies.
  - `imported_course_simulates_like_before`: for a fixture with master triggers, `simulate` effects of the new import (via `for_play`) equal the effects recorded from the old import (record them once in the test as expected values).
  - `imported_course_validates`.
- [ ] **Step 2:** `cargo test -p coursecraft-story m76_` → FAIL.
- [ ] **Step 3:** Implement. Keep master and slide ids disjoint (validation from Task 2 enforces it).
- [ ] **Step 4:** PASS, plus `cargo test -p coursecraft-story`. Hand check: `cargo run -p coursecraft-cli -- import-story "/home/luca/Scaricati/Story/Introduzione_IA_v1.story" -o <scratchpad>/ia.ccraft` (check exact subcommand in `docs/cli.md`), then `validate` → no errors, master `slideMaster4` carries its 3 triggers, no slide carries copies.
- [ ] **Step 5:** Commit `M76: Storyline import keeps master triggers and interactive objects on the master`.

### Task 7: Close out

- [ ] `cargo xtask ci` green in the worktree.
- [ ] Add an "M76 Interactive slide masters" section to `docs/roadmap.md` (on this branch only) pointing to design and plan.
- [ ] Commit `M76: roadmap entry`. Do not merge into `main`; report the branch to the user.
