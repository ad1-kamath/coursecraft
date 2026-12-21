# M106 Break-it Hunt Fixes Report

**Milestone** M106 is done, reviewed and gated, pending release with M104 in CourseCraft 0.18.0.  
**Scope** The [eight planned steps](m106-plan.md) and a ninth step to finish M12 addressed all 34 findings from the [0.18.0 hunt](../bug-hunt/2026-12-21-break-it-0.18.0.md), covering 9 high, 20 medium and 5 low severity bugs.

## What Shipped Per Step

| Step | Hunt bugs | Fixes |
|---|---|---|
| **s1** | H1, H2, H3 | Inline editing splits formatting runs at every paragraph boundary, keeping all lines visible when direction changes. Auto uses the slide's alignment and inner width so Arabic and Hebrew text stays put and bullets sit beside the text. |
| **s2** | M1, M2, M3, M4, M7 | Auto follows Unicode UAX #9, skipping isolates, recognizing direction marks and inheriting the previous base direction for neutral paragraphs. RTL first-line indents start at the right edge. Column fitting and Shrink account for overflow on the left. |
| **s3** | M5, M6 | The multilingual line breaker filters punctuation breaks through UAX #14 and grapheme boundaries. Wrapping keeps opening parentheses with the following text and combining marks with their base. |
| **s4** | H4, H5, M8, M9, M10, M11, L1 | Escape restores the pre-composition caret and selection while keeping text committed in the same frame. Word deletion uses dictionary boundaries for Thai, Lao, Khmer and Burmese. Motion follows the local run direction and handles Japanese script changes, combining marks and Latin spaces. Switching slides clears a rejected over-limit edit. |
| **s5** | H6 | The installed-font scan indexes coverage once per collection and reuses ranked face lists. Publishing looks up each distinct uncovered character once. Probing a face no longer retains its font file in memory. |
| **s6** | H7, M12, M13, M14, M17, L2 | Validation and publishing check each run against its actual font chain, including project font bytes. Same-name faces remain distinct. Publishing warns about missing glyphs even without a provider. An interim fix kept fonts with layout tables whole for spacing up to 8 MiB. Step s9 removed that cutoff. |
| **s7** | H8, M15, M16, M18, L3, L4 | Layout and published HTML accept valid tags through 64 characters. Explicit scripts govern direction, so `fa-Latn` stays LTR. PowerPoint `rtl="0"` imports as LTR. XLIFF export and apply use XML-safe source text, and export names and rejects units above 256 KiB. Validation checks player string overrides for missing glyphs. |
| **s8** | H9, M19, M20, L5 | A stroke band keeps horizontal and vertical lines visible at zero height or width. Callout leaders clip at the box edge and preserve external tips. Pie text fits the adjusted sweep, and rounded or snipped corners move the text insets. |
| **s9** | M12 (completed) | Publishing uses `skera` to subset author and fallback fonts while preserving positioning, substitutions and the glyphs they reach. It includes capitals, small caps and predictable runtime values. It keeps whole faces for arbitrary text, SVG or shared sources, legacy kerning and failed subsets. |

## Test Coverage

All 34 tests ignored for M106 in `base-check.log` were re-enabled. The final gate passed all 35 `hunt0180_*` tests, including the existing player chrome sweep, and 39 tests named `m106_s*`. The table also covers review regressions under other names.

| Step | Re-enabled | Hunt coverage | Additional regression coverage |
|---|---:|---|---|
| **s1** | 7 | Multiline editing, direction changes, Auto RTL alignment and bullets | Centred, right-aligned and justified paragraphs, aligned markers, mixed Auto indents and unwrapped buttons |
| **s2** | 5 | Indents, neutral numbers, isolates, direction marks and column overflow | Inline inheritance and decorations ending before a later column |
| **s3** | 2 | Opening parentheses and combining marks | Sorted, unique legal breaks and supplementary Han |
| **s4** | 7 | IME cancellation, Thai deletion and motion, Japanese deletion, combining marks, slide switches and mixed-script spaces | Same-frame commits, forward deletion, Japanese middle dots, fullwidth digits and word jumps |
| **s5** | 0 | New tests for many distinct characters, retained font bytes and lookup counts | Cold and warm lookups both reach face 401 |
| **s6** | 4 | Same-name fallback, duplicate faces, kerning and missing glyphs | Embedded coverage, matching CLI and publish warnings, unrelated faces, absent providers and large fonts |
| **s7** | 5 | Long tags, Latin script in layout and HTML, PowerPoint LTR and invalid XML characters | Extended language subtags, sanitized source matching, oversized units and player overrides |
| **s8** | 4 | Horizontal line, internal tail, adjusted pie and rounded rectangle | Vertical line, bent leaders, edge overlaps, wedge containment and maximum corner adjustments |
| **s9** | 0 | M12 subset kerning assertion restored | Ligatures, Arabic joining, Hindi shaping, legacy kerning, capitals, runtime changes, SVG pixels, existing font media, malformed fonts, package size and deterministic output |

