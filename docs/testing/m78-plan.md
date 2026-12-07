# M78 plan: runtime correctness, honest docs, panels and translation, Kokoro voice download

Source: `docs/testing/m76-m78-fix-plan.md` (M78 section; untracked in the main checkout), the SubQ Savant
audits and their two verifications (`docs/testing/savant-audit-2026-12-07/`, also untracked in main), and the
Kokoro spike (`docs/testing/m77-kokoro-spike.md`). Base: branch `m77`. Built by Sonnet workers, reviewed by Opus.

Rules for every step: read `AGENTS.md`/`CLAUDE.md`; `cargo xtask ci` passes before each commit; never crash;
everything is a command; play-time behaviour only in `coursecraft-logic`; wasm keeps building; every
user-facing string through `tl!`; runtime changes update `docs/spec/triggers.md` in the same commit, model
changes `course-model.md`, UI changes `docs/ui/` tables and `feature-parity.md` counts; one plain CHANGELOG
line per user-visible change under "Unreleased"; clean-room. Patent watch list: nothing here touches it.

| # | Step | Branch | Worker |
|---|---|---|---|
| 1 | Runtime fixes (each with a test and a spec line), incl. hidden hotspot / question-on-screen check and the PDF sandbox rule | m78a | Sonnet A |
| 2 | Validation gaps + docs tell the truth (ribbon/contextual-tabs statuses, spec lines, roadmap totals) | m78b | Sonnet B |
| 3 | View › Panels "More panels" list + translation sweep (`tl!`, `trn` plurals) | m78c | Sonnet C |
| 4 | Kokoro voice as an optional download (not bundled): engine crate, download manager with SHA-256, voice list, licence card | m78d | Sonnet D |
| 5 | Merge, full gate in a fresh build folder, look at it on screen | m78 | Opus |
