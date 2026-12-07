# M77 plan: Windows flicker tools, offline voices, free question layout

Source: tester feedback relayed by the owner on 2026-12-07 (Windows flicker, "normal robotic text to speech
without AI", "question and choices should be draggable text boxes"). Overall plan:
`docs/testing/m76-m78-fix-plan.md` (untracked in main). Base: branch `m76`. Built by Sonnet workers, reviewed
by Opus. The review link part is ON HOLD (owner) and is not in this milestone.

Rules for every step: read `AGENTS.md`/`CLAUDE.md`; `cargo xtask ci` passes before each commit; never crash
(file names, OS output, downloaded data and course JSON are hostile); everything is a command; play-time
behaviour only in `coursecraft-logic`; wasm keeps building; every user-facing string through `tl!`; runtime
changes update `docs/spec/triggers.md`, model changes `docs/spec/course-model.md`, UI changes `docs/ui/` tables
and `feature-parity.md` counts; one plain `CHANGELOG.md` line per user-visible change under "Unreleased";
clean-room. Patent check 2026-12-07: free placement of answer choices is common in other authoring tools
(prior art); offline TTS and graphics settings touch nothing on the watch list.

| # | Step | Branch | Worker |
|---|---|---|---|
| 1 | Flicker tools: Help › Copy system info, Settings › Graphics renderer choice, `--renderer` flag / `COURSECRAFT_RENDERER`, audit our own per-frame size flips | m77a | Sonnet A |
| 2 | Native Windows ARM64 build in the release workflow (installer + portable) | m77a | Sonnet A |
| 3 | Offline voices: "This computer" narration source (Windows / macOS / Linux), licence line per source | m77b | Sonnet B |
| 4 | Kokoro spike: can Kokoro-82M run in pure Rust (`tract`)? Report only, nothing shipped | m77c | Sonnet C |
| 5 | Free question layout, model + one shared layout function + player hit/focus + validation | m77d | Sonnet D |
| 6 | Free question layout, editor canvas: drag/resize prompt and choices, Reset layout, Use my own text boxes | m77d | Sonnet D |
| 7 | Merge, full gate in a fresh build folder, look at it on screen | m77 | Opus |

Kokoro as a download (licence card, checksum, remove) is planned after step 4, depending on its result.
