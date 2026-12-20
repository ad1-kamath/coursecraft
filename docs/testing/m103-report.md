# M103 Break-it Hunt Fixes Report

**Milestone** M103 is done, reviewed and gated, pending release.  
**Scope** All 28 findings from the [0.17.0 hunt](../bug-hunt/2026-12-20-break-it-0.17.0.md) across the [eight planned steps](m103-plan.md) were fixed. The hunt found 4 high, 20 medium and 4 low severity bugs.

## What Shipped Per Step

| Step | Hunt bugs | Fixes |
|---|---|---|
| **s1** | H1, H2 | Sync to narration, Transcribe, model download and removal confirmations block editor shortcuts, including Delete, Save and Close. Closing Preferences clears pending removal. A transcription finishing after clip deletion leaves no orphan transcript. |
| **s2** | H3, M17, M4, M20, L3 | Timeline rename takes focus and selects the old name before the first keystroke. C clamps to the active layer end and does nothing at zero duration. Ruler and video cues move by pointer travel and snap from the cue position. Guides appear only for reachable snaps. End badges and their hit areas stay inside the ruler. |
| **s3** | H4, M16 | Preview expands draw slides within the selected scene and starts at its designated slide, including the first question when that slide is a draw. Replay and quiz retry retain the authored scope when redrawing. Trusted resume preserves draw IDs. See the [runtime contract](../spec/triggers.md). |
| **s4** | M5, M6, L1 | Word actions explain why locked targets are disabled. Sync excludes locked rows and the engine skips locked objects. Group emphasis shifts with its members. Captions crossing 100 hours are shortened or omitted with a visible note. |
| **s5** | M7, M8, M9, M10 | Feedback fields scroll internally. Edits respect the 4,096-byte UTF-8 limit with an inline warning, preserving untouched imports. Columns shrink or stack at 1024×600. Paragraph commands include a selected trailing empty paragraph. |
| **s6** | M11, M12, M13, M14, M15, L2 | Escape cancels IME composition. Blank new boxes and their formatting history are discarded even after Bullets or New Slide. Offscreen Course Map renames commit and release the keyboard. Pasted line breaks become spaces. Any framed picture enables frame controls, and empty patches are skipped. |
| **s7** | M18, M19, L4 | Enter validates a draft that survives settings edits. Only Publish saves it. Cancel and window close discard it. Tabs and line breaks become spaces, other controls are stripped, and blank or over-4,096-byte titles block publishing with an inline error. |
| **s8** | M1, M2, M3 | Model file operations reject linked roots, staging paths and unsafe traversal. Cohere and Parakeet loaders use the selected model's registered weight limit. The CLI writes transcript JSON first and splits long WebVTT words across cues bounded by length and duration. |

## Test Coverage

The steps re-enabled 30 hunt tests. All 47 `hunt0170_*` tests in the final workspace run passed, including existing checks outside the fix list.

| Step | Re-enabled | Hunt coverage | Additional regression coverage |
|---|---:|---|---|
| **s1** | 2 | Delete in Sync and Transcribe | Download and removal dialogs, Save and Preferences shortcuts, completion after clip deletion |
| **s2** | 6 | First C, short layer, zero duration, badge drag, unreachable guide, edge badges | First input replaces the old name, word snapping from the badge edge |
| **s3** | 2 | Draw-only scene and designated start | Mixed scene, draw as start, subset restart, Replay, retry and resume |
| **s4** | 3 | Locked word action, group emphasis, saveable captions | Engine lock enforcement and a note when only the caption end changes |
| **s5** | 4 | 10,000-character feedback height and save, minimum width, empty paragraph | Imported feedback and multibyte insertion limits |
| **s6** | 6 | IME, Bullets, New Slide, hidden rename, multiline paste, secondary frame | Full undo history, hidden scene rename and empty frame edits |
| **s7** | 4 | Cancel, two control-character cases and excessive length | Draft retention and localized disabled controls. The BEL assertion follows sanitization and the M102 Enter test now expects validation without saving. |
| **s8** | 3 | Staging symlink, Parakeet weight limit and CLI long word | Linked root, swapped parent and cue duration limits |

