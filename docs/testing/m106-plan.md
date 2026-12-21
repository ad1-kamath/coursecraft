# M106 plan: fixes for the 0.18.0 break-it hunt

Source: `docs/bug-hunt/2026-12-21-break-it-0.18.0.md` (34 bugs: 9 high, 20 medium, 5 low). 29 bugs have
a failing test named `hunt0180_*`, committed with `#[ignore = "M106 sN: ..."]`; the step that fixes the
bug removes the ignore. H6, M17, L2, L3 and L4 were proved by command and get new `m106_*` tests in
their step.

| Step | Bugs | Area |
|---|---|---|
| s1 | H1, H2, H3 | Inline editor keeps every paragraph; Auto direction matches the slide |
| s2 | M1, M2, M3, M4, M7 | Paragraph direction by UAX #9 P2/P3; RTL indents and columns |
| s3 | M5, M6 | Line breaks keep UAX #14 rules and grapheme clusters |
| s4 | H4, H5, M8, M9, M10, M11, L1 | Word editing and IME in every script |
| s5 | H6 | Validate and publish speed with many distinct characters |
| s6 | H7, M12, M13, M14, M17, L2 | Fallback fonts by real coverage, kerning kept, missing-glyph warning |
| s7 | H8, M15, M16, M18, L3, L4 | Language tags, script subtags, XLIFF and PowerPoint direction |
| s8 | H9, M19, M20, L5 | Zero-height lines, line callout tails, pie and rounded-shape text areas |

Flow: Muse Ember 1.1 (high, OpenCode Go) implements; crate checks per step; one review by Astra 6.3
(medium, Codex; Gemini 4 Neon high as fallback) after s1–s4 and one after s5–s8, with fixes; full gate
after each review; web player build, release perf tests and report at the end.

Rules: no change to left-to-right Latin layout; never change an existing shortcut; editing through engine
commands, one undo step per action; CHANGELOG line per bug; no hunt test weakened.

Owner checks after the run: double-click a multi-paragraph Arabic box and a centred multi-line box;
Japanese IME, Escape, then type; Option+Backspace in Thai and Japanese; validate and publish the Japanese
sample and time it.
