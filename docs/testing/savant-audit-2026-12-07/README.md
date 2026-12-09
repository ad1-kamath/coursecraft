# SubQ Savant 1.4 audits, 2026-12-07 (read-only)

Model: `opencode/subq-savant-1.4-free` through OpenCode (plan agent, read-only copy of `main` at b7a5a934). Cost $0 (free), about 106M tokens, 129 steps, about 1 h 40 min. The copy had no changes afterwards.

| # | Report | Findings | Top items |
|---|---|---|---|
| 1 | [Spec vs runtime](1-spec-vs-runtime.md) | 28 | bank draw counted in wrong scene; marker close jump keeps running; decorative objects in `keyboard_objects()`; loop cap per nested queue |
| 2 | [Drag and drop end to end](2-drag-and-drop.md) | 23 | Submit button as default item (PhilOB); shared target + one-per-target impossible; item read-only; hidden items still draggable/graded |
| 3 | [UI docs vs editor code](3-ui-docs-vs-code.md) | 18 | ribbon.md ✅ rows drawn disabled (Hyperlink, Apply Layout, Quick Styles, Question Banks, Background Styles); View › Panels unreachable with ribbon on; untranslated strings |
| 4 | [Feedback triage](4-feedback-triage.md) | grouped list | HTML file web object; video pause/toggle; #25 Storyline audio; #10 media; real full screen; Windows installer |

## Spot checks by Claude (code read, not run)
- 1 #4 decorative objects in `keyboard_objects`: confirmed, no `decorative` check in `crates/logic/src/run/mod.rs`.
- 1 #12 loop budget: confirmed, `MAX_EVENTS_PER_INPUT` budget is created fresh in four places in `run/mod.rs`.
- 2 D1 shared target: confirmed, validation has no `one_per_target` check.
- 2 D4/D5/D6: match what I found for PhilOB.
- 3 F1: confirmed, `ribbon/spec.rs` marks those buttons `NotYet(WIRING_…)` while `ribbon.md` rows say ✅ (line 99 of ribbon.md admits it).
- Everything else is unchecked model output. Treat severities as suggestions.
