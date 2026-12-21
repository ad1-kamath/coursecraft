//! Line breaking for course text in every script (M104 s3).
//!
//! Egui's text layout asks a [`LineBreaker`] where a row may end. The default
//! [`SimpleLineBreaker`] only knows spaces, a few CJK rules, and small
//! penalties after `-` and ASCII punctuation, so Thai text (which is written
//! without spaces between words) could only break between grapheme clusters.
//! [`CourseLineBreaker`] uses UAX #14 line breaking from `craft-text` for
//! scripts that need it — dictionary word breaking for Thai, Lao, Khmer and
//! Burmese, kinsoku rules for Japanese and Chinese, and word-by-word setting
//! for Korean — while plain Latin paragraphs keep the old breaker's breaks
//! exactly, so no existing course re-wraps.
//!
//! Emergency breaks need no work here: when a word is wider than the row and
//! offers no break, egui's layout already breaks it between grapheme
//! clusters (never inside a cluster), which is what
//! `craft_text::segment::emergency_breaks` computes. The tests in
//! `m104_s3_tests` pin that behaviour down for Hindi conjuncts.

use std::sync::Arc;

use egui::epaint::text::{LineBreak, LineBreakKind, LineBreaker, SimpleLineBreaker};

/// The shared line breaker installed by [`crate::install_fonts`].
///
/// Stateless; install one `Arc` per context with [`course_line_breaker`]
/// (or call [`crate::install_line_breaker`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct CourseLineBreaker;

/// A fresh shared [`CourseLineBreaker`] for [`egui::Context::set_line_breaker`].
///
/// Other CourseCraft crates use this (or [`crate::install_line_breaker`])
/// instead of depending on `craft-text` themselves.
#[must_use]
pub fn course_line_breaker() -> Arc<dyn LineBreaker> {
    Arc::new(CourseLineBreaker)
}

impl LineBreaker for CourseLineBreaker {
    fn line_breaks(&self, text: &str, language: Option<&str>, out: &mut Vec<LineBreak>) {
        if text.is_empty() {
            return;
        }
        if !needs_craft_line_breaks(text) {
            // Plain space-separated text (Latin and the European scripts that
            // break the same way): the old breaker's breaks and penalties,
            // unchanged, so existing courses wrap exactly as before. UAX #14
            // would, for example, break after `-` and `/` in a URL at
            // penalty 0 instead of 1 and 2, and would not break after `:`.
            SimpleLineBreaker.line_breaks(text, language, out);
            return;
        }
        let options = craft_text::segment::Options::for_language(language);
        // Grapheme-cluster boundaries: a soft break must never fall inside a
        // cluster (before a combining mark, ZWJ or variation selector).
        let grapheme_boundaries = crate::text_layout::grapheme_boundaries(text);
        let on_grapheme_boundary =
            |offset: usize| grapheme_boundaries.binary_search(&offset).is_ok();
        let mut merged: Vec<LineBreak> = Vec::new();
        let mut craft_offsets: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for brk in craft_text::segment::line_breaks(text, &options) {
            // Hard breaks are paragraph structure (after a newline character
            // or at the end of the text); soft breaks are kept only on
            // grapheme-cluster boundaries.
            if brk.mandatory || on_grapheme_boundary(brk.offset) {
                craft_offsets.insert(brk.offset);
                if brk.mandatory {
                    merged.push(LineBreak::hard(brk.offset));
                } else {
                    merged.push(LineBreak::soft(brk.offset));
                }
            }
        }
        // Keep the old breaker's fallbacks at their small penalties — after a
        // `-` (1) and after other ASCII punctuation such as in URLs (2) —
        // only where UAX #14 (the craft-text list above) also allows a break,
        // the offset is a grapheme-cluster boundary, and the break is not
        // after an opening bracket. The old breaker offers a penalty break
        // after every ASCII punctuation character, including after `(`,
        // `[` and `{` and between a punctuation mark and a following
        // combining mark; UAX #14 and the kinsoku rules forbid those, so
        // they must not be re-added. The penalty-0 breaks are not re-added
        // either: for East Asian text they would reintroduce breaks the
        // kinsoku rules just removed.
        let mut simple = Vec::new();
        SimpleLineBreaker.line_breaks(text, language, &mut simple);
        for brk in simple {
            if let LineBreakKind::Soft { penalty: 1 | 2 } = brk.kind
                && craft_offsets.contains(&brk.offset)
                && on_grapheme_boundary(brk.offset)
                && !ends_with_opening_bracket(text, brk.offset)
            {
                merged.push(brk);
            }
        }
        // One list, in order, with no duplicate offsets: where the simple
        // fallback repeats a craft-text break, the stable sort keeps the
        // craft-text break (penalty 0, or hard) first and the duplicate
        // copy is dropped.
        merged.sort_by_key(|brk| brk.offset);
        merged.dedup_by_key(|brk| brk.offset);
        out.extend(merged);
    }
}

