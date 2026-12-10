# M89 review fixes report

Source: `docs/testing/m89-neon-findings.md` (10 findings). All were confirmed in the code.

| # | Result | Why | Test |
|---|---|---|---|
| 1 | fixed | `load_prefs_recovering` now writes the recovered prefs (automation off) back as soon as the damaged file is safely renamed aside, so a quit without a settings change keeps the API keys and the list of recent files. `docs/automation.md` updated. The older test that asserted "no `prefs.json` afterwards" now asserts a fresh one exists. | `m89_t2_recovered_prefs_are_written_back_so_a_quit_loses_nothing` (apps/coursecraft/src/tests.rs) |
| 2 | fixed | The keepalive progress PUT (checkpoint and finish) is now tracked as `Pending::ProgressPut(revision)`, so a 2xx sets `progress.exists = Some(true)` and the end-of-session PUT uses `If-Match: *`. Verified the test fails without the change. | `m89_fix_checkpoint_progress_put_teaches_that_the_document_exists` (crates/lms/src/lrs_tests.rs) |
| 3 | fixed | Both flaws were real: `retry_later` was called with the state mutex held (a `std` mutex is not re-entrant), and a failed `set_timeout` left the entry pending forever. The lock is now released before `retry_later`; scheduling goes through `schedule_retry_or_give_up`, which turns the entry into Missing (Retry prompt) and repaints when no timer can be set. | `m89_fix_retry_scheduler_runs_without_the_state_lock_and_a_failed_timer_gives_up` (apps/coursecraft-player/src/media.rs) |
| 4 | fixed (part) | `MediaOp::Pause` now clears the held failure prompt. The suggested extra `issues.remove` in `poll` for ended tracks was left out: a track that failed never plays, so it cannot end with an issue held. | `m89_fix_pausing_clears_a_held_failure_prompt` (crates/render/src/m89_media_failure_tests.rs) |
| 5 | fixed | `init_player` returns no LMS handle (and registers no page-close listeners) when the bridge is inactive after a refused `Initialize`, so `start_scorm` posts `trackingOff`. The code is wasm-only so it has no native test; the bridge contract it relies on is covered by `failed_initialize_makes_bridge_inactive`; `cargo check -p coursecraft-player --target wasm32-unknown-unknown` passes. Spec updated. | none native (wasm-only wiring) |
| 6 | fixed | `master.delete_unused`, `bank.delete` (its slides) and `template.delete` now retire the ids; undo restores the list (FullCourse scope). `docs/spec/course-model.md` updated. | `master_delete_unused_retires_the_ids_and_undo_restores_them`, `bank_delete_retires_its_slide_ids_and_undo_restores_them`, `template_delete_retires_the_id_and_undo_restores_it` (crates/engine/src/m89_t2_tests.rs) |
| 7 | fixed | `course_for_autosave` saves and restores `ui.doc_tabs`; `pending_inline_stamp` hashes `extra_id`; `update_autosave` clears `last_autosaved_revision` when the save held typing, so a cancelled draft is overwritten by a clean autosave. Both tests verified to fail without the fix. | `m89_fix_the_autosave_snapshot_does_not_open_document_tabs` (crates/ui-egui/src/m89_t2_tests.rs), `m89_fix_cancelled_draft_is_overwritten_by_a_clean_autosave` (apps/coursecraft/src/files_tests.rs) |
| 8 | fixed | `scoped_write_roots` uses the working folder as the project folder when the project path is a bare file name (that is where such a file is). Without a project there is still no working-folder root. | `m89_fix_a_bare_project_file_name_keeps_its_own_folder_as_a_root` (crates/control/src/m69_s2_tests.rs) |
| 9 | fixed | The player keeps the egui context (`lifecycle::set_repaint_context`, set in `new_web`) and requests a repaint when it raises the reload notice, via the testable `raise_reload_needed`. This avoids changing the three `register` callers. | `m89_fix_a_reload_notice_wakes_the_idle_ui` (apps/coursecraft-player/src/lifecycle.rs) |
| 10 | fixed | The HTML loading screen is removed only once the state leaves `Loading` (after the loader poll), so its 45 s timeout and Reload button cover a stalled `course.json` fetch. | `m89_fix_loading_screen_stays_until_the_course_fetch_resolved` (apps/coursecraft-player/src/app.rs) |

## Files changed

- apps/coursecraft/src/prefs.rs, desktop_app.rs, tests.rs, files_tests.rs
- apps/coursecraft-player/src/media.rs, lms.rs, lifecycle.rs, app.rs
- crates/lms/src/lrs.rs, lrs_tests.rs
- crates/render/src/media_driver.rs, m89_media_failure_tests.rs
- crates/engine/src/commands/slide.rs, m89_t2_tests.rs
- crates/ui-egui/src/canvas/inline_edit.rs, m89_t2_tests.rs
- crates/control/src/host.rs, m69_s2_tests.rs
- docs/automation.md, docs/spec/triggers.md, docs/spec/course-model.md, CHANGELOG.md

No command was added or changed in the registry, so the golden lock is unchanged.

## Gate

`cargo xtask ci` passed (fmt, clippy -D warnings, workspace tests, wasm checks, layers; exit 0) on the final code. Only docs and this report changed after it.
