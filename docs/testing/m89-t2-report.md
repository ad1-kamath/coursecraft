# M89 T2 report: author data safety

Branch `m89-t2`. All five items were real and are fixed; each has a test that failed before the fix.

## Item 1: autosave includes text being typed — fixed

- Problem confirmed: `update_autosave` cloned `session.course`, which has no inline-edit buffer, and the
  dirty check only looked at the revision, which typing does not move.
- Fix: `Editor::course_for_autosave` (crates/ui-egui/src/canvas/inline_edit.rs) applies the pending
  text with the normal `commit_inline_edit` code on a throw-away `Session` swapped in for the call, then
  swaps back and restores the open edit, selection and error state. Nothing is committed in the live
  session: no undo step, no revision bump, the author keeps typing. `Editor::pending_inline_stamp`
  hashes (slide, object, cell, state, buffer) when the buffer differs from the original.
  `Autosaver::take_due_pending` treats a new stamp as an unsaved change (so autosave runs during long
  typing, and runs again only when the typing changed). `AutosaveOutcome` carries the stamp; an
  autosave that held typing does not mark its revision as saved (the typing may be abandoned).
- Choice: I did not call `flush_pending_edits`, because it ends the author's edit (loses the cursor
  and selection) every minute. Panel (Inspector/Question) pending edits are not included; the brief
  named inline edits only.
- Tests: `files_tests::m89_t2_autosave_includes_text_being_typed` (app: autosave fires with no revision
  change, the file holds the typed text, the live course is untouched, same typing is not rewritten, new
  typing is), `ui-egui m89_t2_tests::{the_autosave_snapshot_includes_text_still_being_typed,
  pending_inline_text_counts_as_an_unsaved_change, without_an_inline_edit_the_snapshot_is_just_the_course}`.

## Item 2: delete cleans every reference; ids are not reused — fixed

- Problem confirmed: `clean_after_slides_removed`, object and layer delete only removed triggers when the
  course had been valid (`was_valid`), and found them by matching validation message prefixes.
- Fix: `GoneRefs` plus `remove_triggers_naming*` (crates/engine/src/commands/object_states.rs) walk every
  trigger's event, action and condition (including value sources and `layer`/`timer` fields) and drop
  those naming a deleted id or timer variable. Slide and scene delete sweep every slide (scenes, banks,
  masters, templates, feedback layouts, layers); object delete and layer delete sweep their slide. This
  runs whether or not the course was valid. `remove_dangling_triggers` (message based) remains only for
  the group-cleanup, feedback-layout and background-audio paths, which the brief did not name.
- Id reuse, narrowest option that survives save/load: `editor.retired_ids` (a sorted set in the course's
  existing `editor` block, omitted when empty, so unused courses and `simulate` output are byte-identical).
  Slide, master, bank-slide and scene deletes record the id; `fresh_id` for slides, masters, layouts,
  templates, scenes, results/certificate slides, duplicates, and the outline and question importers skip
  those ids (`Course::taken_slide_ids`, `taken_scene_ids`). An explicit `"id"` is still accepted. Undo
  restores the list with the slide. Documented in docs/spec/course-model.md.
- Left: object and layer ids are not retired. `object.delete` and `layer.delete` are `SingleSlide` undo
  scope and a scope-isolation test forbids them from touching course-level data; making them full-course
  would cost undo performance. They are only unique per slide and deleting one now removes every trigger
  naming it, so a new object cannot inherit triggers.
- Existing tests changed: `slide_uid_tests` asserted the editor reuses a deleted slide's id (now asserts it
  does not, and the uid is new too, renamed); the hello-course rebuild tests (engine and MCP) clear
  `editor.retired_ids` before comparing, since the script deletes the blank course's first slide and scene.
- Tests (`crates/engine/src/m89_t2_tests.rs`): slide, scene, object, layer delete in a course with an
  unrelated error; lightbox trigger on a layer; object-state condition and play-media action; new slide and
  scene never take a deleted id, also after a JSON save/load; unused courses serialise without
  `retired_ids`; undo of a delete still works. Nine of the eleven failed before the fix (the other two are
  guards).

## Item 3: damaged prefs.json — fixed

- `load_prefs_recovering` (apps/coursecraft/src/prefs.rs), used only by `EditorApp::new_desktop`: a file
  that does not read whole is renamed to `prefs.json.corrupt-<unix seconds>` (with `-N` if taken), fields
  are read one at a time (a field is accepted only if the prefs still load with it, so one bad field
  keeps the rest), `automation_enabled` is forced off, and a message is shown once in the existing error
  modal (through `translate_with`). `load_prefs` stays pure (it is also called at startup to peek at the
  renderer, so it must not rename the file).
- Created private: `files::write_atomic_private` makes the temp file with mode 0600 at creation
  (`OpenOptionsExt::mode`), so the file is never world-readable, with or without keys. The old
  chmod-after-write is removed.
- Tests (apps/coursecraft/src/tests.rs): `m89_t2_damaged_prefs_is_kept_reported_and_keeps_automation_off`,
  `m89_t2_one_bad_field_does_not_drop_the_others`, `m89_t2_a_good_prefs_file_is_left_alone`,
  `m89_t2_prefs_are_never_readable_by_others`.
- Choice: if renaming fails the message omits the path; the author still hears about the damage.

## Item 4: CLI imports write atomically — fixed

- `write_imported` (apps/coursecraft-cli/src/lib.rs) now calls `write_course_output`, which uses
  `save_ccraft_atomic` (temp file, sync, verify, rename) and the atomic folder writer, and matches `.ccraft`
  with `coursecraft_format::is_ccraft_path` (case-insensitive). Before, it used `fs::write` and
  `ends_with(".ccraft")`, so `OUT.CCRAFT` became a folder.
- Choice: reused the CLI's existing atomic writers rather than the app's `files::write_atomic`, because the
  app is a binary crate the CLI cannot depend on.
- Tests: `m89_t2_import_scorm_treats_an_uppercase_ccraft_extension_as_a_project_file`,
  `m89_t2_import_scorm_replaces_an_existing_project_atomically`,
  `m89_t2_import_scorm_into_a_folder_writes_course_json_and_media`.

## Item 5: version snapshots prune by parsed time — fixed

- `versions::ids` sorted ids as text, so `-10` sorted before `-9` and pruning dropped the newest of a
  burst. Now sorted by `(date, time, -N, id)` parsed as numbers (`id_order`).
- Tests: `m89_t2_versions_in_one_second_sort_by_number_not_text` (failed before),
  `m89_t2_a_later_second_is_newer_than_any_tiebreak`.

## Files changed

crates/course/src/{lib.rs,model/types.rs}; crates/engine/src/{lib.rs,commands/{slide,layer,object_states,csv_import}.rs,
m89_t2_tests.rs,slide_uid_tests.rs,tests.rs}; crates/ui-egui/src/{lib.rs,canvas/inline_edit.rs,m89_t2_tests.rs};
apps/coursecraft/src/{autosave,desktop_app,files,prefs,versions}.rs and tests (files_tests, tests, versions_tests);
apps/coursecraft-cli/src/{lib,tests}.rs; apps/coursecraft-mcp/src/tests.rs; docs/spec/course-model.md,
docs/automation.md, CHANGELOG.md. No command registry change, so no golden-lock update.

## Gate

`cargo xtask ci` (fmt, clippy -D warnings, tests, layers, wasm checks) passed (exit 0) on the final code. The
only changes after that run are this report and docs.
