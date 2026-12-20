# M103 plan: fixes for the 0.17.0 break-it hunt

Source: `docs/bug-hunt/2026-12-20-break-it-0.17.0.md` (28 bugs). Every bug has a failing test named
`hunt0170_*`, committed with `#[ignore = "M103 sN: ..."]`; the step that fixes the bug removes the
ignore. M3 gets its test in s8.

| Step | Bugs | Area |
|---|---|---|
| s1 | H1, H2 | Sync to narration, Transcribe and model download dialogs own the keyboard |
| s2 | H3, M17, M4, M20, L3 | C adds a cue, cue drag offset, snap guide reach, ruler badges at the edges |
| s3 | H4, M16 | Preview this scene with draw-from-bank slides and the scene start slide |
| s4 | M5, M6, L1 | Word actions and Sync respect locks and group emphasis; captions from transcript |
| s5 | M7, M8, M9, M10 | Question Form View long feedback and small windows; trailing empty paragraph |
| s6 | M11, M12, M13, M14, M15, L2 | Blank text boxes, Course Map rename, multi-picture frame controls |
| s7 | M18, M19, L4 | Publish dialog title |
| s8 | M1, M2, M3 | Model download symlinks, weight size caps, `transcribe --vtt` long words |

Flow: Muse Ember 1.1 (high, OpenCode Go) implements; crate checks per step; one review by Astra 6.3
(medium, Codex; Gemini 4 Neon high as fallback) after s1–s4 and one after s5–s8, with fixes; full gate
after each review; web player build, release perf tests and report at the end.

Rules: never change an existing shortcut (modal dialogs owning the keyboard is the existing rule for
dialogs, not a change); editing through engine commands, one undo step per action; CHANGELOG line per
bug; no hunt test weakened.

Owner checks after the run: the four high bugs by hand (Delete with Sync to narration and Transcribe
open; type a name starting with c while the Timeline plays; Preview this scene on a scene with a draw
slide).
