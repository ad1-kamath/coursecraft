# M104 plan: Languages and scripts

Owner approved on 2026-12-20: add `craft-text` (line breaking) and `subsetter` (publish-time font subsetting); use installed fonts on desktop and embed only the glyphs a course uses. Spell check for other languages comes later. The editor's own menus stay left to right.

Steps (implementer: Muse Ember 1.1, high; batch review after s5 and after s9; full gate after each batch; player build, perf tests and report at the end):

- s1: Course language reaches every text layout, and the published page says its language and direction
- s2: Paragraph direction (Auto / Left to right / Right to left) with mirrored bullets and indents
- s3: Line breaking for every script (craft-text)
- s4: Installed fonts by character coverage (desktop editor)
- s5: Publish embeds the fallback fonts, subset to the glyphs the course uses
- s6: Editing in every script
- s7: Warnings, translation files and PowerPoint import
- s8: Player controls for right-to-left courses
- s9: Sample courses and a mixed-script check

## Shared rules

- **No regressions for existing courses.** Left-to-right Latin text must lay out exactly as before (same line breaks, same positions). Existing golden/snapshot tests must keep passing unchanged; if one changes, stop and explain why in your summary instead of updating it.
- New course fields are optional, `skip_serializing_if` default, so old `course.json` files load and save byte-identical. Update `docs/spec/course-model.md` for every new field.
- Editing goes through `coursecraft-engine` commands, one undo step per user action. Play-time behaviour only in `coursecraft-logic`; if play-time behaviour changes, update `docs/spec/triggers.md`.
- Editor UI follows `docs/ui/`: a new or wired control updates `docs/ui/ribbon.md` (or `contextual-tabs.md`) and `docs/ui/feature-parity.md` with its summary counts. Every user-facing string through `tl!`, sentence case, plain words.
- **Never change an existing keyboard shortcut.**
- Library crates (L0–L5: course, logic, engine, render, media, format, publish …) must still build for `wasm32-unknown-unknown`: no `std::fs`, threads or system font scanning outside `#[cfg(not(target_arch = "wasm32"))]`.
- Tests: name new tests `m104_<step>_<what>`. Use short real strings in each script (e.g. Arabic "مرحبا بالعالم", Hebrew "שלום עולם", Hindi "नमस्ते दुनिया", Japanese "こんにちは世界。", Chinese "你好，世界。", Korean "안녕하세요 세계", Thai "สวัสดีชาวโลก"). Tests must not depend on fonts installed on this Mac; where a test needs glyphs, embed a small test font only if one is already in the repo, otherwise test the layout inputs (job.direction, job.language, break offsets) rather than pixels.
- Add one line per user-visible change under `## Unreleased` › `### New` in `CHANGELOG.md` (create the section if missing), in plain words describing what the author now sees.
- Small, focused changes. Don't refactor unrelated code.

## Step s1: Course language reaches every text layout, and the published page says its language and direction

Crates to check: `coursecraft-render`, `coursecraft-course`. The player app (`apps/coursecraft-player`) is wasm-only: edit it carefully, the full gate builds it later.

