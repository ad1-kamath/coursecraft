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

One step per group of hunt findings, planned from the hunt report. Already known and included: `.story`
freeform drawings with more than 2,000 points are dropped on import instead of being thinned.

Then a review with fixes, the full gate, and the Linux, Windows and browser checks on a test branch
**before** the version is tagged.

## Decisions (owner, 2026-12-22)

- A bug we find is ours to fix, whoever wrote the code, the `.story` importer included. New importer
  features stay with the contributor who works on it.
- Hunters: DeepSeek V4.1 Flash. Builder: Muse Ember 1.1. Reviewer: Gemini 4 Neon.
