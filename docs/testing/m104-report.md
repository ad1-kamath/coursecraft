# M104 Languages and Scripts Report

**Milestone** M104 is done, reviewed and gated, pending release.  
**Scope** The [nine planned steps](m104-plan.md) cover right-to-left (RTL), Indic, Chinese, Japanese, Korean and Thai course text in the CourseCraft editor, preview and published player. The editor's own menus stay left to right.

## What Shipped Per Step

| Step | What shipped | How it works |
|---|---|---|
| **s1** | Course language in layout and on the launch page | The renderer passes a normalized language tag to text jobs and invalidates cached layouts, frames and group fades when it changes. Published HTML sets `lang` and `dir` before startup and the player preserves them. |
| **s2** | Home › Paragraph › Reading direction and the Text inspector | An undoable command sets Auto, Left to right or Right to left per paragraph. Old files default to Auto. Auto follows the text and inherits the previous direction for empty paragraphs. RTL layout mirrors markers, indents and alignment. |
| **s3** | Script-aware wrapping | The shared line breaker uses `craft-text` with the course language for Thai word boundaries, CJK punctuation and spacing rules, and Indic clusters. Emergency breaks fall between graphemes. Latin text keeps the existing breaker. |
| **s4** | Installed fonts for missing characters | Desktop layout and validation consult cached font character maps. The renderer adds a matching face to the active font family, aligns its baseline and refreshes layout. Buttons and question prompts use the same lookup. |
| **s5** | Fallback fonts in published packages | Desktop and CLI publishing collect characters from course and player text, including captions, custom bullets and variable values. The publisher groups missing glyphs by face, subsets eligible fonts, rebuilds and verifies their character maps, and reports exceptions. The player installs the packaged faces in its fallback lists. |
| **s6** | Canvas editing across scripts | Caret and selection use visual row positions. Dictionary boundaries drive word moves and double-click selection in Thai, Lao, Khmer and Burmese. The editor passes the caret rectangle to the input method (IME). Paste truncation respects graphemes and over-limit edits show a character count. |
| **s7** | Validation, XLIFF and PowerPoint | Validation no longer warns solely because of the script. XLIFF preserves Unicode text and keeps the target language as metadata. Import leaves the course language unchanged. PowerPoint import maps RTL paragraphs and suggests the most frequent slide text language. |
| **s8** | RTL player controls | Course direction moves the drawer and sidebar to the right, swaps navigation buttons and arrows, and reverses seek fill and hit testing. Video controls mirror in the editor and player. Right Arrow still means Next. |
| **s9** | [Arabic, Hindi and Japanese samples](../recipes/translate-and-check.md) | Each safety course includes a question and a recorded passing input sequence. The samples exercise RTL bullets, numbered Devanagari text and Japanese punctuation at line breaks. |

## Test Coverage

All **103** tests named `m104_sN_*` passed in the final workspace run. Counts include review regressions and exclude existing tests updated for the new behavior.

| Step | Passed | Coverage |
|---|---:|---|
| **s1** | 11 | Invalid tags, launch and startup attributes, language changes in cached frames, inline jobs and unchanged Latin layout |
| **s2** | 17 | JSON defaults and round trips, range edits and undo, ribbon dispatch, mixed directions, short and justified RTL lines, markers and highlights |
| **s3** | 7 | Breaker installation, Thai words, Japanese punctuation, Korean spaces, Hindi conjuncts, emergency breaks and Latin parity across widths |
| **s4** | 13 | Cached and bounded font probes, corrupt data, family preference, control coverage, CLI and control validation |
| **s5** | 15 | Exact subset glyphs, installation and reuse, restricted and corrupt fonts, shaping guard, captions in folders and archives, markers, variables and byte-identical Latin output |
| **s6** | 13 | Visual RTL arrows, aligned Arabic selection in mixed text, Thai moves and typing in one frame, inspector focus, Japanese preedit, IME position and safe paste limits |
| **s7** | 8 | State text validation, XLIFF round trips, decomposed marks, empty RTL imports and PowerPoint direction versus alignment |
| **s8** | 11 | Drawer and navigation placement in both directions, keyboard semantics, seek position and fill, video controls and mixed Hebrew/Latin labels |
| **s9** | 8 | Sample validation, serialization, questions, offscreen layout and a mixed-script engine edit with 20 undo/redo cycles and byte-exact JSON round trip |

All three sample simulations scored **100** and passed. CLI validation found no errors. Arabic and Japanese had no warnings. On the test Mac, Hindi produced one notice because publishing kept Kohinoor Devanagari whole to preserve shaping.

## Driver Gates and Perf

Results come from `target/m104/` in the parent checkout.