The 12 new `m106_s9_*` tests include comparisons of mapped glyph IDs and advances between full and subset fonts for Latin, Hindi and Arabic. The M12 hunt test once again checks GPOS on the subset itself.

## Driver Gates and Perf

Results come from `target/m106/` in the parent checkout.

- **Step checks** passed on the first attempt for all nine steps. Each review led to fixes and regression tests before its gate, covering seven findings in s1–s4, ten in s5–s8 and six in s9.
- **First full gate** (`g1`, after s4) passed on attempt one with 9,241 passed, 0 failed and 51 ignored across 112 suites.
- **Second full gate** (`g2`, after s8) passed on attempt one with 9,271 passed, 0 failed and 38 ignored across 112 suites.
- **Final full gate** (`g3`, after s9) passed `cargo xtask ci` on attempt one with **9,283 passed, 0 failed and 38 ignored** across 112 suites. Formatting, strict all-target Clippy, layers, story catalog and model checks (615 elements in 12 modules), and the 22-crate wasm check passed.
- **Web player** (`p1` and `p2`) passed `cargo xtask build-player` after s8 and s9. Both builds measured 11,958,321 B raw (11.40 MiB) and 4,661,580 B gzip (4.45 MiB).
- **Release editor performance** (`perf1`, after s8) passed all 13 tests in 1.51 s with 0 failed and 0 ignored.

### Measured Performance

Timings are in milliseconds from `target/m106/perf.log`. All measured stages with printed budgets met them. The edit benchmark reports its worst sample. The log contains no CLI validation or publishing times for H6.

| Stage | Budget | Median or single | p95 or worst |
|---|---:|---:|---:|
| check spelling, open | 250 | 22.81 | — |
| check spelling, ignore step (20 issues) | 33 | 0.29 | 0.39 |
| idle | 16 | 0.29 | 0.33 |
| select slide 150 | 33 | 0.46 | 0.57 |
| scroll slide list | 33 | 0.23 | 0.24 |
| typing in a text field | 33 | 0.35 | 0.37 |
| first frame | 500 | 5.47 | — |
| insert interaction + undo (8 kinds) | 100 | 0.92 | 1.22 |
| low-end lite 300 slides (media 4.4 MiB, undo 0.0 KiB) | 33 | 7.54 | 23.38 |
| command search 300x50 | 16 | 1.02 | 1.52 |
| hover preview 300 slides | 16 | 0.34 | 0.42 |
| preview_closed_panels | 16 | 0.05 | 0.05 |
| edit_200_slides | — | 0.60 | 0.77 worst |
| type on canvas with spell check | 33 | 0.49 | 0.52 |
| undo / redo move (30 cycles) | 33 | 1.72 | 1.86 |
| visit every slide (RSS 300 → 300 MB) | 33 | 0.29 | 0.49 |
| visit every slide, real pictures (RSS 302 → 302 MB, media 0.2 MiB, 1 decoded picture) | 33 | 0.29 | 0.48 |

## Skipped Steps and Open Concerns

- **No skips.** All nine steps completed. There was no `target/m106/SKIPPED` file.
- **Review follow-up.** `target/m106/REVIEW.md` leaves native IME verification to the owner. The explicit RTL button test sets direction on the live paragraph because button labels store no paragraphs.
- **CLI round trip.** During the second review the sandbox blocked the test server from listening and the unrestricted retry was denied. The same `test_cli_editor_round_trip` passed in both `g2-1.log` and `g3-1.log`.
- **Font spacing.** The s9 review closed all six findings. The automated shaping comparisons cover Latin, Hindi and Arabic. Japanese spacing still needs a visual check with a Japanese font.

## Owner's Manual Checklist

- [ ] **H1–H3** Double-click a multi-paragraph Arabic list and a centred multiline box. Change direction while editing. Check that every line remains visible and bullets stay beside the text.
- [ ] **H4** With a native Japanese IME, compose in the middle of existing text, press Escape and type `X`. Check that it inserts at the original caret without replacing surrounding characters.
- [ ] **H5, M8** Press Option+Backspace in Thai and Japanese. Check that one word or segment disappears and the rest of the sentence remains.
- [ ] **H6, H7, M12** Time validation and publishing of `examples/languages-japanese/course.json` in release mode. Compare Japanese punctuation spacing and line breaks in the player with the editor. Check any font warnings.
- [ ] **H8, H9** Publish with `ar-abcdefgh-abcdefgh-abcdefgh-abcdefgh` and a zero-height horizontal line. Check the page retains the tag, the controls mirror and the line is visible.