## Driver Gates and Perf

Results come from `target/m103/` in the parent checkout.

- **Step checks** passed on the first attempt except s4. The disabled-reason check passed on attempt two. Both review batches requested fixes, which were applied before their respective gates.
- **First full gate** (`g1`, after s4) passed on attempt two with 9,032 passed, 0 failed and 53 ignored across 112 suites. The first run exposed a transcription fixture missing the clip it expected to save. Adding the audio object fixed the fixture without changing the assertion.
- **Final full gate** (`g2`, after s8) passed `cargo xtask ci` on attempt one. Workspace tests across 112 suites had **9,054 passed, 0 failed and 36 ignored**. Formatting, strict all-target Clippy, layers, story catalog and model checks (615 elements in 12 modules), and the 22-crate wasm check passed.
- **Web player** (`p1`) passed `cargo xtask build-player`. The wasm-release build took 1m 12s. The player measured 11,521,906 B raw (10.99 MiB) and 4,324,149 B gzip (4.12 MiB).
- **Release editor performance** (`perf1`) passed all 13 tests in 1.54 s with 0 failed and 0 ignored.

### Measured Performance

All timings below are in milliseconds from `target/m103/perf.log`. The first timing is the median or the single observation. The edit benchmark reports its worst sample in place of p95. Every reported p95 was within its printed budget.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 22.31 | — |
| check spelling, ignore step (20 issues) | 33 | 0.29 | 0.40 |
| idle | 16 | 0.29 | 0.31 |
| select slide 150 | 33 | 0.45 | 0.55 |
| scroll slide list | 33 | 0.23 | 0.24 |
| typing in a text field | 33 | 0.34 | 0.41 |
| first frame | 500 | 5.55 | — |
| insert interaction + undo (8 kinds) | 100 | 0.91 | 1.22 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 7.60 | 23.93 |
| command search 300x50 | 16 | 1.04 | 1.57 |
| hover preview 300 slides | 16 | 0.35 | 0.43 |
| preview_closed_panels | 16 | 0.05 | 0.05 |
| edit_200_slides | — | 0.60 | 0.80 worst |
| type on canvas with spell check | 33 | 0.46 | 0.67 |
| undo / redo move (30 cycles) | 33 | 2.01 | 2.22 |
| visit every slide (rss 299 → 299 MB) | 33 | 0.31 | 0.52 |
| visit every slide, real pictures (rss 301 → 301 MB, media 0.2 MiB, 1 decoded pictures) | 33 | 0.29 | 0.49 |

## Skipped Steps and Open Concerns

- **No skips.** All eight steps completed. There was no `target/m103/SKIPPED` file.
- **Review follow-up.** `target/m103/REVIEW.md` lists no outstanding s1–s4 concerns. During the second review the sandbox denied a local socket for `test_cli_editor_round_trip` and rejected escalation. The same test passed in `g2-1.log`.
- **Windows verification remains open.** The run did not verify model download handling of Windows reparse points.

## Owner's Manual Checklist

Run CourseCraft with `cargo run -p coursecraft` for the four high-severity checks.

- [ ] **H1** Select text, open Sync to narration and press Delete. Cancel and confirm the object remains.
- [ ] **H2** Select a clip and press Delete in Transcribe and again in the model download prompt. Confirm the clip remains and Ctrl/Cmd+W leaves the course open.
- [ ] **H3** During playback, double-click a Timeline object name and immediately type `caption`. Confirm the full name appears and the cue count stays unchanged.
- [ ] **H4** Preview a second scene containing only a draw slide, then add a regular slide and designate the draw as the start. Confirm both previews and Replay start with a drawn question and stay inside the scene.
- [ ] **Windows** In a disposable models folder, verify that a staging junction pointing outside the folder is refused on download and resume and that the destination stays unchanged.
