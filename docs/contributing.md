# Contributing

## Gate

`cargo xtask ci` must pass: fmt, clippy with `-D warnings`, tests, layers.

The gate also lints for other platforms, where the native pass cannot see
`cfg` code: the web player on `wasm32-unknown-unknown`, the crates in
`WINDOWS_CLIPPY_CRATES` in `xtask/src/main.rs` on `x86_64-pc-windows-gnu`
(every workspace crate except the two that are only built for wasm32), and,
off Linux, the crates in `LINUX_CLIPPY_CRATES` on
`x86_64-unknown-linux-gnu`. The Linux list holds only crates that cross-check
without Linux system libraries (the ALSA sound library) or a Linux C compiler
(ring, whisper); the rest are left out with a reason next to the list. On a
machine that is already Windows or Linux x86_64, the native pass covers that
platform and the cross pass for it is not run again. Install a target with
`rustup target add x86_64-pc-windows-gnu` (likewise
`x86_64-unknown-linux-gnu`) to have its pass run; without it the pass is
skipped with one plain printed line, and `ci` ends by printing which platform
passes were skipped, so a green run never hides what was not checked.

A change to publishing, the player's LMS bridge or `coursecraft-lms` should also pass `cargo xtask lms-conformance` (Docker; CI runs it). Run `scripts/lms-conformance-all.sh` for lrsql, Moodle and ILIAS too: see `docs/testing/lms-conformance.md`.

## Add a command

1. Write `fn my_cmd(s: &mut Session, p: &Json) -> Result<Json>` in the matching domain module under `crates/engine/src/commands/`. Parse params with `req`/`opt`. Return `Err`, never panic.
2. If it mutates, set `mutates: true` and call `keep_valid(s, was_valid)` before returning.
3. Add a row to `REGISTRY` in `crates/engine/src/commands/mod.rs` declaring `id` (`area.verb`), `label`, `menu`, `shortcut`, `params`, `mutates`, `scope`, and `slide_validation` in one row.
4. Add a test. `panic_hunt` covers hostile params automatically.
5. Add its line to the command list in `docs/cli.md`, from `coursecraft-cli commands`. A test holds this.

## Add a trigger action or event

1. Add the variant in `crates/course/src/model.rs`, its validation in `validate.rs`, and its behaviour in `crates/logic/src/run.rs`.
2. Document it in `docs/spec/triggers.md` (mark **[verify]** until checked by observation).
3. Add a runtime test that drives it through `Player::handle`.

## Add or wire a UI control

The editor's layout is specified in `docs/ui/` (start at `docs/ui/README.md`).

1. Find the control in `docs/ui/ribbon.md` or `docs/ui/contextual-tabs.md`. If it is not there,
   add it first in the matching task group.
2. If it edits the course, add the engine command first (above). UIs only dispatch.
3. In the ribbon spec, change its action from `NotYet(..)` to the command or UI action. A planned
   control whose feature is missing stays in place, drawn disabled with its reason (`NotPlanned`
   controls stay in the spec but are hidden from the UI).
4. Update its status in the doc table and the feature's row and summary in
   `docs/ui/feature-parity.md`.
5. Labels follow the naming conventions in `docs/ui/README.md` › Clean-room.
6. Every user-facing string is English in the code and goes through `tl!` (or `tid`, `trn`,
   `fmt`); never concatenate sentences. Translations go to the craft-i18n data repository, not
   here (`docs/ui/localization.md`).
7. Use `craft-ui` components (panes, docking, tabs, buttons, combos, number fields) before writing
   a new widget; generic additions go upstream to craft-libs.

## Clean-room rules

- Study other authoring tools for **behaviour only**: what happens when you click, the order triggers fire in. Design our own look and layout from `DESIGN.md`.
- Never copy another product's code, player JS/CSS, icons, templates, fonts, characters or other assets from closed-source or commercial tools (Articulate, Adobe or any other). Never decompile or unpack their players.
- **Open-source code is welcome** when its licence is compatible with ours (Apache-2.0 / MIT; for example the ArtCraft Crafting Apps such as DeckCraft). Keep the original copyright and licence notice on copied files, credit the source in the PR and the changelog, and check the licence first: GPL or other copyleft code can't come in without changing CourseCraft's licence.
- Use our own names in the UI. Generic terms (layer, trigger, state, lightbox, seekbar) are fine; a competitor's coined terms are not (we renamed "Story view" to "Course map" and "Freeform" to "Custom question").
- In docs, competitor names may describe comparable features ("what a Storyline author expects"), never "copied from" or "in the style of". The README carries the trademark notice.
- Build parity test cases from courses **you made yourself**. Never use client or employer courses.
- Standards come from public specs: ADL SCORM 1.2/2004, xAPI, cmi5, WCAG.
- `.story` import touches a proprietary format. The format notes are in `docs/formats/story/` (own or openly shared samples only, never committed, never cited; see its README) and the importer is `coursecraft-story`, built for interoperability from saved files only. A legal check was due before a release shipped it; the owner chose (2026-11-30) to ship import in 0.8.0 as an experimental feature before that check. `coursecraft_story::IMPORT_ENABLED` switches every way in off again if needed. The exporter still waits for the legal check. Facts that other open-source projects publish about the format may seed an import rule, read for the facts only and marked to verify (`docs/formats/story/README.md`, rule 7); their code is never copied.
- Third-party assets must be permissively licensed, keep their licence file next to them, and get a row in `ATTRIBUTION.md`.

