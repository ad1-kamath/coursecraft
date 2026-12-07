# M79 plan: PR #30 must-fix list

Base: branch `pr30` (Luca's PR #30, head `63191802`, main 0.8.8 already merged in). Work stays local: no push, no
GitHub comment, no merge into main. The full review is in `docs/testing/pr30-review.md`; this plan covers only its
"Must fix before merge" list. Leave the "Should fix" and "Nits" lists alone.

Rules for every step: golden rules in `AGENTS.md` (no unwrap/expect/panic in non-test code, input numbers are
hostile), every user-facing string through `tl!`, runtime changes update `docs/spec/triggers.md` in the same
commit, a CHANGELOG line in plain words under Unreleased, a test for each fix that fails without it. Clean-room:
no code, strings or fixtures from other tools; Midline (MPL-2.0) is credited, not copied. Run `cargo xtask ci`
before each commit.

## Step 1: SCORM import hardening (`crates/scorm-import`, desktop app, CLI)
1. **Percent-encoded hrefs.** In `crates/scorm-import/src/package.rs` `resolve()` / `find()`: after stripping
   `?query` and `#fragment`, percent-decode each path segment, then run the existing path checks on the decoded
   string. Refuse `%2f`, `%5c`, `%00` and invalid UTF-8 (treat as missing, with an import-report line). Tests:
   `My%20Page.html` resolves; `%2e%2e/secret` and `a%5cb` are refused.
2. **Memory and UI freeze.** Lower the desktop import defaults to about 1 GiB inflated total, 256 MiB per part,
   ratio at most 100. Move media bytes into the course instead of copying (`bytes.to_vec()`). Run the import
   (`finish_import_scorm` path) on a worker thread with the usual progress/finish message, so the UI stays live.
   Tests for the limits (a part over 256 MiB declared size is refused before inflating).
3. **Zip size before read.** `desktop_app.rs` `read_scorm_zip` and the CLI `import_scorm_to`: check the file
   size with metadata against a cap (same total cap) before `fs::read`; refuse with a clear message.
4. **XML limits.** Parse the manifest and QTI with explicit craft-xml limits (about 16 MiB input, 200k nodes) and
   cap resources (e.g. 10,000) and files per resource (e.g. 10,000). Tests: an oversized manifest is refused with a
   message, not a crash.

## Step 2: masters behaviour, docs and tests (`masters_play.rs`, `triggers.md`, CHANGELOG)
5. **Masters behaviour change.** Buttons and objects with states on a slide master are now live on every slide
   that uses it (clickable, Tab stop, saved in progress). Keep that. Say so plainly in the CHANGELOG and
   `triggers.md`, and make the two edited tests assert the new behaviour openly (names and comments say "now live").
6. **Id-collision rename in `for_play`.** Add tests for `fresh_master_id` / `rename_*`: master object id that
   clashes with a slide object, a layer object, a group, and a trigger target; `Timer.<id>.Remaining` renamed too;
   the 128-character cut; a master lightbox that points at its own slide; master video cues on a slide shorter than
   the cue. Add a `triggers.md` line: renamed ids appear in saved progress, and resume ignores ids it doesn't know
   (add a test that resume with an unknown id does not fail).

## Step 3: credit and experimental marks (ATTRIBUTION, CHANGELOG, story import)
7. **Credit Midline** (MPL-2.0) in `ATTRIBUTION.md` and the CHANGELOG for the ideas used: form question import
   facts, the LMS conformance idea, `writing.md`. Wording: "ideas and format facts, no code copied".
8. **Experimental `.story` form questions.** Mark the 12 new form question kinds as experimental in the
   CHANGELOG, and add an import-report note on each imported one: "Check the correct answer: this question type is
   experimental." (through `tl!` if shown in the UI). Test that the note appears.

Finish with a full gate and a short report listing each item, its test, and anything left open.
