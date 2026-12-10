# M89 T1: Learner tracking reliability, report

## Per item

1. **SCORM 1.2 mastery score follows the status mode: fixed.** `scorm_mastery_score` in `crates/publish/src/lib.rs`
   omits `adlcp:masteryscore` for SCORM 1.2 when `editor.last_publish.lms_status` is `CompletedIncomplete` or
   `CompletedFailed` (CompletedFailed counts as a completed mode: it never reports passed). `Auto`,
   `AutoKeepCompleted` and the passed modes keep it. SCORM 2004 is unchanged. The status mode is read from
   `last_publish`, the same place the runtime bridge reads it; the CLI has no separate flag. Test:
   `m89_scorm12_mastery_score_follows_status_mode` (failed before the fix).
2. **Tracking never turns off silently: fixed.**
   (a) Publish injects `<meta name="coursecraft-standard">` before `</head>` of `index.html` for every standard
   (skipped when the page has no `</head>` or is not UTF-8). The player reads it first, skips the marker fetch when
   it is usable, otherwise fetches with one retry on network or 5xx errors (404 is a normal "no marker").
   Constant lives in `coursecraft-xapi` (publish and lms cannot depend on each other). Tests:
   `m89_launch_page_states_the_package_standard`, `m89_meta_injection_skips_pages_without_a_head`,
   `m89_meta_names_the_standard_and_wins_over_the_marker`, `m89_launch_meta_skips_the_marker_fetch_and_decides_the_standard`,
   `m89_marker_fetch_retries_once_on_network_or_server_errors_only`. The zero-copy test
   `r2_03_zero_copy_...` now excludes `index.html` on purpose; `fake_player` gained a `<head>`.
   (b) New chrome string `trackingOff`, posted with `post_notice` when SCORM finds no API or xAPI/cmi5 has no launch
   parameters. Web and LTI stay silent. Test: `m89_tracking_off_notice_is_an_editable_chrome_string`.
   Note: "Open in browser" serves the last published zip, so a SCORM zip opened that way shows the notice (true:
   nothing is recorded). Dismissible.
3. **Media failures are not "media ended": fixed for the web player, opt-in.** `MediaBackend::take_failures`
   (default none) with `MediaFailure::{LoadFailed, AutoplayBlocked}`; `WebBackend` reports `NotAllowedError` as
   blocked, `NotSupportedError`, element `error` events, blob and element failures as load failures.
   `MediaDriver::set_hold_failures(true)` (web player only) keeps them as issues instead of `MediaEnded`;
   `retry` re-plays (a failed load drops the track and asks the source to forget the failure). Editor preview and
   desktop player keep the old "ended right away" behaviour (flag off) so triggers cannot hang there. An unknown
   object id still ends at once (authoring error). `WebMediaState` retries transient fetch failures 3 times
   (0.5 s, 1.5 s). The control is a DOM button (`media_prompt.rs`) with four new chrome strings. Tests:
   `m89_media_failure_tests::*` (4), `m89_media_fetch_retries_transient_failures_three_times_then_gives_up`,
   `m89_blocked_autoplay_and_failed_load_get_different_controls`. The DOM glue is wasm-only and checked with
   `cargo check --target wasm32-unknown-unknown`, not run in a browser.
4. **Session ends on `pagehide` only: fixed.** New `checkpoint` on `LmsBridge`, `XapiBridge` and
   `ExternalLrsBridge` (save, no terminate). `lifecycle.rs` maps events to actions (pure, tested); the three
   bridges register through it. Non-persisted `pagehide` terminates once; `pageshow` persisted after a terminate
   posts `reloadToRecord`. LTI untouched. Tests: `m89_checkpoint_commits_without_finishing_and_finish_still_runs_once`,
   `m89_checkpoint_flushes_with_keepalive_without_terminating`, `lifecycle::tests::*`.
5. **SCORM 2004 never lowers a finished status: not real.** `ever_completed` is seeded from the LMS at start and
   guards both score and completion paths; the only first-launch `incomplete` write is skipped when a finished
   status is read. Left the code; added regression test `m89_scorm2004_never_lowers_a_finished_status_on_reopen`
   (seven reopen combinations, passes without a fix).
6. **Web player never spins forever: fixed.** `index.html`: `<noscript>` text, 45 s load timeout, `error` and
   `unhandledrejection` handlers that show a message and a Reload button while the loading screen exists. Panic
   hook (`errors.rs`, installed before `WebRunner::new`, chains to the previous hook) draws an overlay with
   Reload. Before the course loads English fallbacks are used; afterwards the course strings `playerError` and
   `reloadPage`. Tests: `m89_error_screen_uses_the_course_strings_or_english`, `m89_launch_page_never_spins_forever`,
   `m89_error_strings_are_in_the_course_chrome_table`.

## Choices where the brief was open
- Unknown/absent meta falls back to the marker fetch; a usable meta wins without warning.
- Checkpoint for xAPI sends copies of queued statements and leaves them queued (duplicates are 409, counted sent).
- Hold-failures is a driver flag rather than changing every host.

## Files changed
crates/publish/src/lib.rs, tests.rs; crates/lms/src/{bridge,lrs,marker,lib,tests,lrs_tests,marker_tests}.rs;
crates/xapi/src/lib.rs; crates/course/src/model/types.rs (8 chrome strings); crates/playback/src/lib.rs;
crates/render/src/{media,media_driver,lib,m89_media_failure_tests}.rs; apps/coursecraft-player/{index.html,
src/{app,load,lms,lrs,main,media,tests,lifecycle,errors,media_prompt}.rs}; docs/spec/triggers.md; CHANGELOG.md.
Golden lock unchanged (no engine commands). No editor UI change, so docs/ui untouched.

## Gate
`cargo xtask ci` passes (fmt, clippy -D warnings, tests, layers). Wasm-only code was also checked with `cargo check -p coursecraft-player --target wasm32-unknown-unknown`.