### Patent watch list

A patent check on 2026-11-11 found nothing that CourseCraft as built practises. Before building any of these, read the claims of the listed patents and design around them:

- **SCORM data:** use only data-model elements the SCORM, xAPI and cmi5 specs define. KnowBe4 patents content that asks the LMS for undefined elements (US10949760, US11599810, US11847579).
- **Automatic course from documents:** an AI pipeline that splits uploaded documents into blocks, summarises them, scores keywords and assembles a course is close to Docebo US11720617B2. Drafting from the author's outline, or the author's own agent reading a file, is fine.
- **Screen recording and software simulation (M20):** Assima patents copying a running app's screens for training (US9570050B2, US12360646B2). Adobe's screenshot-and-mouse-path patent (US7086032B2) expired in 2024.
- **Learner classification and adaptive content:** machine learning that classifies learners and reorders content is Adobe US10911553B2 (to 2038); knowledge tracing with hints is Adobe US10943497B2.
- **Video codecs:** since 2026-11-29 `coursecraft-video` decodes H.264 and HEVC and encodes H.264 and AAC with craft-libs' own code instead of the operating system's licensed codecs, as DeckCraft does. These codecs are covered by patent pools (Via LA for AVC and AAC; Access Advance and Via LA for HEVC). VP9 and AV1 are offered royalty-free. Check the pools' terms before a commercial distribution of the app.

## Timing tests

A wall-clock limit close to the real time fails on a busy or slow machine, so:

- **Quadratic or worse growth:** compare two sizes in the same run. Best of 3 for each size, `N` against `4N`; four times the input must not take more than about eight times as long. A quadratic bug grows sixteen-fold. The check may only fail when the larger run is clearly slow in absolute terms, so give the smaller time a wide floor — 25 ms, or 50 ms where the smaller size cannot be made to take that long — and enlarge the smaller size until it takes at least tens of milliseconds in a debug build on a normal machine, where a cap or the cost on a slow machine allows it. Then a few milliseconds of timer or scheduling noise, and a machine ten times slower than a fast development machine, cannot fail a linear implementation (true ratio about four against the limit of eight), while the quadratic bug, at sixteen-fold growth from the enlarged sizes, still exceeds eight times the floored smaller time by a clear margin. Keep the floor low enough for that last part, and say in a comment how the margin was checked. Where enlarging would itself push a near-limit ratio over eight (measured growth rising with size), keep the sizes and rely on the wide floor instead, saying so in the comment. Every growth test must still fail for the bug it was written for: prove it by temporarily reintroducing the bug and running the test, then restoring the fix.
- **"Does not hang" or "does not block":** the limit must be at least 10 times the time measured in a debug build on a normal machine. Where a correctness assertion already proves the behaviour (the result, the error, the count of work done), say so in a comment and keep the time limit as a hang guard only.
- **A real promise in milliseconds** (such as answering within one frame): keep the promise by counting work or calls where possible. Otherwise mark the test `#[ignore]` with a reason and make sure the release perf tests cover it.

Every timing test must still fail for the bug it was written for. When converting one, prove it by temporarily undoing the fix.

### Before a version is tagged

Push the release candidate to a branch named `release-check/<version>`. The Linux and Windows tests and
the browser checks run there exactly as they do on main. Tag only after all of them pass.

## Style

- Never panic on input. Use `get()` instead of indexing for input-derived indices, use checked/saturating arithmetic, and bound recursion.
- Write tests first for formats and runtime rules. One behaviour per test, named after the behaviour.

## Tester feedback

Tester notes, screenshots and screen recordings are kept outside the repo, in a `ScormCraft-feedback/` folder next to the checkout (`docs/user-feedback/` is ignored by git). Plans and reports cite those files by name; summarize what a plan needs from them rather than committing the originals.