1. **Language into layout.** Add to `crates/render/src/text_layout.rs` a context-scoped text language, e.g. `pub fn set_text_language(ctx: &Context, language: Option<&str>)` stored in `ctx.data` (like the other `coursecraft-*` keys in `font.rs`), and a getter. Every `LayoutJob` CourseCraft builds for course text (the paragraph job and its shadow job, list markers, `inline_edit_layout_job_with_wrap`, and the jobs in `crates/render/src/paint/*` for controls, charts/tables and effects) sets `job.language` from it. Normalise the tag: trim, at most 35 ASCII chars of `[A-Za-z0-9-_]`, otherwise `None` (hostile input). Include the language in any text-layout cache key so changing it re-lays text.
2. **Who sets it.** Wherever a course is rendered (the editor canvas and preview in `coursecraft-ui-egui`, the player in `apps/coursecraft-player`, the offscreen renderer in `crates/render/src/offscreen.rs` used for thumbnails/exports), call `set_text_language` with `course.language` before drawing. Find the one place per host where the course is installed (e.g. next to `install_course_fonts`) rather than sprinkling calls.
3. **Published page.** In `apps/coursecraft-player/src/a11y.rs` the `<html lang>` is set from the course language (line ~320) and defaults to `en` (~162). Also set `<html dir="rtl">` when the course language is right to left (reuse `coursecraft_logic::...::language_is_right_to_left` or the same rule; don't duplicate the language list, expose it if needed), else `dir="ltr"`. In the publish step that writes `index.html`, if the HTML template is filled server-side (check `crates/publish`), write the same `lang`/`dir` into the static `<html>` tag too so the page is right before the script runs.
4. **Direction stays Auto.** Leave `job.direction` at its default (`Auto`) in this step; per-paragraph direction comes in s2.

Tests (`m104_s1_*`): the paragraph job and inline-edit job carry the language set on the context; a hostile tag (`"../../x"`, 500 chars, control characters) gives `None`; a Latin paragraph lays out identically with and without a language; `dir` is `rtl` for `ar`, `he-IL`, `fa`, `ur` and `ltr` for `en`, `ja`, `hi`.

## Step s2: Paragraph direction (Auto / Left to right / Right to left) with mirrored bullets and indents

Crates to check: `coursecraft-course`, `coursecraft-engine`, `coursecraft-render`, `coursecraft-ui-egui`.

1. **Model.** Add `direction: ParagraphDirection` to `Paragraph` (`crates/course/src/model/objects.rs`), enum `Auto` (default, omitted from JSON), `Ltr`, `Rtl`, serde `"auto" | "ltr" | "rtl"`. Document it in `docs/spec/course-model.md`.
2. **Engine.** A command to set paragraph direction on the selected paragraphs of a text object (follow how the existing paragraph commands such as alignment or line spacing are built, including the inline-edit selection case), one undo step. List it in `coursecraft-cli commands` output if commands are listed automatically; otherwise follow the add-a-command checklist in `docs/contributing.md`.
3. **Layout.** In `text_layout.rs` map the paragraph's direction to `job.direction` (`Auto` → `TextDirection::Auto`, which takes the direction of the first strong character). Resolve each paragraph's effective direction once (for `Auto`: the first strong character via `unicode_bidi`'s or egui's helper; empty paragraph inherits the previous one) and, for a right-to-left paragraph:
   - Alignment: the box/paragraph alignment `Left` means *start* (right edge for RTL) and `Right` means *end*, like Word and PowerPoint do; use `job.halign_min_is_start` if it fits, otherwise mirror `halign` yourself. `Center` and `Justify` unchanged (justified RTL lines are flush right on the last line).
   - Indents and list markers mirror: `margin_left`/indent/hanging values apply from the right edge, and the bullet or number sits on the right of the text (the marker job near line 2089 is hard-coded `halign: RIGHT`; it must be placed at the right side with the gap mirrored). Numbers keep their digits ("1." stays readable).
   - Left-to-right paragraphs: no change at all.
4. **UI.** Home › Paragraph group and the Format/Text inspector get a direction control (three choices: "Auto", "Left to right", "Right to left") dispatching the engine command. Check `docs/ui/ribbon.md` for an existing planned row (it may be drawn disabled already); wire it, or add the row. Update `docs/ui/feature-parity.md` and its counts.
5. Selection highlights and the caret in inline editing must still line up with the glyphs for RTL paragraphs (egui's galley handles bidi; make sure CourseCraft's own highlight/underline/backdrop code in `text_layout.rs` uses the galley's glyph positions and not assumptions that x grows with the character index).

Tests (`m104_s2_*`): JSON round trip with and without the field (old files unchanged); the command sets and undoes direction; an Arabic paragraph with `Auto` gets RTL, a Latin one LTR; an RTL bulleted paragraph places its marker to the right of the text and the text's right edge at the right inset minus the indent; LTR bulleted layout positions unchanged from before (compare against values computed before your change); underline/highlight rects of an RTL run sit over its glyphs.

## Step s3: Line breaking for every script (craft-text)

Crates to check: `coursecraft-render`, `coursecraft-ui-egui`.

1. Implement egui's `LineBreaker` trait (`epaint::text::LineBreaker`, see `crates/epaint/src/text/line_break.rs` in the egui fork checkout) in `coursecraft-render` with `craft_text::segment::line_breaks(text, &Options::for_language(language))`: map each `Break { offset, mandatory }` to `LineBreak::hard` / `LineBreak::soft`. Keep the default breaker's small penalties for breaking after `-` and after ASCII punctuation in URLs (penalty 1 and 2) so English wrapping does not change; if UAX #14 offers breaks the old breaker didn't (or the other way round) for plain English/Latin text, prefer the old behaviour for Latin-only paragraphs so no existing course re-wraps. Write a test that wraps a set of typical English/French/German paragraphs (with hyphens, URLs, numbers, brackets, quotes) at several widths and asserts identical row breaks with the old and new breakers.
2. Install it with `Fonts::set_line_breaker` (or the egui-context equivalent the fork exposes) in `install_fonts` in `crates/render/src/font.rs`, so the editor, preview, offscreen renderer and web player all use it. It must work on wasm (craft-text's `lstm` feature is on for that reason).
3. Emergency breaks: a single word wider than the box still breaks between grapheme clusters (never inside a cluster, never between a letter and its combining marks). Check egui already does this; if not, use `craft_text::segment::emergency_breaks`.

Tests (`m104_s3_*`): Thai "สวัสดีชาวโลกนี่คือการทดสอบการตัดคำ" wraps at word boundaries (break offsets are a subset of ICU word breaks, never mid-cluster); Japanese "こんにちは、世界。" never starts a row with "、" or "。"; Korean with language `ko` breaks only at spaces; Hindi never splits a conjunct (e.g. "क्षत्रिय") across rows; the English no-regression test above.

## Step s4: Installed fonts by character coverage (desktop editor)

Crates to check: `coursecraft-media`, `coursecraft-render`, `coursecraft-ui-egui`.

Today a character Inter and the symbol fonts can't draw shows as an empty box unless the author picked a font family that has it. Make the desktop editor find an installed font that covers it, automatically, like an office app does.

1. In `coursecraft_media::system_fonts::SystemFontIndex` (desktop only, `#[cfg(not(target_arch = "wasm32"))]`) add lookup by coverage: `fn face_covering(&self, ch: char, prefer: Option<&str>) -> Option<&SystemFontFace>` (and/or a batch version for a whole string). Read each candidate's cmap with `skrifa` (already a dependency) lazily and cache the result per face; never read every font file at startup. Prefer, in order: a face of the requested family if it covers the char; well-known script fonts by name per script (e.g. macOS: "Geeza Pro", "Arial Hebrew", "Kohinoor Devanagari", "Hiragino Sans", "PingFang SC", "Apple SD Gothic Neo", "Thonburi"; Windows: "Segoe UI", "Nirmala UI", "Yu Gothic", "Microsoft YaHei", "Malgun Gothic", "Leelawadee UI"; Linux: "Noto Sans <Script>", "Noto Sans CJK"), then any face that covers it, regular weight upright first. Bound the work (a cap on faces probed per lookup, file size cap already used by `load_face_bytes`).
2. In `crates/render/src/font.rs`, when laying out course text, find the characters no font in the current family's fallback chain covers and, on desktop, add the covering installed face to the end of the fallback chain (before Phosphor icons) for the families in use — once per face, bump the font epoch so layout caches refresh, and record which faces were added (publish needs the list in s5). Use `FontTweak::fallback_align` (or the fork's equivalent) so CJK and Indic fallback glyphs sit on the same baseline and size as the main font. The web player (no system fonts) is unchanged in this step.
3. `undrawable_chars` and the validator: on desktop, a character an installed font covers is no longer reported. Add a provider-aware variant rather than changing the wasm-safe one.

Tests (`m104_s4_*`): with a fake index/provider (see the existing mock providers in `font.rs` tests and `font_harness_tests.rs`), a run in "Inter" containing Arabic gets the covering face appended to its fallback chain and the epoch bumps once; asking again doesn't re-probe; a face's cmap is read at most once; hostile/garbage font bytes in the index are skipped without a crash; LTR Latin-only text adds nothing.

## Step s5: Publish embeds the fallback fonts, subset to the glyphs the course uses

Crates to check: `coursecraft-publish`, `coursecraft-render`, `coursecraft-media`, `coursecraft-course`.

The web player has no installed fonts, so a published Arabic or Japanese course must carry its fonts. Embedding whole CJK fonts would add 10–20 MB, so embed only the glyphs used.

1. At publish, collect every character of learner-visible course text (reuse `coursecraft_course::course_strings` and whatever `undrawable_chars` walks; include player chrome strings the course sets, captions, alt text that's drawn, question feedback). For characters that no bundled font and no embedded course font covers, use the installed-font coverage lookup from s4 (through the existing publish font provider in `crates/publish/src/lib.rs` near the auto-embed code at ~1165–1460) to find faces.
2. Subset each such face with `subsetter` to the glyphs for those characters (map chars to glyph ids with `skrifa`'s charmap; include glyph 0). Keep the shaping tables needed for Arabic/Indic joining (subsetter keeps GSUB/GPOS lookups for the kept glyphs as far as it supports; verify Arabic still joins and Devanagari conjuncts still form after subsetting by laying out the subset font in a test). If subsetting fails or a table the script needs is dropped, embed the whole face instead and log a warning (`tl!` text in the publish report), never fail the publish.
3. Respect embedding permissions (OS/2 fsType) exactly as the existing auto-embed does; a restricted font is reported, not embedded.
4. Register the embedded subsets in the published course as fallback faces (not as a font family the author picked): add an optional field (e.g. `fallback: true` on the embedded font entry, documented in `docs/spec/course-model.md`) so the player installs them after Inter in the Proportional fallback chain, in the same order as on desktop. `install_course_fonts` in `font.rs` handles that field for both desktop and web.
5. Also subset the author's own embedded course fonts? No: out of scope, leave them whole.

Tests (`m104_s5_*`): publishing a course with Arabic and Japanese text using a fake provider that returns a real font file from the repo test fixtures (if none covers these scripts, build the test around a Latin font with a few chars and assert the subset contains exactly those glyphs + notdef and is smaller); a restricted font isn't embedded; a corrupt font falls back without failing; the published course JSON lists the fallback faces; installing it puts them after Inter; a course with only Latin text publishes byte-identical to before.

## Step s6: Editing in every script

Crates to check: `coursecraft-ui-egui`, `coursecraft-render`.

Inline text editing (`crates/ui-egui/src/canvas/inline_edit.rs` and the render helpers it calls) must work with right-to-left, mixed-direction, Indic, CJK and Thai text.

1. Caret and selection: arrow keys move visually in RTL runs (egui's visual cursor), Shift+arrows extend, Home/End go to the visual start/end of the row; the selection highlight painted by CourseCraft covers exactly the selected glyphs in mixed text (e.g. "Hello مرحبا world").
2. IME: typing Japanese/Chinese/Korean through the OS input method shows the preedit text in place and the candidate window next to the caret (check egui's `ImeOutput`/`IMEOutput` rect is set from the caret position in screen coordinates for the inline editor; set it if missing).
3. Word moves and double-click: Ctrl/Option+arrows and double-click select words using `craft_text`'s word data for Thai/Lao/Khmer (word breaks from `craft_text::segment` are line breaks; use them as word boundaries where egui's own word logic would select a whole Thai sentence) and grapheme clusters everywhere; Backspace deletes one grapheme in Latin/CJK, and in Indic and Arabic follows the platform convention (Backspace removes the last code point of a cluster so a vowel sign can be retyped — check what egui does and keep it if sane).
4. Limits: the existing per-run/paragraph byte limits (4,096-byte and similar caps) are byte-based; make sure the editor never cuts inside a UTF-8 character or a grapheme cluster when it enforces them, and that the warning text counts characters, not bytes.
5. Never change an existing shortcut. If a key needs new behaviour only in RTL text, it is the same key doing the visually natural thing, not a new binding.

Tests (`m104_s6_*`): in an RTL paragraph, Right arrow moves the caret one grapheme visually right; selecting the Arabic word in "Hello مرحبا world" highlights rects over those glyphs only; enforcing the byte limit on a string of 4-byte emoji and Hindi conjuncts never produces invalid UTF-8 or a split cluster; the IME rect is inside the text box.

## Step s7: Warnings, translation files and PowerPoint import

Crates to check: `coursecraft-course`, `coursecraft-format`, `coursecraft-pptx`, `coursecraft-render`.

1. **Validator.** Remove the "right-to-left and complex shaping are not supported" warning (`script_unsupported` in `crates/course/src/model/types.rs`, `slide_has_unsupported_script` in `crates/course/src/validate/slides.rs` and their callers). Replace it with a warning only for characters no available font can draw: on the CLI/editor that's the provider-aware check from s4; in the plain validator (no fonts available) say nothing rather than a false alarm. Update the validator docs and any test that asserted the old warning (say which in your summary).
2. **XLIFF.** In `crates/format/src/xliff.rs`: export writes the course language as `srcLang`/`source-language`; import accepts targets in Arabic, Hebrew, Hindi, Japanese, Chinese, Korean and Thai and keeps the text byte-for-byte (no normalisation that breaks combining marks; NFC only if the existing code already does it); an imported translation into an RTL language sets `Course.language` if the user chose "update course language" (only if such an option exists; otherwise leave the language alone and note it). Round-trip test per script.
3. **PowerPoint import.** In `crates/pptx`: read `rtl="1"` on `a:pPr` into the paragraph direction from s2, and `lang` on `a:rPr`/`a:endParaRPr` (most common value) into a course language suggestion only when the course has none. `algn="r"` on an RTL paragraph means start alignment; map it consistently with s2.

Tests (`m104_s7_*`): a course with Arabic text validates with no script warning; XLIFF round trip per script is lossless; a pptx fixture (build it in the test from XML, as the existing pptx tests do) with an `rtl="1"` paragraph imports as `ParagraphDirection::Rtl`.

## Step s8: Player controls for right-to-left courses

Crates to check: `coursecraft-render`, `coursecraft-logic`, `coursecraft-player` (wasm: rely on `cargo test -p coursecraft-render -j 4`; do not run trunk).

When `Player.RightToLeft` is true (course language is right to left), the learner-facing player chrome mirrors, like it does in commercial players and on RTL websites:
1. The player frame/chrome (`crates/render/src/chrome.rs`, `player_frame*`, `video_controls.rs`, `drawer.rs`, the menu/sidebar): the sidebar/menu moves to the right, Prev/Next swap sides and their arrow icons flip, the seek bar fills from right to left, dialogs and the transcript/notes panels align their text to the right. Media timelines in videos keep a right-to-left seek bar too.
2. Built-in player strings are already translated by language elsewhere (check); make sure their layout uses the s1 language and RTL direction.
3. Keyboard: the arrow keys in the player keep their meaning (Right = next slide stays as documented in `docs/spec/triggers.md`); do NOT swap keys. Only the visual layout mirrors.
4. Document the mirroring in `docs/spec/triggers.md` (player section) since learners see it.
5. LTR courses: pixel-identical chrome to before (existing chrome snapshot tests must not change).

Tests (`m104_s8_*`): with `Player.RightToLeft` true, the menu rect is on the right half, Next is left of Prev, the seek bar's filled part starts at its right edge; false gives the old layout.

## Step s9: Sample courses and a mixed-script check

Crates to check: `coursecraft-course`, `coursecraft-render`, `coursecraft-cli`.

1. Add three small sample courses under `examples/` in the same format as `examples/hello-course`: `languages-arabic` (language `ar`, RTL paragraphs, a bulleted list, a button, a multiple-choice question with feedback), `languages-hindi` (`hi`, Devanagari with conjuncts and a numbered list) and `languages-japanese` (`ja`, long paragraph that wraps with kinsoku, a text-entry question). Write the text yourself (simple, correct sentences about a safety-training topic); no copied material. Each must pass `coursecraft-cli validate` with no warnings and `simulate` with a pass inputs file like the hello-course one.
2. A test that loads each sample, lays out every text object with the offscreen renderer (no installed fonts needed: assert layout inputs and that no text overflows its box given the egui fallback metrics), and checks paragraph directions and languages.
3. A mixed-script stress test: one text box with Latin, Arabic numbers, Hebrew, Hindi, CJK, Thai and emoji in one paragraph, edited through the engine (insert, delete, change direction, undo/redo 20 times) without panics and with the course JSON round-tripping.
4. List the samples in `docs/recipes/translate-and-check.md` (one short section) and in `examples/README.md` if it exists.