- **Step checks** passed on the first check for each step. The first s6 worker stopped before making changes and the driver resumed at s6. Both reviews requested fixes, applied before their respective gates.
- **First full gate** (`g1`, after s5) passed on attempt one with 9,117 passed, 0 failed and 36 ignored across 112 suites.
- **Final full gate** (`g2`, after s9) passed `cargo xtask ci` on attempt one with **9,154 passed, 0 failed and 36 ignored** across 112 suites. Formatting, strict all-target Clippy, layers, story catalog and model checks (615 elements in 12 modules), and the 22-crate wasm check passed. The wasm check warned about three unused player seek helpers.
- **Web player** builds passed after both gates. In `p1-player.log` the wasm-release build took 1m 01s. After wasm-opt the player measured **11,928,007 B raw (11.38 MiB)** and **4,649,127 B gzip (4.43 MiB)**.
- **Release editor performance** (`perf1`) passed all 13 tests in 1.74 s with 0 failed and 0 ignored.

### Measured Performance

Timings are in milliseconds from `target/m104/perf.log`. All reported p95 values and single observations met their printed budgets. The 200-slide edit benchmark reports its worst sample and gives no budget.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 25.66 | — |
| check spelling, ignore step (20 issues) | 33 | 0.32 | 0.46 |
| idle | 16 | 0.32 | 0.38 |
| select slide 150 | 33 | 0.50 | 0.60 |
| scroll slide list | 33 | 0.26 | 0.30 |
| typing in a text field | 33 | 0.38 | 0.39 |
| first frame | 500 | 6.23 | — |
| insert interaction + undo (8 kinds) | 100 | 1.09 | 1.44 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 8.33 | 30.50 |
| command search 300x50 | 16 | 1.19 | 1.70 |
| hover preview 300 slides | 16 | 0.41 | 0.49 |
| preview_closed_panels | 16 | 0.06 | 0.06 |
| edit_200_slides | — | 0.67 | 0.92 worst |
| type on canvas with spell check | 33 | 0.53 | 0.54 |
| undo / redo move (30 cycles) | 33 | 1.99 | 2.24 |
| visit every slide (rss 298 → 299 MB) | 33 | 0.34 | 0.57 |
| visit every slide, real pictures (rss 301 → 301 MB, media 0.2 MiB, 1 decoded picture) | 33 | 0.34 | 0.58 |

## Skipped Steps and Open Concerns

- **No skips.** All nine steps completed. There was no `target/m104/SKIPPED` file.
- **Review environment.** `target/m104/REVIEW.md` records 1 CLI, 6 control and 13 desktop failures during the first review fixes. The sandbox blocked local servers and two recovery prompts also failed. The second review again hit the socket restriction in `test_cli_editor_round_trip`. Escalated retries were rejected. Both full gates passed, including the CLI round trip.
- **Browser verification remains open.** Rust helpers tested startup attributes. The review did not observe the page loading in a browser or verify a real platform IME candidate window.
- **Shaping verification remains open.** Lato exercised actual subset installation and reuse. Without a suitable Arabic or Indic fixture, the shaping guard test checked only that the font bytes survived unchanged. Joined glyphs still need visual inspection.

## Known Limits

- Desktop lookup probes at most 192 new faces per lookup and skips font files over 15 MiB. This can exclude large CJK fonts. Missing, unreadable or embedding-restricted fonts can leave learners with empty boxes. Check publish warnings.
- Fonts that require intact shaping tables, forbid subsetting or fail subsetting can ship whole when embedding is allowed. This increases package size. Author-embedded fonts also stay whole. A subset may lack characters entered only at playback.
- RTL tabs use their normal advance. Custom tab stops do not mirror. Auto uses an alphabetic-character check to decide when to inherit direction. Text limits still count UTF-8 bytes, so fewer multibyte characters fit.
- After XLIFF import, set the translated course language yourself to change player direction. PowerPoint language detection counts slide text only and excludes masters, layouts and notes.

## Owner's Manual Checklist

Run CourseCraft with `cargo run -p coursecraft`. For each language, set the course language, insert a narrow text box, type the sample and compare the canvas with Preview.

- [ ] **Arabic (`ar`)** Type “مرحبا بالعالم 123” and add a bulleted paragraph. Check joined letters, number order, right-side bullets and indents. Move the caret and select just the Arabic word in “Hello مرحبا world”.
- [ ] **Hindi (`hi`)** Type “सुरक्षा क्षेत्र में प्रवेश करें”. Narrow the box and check that conjuncts and vowel marks stay together across lines.
- [ ] **Japanese (`ja`)** Type “安全第一。標識を確認してください。” using an IME. Check that candidates appear by the caret and no wrapped line starts with “。”.
- [ ] **Thai (`th`)** Type “กรุณาตรวจสอบความปลอดภัยก่อนเริ่มงาน”. Check wrapping without spaces, double-click selection and word jumps.
- [ ] **Publish** each version, review font warnings and serve the published files over HTTP. Open each launch page in a browser, ideally on a device without the author's fallback fonts. Compare glyphs and line breaks with Preview. Look for missing boxes, detached marks and broken joins.
- [ ] **Browser controls** Check that the page keeps the expected `lang` and `dir` after startup. In Arabic, open the menu on the right, seek from the right edge to the start and use Right Arrow for Next. Confirm the other three versions keep left-to-right controls.
