# M79 Report — PR #30 Must-Fix List

**Milestone:** M79 (PR #30 "Must fix before merge" list — done, pending owner review & merge)  
**Plan:** [`docs/testing/m79-plan.md`](m79-plan.md) (from [`docs/testing/pr30-review.md`](pr30-review.md), base `pr30` head `63191802`)  
**Scope:** All 8 must-fix items (`M79-1`–`M79-8`) across 6 driver steps (`s1`–`s6`): SCORM import hardening (percent-encoded hrefs, XML/manifest limits, tighter memory defaults, zero-copy media moves, zip size cap before read, desktop worker-thread import), slide-master live-behaviour docs/tests and `for_play` id-collision/resume tests, Midline attribution, and experimental `.story` form-question marks. "Should fix" and "Nits" from `pr30-review.md` were left untouched per plan.

## What Shipped Per Step (`s1`–`s6`)

| Step | Plan Item(s) | Status | Summary | Review Verdict |
|---|---|---|---|---|
| **s1** | Step 1 (`M79-1`, `M79-4`) | **Done** | **SCORM percent-encoded hrefs and XML/manifest limits.** Added per-segment percent decoding (`decode_segment`, `hex_nibble`) in `crates/scorm-import/src/package.rs` (`resolve`, `Package::find`) after stripping `?query`/`#fragment`, refusing `%2f`, `%5c`, `%00`, invalid UTF-8, backslashes, colons, control chars, and traversal above root. Added `max_xml_bytes` (`16 MiB`), `max_xml_nodes` (`200,000`), `max_resources` (`10,000`), and `max_files_per_resource` (`10,000`) to `Limits` (`crates/scorm-import/src/lib.rs`), passed explicit `craft_xml::Limits` in `manifest.rs` and `qti.rs`/`build.rs`, enforced resource/file caps in `read_resources`, and documented the rules in `docs/formats/scorm/importer.md`. Added 5 `m79_*` tests. | `FIXED` *(Neon fixer lowered `many_missing_refs_give_one_note` to 50k refs under the 200k-node cap and added literal unsafe zip entries + `"outside the package"` assertions in `m79_percent_encoded_unsafe_hrefs_are_refused`)* |
| **s2** | Step 1 (`M79-2`, library) | **Done** | **SCORM memory limits and zero-copy media move.** Lowered `Limits::default()` (`crates/scorm-import/src/lib.rs`) to `max_total_bytes = 1 GiB` and `max_part_bytes = 256 MiB`, and lowered `RATIO` in `package.rs` from `200` to `100`. Changed `Package::entries` to `Vec<(String, Option<Vec<u8>>)>` with `Package::take(&mut self, path)` and updated `restore.rs`, `build.rs` (`MediaBytes`, `MediaSink::add_web_package_file`, `MediaSink::into_files`), and `web.rs` to move single-use (and last-use shared) media bytes out of `Package` instead of copying via `bytes.to_vec()`. Updated `docs/formats/scorm/importer.md`. Added 4 `m79_*` tests (3 initial + 1 review fixer). | `FIXED` *(Neon fixer checked `copied.contains(&entry)` before `pkg.get(&entry)` in `restore.rs` so duplicate/case-variant references emit the duplicate note instead of "missing"; switched restore test from `HELLO` to `REFERENCE` and added `+1` test)* |
| **s3** | Step 1 (`M79-2` UI, `M79-3`) | **Done** | **SCORM `.zip` size cap before read and desktop worker-thread import.** Added `import_scorm_to_with_cap` in `apps/coursecraft-cli/src/lib.rs` checking `std::fs::metadata(package)` against `Limits::default().max_total_bytes` before `std::fs::read`. Added `ScormZipRead` (`Ready`/`TooLarge`/`NotScorm`) and `read_scorm_zip_with_cap` / `read_scorm_zip` in `apps/coursecraft/src/desktop_app.rs`, wired `initiate_open`, `handle_dropped_files`, `PendingAction::ImportScormBytes`, and `import_scorm_file` to check file size before reading and run SCORM import on a `"coursecraft-scorm-import"` worker thread (`spawn_scorm_import_job`, `start_import_scorm_bytes`, `poll_scorm_import`, `report_scorm_too_large`), factored `apply_import_scorm` out of `finish_import_scorm` in `apps/coursecraft/src/main.rs` (preserving wasm `finish_import_scorm`), and routed new UI strings through `tl!` / `translate_with`. Added 3 `m79_*` tests. | **Not reviewed** *(Neon review failed with HTTP `404 NOT_FOUND`; step left as is — see Open Concerns)* |
| **s4** | Step 2 (`M79-5`) | **Done** | **Slide masters live-behaviour docs and edited tests.** Added an explicit paragraph under `## Slide masters` in `docs/spec/triggers.md` stating that buttons and objects with states on a slide master are live on every using slide (clickable, Tab stop, saved in `object_states` and suspend data even without master triggers), while plain static master objects remain non-interactive and decorative. Added a plain-words `**Editor and player**` bullet in `CHANGELOG.md` (unstaged). Renamed and expanded the two edited tests in `crates/logic/src/tests.rs` so they openly assert both static-master non-interactivity and live master buttons/states + suspend/resume. | `CONCERN` *(code, tests, and spec `OK`; `CHANGELOG.md` unstaged in working tree)* |
| **s5** | Step 2 (`M79-6`) | **Done** | **Slide masters `for_play` collision-rename and resume tests.** Added a spec line under `## Slide masters` in `docs/spec/triggers.md` stating that renamed master object/group ids appear under their renamed ids in saved progress (`object_states` and suspend data) and that resume ignores unknown object ids without failing. Added 10 `m79_*` tests (7 in `crates/course/src/model/masters_play_tests.rs`, 3 in `crates/logic/src/m76_master_triggers_tests.rs`). | `OK` *(no changes needed)* |
| **s6** | Step 3 (`M79-7`, `M79-8`) | **Done** | **Midline credit and experimental `.story` form question notes.** Added `## Ideas and format notes` in `ATTRIBUTION.md` and `**Attribution**` / `**Import**` bullets in `CHANGELOG.md` (both unstaged) crediting Midline (`https://github.com/natestoker/midline`, MPL-2.0) with `"ideas and format facts, no code copied"` and marking the 12 new `.story` form question kinds as experimental. Added `EXPERIMENTAL_QUESTION_NOTE` (`"Check the correct answer: this question type is experimental."`) and `NoteKind::Experimental` in `crates/story/src/lib.rs`, emitted the note on successful `forms::convert` in `crates/story/src/import/forms.rs`, and routed it through `coursecraft_ui_egui::tl!` in `apps/coursecraft/src/main.rs` (`finish_import_story`). Added 2 `m79_*` tests. | `CONCERN` *(code and tests `OK`; `ATTRIBUTION.md` and `CHANGELOG.md` unstaged in working tree)* |

## Test Coverage (`M79-01`–`M79-24`, 24 New Tests + 2 Renamed/Expanded)

| ID | Step | Crate / File | Coverage |
|---|---|---|---|
| `M79-01` | s1 | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_percent_encoded_href_resolves`: `My%20Page.html` (including query/fragment handling) resolves to the packaged page |
| `M79-02` | s1 | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_percent_encoded_unsafe_hrefs_are_refused`: literal zip entries `%2e%2e/secret`, `a%5cb`, `a%2fb`, `a%00b`, `%ff.html`, `C%3a/x` are refused by `Package::find`, and manifest refs `r1`/`r2` emit `"outside the package"` notes |
| `M79-03` | s1 | `coursecraft-scorm-import` (`src/manifest.rs`) | `m79_oversized_manifest_is_refused_cleanly`: oversized `imsmanifest.xml` refused with a clean error under explicit `craft_xml::Limits` |
| `M79-04` | s1 | `coursecraft-scorm-import` (`src/manifest.rs`) | `m79_too_many_resources_and_files_are_refused`: enforces `max_resources` (`10,000`) and `max_files_per_resource` (`10,000`) caps |
| `M79-05` | s1 | `coursecraft-scorm-import` (`src/qti.rs`) | `m79_qti_respects_xml_node_limit`: QTI XML parsing enforces `max_xml_nodes` (`200,000`) via explicit `craft_xml::Limits` |
| `M79-06` | s2 | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_default_limits_are_1gib_total_256mib_part_and_100x_ratio`: asserts `Limits::default()` is 1 GiB total, 256 MiB per part, and 100× zip ratio |
| `M79-07` | s2 | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_part_over_256_mib_declared_size_is_refused_before_inflating`: zip entry declaring > 256 MiB is refused before inflating |
| `M79-08` | s2 | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_media_bytes_moved_zero_copy_for_single_and_shared_entries`: verifies zero-copy `Package::take` for single/last-use entries, shared-entry preservation, and full `REFERENCE` course restore (regular files + web folders) |
| `M79-09` | s2 *(review)* | `coursecraft-scorm-import` (`src/tests.rs`) | `m79_restore_case_variant_reference_notes_duplicate_not_missing`: case-variant reference (`ALT-STATE.PNG`) to an already-taken entry emits the duplicate-path note and never a false `"is missing from the package"` note |
| `M79-10` | s3 | `coursecraft-cli` (`src/tests.rs`) | `m79_import_scorm_refuses_file_over_size_cap_before_read`: `import_scorm_to_with_cap` checks file metadata size and refuses over-cap `.zip` before reading |
| `M79-11` | s3 | `coursecraft` (`src/tests.rs`) | `m79_read_scorm_zip_refuses_file_over_cap_before_read`: `read_scorm_zip_with_cap` returns `ScormZipRead::TooLarge` before `fs::read` |
| `M79-12` | s3 | `coursecraft` (`src/tests.rs`) | `m79_desktop_scorm_import_runs_on_worker_thread_and_finishes`: desktop SCORM import spawns background worker thread and delivers imported course through `poll_scorm_import` |
| `M79-13` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_object_collision_with_slide_object_renames_object_and_trigger_targets`: master object colliding with slide object renames to `_m` / `_m2` and rewrites click/condition/change-state targets while leaving slide object intact |
| `M79-14` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_object_collision_with_layer_object_renames_cleanly`: master object colliding with slide-layer object renames to `_m` without altering the layer object |
| `M79-15` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_group_collision_renames_group_members_and_triggers`: colliding master group renames group id, members' `.group` links, and trigger targets while leaving slide group intact |
| `M79-16` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_timer_collision_renames_timer_remaining_variables`: colliding master timer rewrites `Timer.<id>.Remaining` across `VariableChanges`, `Condition::Compare` LHS/RHS, `SetVariable`, `StartTimer`, and `TimerEnds` |
| `M79-17` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_fresh_master_id_respects_128_char_limit`: 128-char master id truncates cleanly for `_m` and `_m2` (`len() <= 128`) and validates cleanly |
| `M79-18` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_lightbox_to_own_slide_is_omitted_on_that_slide_only`: master `lightbox_slide` targeting `s1` is omitted on `s1` and kept on `s2` |
| `M79-19` | s5 | `coursecraft-course` (`src/model/masters_play_tests.rs`) | `m79_master_video_cue_past_short_slide_is_validation_error`: master video cue past a short using slide's duration produces a validation `Error`, clearing when the slide is lengthened |
| `M79-20` | s5 | `coursecraft-logic` (`src/m76_master_triggers_tests.rs`) | `m79_master_collision_plays_and_saves_renamed_id_in_progress`: runtime click on renamed master object `"icon_m"` transitions `"icon_m"` to `"done"`, leaves slide `"icon"` at `"normal"`, and records `"icon_m"` in `object_states` |
| `M79-21` | s5 | `coursecraft-logic` (`src/m76_master_triggers_tests.rs`) | `m79_master_self_lightbox_does_nothing_on_target_slide_and_opens_on_other_slide`: runtime click opens no lightbox on target slide `s1` and opens lightbox `s1` on `s2` |
| `M79-22` | s5 | `coursecraft-logic` (`src/m76_master_triggers_tests.rs`) | `m79_resume_ignores_unknown_object_ids_in_saved_progress`: `Player::resume` succeeds with unknown `"deleted_master_obj"` in `object_states`, preserves known states, and continues ticking/navigating |
| `M79-23` | s6 | `coursecraft-story` (`src/form_tests.rs`) | `m79_experimental_form_questions_emit_check_answer_note`: 8 experimental form kinds (`whichWordIntr`, `matchDragDropIntr`, `seqDragDropIntr`, `textEntryIntr`, `numericIntr`, `hotSpotIntr`, `freeTextEntryIntr`, `likertIntr`) each emit `NoteKind::Experimental` with `EXPERIMENTAL_QUESTION_NOTE` on the right slide |
| `M79-24` | s6 | `coursecraft-story` (`src/form_tests.rs`) | `m79_standard_multiple_choice_does_not_emit_experimental_question_note`: standard `multiChoiceIntr` emits no `NoteKind::Experimental` note |

**Existing tests updated:**
- `s4` (`crates/logic/src/tests.rs`): 2 tests renamed and expanded per `M79-5` — `static_master_leaves_effects_unchanged_while_master_buttons_and_states_are_now_live` and `m49_s4_static_master_objects_stay_noninteractive_while_buttons_and_states_are_now_live` (preserving static-master assertions while testing live master buttons and stateful shapes + suspend/resume).
- `s1` (`crates/scorm-import`): 5 existing stress/limit tests scaled to stay under the new 16 MiB / 200k-node / 10k-resource caps (`resources_are_found_by_an_index`, `many_text_nodes_stay_capped_and_fast`, `match_with_many_choices_and_values_stays_linear`, `many_missing_refs_give_one_note`, `huge_titles_are_cut_on_every_slide`).
- `s2` (`crates/scorm-import/src/tests.rs`): existing `MediaSink` unit tests updated for the new `Package::take` / `into_files` signatures.

## Driver Gates & Web Player Build

All 6 steps (`s1`–`s6`) ran in `CARGO_TARGET_DIR = /Users/aditya/Documents/Claude Projects/ScormCraft/target/ct-m79` with per-crate `fmt` + `clippy --all-targets -- -D warnings` + `test`, two full workspace CI gates (`g1` after `s3`, `g2` after `s6`), two `wasm-release` web player builds (`p1`, `p2`), and the release editor perf suite (`perf`):

- **Per-step checks (`s1`–`s6`):**
  - `s1` (`s1-check1.log` → `s1-neonfix-check.log`, `coursecraft-scorm-import`): **133 passed; 0 failed; 0 ignored**; `fmt` and `clippy` clean (0 warnings).
  - `s2` (`s2-check1.log` → `s2-neonfix-check.log`, `coursecraft-scorm-import`): **136 passed** initially → **137 passed; 0 failed; 0 ignored** after Neon fixer; `fmt` and `clippy` clean (0 warnings).
  - `s3` (`s3-check1.log`, `coursecraft` + `coursecraft-cli`): **406 passed; 0 failed; 1 ignored** (`coursecraft`: 242 passed; `coursecraft-cli`: 164 passed, 1 ignored); `fmt` and `clippy` clean (0 warnings).
  - `s4` (`s4-check1.log`, `coursecraft-course` + `coursecraft-logic`): **1,016 passed; 0 failed; 0 ignored**; `fmt` and `clippy` clean (0 warnings).
  - `s5` (`s5-check1.log`, `coursecraft-course` + `coursecraft-logic`): **1,026 passed; 0 failed; 0 ignored**; `fmt` and `clippy` clean (0 warnings).
  - `s6` (`s6-check1.log`, `coursecraft` + `coursecraft-story`): **386 passed; 0 failed; 1 ignored** (`coursecraft`: 242 passed; `coursecraft-story`: 144 passed, 1 ignored); `fmt` and `clippy` clean (0 warnings).
- **Full workspace CI gate `g1` (`g1-1.log`, after `s3`): passed on attempt 1**
  - `cargo fmt --all --check`: passed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 warnings (`1m 12s`).
  - `cargo test --workspace`: **6,325 passed; 0 failed; 22 ignored** (`3m 21s` build; all 12 `s1`–`s3` `m79_*` tests passed).
  - `cargo xtask layers`: `layers: ok`.
  - `cargo check --target wasm32-unknown-unknown` (22 wasm crates): passed (`39.19s`; 15 pre-existing `dead_code` warnings in `coursecraft-playback`).
- **Web player build `p1` (`p1-player.log`, `cargo xtask build-player` after `g1`):**
  - `trunk build --release`: **passed** (`2m 28s` `wasm-release` compile, `✅ success`; same 15 pre-existing `coursecraft-playback` warnings).
- **Full workspace CI gate `g2` (`g2-1.log`, after `s6`): passed on attempt 1**
  - `cargo fmt --all --check`: passed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 warnings (`10.33s`).
  - `cargo test --workspace`: **6,337 passed; 0 failed; 22 ignored** (`23.84s` build; all **24 of 24** `m79_*` tests passed).
  - `cargo xtask layers`: `layers: ok`.
  - `cargo check --target wasm32-unknown-unknown` (22 wasm crates): passed (`3.88s`; 15 pre-existing `dead_code` warnings in `coursecraft-playback`).
- **Web player build `p2` (`p2-player.log`, `cargo xtask build-player` after `g2`):**
  - `trunk build --release`: **passed** (`0.44s` incremental `wasm-release` compile, `✅ success`; same 15 pre-existing `coursecraft-playback` warnings).
- **Release editor perf suite (`perf` — `perf.log`, after `p2`):**
  - `release` profile build (`4m 14s`) into `ct-m79/release`; `coursecraft-ui-egui` `perf_tests`: **12 passed; 0 failed; 0 ignored** (`2,046` filtered out) in `2.85s` (`neon_bughunt_tests`: `0 passed; 0 failed; 5 filtered out`).

## Measured Performance (`perf.log`) vs. Baseline

`docs/testing/m79-plan.md` does not define an M79-specific numeric baseline. The real numbers measured in `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m79/perf.log` are compared below against each stage's budget and the recorded `docs/performance.md` baseline (where recorded). *(Only the `coursecraft-ui-egui` release `perf_tests` suite ran in `perf.log`; `coursecraft-cli` `big_course` was not part of the M79 gate.)*

| Stage (`perf.log`) | Budget | `docs/performance.md` Baseline (median / p95) | Measured (`perf.log`) | Note |
|---|---|---|---|---|
| `check spelling, open` | `250 ms` | `31 ms` | `38.28 ms` | Pass |
| `check spelling, ignore step` | `33 ms` | `9.5 / 10.0 ms` | `0.46 / 0.60 ms` | Pass (`20 issues`) |
| `idle` (300-slide course) | `16 ms` | `2.1 / 2.2 ms` | `0.42 / 0.43 ms` | Pass |
| `select slide 150` | `33 ms` | `2.1 / 2.1 ms` | `0.69 / 0.86 ms` | Pass |
| `scroll slide list` | `33 ms` | `1.9 / 2.1 ms` | `0.38 / 0.39 ms` | Pass |
| `typing in a text field` | `33 ms` | `2.0 / 2.0 ms` | `0.64 / 0.65 ms` | Pass |
| `first frame` | `500 ms` | `13 ms` | `9.32 ms` | Pass |
| `insert interaction + undo` | `100 ms` | `2.0 / 2.2 ms` | `1.63 / 2.14 ms` | Pass (`8 kinds`) |
| `low-end lite 300 slides` | `33 ms` | — | `16.01 / 49.81 ms` | Test `ok` (median under budget; p95 `49.81 ms` over `33 ms` display budget; `media 4.4 MiB, undo 0.0 KiB`) |
| `command search 300x50` | `16 ms` | — | `1.81 / 2.69 ms` | Pass |
| `hover preview 300 slides` | `16 ms` | — | `0.52 / 0.57 ms` | Pass |
| `preview_closed_panels` | `16 ms` | — | `0.48 / 0.49 ms` | Pass |
| `type on canvas with spell check` | `33 ms` | `0.42 / 0.44 ms` | `0.81 / 0.82 ms` | Pass |
| `undo / redo move` | `33 ms` | `8.2 / 8.7 ms` (M33 target `≤ 6.5 / 7.5 ms`) | `3.57 / 3.89 ms` | Pass (`30 cycles`) |
| `visit every slide` | `33 ms` | `1.9 / 1.9 ms` | `0.47 / 0.77 ms` | Pass (`rss 290 -> 290 MB`) |
| `visit every slide, real pictures` | `33 ms` | `4.2 / 7.0 ms` | `0.47 / 0.77 ms` | Pass (`rss 292 -> 292 MB, media 0.2 MiB, 1 decoded pictures`) |

## Skipped Steps & Open Concerns

- **Skipped steps (`/Users/aditya/Documents/Claude Projects/ScormCraft/target/m79/SKIPPED`):**
  - File does **not exist** — zero steps were skipped (`s1`–`s6`, `g1`, `p1`, `g2`, `p2`, and `perf` all ran and passed).
- **Open concerns from `/Users/aditya/Documents/Claude Projects/ScormCraft/target/m79/REVIEW.md` and driver logs:**
  1. **Step `s3` had no Neon review pass:** `s3-review.log` failed with an API error (`NOT_FOUND (code 404)` after 61 s), so the driver recorded `s3: Neon wrote no findings file, step left as is`. `s3` passed its crate checks (`s3-check1.log`), `g1`, `p1`, `g2`, and `p2`, but its diff (`apps/coursecraft-cli/src/lib.rs`, `apps/coursecraft/src/main.rs`, `apps/coursecraft/src/desktop_app.rs`, and the 3 `s3` tests) has not been independently reviewed yet.
  2. **Unstaged `CHANGELOG.md` and `ATTRIBUTION.md` (`REVIEW.md` `CONCERN` on `s4` and `s6`):** Both files hold M79 edits in the working tree that were left unstaged outside step commits (`s4` commit `21332145`, `s6` commit `5ee1498e`). They must be reviewed, staged, and committed before merging `pr30`.
  3. **`CHANGELOG.md` is missing the `s1` (M79-1 / M79-4) SCORM details (`REVIEW.md` `s2` fixer note):** Earlier unstaged `CHANGELOG.md` edits from `s1` were reset during failed automated fix attempts. The current working-tree `CHANGELOG.md` SCORM bullet (line 8) covers `s2` and `s3` (1 GiB / 256 MiB / 100× limits, zip size cap before read, desktop worker-thread import), but omits `s1` (percent-encoded SCORM hrefs and 16 MiB / 200k-node XML + 10k resource/file caps). Add those details back before committing `CHANGELOG.md`.
  4. **Closed review findings (`s1` and `s2`):** Both `s1` and `s2` received `Verdict: FIX`; Hydrogen's two automated fix attempts failed checks and were dropped, and Neon's fixer pass resolved all findings (`Verdict: FIXED`) and passed crate checks before continuing.
  5. **Pre-existing environment / compiler items (unrelated to M79):**
     - `g1`, `g2`, `p1`, and `p2` emit the same 15 pre-existing `dead_code` warnings in `coursecraft-playback` on `wasm32-unknown-unknown`.
     - Inside the sandboxed agent runs during `s3` and `s6`, 2 pre-existing `DEAD_PID` untitled-autosave tests in `coursecraft` (`untitled_recovery_prompt_and_restore` and `d13_5_untitled_autosave_write_restore_discard_and_cleanup_on_save`) failed; all 242 `coursecraft` tests passed in the unsandboxed driver checks (`s3-check1.log`, `s6-check1.log`, `g1`, `g2`).
  6. **`low-end lite 300 slides` p95 spike in `perf.log`:** The test passed (`ok`) with `median 16.01 ms`, while `p95` measured `49.81 ms` (above the `33 ms` display budget). M79 did not modify `coursecraft-ui-egui` rendering/perf paths; worth re-checking on an idle host if concerned.
  7. **`docs/roadmap.md` unchanged:** `docs/roadmap.md` has no M79 section, so it was not modified.
  8. **Intentionally deferred items (`pr30-review.md`):** The "Should fix" and "Nits" lists in `docs/testing/pr30-review.md` were left out per `docs/testing/m79-plan.md`, and all work remains local on the `pr30` worktree (no push, no GitHub comment, no merge into `main`).

## Owner Manual Verification Checklist

`docs/testing/m79-plan.md` does not include a separate manual-test section; the checks below close out the plan items and open concerns before merging PR #30:

- [ ] **Hand-review Step `s3` diff** (unreviewed due to Neon `404` API error): inspect `apps/coursecraft-cli/src/lib.rs`, `apps/coursecraft/src/main.rs`, `apps/coursecraft/src/desktop_app.rs`, and the 3 `s3` tests (`m79_import_scorm_refuses_file_over_size_cap_before_read`, `m79_read_scorm_zip_refuses_file_over_cap_before_read`, `m79_desktop_scorm_import_runs_on_worker_thread_and_finishes`).
- [ ] **Review, complete, and commit `CHANGELOG.md` and `ATTRIBUTION.md`:** check the unstaged Midline credit (`"ideas and format facts, no code copied"`), the 12 experimental `.story` form question kinds, and the live slide-masters bullet; restore the missing `s1` SCORM percent-encoded href and XML/manifest-limit wording in the `**Import**` SCORM bullet, then stage and commit both files.
- [ ] **Spot-check desktop SCORM import responsiveness & zip size cap (M79-1, M79-2, M79-3):** import a real SCORM `.zip` (including one with percent-encoded hrefs such as `My%20Page.html` and a large package) via **File › Import › SCORM Package…** and drag-and-drop; verify the UI stays live on the worker thread and an over-cap `.zip` is refused cleanly before reading.
- [ ] **Spot-check live slide-master buttons, states, and collisions (M79-5, M79-6):** in Preview and a published web player, test a master button (click + keyboard Tab stop) and a stateful master object across suspend/resume, including a slide with a colliding object id.
- [ ] **Spot-check experimental `.story` form question import report in the desktop app (M79-8):** import a `.story` with one of the 12 experimental form question kinds and verify `"Check the correct answer: this question type is experimental."` renders through `tl!` in the import report.
- [ ] **Merge decision & PR #30 follow-ups:** decide when to push/merge `pr30` and whether to schedule the remaining "Should fix" and "Nits" items from `docs/testing/pr30-review.md`.