/// Whether the character just before byte `offset` in `text` is an opening
/// bracket, after which UAX #14 (LB14) forbids a line break.
fn ends_with_opening_bracket(text: &str, offset: usize) -> bool {
    text.get(..offset)
        .and_then(|prefix| prefix.chars().next_back())
        .is_some_and(|c| matches!(c, '(' | '[' | '{' | '（' | '［' | '｛'))
}

/// Whether `text` contains a character from a script whose line breaking the
/// simple breaker does not know: right-to-left scripts (Hebrew, Arabic and
/// Persian/Urdu in the Arabic block), the Indic and other Brahmic scripts,
/// Thai/Lao/Khmer/Burmese, Tibetan and Mongolian, and the East Asian scripts
/// (Han, kana, Hangul and their punctuation). Everything else — Latin,
/// Greek, Cyrillic and Armenian letters, digits, punctuation, symbols and
/// emoji — separates words with spaces exactly as the simple breaker
/// expects, and keeps its breaks unchanged.
pub(crate) fn needs_craft_line_breaks(text: &str) -> bool {
    text.chars().any(|c| {
        crate::text_layout::is_han_char(c)
            || matches!(
                c as u32,
                // Hebrew, Arabic (incl. Persian and Urdu), Syriac, Thaana, NKo,
                // Samaritan, Mandaic and the Arabic extensions.
                0x0590..=0x08FF
                // Indic scripts, Tibetan, Myanmar, Thai, Lao, Ethiopic, Georgian,
                // Hangul Jamo, Canadian Aboriginal, Tagalog and Mongolian.
                | 0x0900..=0x18FF
                // Tai Tham, Balinese, Sundanese, Batak, Lepcha and the Ol Chiki.
                | 0x1A00..=0x1CFF
                // CJK radicals, ideographic description, CJK symbols and
                // punctuation, Hiragana, Katakana, Bopomofo, Hangul compatibility
                // jamo, kanbun, enclosed CJK and CJK strokes/compatibility.
                | 0x2E80..=0x33FF
                // CJK Unified Ideographs extensions and the main block.
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                // Saurashtra, Kayah Li, Javanese, Cham, Tai Viet, Meetei Mayek,
                // Hangul Jamo Extended-A.
                | 0xA880..=0xABFF
                // Hangul Syllables.
                | 0xAC00..=0xD7FF
                // Compatibility ideographs and CJK compatibility forms.
                | 0xF900..=0xFAFF
                | 0xFE30..=0xFE6F
                // Hebrew and Arabic presentation forms.
                | 0xFB1D..=0xFDFF
                | 0xFE70..=0xFEFF
                // Fullwidth and halfwidth forms (、。！？, halfwidth kana, …).
                | 0xFF00..=0xFFEF
                // Supplementary ideographs (Extensions B and beyond, compatibility).
                | 0x20000..=0x2FA1F
            )
    })
}
