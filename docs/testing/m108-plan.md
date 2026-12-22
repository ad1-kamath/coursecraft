# M108 plan: stability

No new features. 0.19.0 was held for a morning because checks on one Mac could not see failures on Linux,
Windows and in browsers, and a review then found 32 problems. M108 closes those gaps and puts the 0.19.0
editor changes through a break-it hunt. Approved by the owner on 2026-12-22; ships as 0.19.1.

**Part A** builds the safety nets and runs the hunt. **Part B** fixes everything it finds.

## Part A

| Step | What |
|---|---|
| s1 | GitHub runs the whole test suite on Windows as well as Linux, on every push to main and every pull request |
| s2 | `cargo xtask ci` lints the code that only compiles for Windows, and says plainly what it could not check; the MCP server gets the same 8 MB command stack as the command line |
| s3 | Timing tests fail only for a real slowdown: wide margins, or a comparison of two sizes instead of a wall-clock limit |
| s4 | The review browser check also covers a cue-point video with a pop-up, a trimmed clip, a comment on a video slide and a PDF, in a review copy and in a web package on a server without byte ranges |
| s5 | Break-it hunt: Properties panel; tables; player questions (Submit, distractors, feedback by choice, resume); fill, stretch and the new animation options; `.story` import; the fixes made for 0.19.0 |

## Part B

Fixes for every bug in `docs/bug-hunt/2026-12-22-break-it-0.19.0.md` (47 from the hunt, one known before).
Each hunt test is in the tree with `#[ignore = "M108 Part B bN: …"]`; the step that fixes the bug removes
the mark. A bug without a test gets one.

| Step | Bugs | What |
|---|---|---|
| b1 | F1 F2 F6 D7 | Publishing into folders, review-copy file names, short trims on the web |
| b2 | C1 C2 C3 C4 C7 | Questions: retry, resume, feedback after coming back, Submit with conditions, question banks |
| b3 | C5 C6 F3 | Test course answers freeform and drag-and-drop questions like a learner |
| b4 | A2 A3 A4 A5/F5 A6 A7 A8 A9 | Properties never loses a typed edit and never writes one nobody made |
| b5 | A1 B1–B8 | Tables: ranges, stale cells, states, borders, screen readers |
| b6 | D1–D6 D8 | Exports use the fonts the editor shows; stretch in frames; contrast; timeline poses match the player |
| b7 | E1–E5 E9 E10 K1 | `.story`: callouts, states, texts, and a report line for everything left out |
| b8 | E6 E7 E8 E11 | `.story`: layer copies of master objects, paragraph entrances, wrapping, check-box triggers |
| b9 | — | Growth tests keep a wide floor, so noise on a slow machine cannot fail them |

Then a review with fixes, the full gate, and the Linux, Windows and browser checks on a test branch
**before** the version is tagged.

## Decisions (owner, 2026-12-22)

- A bug we find is ours to fix, whoever wrote the code, the `.story` importer included. New importer
  features stay with the contributor who works on it.
- Hunters: DeepSeek V4.1 Flash. Builder: Muse Ember 1.1. Reviewer: Gemini 4 Neon.
