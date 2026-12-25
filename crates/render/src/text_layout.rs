//! Paragraph layout for slide text.
//!
//! One function lays out bullets, numbering, indents, line spacing, spacing
//! before and after, links and shrink-to-fit text. The renderer, the hit
//! regions and the tests all use it, so a bullet in the canvas is the same
//! bullet in preview and in the published player.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use coursecraft_course::{
    Align, Autofit, Link, ListKind, NumberScheme, Paragraph, ParagraphDirection, VAlign,
};
use egui::epaint::text::{LayoutJob, TextDirection as JobDirection, TextFormat, TextWrapping};
use egui::{Color32, Context, Pos2, Rect, Stroke, pos2};

use crate::compose::ResolvedTextRun;
use crate::compose::{DrawItem, ResolvedLinkRect, Visual, validate_frame};

/// Default maximum number of cached text layouts per [`egui::Context`].
pub const DEFAULT_TEXT_LAYOUT_CACHE_MAX: usize = 256;

const TEXT_LAYOUT_CACHE_ID: &str = "coursecraft-text-layout-cache";

/// `ctx.data` key holding the normalised course text language (`Option<String>`),
/// set from `Course::language` by [`set_text_language`].
const TEXT_LANGUAGE_ID: &str = "coursecraft-text-language";

/// Set the course text language used for every [`LayoutJob`] built on `ctx`.
///
/// The tag is normalised with
/// [`coursecraft_course::normalize_language_tag`]; a hostile or over-long tag
/// becomes `None` (unknown language), so layout falls back to its previous
/// behaviour. Setting the value already stored is a no-op.
pub fn set_text_language(ctx: &Context, language: Option<&str>) {
    let normalized = language.and_then(coursecraft_course::normalize_language_tag);
    let id = egui::Id::unique(TEXT_LANGUAGE_ID);
    let unchanged =
        ctx.data(|data| data.get_temp::<Option<String>>(id).as_ref() == Some(&normalized));
    if unchanged {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(id, normalized));
}

/// The course text language stored on `ctx` by [`set_text_language`], if any.
#[must_use]
pub fn text_language(ctx: &Context) -> Option<String> {
    ctx.data(|data| {
        data.get_temp::<Option<String>>(egui::Id::unique(TEXT_LANGUAGE_ID))
            .flatten()
    })
}

pub(crate) fn apply_text_language(ctx: &Context, job: &mut LayoutJob) {
    job.language = text_language(ctx);
}

/// Lay out `text` like [`egui::Painter::layout`], carrying the course text
/// language from `painter`'s context (see [`set_text_language`]).
#[must_use]
pub fn layout_with_text_language(
    painter: &egui::Painter,
    text: String,
    font_id: egui::FontId,
    color: Color32,
    wrap_width: f32,
) -> Arc<egui::Galley> {
    crate::font::ensure_family_coverage(painter.ctx(), &font_id.family, &text);
    let mut job = LayoutJob::simple(text, font_id, color, wrap_width);
    apply_text_language(painter.ctx(), &mut job);
    painter.layout_job(job)
}

/// Like [`layout_with_text_language`], with an explicit paragraph direction
/// for built-in player chrome text: `rtl` lays the text out right to left
/// (used when the course language is right to left), otherwise the direction
/// follows the text itself, exactly as before.
#[must_use]
pub fn layout_with_text_language_rtl(
    painter: &egui::Painter,
    text: String,
    font_id: egui::FontId,
    color: Color32,
    wrap_width: f32,
    rtl: bool,
) -> Arc<egui::Galley> {
    crate::font::ensure_family_coverage(painter.ctx(), &font_id.family, &text);
    let mut job = LayoutJob::simple(text, font_id, color, wrap_width);
    apply_text_language(painter.ctx(), &mut job);
    if rtl {
        job.direction = JobDirection::RightToLeft;
    }
    painter.layout_job(job)
}

fn f32_bits(v: f32) -> u32 {
    if v.is_nan() {
        f32::NAN.to_bits()
    } else if v == 0.0 {
        0.0_f32.to_bits()
    } else {
        v.to_bits()
    }
}

fn quantize_dim_4(v: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    (v * 4.0).clamp(0.0, i32::MAX as f32).round() as i32
}

fn align_tag(align: Align) -> u8 {
    match align {
        Align::Left => 0,
        Align::Center => 1,
        Align::Right => 2,
        Align::Justify => 3,
    }
}

fn valign_tag(valign: VAlign) -> u8 {
    match valign {
        VAlign::Top => 0,
        VAlign::Middle => 1,
        VAlign::Bottom => 2,
    }
}

fn autofit_tag(autofit: Autofit) -> u8 {
    match autofit {
        Autofit::None | Autofit::Grow => 0,
        Autofit::Shrink => 1,
    }
}

fn baseline_tag(baseline: coursecraft_course::Baseline) -> u8 {
    match baseline {
        coursecraft_course::Baseline::Normal => 0,
        coursecraft_course::Baseline::Superscript => 1,
        coursecraft_course::Baseline::Subscript => 2,
    }
}

fn paragraph_direction_tag(direction: ParagraphDirection) -> u8 {
    match direction {
        ParagraphDirection::Auto => 0,
        ParagraphDirection::Ltr => 1,
        ParagraphDirection::Rtl => 2,
    }
}

/// Map a paragraph's reading direction to the egui job direction. `Auto`
/// stays `Auto`, so egui takes the direction of the first strong character.
fn job_direction(direction: ParagraphDirection) -> JobDirection {
    match direction {
        ParagraphDirection::Auto => JobDirection::Auto,
        ParagraphDirection::Ltr => JobDirection::LeftToRight,
        ParagraphDirection::Rtl => JobDirection::RightToLeft,
    }
}

/// `text` with the contents of every bidi isolate removed: characters between
/// an isolate initiator (LRI U+2066, RLI U+2067, FSI U+2068) and its matching
/// PDI (U+2069) are dropped, nested isolates included. An unmatched initiator
/// drops the rest of the paragraph. Borrowed unchanged when there is no
/// isolate initiator. UAX #9 rule P2 looks for the first strong character
/// outside any isolate, so this is the text that decides an `Auto` direction.
fn strip_isolate_contents(text: &str) -> std::borrow::Cow<'_, str> {
    if !text
        .chars()
        .any(|c| matches!(c, '\u{2066}' | '\u{2067}' | '\u{2068}'))
    {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '\u{2066}' | '\u{2067}' | '\u{2068}' => depth = depth.saturating_add(1),
            '\u{2069}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    std::borrow::Cow::Owned(out)
}

/// The one resolver for a paragraph's reading direction. Its `rtl` drives
/// CourseCraft's alignment, indents and markers, and its `job_direction`
/// drives the egui `LayoutJob`, so the two can never disagree.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedParagraphDirection {
    pub(crate) rtl: bool,
    pub(crate) job_direction: JobDirection,
}

/// Resolve a paragraph's direction following UAX #9 rules P2/P3, through
/// `craft-text`'s bidi paragraph resolution (bidi classes L/R/AL, so RLM,
/// ALM and LRM count as the strong characters they are). An explicit choice
/// wins. `Auto` follows the first strong character outside any isolate; when
/// there is one, egui's `Auto` resolves it the same way, so the job stays
/// `Auto`. A paragraph with no strong character (empty, digits or punctuation
/// only) inherits the previous paragraph's direction, and that inherited
/// direction is set on the job explicitly: egui's `Auto` would otherwise fall
/// back to left-to-right for neutral text and disagree with the alignment.
pub(crate) fn resolve_paragraph_direction(
    style: &Paragraph,
    text: &str,
    previous_rtl: bool,
) -> ResolvedParagraphDirection {
    match style.direction {
        ParagraphDirection::Ltr | ParagraphDirection::Rtl => ResolvedParagraphDirection {
            rtl: style.direction == ParagraphDirection::Rtl,
            job_direction: job_direction(style.direction),
        },
        ParagraphDirection::Auto => {
            let stripped = strip_isolate_contents(text);
            let auto_rtl =
                craft_text::bidi::Paragraph::new(&stripped, craft_text::bidi::Direction::Auto)
                    .is_rtl();
            if auto_rtl {
                // The first strong character outside the isolates is
                // right-to-left; egui's Auto resolves it the same way.
                return ResolvedParagraphDirection {
                    rtl: true,
                    job_direction: JobDirection::Auto,
                };
            }
            if !previous_rtl {
                // A left-to-right strong character, or no strong character
                // inheriting left-to-right: egui's Auto agrees either way.
                return ResolvedParagraphDirection {
                    rtl: false,
                    job_direction: JobDirection::Auto,
                };
            }
            // Ambiguous: either an L strong character (the paragraph is
            // left-to-right on its own) or no strong character at all (it
            // inherits the previous right-to-left direction). Appending RLM
            // (U+200F, a strong right-to-left mark) decides it: with no strong
            // character the mark becomes the first strong one and the probe
            // reads right-to-left; an earlier L strong character still wins.
            let mut probe = stripped.into_owned();
            probe.push('\u{200F}');
            if craft_text::bidi::Paragraph::new(&probe, craft_text::bidi::Direction::Auto).is_rtl()
            {
                ResolvedParagraphDirection {
                    rtl: true,
                    job_direction: JobDirection::RightToLeft,
                }
            } else {
                ResolvedParagraphDirection {
                    rtl: false,
                    job_direction: JobDirection::Auto,
                }
            }
        }
    }
}

/// The effective reading direction of one paragraph, from
/// [`resolve_paragraph_direction`].
fn effective_paragraph_rtl(style: &Paragraph, text: &str, previous_rtl: bool) -> bool {
    resolve_paragraph_direction(style, text, previous_rtl).rtl
}

/// Move a right-to-left paragraph's first row in from the right edge by its
/// first-line indent. egui's right-aligned rows discard the first section's
/// `leading_space`, so the indent only narrowed the first line's wrap width;
/// shifting the placed row left restores the indent from the right, the
/// mirror of the left-to-right leading gap. Wrapped justified rows are
/// stretched to fill the width by egui and keep the job's leading space.
fn apply_rtl_first_line_indent(
    galley: &mut Arc<egui::Galley>,
    align: Align,
    rtl: bool,
    wrap: bool,
    first_line: f32,
) {
    if !rtl || !first_line.is_finite() || first_line <= 0.0 {
        return;
    }
    if align == Align::Justify && wrap {
        return;
    }
    if !matches!(align, Align::Left | Align::Justify) {
        return;
    }
    let g = Arc::make_mut(galley);
    let Some(row) = g.rows.first_mut() else {
        return;
    };
    row.pos.x -= first_line;
    let mut rect = Rect::ZERO;
    let mut mesh_bounds = Rect::NOTHING;
    for placed_row in &g.rows {
        rect |= placed_row.rect();
        mesh_bounds |= placed_row
            .visuals
            .mesh_bounds
            .translate(placed_row.pos.to_vec2());
    }
    g.rect = rect;
    g.mesh_bounds = mesh_bounds;
}

/// Whether `c` belongs to a dictionary script whose words are not separated
/// by spaces (Thai, Lao, Khmer, Burmese). For these, egui's UAX #29 word
/// segmentation sees a whole sentence as one word, so word motion and
/// double-click selection use `craft-text` line breaks instead.
fn is_dictionary_word_char(c: char) -> bool {
    matches!(
        c as u32,
        0x0E00..=0x0E7F | 0x0E80..=0x0EFF | 0x1780..=0x17FF | 0x1000..=0x109F
    )
}

/// Whether `c` is a Han ideograph.
pub(crate) fn is_han_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3005 | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2EBEF
            | 0x30000..=0x323AF
    )
}

/// Whether `c` is Hiragana.
fn is_hiragana_char(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x309F | 0x1B001..=0x1B11F)
}

/// Whether `c` is Katakana (including halfwidth forms).
fn is_katakana_char(c: char) -> bool {
    matches!(c as u32, 0x30A1..=0x30FA | 0x30FC..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D)
}

/// Whether `c` is a Hangul syllable or jamo.
fn is_hangul_char(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7AF | 0xD7B0..=0xD7FF
            | 0xFFA0..=0xFFDC
    )
}

/// Whether `c` belongs to an unspaced script with no `craft-text` dictionary
/// (Han, Hiragana, Katakana, Hangul) on top of the dictionary scripts. Word
/// boundaries inside these scripts come from script runs instead.
fn is_unspaced_word_char(c: char) -> bool {
    is_dictionary_word_char(c)
        || is_han_char(c)
        || is_hiragana_char(c)
        || is_katakana_char(c)
        || is_hangul_char(c)
}

/// Whether `text` contains characters whose words are not separated by
/// spaces: dictionary scripts (Thai, Lao, Khmer, Burmese) or unspaced
/// Han/Hiragana/Katakana/Hangul runs. Word motion and deletion in such text
/// use dictionary or script-run boundaries rather than egui's word rules.
#[must_use]
pub fn text_needs_dictionary_word_breaks(text: &str) -> bool {
    text.chars().any(is_unspaced_word_char)
}

fn is_word_char_for_boundaries(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_unspaced_word_char(c)
}

/// The script run a word character belongs to, for script-run word
/// boundaries. Only the named scripts and digits split a word run; other
/// word characters stay one run, as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WordScript {
    Han,
    Hiragana,
    Katakana,
    Hangul,
    Complex,
    Latin,
    Digit,
    Other,
}

fn word_script_of(c: char) -> WordScript {
    if unicode_general_category::get_general_category(c)
        == unicode_general_category::GeneralCategory::DecimalNumber
    {
        WordScript::Digit
    } else if is_han_char(c) {
        WordScript::Han
    } else if is_hiragana_char(c) {
        WordScript::Hiragana
    } else if is_katakana_char(c) {
        WordScript::Katakana
    } else if is_hangul_char(c) {
        WordScript::Hangul
    } else if is_dictionary_word_char(c) {
        WordScript::Complex
    } else if matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF | 0xFF21..=0xFF3A | 0xFF41..=0xFF5A)
        || c.is_ascii_uppercase()
        || c.is_ascii_lowercase()
    {
        WordScript::Latin
    } else {
        WordScript::Other
    }
}

fn is_segmented_script(script: WordScript) -> bool {
    !matches!(script, WordScript::Other)
}

/// Every grapheme-cluster boundary of `text` as byte offsets, ascending,
/// including `0` and `text.len()`. Never inside a UTF-8 character.
#[must_use]
pub fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut set: std::collections::HashSet<usize> =
        craft_text::segment::emergency_breaks(text, 0..text.len())
            .into_iter()
            .filter(|&offset| offset <= text.len() && text.is_char_boundary(offset))
            .collect();
    set.insert(0);
    set.insert(text.len());
    let mut out: Vec<usize> = set.into_iter().collect();
    out.sort_unstable();
    out
}

/// The longest prefix of `text` within `max_bytes` that ends on a grapheme
/// cluster boundary (and so on a UTF-8 char boundary). Used when a byte limit
/// must cut text: an emoji sequence or an Indic conjunct is never split.
#[must_use]
pub fn prefix_within_byte_limit(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = 0usize;
    for boundary in grapheme_boundaries(text) {
        if boundary > max_bytes {
            break;
        }
        end = boundary;
    }
    text.get(..end).unwrap_or_default()
}

struct WordBoundaryData {
    boundaries: Vec<usize>,
    word_starts: std::collections::HashSet<usize>,
    word_ends: std::collections::HashSet<usize>,
    graphemes: std::collections::HashSet<usize>,
    grapheme_list: Vec<usize>,
}

/// The base character of the grapheme cluster starting at `offset` (the
/// cluster's first character), if any. Word-ness is decided by the base, so
/// a cluster ending in a combining mark (`e` + U+0301) counts through its
/// base letter, not through the mark.
fn cluster_base_at(text: &str, offset: usize) -> Option<char> {
    text.get(offset..).and_then(|s| s.chars().next())
}

/// The base character of the grapheme cluster ending at `boundary`: the
/// first character of the cluster that starts at the previous grapheme
/// boundary.
fn previous_cluster_base(text: &str, grapheme_list: &[usize], boundary: usize) -> Option<char> {
    let index = grapheme_list.partition_point(|&b| b < boundary);
    if index == 0 {
        return None;
    }
    grapheme_list
        .get(index - 1)
        .and_then(|&start| cluster_base_at(text, start))
}

fn word_boundary_data(text: &str, language: Option<&str>) -> WordBoundaryData {
    let grapheme_list = grapheme_boundaries(text);
    let graphemes: std::collections::HashSet<usize> = grapheme_list.iter().copied().collect();
    let mut boundary_set: std::collections::HashSet<usize> = std::collections::HashSet::new();
    boundary_set.insert(0);
    boundary_set.insert(text.len());
    // Transitions between grapheme clusters, decided by each cluster's base
    // character: word/non-word changes, plus script-run changes inside a
    // word run (Han/Hiragana/Katakana/Hangul/Latin/digits/dictionary
    // scripts). Punctuation such as `。` is a non-word cluster, so the
    // word/non-word transitions already bound it on both sides.
    let mut previous_word = false;
    let mut previous_script = WordScript::Other;
    let mut has_previous = false;
    for pair in grapheme_list.windows(2) {
        let start = pair[0];
        let Some(base) = cluster_base_at(text, start) else {
            continue;
        };
        let word = is_word_char_for_boundaries(base);
        let script = if word {
            word_script_of(base)
        } else {
            WordScript::Other
        };
        let script_change = has_previous
            && previous_word
            && word
            && script != previous_script
            && is_segmented_script(script)
            && is_segmented_script(previous_script);
        if has_previous && (word != previous_word || script_change) {
            boundary_set.insert(start);
        }
        previous_word = word;
        previous_script = script;
        has_previous = true;
    }
    // Dictionary scripts: line breaks are word breaks, but only where a
    // dictionary-script cluster touches the break. Breaks elsewhere (after
    // spaces in Latin text, between CJK characters) are not word breaks.
    if text.chars().any(is_dictionary_word_char) {
        let options = craft_text::segment::Options::for_language(language);
        for brk in craft_text::segment::line_breaks(text, &options) {
            if brk.offset == 0 || brk.offset >= text.len() || !graphemes.contains(&brk.offset) {
                continue;
            }
            let touches_dictionary = cluster_base_at(text, brk.offset)
                .is_some_and(is_dictionary_word_char)
                || previous_cluster_base(text, &grapheme_list, brk.offset)
                    .is_some_and(is_dictionary_word_char);
            if touches_dictionary {
                boundary_set.insert(brk.offset);
            }
        }
    }
    let mut boundaries: Vec<usize> = boundary_set
        .iter()
        .copied()
        .filter(|offset| graphemes.contains(offset))
        .collect();
    boundaries.sort_unstable();
    boundaries.dedup();
    // A boundary is a word start when the cluster after it is a word
    // cluster, and a word end when the cluster before it is one. The two
    // are separate: a break after a space is a word start, not a word end.
    let mut word_starts: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut word_ends: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut previous_cluster_word = false;
    for pair in grapheme_list.windows(2) {
        let start = pair[0];
        let word = cluster_base_at(text, start).is_some_and(is_word_char_for_boundaries);
        if boundary_set.contains(&start) {
            if previous_cluster_word {
                word_ends.insert(start);
            }
            if word {
                word_starts.insert(start);
            }
        }
        previous_cluster_word = word;
    }
    if boundary_set.contains(&text.len()) && previous_cluster_word {
        word_ends.insert(text.len());
    }
    WordBoundaryData {
        boundaries,
        word_starts,
        word_ends,
        graphemes,
        grapheme_list,
    }
}

/// Word boundaries of `text` as byte offsets, ascending, including `0` and
/// `text.len()`. Boundaries fall where word characters start or end; for
/// Thai, Lao, Khmer and Burmese text (which has no spaces between words) the
/// dictionary word breaks from `craft-text` line breaking are included, and
/// for Han, Hiragana, Katakana and Hangul text a boundary falls where the
/// script run changes. Every offset is a grapheme-cluster boundary.
#[must_use]
pub fn word_boundaries(text: &str, language: Option<&str>) -> Vec<usize> {
    word_boundary_data(text, language).boundaries
}

fn grapheme_floor(
    graphemes: &std::collections::HashSet<usize>,
    offset: usize,
    len: usize,
) -> usize {
    let offset = offset.min(len);
    let mut best = 0usize;
    for &boundary in graphemes {
        if boundary <= offset && boundary > best {
            best = boundary;
        }
    }
    best
}

/// The next word boundary strictly after byte `offset`: the end of the word
/// at or after `offset` (spaces and punctuation are skipped over). Returns
/// `text.len()` at the end of the text. The result is a grapheme boundary.
#[must_use]
pub fn next_word_boundary(text: &str, language: Option<&str>, offset: usize) -> usize {
    let data = word_boundary_data(text, language);
    let from = grapheme_floor(&data.graphemes, offset, text.len());
    data.boundaries
        .iter()
        .copied()
        .find(|&b| b > from && data.word_ends.contains(&b))
        .unwrap_or(text.len())
}

/// The previous word boundary strictly before byte `offset`: the start of the
/// word at or before `offset` (spaces and punctuation are skipped over).
/// Returns `0` at the start of the text. The result is a grapheme boundary.
#[must_use]
pub fn previous_word_boundary(text: &str, language: Option<&str>, offset: usize) -> usize {
    let data = word_boundary_data(text, language);
    let from = grapheme_floor(&data.graphemes, offset, text.len());
    data.boundaries
        .iter()
        .rev()
        .copied()
        .find(|&b| b < from && data.word_starts.contains(&b))
        .unwrap_or(0)
}

/// The `(start, end)` byte range of the word at byte `offset`, for
/// double-click selection. At a word's end the word is the one before the
/// offset; on whitespace or punctuation the run under the offset is returned.
#[must_use]
pub fn word_range_at(text: &str, language: Option<&str>, offset: usize) -> (usize, usize) {
    if text.is_empty() {
        return (0, 0);
    }
    let data = word_boundary_data(text, language);
    let at = grapheme_floor(&data.graphemes, offset, text.len());
    let char_at = cluster_base_at(text, at);
    let char_before = previous_cluster_base(text, &data.grapheme_list, at);
    let at_word = char_at.is_some_and(is_word_char_for_boundaries);
    let after_word = char_before.is_some_and(is_word_char_for_boundaries);
    if at_word || (after_word && char_at.is_none_or(|c| !is_word_char_for_boundaries(c))) {
        let start = if at_word {
            data.boundaries
                .iter()
                .rev()
                .copied()
                .find(|&b| b <= at && data.word_starts.contains(&b))
                .unwrap_or(0)
        } else {
            previous_word_boundary(text, language, at)
        };
        let end = if at_word {
            data.boundaries
                .iter()
                .copied()
                .find(|&b| b > at && data.word_ends.contains(&b))
                .unwrap_or(text.len())
        } else {
            at
        };
        return (start.min(end), end);
    }
    let start = data
        .boundaries
        .iter()
        .rev()
        .copied()
        .find(|&b| b <= at)
        .unwrap_or(0);
    let end = data
        .boundaries
        .iter()
        .copied()
        .find(|&b| b > at)
        .unwrap_or(text.len());
    (start, end.max(start))
}

/// Screen-space rects covering exactly the glyphs of the character range
/// `[sel_start, sel_end)` (char indices) of `galley` placed at `galley_pos`.
/// In mixed-direction text the selected glyphs can sit in several runs on a
/// row; each run gets its own rect, so the highlight never covers glyphs
/// between the runs.
#[must_use]
pub fn selection_rects(
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    sel_start: usize,
    sel_end: usize,
) -> Vec<Rect> {
    let mut rects = Vec::new();
    if sel_start >= sel_end {
        return rects;
    }
    let galley_pos = galley_pos - egui::vec2(galley.rect.left(), 0.0);
    let mut row_start = 0usize;
    for placed in &galley.rows {
        let char_count = placed.row.char_count_excluding_newline().0;
        let row_end = row_start.saturating_add(char_count);
        let s = sel_start.max(row_start);
        let e = sel_end.min(row_end);
        if s < e {
            let local = char_index_range(s - row_start, e - row_start);
            for range in placed.row.x_ranges(local) {
                let lo = range.min.min(range.max);
                let hi = range.min.max(range.max);
                if hi > lo && lo.is_finite() && hi.is_finite() {
                    rects.push(Rect::from_min_max(
                        pos2(
                            galley_pos.x + placed.pos.x + lo,
                            galley_pos.y + placed.pos.y,
                        ),
                        pos2(
                            galley_pos.x + placed.pos.x + hi,
                            galley_pos.y + placed.pos.y + placed.row.size.y,
                        ),
                    ));
                }
            }
        }
        row_start = row_end.saturating_add(usize::from(placed.ends_with_newline));
        if row_start >= sel_end {
            break;
        }
    }
    rects
}

fn char_index_range(start: usize, end: usize) -> std::ops::Range<egui::text::CharIndex> {
    egui::text::CharIndex(start)..egui::text::CharIndex(end)
}

/// The screen-space rect of the caret for `cursor` in `galley` placed at
/// `galley_pos` (where a `TextEdit` reports its galley). This is the rect to
/// give the OS input method so its candidate window sits by the caret.
#[must_use]
pub fn caret_screen_rect(
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    cursor: egui::text::CCursor,
) -> Rect {
    let offset = galley_pos.to_vec2() - egui::vec2(galley.rect.left(), 0.0);
    galley.pos_from_cursor(cursor).translate(offset)
}

fn list_kind_tag(list: ListKind) -> u8 {
    match list {
        ListKind::None => 0,
        ListKind::Bullet => 1,
        ListKind::Number => 2,
    }
}

fn number_scheme_tag(scheme: NumberScheme) -> u8 {
    match scheme {
        NumberScheme::ArabicPeriod => 0,
        NumberScheme::ArabicParenR => 1,
        NumberScheme::AlphaLcPeriod => 2,
        NumberScheme::AlphaLcParenR => 3,
        NumberScheme::AlphaUcPeriod => 4,
        NumberScheme::RomanLcPeriod => 5,
        NumberScheme::RomanUcPeriod => 6,
        NumberScheme::ArabicPlain => 7,
        NumberScheme::ArabicParenBoth => 8,
        NumberScheme::AlphaLcParenBoth => 9,
        NumberScheme::AlphaUcParenR => 10,
        NumberScheme::AlphaUcParenBoth => 11,
        NumberScheme::RomanLcParenR => 12,
        NumberScheme::RomanLcParenBoth => 13,
        NumberScheme::RomanUcParenR => 14,
        NumberScheme::RomanUcParenBoth => 15,
    }
}

/// Independent dual 64-bit FNV-1a hash (128 bits total) for zero-allocation lookups.
struct DualHash {
    h1: u64,
    h2: u64,
}

impl DualHash {
    fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        const P1: u64 = 0x0000_0100_0000_01b3;
        const P2: u64 = 0x9e37_79b9_7f4a_7c15;
        for &b in bytes {
            self.h1 ^= u64::from(b);
            self.h1 = self.h1.wrapping_mul(P1);
            self.h2 = self.h2.wrapping_mul(P2) ^ u64::from(b).wrapping_add(0x51);
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    fn finish(self) -> (u64, u64) {
        (self.h1, self.h2)
    }
}

#[derive(Clone, PartialEq, Eq)]
enum LinkKey {
    Url(String),
    Slide(String),
}

impl LinkKey {
    fn from_link(link: &Link) -> Self {
        match link {
            Link::Url { url } => Self::Url(url.clone()),
            Link::Slide { slide } => Self::Slide(slide.clone()),
        }
    }

    fn matches(&self, link: &Link) -> bool {
        match (self, link) {
            (Self::Url(a), Link::Url { url: b }) => a == b,
            (Self::Slide(a), Link::Slide { slide: b }) => a == b,
            _ => false,
        }
    }
}

fn caps_tag(caps: coursecraft_course::TextCaps) -> u8 {
    match caps {
        coursecraft_course::TextCaps::None => 0,
        coursecraft_course::TextCaps::AllCaps => 1,
        coursecraft_course::TextCaps::SmallCaps => 2,
    }
}

fn underline_style_tag(style: coursecraft_course::UnderlineStyle) -> u8 {
    match style {
        coursecraft_course::UnderlineStyle::Single => 0,
        coursecraft_course::UnderlineStyle::Double => 1,
        coursecraft_course::UnderlineStyle::Dotted => 2,
        coursecraft_course::UnderlineStyle::Dashed => 3,
        coursecraft_course::UnderlineStyle::Thick => 4,
        coursecraft_course::UnderlineStyle::Wavy => 5,
    }
}

fn tab_stop_kind_tag(kind: coursecraft_course::TabStopKind) -> u8 {
    match kind {
        coursecraft_course::TabStopKind::Left => 0,
        coursecraft_course::TabStopKind::Center => 1,
        coursecraft_course::TabStopKind::Right => 2,
        coursecraft_course::TabStopKind::Decimal => 3,
    }
}

#[derive(Clone, PartialEq, Eq)]
struct RunKey {
    text: String,
    size_bits: u32,
    color: [u8; 4],
    bold: bool,
    weight: Option<u16>,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    baseline: u8,
    letter_spacing_bits: u32,
    font: Option<String>,
    link: Option<LinkKey>,
    highlight: Option<[u8; 4]>,
    shadow: bool,
    caps: u8,
    underline_style: Option<u8>,
    underline_color: Option<[u8; 4]>,
}

impl RunKey {
    fn from_run(run: &ResolvedTextRun) -> Self {
        Self {
            text: run.text.clone(),
            size_bits: f32_bits(run.size),
            color: run.color.to_array(),
            bold: run.bold,
            weight: run.weight,
            italic: run.italic,
            underline: run.underline,
            strikethrough: run.strikethrough,
            baseline: baseline_tag(run.baseline),
            letter_spacing_bits: f32_bits(run.letter_spacing),
            font: run.font.clone(),
            link: run.link.as_ref().map(LinkKey::from_link),
            highlight: run.highlight.map(|c| c.to_array()),
            shadow: run.shadow,
            caps: caps_tag(run.caps),
            underline_style: run.underline_style.map(underline_style_tag),
            underline_color: run.underline_color.map(|c| c.to_array()),
        }
    }

    fn matches(&self, run: &ResolvedTextRun) -> bool {
        self.size_bits == f32_bits(run.size)
            && self.color == run.color.to_array()
            && self.bold == run.bold
            && self.weight == run.weight
            && self.italic == run.italic
            && self.underline == run.underline
            && self.strikethrough == run.strikethrough
            && self.baseline == baseline_tag(run.baseline)
            && self.letter_spacing_bits == f32_bits(run.letter_spacing)
            && self.font.as_deref() == run.font.as_deref()
            && self.highlight == run.highlight.map(|c| c.to_array())
            && self.shadow == run.shadow
            && self.caps == caps_tag(run.caps)
            && self.underline_style == run.underline_style.map(underline_style_tag)
            && self.underline_color == run.underline_color.map(|c| c.to_array())
            && match (&self.link, &run.link) {
                (None, None) => true,
                (Some(a), Some(b)) => a.matches(b),
                _ => false,
            }
            && self.text == run.text
    }
}

fn line_height_key(p: &Paragraph) -> Option<(u8, u32)> {
    p.line_height.map(|h| match h {
        coursecraft_course::LineHeight::Exactly(v) => (1, f32_bits(v)),
        coursecraft_course::LineHeight::AtLeast(v) => (2, f32_bits(v)),
    })
}

#[derive(Clone, PartialEq, Eq)]
struct ParagraphKey {
    direction: u8,
    list: u8,
    level: u8,
    line_spacing_bits: u32,
    line_height: Option<(u8, u32)>,
    space_before_bits: u32,
    space_after_bits: u32,
    bullet: Option<String>,
    bullet_color: Option<String>,
    bullet_size_bits: Option<u32>,
    number_scheme: Option<u8>,
    start_at: Option<u32>,
    bullet_icon: Option<coursecraft_course::BulletIcon>,
    bullet_scale_bits: Option<u32>,
    margin_left_bits: Option<u32>,
    indent_bits: Option<u32>,
    tab_stops: Vec<(u32, u8)>,
    default_tab_stop_bits: Option<u32>,
}

impl ParagraphKey {
    fn from_paragraph(p: &Paragraph) -> Self {
        Self {
            direction: paragraph_direction_tag(p.direction),
            list: list_kind_tag(p.list),
            level: p.level,
            line_spacing_bits: f32_bits(p.line_spacing),
            line_height: line_height_key(p),
            space_before_bits: f32_bits(p.space_before),
            space_after_bits: f32_bits(p.space_after),
            bullet: p.bullet.clone(),
            bullet_color: p.bullet_color.as_ref().map(|c| c.0.clone()),
            bullet_size_bits: p.bullet_size.map(f32_bits),
            number_scheme: p.number_scheme.map(number_scheme_tag),
            start_at: p.start_at,
            bullet_icon: p.bullet_icon.clone(),
            bullet_scale_bits: p.bullet_scale.map(f32_bits),
            margin_left_bits: p.margin_left.map(f32_bits),
            indent_bits: p.indent.map(f32_bits),
            tab_stops: p
                .tab_stops
                .iter()
                .map(|s| (f32_bits(s.pos), tab_stop_kind_tag(s.kind)))
                .collect(),
            default_tab_stop_bits: p.default_tab_stop.map(f32_bits),
        }
    }

    fn matches(&self, p: &Paragraph) -> bool {
        self.direction == paragraph_direction_tag(p.direction)
            && self.list == list_kind_tag(p.list)
            && self.level == p.level
            && self.line_spacing_bits == f32_bits(p.line_spacing)
            && self.line_height == line_height_key(p)
            && self.space_before_bits == f32_bits(p.space_before)
            && self.space_after_bits == f32_bits(p.space_after)
            && self.bullet.as_deref() == p.bullet.as_deref()
            && self.bullet_color.as_deref() == p.bullet_color.as_ref().map(|c| c.0.as_str())
            && self.bullet_size_bits == p.bullet_size.map(f32_bits)
            && self.number_scheme == p.number_scheme.map(number_scheme_tag)
            && self.start_at == p.start_at
            && self.bullet_icon == p.bullet_icon
            && self.bullet_scale_bits == p.bullet_scale.map(f32_bits)
            && self.margin_left_bits == p.margin_left.map(f32_bits)
            && self.indent_bits == p.indent.map(f32_bits)
            && self.default_tab_stop_bits == p.default_tab_stop.map(f32_bits)
            && self.tab_stops.len() == p.tab_stops.len()
            && self
                .tab_stops
                .iter()
                .zip(p.tab_stops.iter())
                .all(|((pos_bits, kind), s)| {
                    *pos_bits == f32_bits(s.pos) && *kind == tab_stop_kind_tag(s.kind)
                })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct TextLayoutKey {
    language: Option<String>,
    font_epoch: u64,
    ppp_bits: u32,
    width_q: i32,
    height_q: i32,
    scale_bits: u32,
    align: u8,
    valign: u8,
    autofit: u8,
    wrap: bool,
    columns: u8,
    column_gap_bits: u32,
    justify_origin_x_bits: u32,
    runs: Vec<RunKey>,
    paragraphs: Vec<ParagraphKey>,
}

struct BorrowedTextKey<'a> {
    language: Option<&'a str>,
    font_epoch: u64,
    ppp_bits: u32,
    width_q: i32,
    height_q: i32,
    scale_bits: u32,
    align: u8,
    valign: u8,
    autofit: u8,
    wrap: bool,
    columns: u8,
    column_gap_bits: u32,
    justify_origin_x_bits: u32,
    runs: &'a [ResolvedTextRun],
    paragraphs: &'a [Paragraph],
}

impl BorrowedTextKey<'_> {
    fn hash128(&self) -> (u64, u64) {
        let mut h = DualHash::new();
        match self.language {
            Some(language) => {
                h.write_u8(1);
                h.write_str(language);
            }
            None => h.write_u8(0),
        }
        h.write_u64(self.font_epoch);
        h.write_u32(self.ppp_bits);
        h.write_i32(self.width_q);
        h.write_i32(self.height_q);
        h.write_u32(self.scale_bits);
        h.write_u8(self.align);
        h.write_u8(self.valign);
        h.write_u8(self.autofit);
        h.write_u8(u8::from(self.wrap));
        h.write_u8(self.columns);
        h.write_u32(self.column_gap_bits);
        h.write_u32(self.justify_origin_x_bits);
        h.write_u64(self.runs.len() as u64);
        for run in self.runs {
            h.write_str(&run.text);
            h.write_u32(f32_bits(run.size));
            h.write_bytes(&run.color.to_array());
            h.write_u8(
                u8::from(run.bold)
                    | (u8::from(run.italic) << 1)
                    | (u8::from(run.underline) << 2)
                    | (u8::from(run.strikethrough) << 3),
            );
            h.write_u32(u32::from(run.weight.unwrap_or(0)));
            h.write_u8(baseline_tag(run.baseline));
            h.write_u32(f32_bits(run.letter_spacing));
            match run.highlight {
                Some(c) => {
                    h.write_u8(1);
                    h.write_bytes(&c.to_array());
                }
                None => h.write_u8(0),
            }
            h.write_u8(u8::from(run.shadow));
            h.write_u8(caps_tag(run.caps));
            match run.underline_style {
                Some(st) => {
                    h.write_u8(1);
                    h.write_u8(underline_style_tag(st));
                }
                None => h.write_u8(0),
            }
            match run.underline_color {
                Some(c) => {
                    h.write_u8(1);
                    h.write_bytes(&c.to_array());
                }
                None => h.write_u8(0),
            }
            if let Some(font) = &run.font {
                h.write_u8(1);
                h.write_str(font);
            } else {
                h.write_u8(0);
            }
            match &run.link {
                None => h.write_u8(0),
                Some(Link::Url { url }) => {
                    h.write_u8(1);
                    h.write_str(url);
                }
                Some(Link::Slide { slide }) => {
                    h.write_u8(2);
                    h.write_str(slide);
                }
            }
        }
        h.write_u64(self.paragraphs.len() as u64);
        for p in self.paragraphs {
            h.write_u8(paragraph_direction_tag(p.direction));
            h.write_u8(list_kind_tag(p.list));
            h.write_u8(p.level);
            h.write_u32(f32_bits(p.line_spacing));
            match line_height_key(p) {
                Some((kind, bits)) => {
                    h.write_u8(kind);
                    h.write_u32(bits);
                }
                None => h.write_u8(0),
            }
            h.write_u32(f32_bits(p.space_before));
            h.write_u32(f32_bits(p.space_after));
            if let Some(b) = &p.bullet {
                h.write_u8(1);
                h.write_str(b);
            } else {
                h.write_u8(0);
            }
            if let Some(c) = &p.bullet_color {
                h.write_u8(1);
                h.write_str(&c.0);
            } else {
                h.write_u8(0);
            }
            if let Some(sz) = p.bullet_size {
                h.write_u8(1);
                h.write_u32(f32_bits(sz));
            } else {
                h.write_u8(0);
            }
            if let Some(scheme) = p.number_scheme {
                h.write_u8(1);
                h.write_u8(number_scheme_tag(scheme));
            } else {
                h.write_u8(0);
            }
            if let Some(start) = p.start_at {
                h.write_u8(1);
                h.write_u32(start);
            } else {
                h.write_u8(0);
            }
            if let Some(icon) = &p.bullet_icon {
                h.write_u8(1);
                h.write_str(&icon.name);
                h.write_str(&icon.path);
                h.write_u8(u8::from(icon.even_odd));
                h.write_u8(icon.style as u8);
            } else {
                h.write_u8(0);
            }
            for value in [p.bullet_scale, p.margin_left, p.indent, p.default_tab_stop] {
                if let Some(v) = value {
                    h.write_u8(1);
                    h.write_u32(f32_bits(v));
                } else {
                    h.write_u8(0);
                }
            }
            h.write_u64(p.tab_stops.len() as u64);
            for stop in &p.tab_stops {
                h.write_u32(f32_bits(stop.pos));
                h.write_u8(tab_stop_kind_tag(stop.kind));
            }
        }
        h.finish()
    }

    fn to_owned_key(&self) -> TextLayoutKey {
        TextLayoutKey {
            language: self.language.map(ToOwned::to_owned),
            font_epoch: self.font_epoch,
            ppp_bits: self.ppp_bits,
            width_q: self.width_q,
            height_q: self.height_q,
            scale_bits: self.scale_bits,
            align: self.align,
            valign: self.valign,
            autofit: self.autofit,
            wrap: self.wrap,
            columns: self.columns,
            column_gap_bits: self.column_gap_bits,
            justify_origin_x_bits: self.justify_origin_x_bits,
            runs: self.runs.iter().map(RunKey::from_run).collect(),
            paragraphs: self
                .paragraphs
                .iter()
                .map(ParagraphKey::from_paragraph)
                .collect(),
        }
    }
}

impl TextLayoutKey {
    fn matches(&self, other: &BorrowedTextKey<'_>) -> bool {
        self.language.as_deref() == other.language
            && self.font_epoch == other.font_epoch
            && self.ppp_bits == other.ppp_bits
            && self.width_q == other.width_q
            && self.height_q == other.height_q
            && self.scale_bits == other.scale_bits
            && self.align == other.align
            && self.valign == other.valign
            && self.autofit == other.autofit
            && self.wrap == other.wrap
            && self.columns == other.columns
            && self.column_gap_bits == other.column_gap_bits
            && self.justify_origin_x_bits == other.justify_origin_x_bits
            && self.runs.len() == other.runs.len()
            && self.paragraphs.len() == other.paragraphs.len()
            && self
                .runs
                .iter()
                .zip(other.runs.iter())
                .all(|(k, r)| k.matches(r))
            && self
                .paragraphs
                .iter()
                .zip(other.paragraphs.iter())
                .all(|(k, p)| k.matches(p))
    }
}

struct TextCacheEntry {
    key: TextLayoutKey,
    laid: Arc<LaidText>,
    last_used: u64,
}

struct TextLayoutCache {
    buckets: HashMap<(u64, u64), Vec<TextCacheEntry>>,
    total_entries: usize,
    max_entries: usize,
    tick: u64,
}

impl TextLayoutCache {
    fn new(max_entries: usize) -> Self {
        Self {
            buckets: HashMap::new(),
            total_entries: 0,
            max_entries,
            tick: 0,
        }
    }

    fn get(&mut self, hash: (u64, u64), key: &BorrowedTextKey<'_>) -> Option<Arc<LaidText>> {
        if self.max_entries == 0 {
            return None;
        }
        let bucket = self.buckets.get_mut(&hash)?;
        for entry in bucket.iter_mut() {
            if entry.key.matches(key) {
                self.tick = self.tick.saturating_add(1);
                entry.last_used = self.tick;
                return Some(Arc::clone(&entry.laid));
            }
        }
        None
    }

    fn insert(&mut self, hash: (u64, u64), key: TextLayoutKey, laid: Arc<LaidText>) {
        if self.max_entries == 0 {
            return;
        }
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        let bucket = self.buckets.entry(hash).or_default();
        if let Some(existing) = bucket.iter_mut().find(|e| e.key == key) {
            existing.laid = laid;
            existing.last_used = tick;
            return;
        }
        bucket.push(TextCacheEntry {
            key,
            laid,
            last_used: tick,
        });
        self.total_entries = self.total_entries.saturating_add(1);
        self.evict_excess();
    }

    fn set_limit(&mut self, max_entries: usize) {
        self.max_entries = max_entries;
        if max_entries == 0 {
            self.clear();
        } else {
            self.evict_excess();
        }
    }

    fn clear(&mut self) {
        self.buckets.clear();
        self.total_entries = 0;
    }

    fn evict_excess(&mut self) {
        while self.total_entries > self.max_entries {
            let mut oldest: Option<(u64, (u64, u64), usize)> = None;
            for (&hash, bucket) in &self.buckets {
                for (idx, entry) in bucket.iter().enumerate() {
                    if oldest.is_none_or(|(best_tick, _, _)| entry.last_used < best_tick) {
                        oldest = Some((entry.last_used, hash, idx));
                    }
                }
            }
            let Some((_, hash, idx)) = oldest else {
                break;
            };
            let mut remove_bucket = false;
            if let Some(bucket) = self.buckets.get_mut(&hash) {
                if idx < bucket.len() {
                    bucket.swap_remove(idx);
                    self.total_entries = self.total_entries.saturating_sub(1);
                }
                remove_bucket = bucket.is_empty();
            }
            if remove_bucket {
                self.buckets.remove(&hash);
            }
        }
    }
}

fn text_layout_cache(ctx: &Context) -> Arc<Mutex<TextLayoutCache>> {
    let id = egui::Id::unique(TEXT_LAYOUT_CACHE_ID);
    if let Some(existing) = ctx.data(|d| d.get_temp::<Arc<Mutex<TextLayoutCache>>>(id)) {
        return existing;
    }
    let created = Arc::new(Mutex::new(TextLayoutCache::new(
        DEFAULT_TEXT_LAYOUT_CACHE_MAX,
    )));
    ctx.data_mut(|d| {
        if let Some(existing) = d.get_temp::<Arc<Mutex<TextLayoutCache>>>(id) {
            return existing;
        }
        d.insert_temp(id, Arc::clone(&created));
        created
    })
}

/// Set the maximum number of entries retained in the per-context text layout cache.
///
/// Passing `0` disables caching and clears existing entries.
pub fn set_text_layout_cache_limit(ctx: &Context, max_entries: usize) {
    let cache = text_layout_cache(ctx);
    let mut guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.set_limit(max_entries);
}

/// Clear all entries from the per-context text layout cache.
pub fn clear_text_layout_cache(ctx: &Context) {
    let cache = text_layout_cache(ctx);
    let mut guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.clear();
}

#[cfg(test)]
pub(crate) fn text_layout_cache_limit(ctx: &Context) -> usize {
    let cache = text_layout_cache(ctx);
    let guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.max_entries
}

fn translate_laid_text(base: &LaidText, offset: egui::Vec2) -> LaidText {
    if offset == egui::Vec2::ZERO {
        return base.clone();
    }
    let paragraphs = base
        .paragraphs
        .iter()
        .map(|p| LaidParagraph {
            galley: Arc::clone(&p.galley),
            pos: p.pos + offset,
            marker: p.marker.as_ref().map(|m| m.translated(offset)),
            indent: p.indent,
            height: p.height,
            underlines: p.underlines.clone(),
            highlights: p.highlights.clone(),
            shadow: p.shadow.clone(),
        })
        .collect();
    let links = base
        .links
        .iter()
        .map(|l| LaidLink {
            link: l.link.clone(),
            text: l.text.clone(),
            rect: l.rect.translate(offset),
            group: l.group,
        })
        .collect();
    LaidText {
        paragraphs,
        links,
        height: base.height,
        width: base.width,
        shrink: base.shrink,
    }
}

/// Smallest scale shrink-to-fit may use.
pub const AUTOFIT_MIN_SCALE: f32 = 0.4;
/// Indent added for each paragraph level, in slide pixels before scaling.
pub const INDENT_STEP: f32 = 24.0;
/// Default marker colour when a paragraph has no run.
const FALLBACK_COLOR: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
const FALLBACK_SIZE: f32 = 20.0;

/// A vector-drawn bullet when the bundled font lacks the symbol glyph.
#[derive(Debug, Clone, Copy)]
pub struct VectorBullet {
    pub ch: char,
    pub size: f32,
    pub color: Color32,
    /// Screen y of the first text line's baseline.
    pub baseline_y: f32,
    /// Screen size of the first text run, which sets where the text's middle sits.
    pub text_size: f32,
}

/// One laid-out marker (bullet or number).
#[derive(Debug, Clone)]
pub struct LaidMarker {
    pub galley: Arc<egui::Galley>,
    /// Screen-space top-left passed to `Painter::galley`. For a right-aligned
    /// marker this is its right edge, as egui expects.
    pub pos: Pos2,
    /// When `Some`, draw this vector symbol instead of `galley`.
    pub vector: Option<VectorBullet>,
    /// When `Some`, draw this library icon instead of `galley`.
    pub icon: Option<IconMarker>,
}

/// A bullet drawn from a library icon (`Paragraph::bullet_icon`).
#[derive(Debug, Clone)]
pub struct IconMarker {
    pub icon: Arc<crate::compose::ResolvedIcon>,
    /// Screen-space square the icon is fitted into.
    pub rect: Rect,
}

impl LaidMarker {
    /// The marker moved by `offset` (screen space).
    #[must_use]
    pub fn translated(&self, offset: egui::Vec2) -> LaidMarker {
        LaidMarker {
            galley: Arc::clone(&self.galley),
            pos: self.pos + offset,
            vector: self.vector.map(|vb| VectorBullet {
                baseline_y: vb.baseline_y + offset.y,
                ..vb
            }),
            icon: self.icon.as_ref().map(|i| IconMarker {
                icon: Arc::clone(&i.icon),
                rect: i.rect.translate(offset),
            }),
        }
    }

    /// The marker drawn in `color` (a vector bullet or an icon; text takes its colour at paint).
    #[must_use]
    pub fn tinted(&self, color: Color32) -> LaidMarker {
        let mut out = self.clone();
        if let Some(vb) = &mut out.vector {
            vb.color = color;
        }
        if let Some(i) = &mut out.icon {
            let mut icon = (*i.icon).clone();
            icon.fill = color;
            i.icon = Arc::new(icon);
        }
        out
    }
}

/// Resolved underline specification for a character range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnderlineSpec {
    pub style: coursecraft_course::UnderlineStyle,
    pub color: Color32,
    pub width: f32,
}

/// Geometry primitive emitted by [`underline_primitives`].
#[derive(Debug, Clone, PartialEq)]
pub enum UnderlinePrimitive {
    Segment([Pos2; 2], Stroke),
    Polyline(Vec<Pos2>, Stroke),
}

/// One laid-out paragraph.
#[derive(Debug, Clone)]
pub struct LaidParagraph {
    pub galley: Arc<egui::Galley>,
    /// Screen-space position passed to `Painter::galley`. For centre and right
    /// alignment this is the content centre or right edge.
    pub pos: Pos2,
    pub marker: Option<LaidMarker>,
    pub indent: f32,
    pub height: f32,
    /// Underlined character ranges of this paragraph and their styles. Drawn by
    /// [`paint_underlines`] at the baseline, because egui puts an underline at
    /// the bottom of the line box, which line spacing pushes away from the text.
    pub underlines: Vec<(usize, usize, UnderlineSpec)>,
    /// Highlighted character ranges of this paragraph and their colours. Drawn by
    /// [`highlight_rects`] behind the glyphs, so they follow justified and wrapped lines.
    pub highlights: Vec<(usize, usize, Color32)>,
    /// The same text drawn in shadow colour, laid out like `galley`, and the offset to
    /// draw it at. `None` when no run of the paragraph has a shadow.
    pub shadow: Option<(Arc<egui::Galley>, egui::Vec2)>,
}

/// Numbers links across runs: adjacent runs with one address are one group,
/// and a run of plain text between two of them starts a new group.
#[derive(Default)]
struct LinkGroups {
    group: usize,
    previous: Option<Link>,
}

impl LinkGroups {
    fn link_run(&mut self, link: &Link, text: &str) -> usize {
        if !text.is_empty() {
            if self.previous.as_ref() != Some(link) {
                self.group = self.group.saturating_add(1);
            }
            self.previous = Some(link.clone());
        }
        self.group
    }

    fn plain_run(&mut self, text: &str) {
        if !text.is_empty() {
            self.previous = None;
        }
    }
}

/// A link region in screen space.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidLink {
    pub link: Link,
    pub text: String,
    pub rect: Rect,
    /// Rects with the same group are lines of one link; adjacent runs with the
    /// same address are one group, plain text between them starts a new one.
    pub group: usize,
}

/// The result of laying out a text box.
#[derive(Debug, Clone)]
pub struct LaidText {
    pub paragraphs: Vec<LaidParagraph>,
    pub links: Vec<LaidLink>,
    pub height: f32,
    pub width: f32,
    pub shrink: f32,
}

impl LaidText {
    /// Whether every paragraph fits inside `rect`.
    #[must_use]
    pub fn fits(&self, rect: Rect) -> bool {
        self.height <= rect.height().max(0.0) + 0.5 && self.width <= rect.width().max(0.0) + 0.5
    }
}

/// Lay out `runs` inside `rect`, applying paragraph formatting and shrink-to-fit.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn layout_text(
    ctx: &Context,
    rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    valign: VAlign,
    autofit: Autofit,
) -> LaidText {
    layout_text_with_wrap(
        ctx, rect, scale, runs, paragraphs, align, valign, autofit, true,
    )
}

/// Lay out `runs` inside `rect`, with explicit `wrap` control.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn layout_text_with_wrap(
    ctx: &Context,
    rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    valign: VAlign,
    autofit: Autofit,
    wrap: bool,
) -> LaidText {
    layout_text_with_columns(
        ctx,
        rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        autofit,
        wrap,
        1,
        coursecraft_course::DEFAULT_COLUMN_GAP,
    )
}

/// Lay out `runs` inside `rect`, with explicit `wrap`, `columns` (`1..=3`),
/// and `column_gap` (in slide px).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn layout_text_with_columns(
    ctx: &Context,
    rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    valign: VAlign,
    autofit: Autofit,
    wrap: bool,
    columns: u8,
    column_gap: f32,
) -> LaidText {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let columns = columns.clamp(1, coursecraft_course::MAX_TEXT_COLUMNS);
    let column_gap = if column_gap.is_finite() {
        column_gap.clamp(0.0, coursecraft_course::MAX_COLUMN_GAP)
    } else {
        coursecraft_course::DEFAULT_COLUMN_GAP
    };
    let rect = if [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
        .iter()
        .all(|value| value.is_finite())
        && rect.width() > 0.0
        && rect.height() > 0.0
    {
        rect
    } else {
        Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1.0, 1.0))
    };

    let offset = rect.min.to_vec2();
    let local_rect = Rect::from_min_size(pos2(0.0, 0.0), rect.size());
    let justify_x_offset = if align == Align::Justify && wrap {
        rect.min.x
    } else {
        0.0
    };
    let pending_before = crate::font::fonts_pending_apply(ctx);
    let epoch = crate::font::font_epoch(ctx);
    let language = text_language(ctx);
    let borrowed = BorrowedTextKey {
        language: language.as_deref(),
        font_epoch: epoch,
        ppp_bits: f32_bits(ctx.pixels_per_point()),
        width_q: quantize_dim_4(local_rect.width()),
        height_q: quantize_dim_4(local_rect.height()),
        scale_bits: f32_bits(scale),
        align: align_tag(align),
        valign: valign_tag(valign),
        autofit: autofit_tag(autofit),
        wrap,
        columns,
        column_gap_bits: f32_bits(column_gap),
        justify_origin_x_bits: f32_bits(justify_x_offset),
        runs,
        paragraphs,
    };
    let hash = borrowed.hash128();
    let cache = text_layout_cache(ctx);
    if !pending_before {
        let mut guard = match cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(hit) = guard.get(hash, &borrowed) {
            return translate_laid_text(&hit, offset);
        }
    }

    #[cfg(debug_assertions)]
    crate::media::test_counts::note_text_layout_miss();

    let computed = compute_layout_at_origin(
        ctx,
        local_rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        autofit,
        wrap,
        columns,
        column_gap,
        justify_x_offset,
    );
    let cached = Arc::new(computed);
    // Do not cache layouts computed while a `ctx.set_fonts` update is still
    // pending for the next pass (e.g. `install_course_fonts` called inside a
    // frame or lazy system-font installation during layout), or if `font_epoch`
    // advanced during layout; otherwise a stale fallback layout could be served
    // under the new `font_epoch`.
    if !pending_before
        && !crate::font::fonts_pending_apply(ctx)
        && crate::font::font_epoch(ctx) == epoch
    {
        let owned_key = borrowed.to_owned_key();
        let mut guard = match cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.insert(hash, owned_key, Arc::clone(&cached));
    }
    translate_laid_text(&cached, offset)
}

#[allow(clippy::too_many_arguments)]
fn compute_layout_at_origin(
    ctx: &Context,
    rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    valign: VAlign,
    autofit: Autofit,
    wrap: bool,
    columns: u8,
    column_gap: f32,
    justify_x_offset: f32,
) -> LaidText {
    let full = layout_at(
        ctx,
        rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        1.0,
        wrap,
        columns,
        column_gap,
        justify_x_offset,
    );
    if autofit != Autofit::Shrink || full.fits(rect) {
        return full;
    }

    let floor = layout_at(
        ctx,
        rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        AUTOFIT_MIN_SCALE,
        wrap,
        columns,
        column_gap,
        justify_x_offset,
    );
    if !floor.fits(rect) {
        return floor;
    }

    // Largest scale in the floor..=1 range that fits.
    let mut low = AUTOFIT_MIN_SCALE;
    let mut high = 1.0;
    for _ in 0..20 {
        let mid = (low + high) * 0.5;
        let candidate = layout_at(
            ctx,
            rect,
            scale,
            runs,
            paragraphs,
            align,
            valign,
            mid,
            wrap,
            columns,
            column_gap,
            justify_x_offset,
        );
        if candidate.fits(rect) {
            low = mid;
        } else {
            high = mid;
        }
    }
    layout_at(
        ctx,
        rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        low,
        wrap,
        columns,
        column_gap,
        justify_x_offset,
    )
}

/// Split runs at newlines. Every paragraph has at least one run so an empty
/// line still gets the font's row height.
fn split_paragraphs(runs: &[ResolvedTextRun]) -> Vec<Vec<ResolvedTextRun>> {
    let mut paragraphs: Vec<Vec<ResolvedTextRun>> = vec![Vec::new()];
    for run in runs.iter().take(2000) {
        let mut first = true;
        for piece in run.text.split('\n') {
            if !first {
                paragraphs.push(Vec::new());
            }
            first = false;
            if !piece.is_empty() {
                let mut part = run.clone();
                part.text = piece.to_owned();
                if let Some(target) = paragraphs.last_mut() {
                    target.push(part);
                }
            }
        }
    }
    let mut last_style: Option<ResolvedTextRun> = runs.first().cloned();
    for paragraph in &mut paragraphs {
        if let Some(last) = paragraph.last() {
            last_style = Some(last.clone());
        } else if let Some(template) = &last_style {
            paragraph.push(ResolvedTextRun {
                text: " ".to_owned(),
                size: template.size,
                color: template.color,
                bold: template.bold,
                weight: template.weight,
                italic: template.italic,
                underline: false,
                font: template.font.clone(),
                link: None,
                strikethrough: false,
                baseline: template.baseline,
                letter_spacing: template.letter_spacing,
                highlight: None,
                shadow: false,
                caps: template.caps,
                underline_style: template.underline_style,
                underline_color: template.underline_color,
            });
        } else {
            paragraph.push(ResolvedTextRun {
                weight: None,
                text: " ".to_owned(),
                size: FALLBACK_SIZE,
                color: FALLBACK_COLOR,
                bold: false,
                italic: false,
                underline: false,
                font: None,
                link: None,
                strikethrough: false,
                baseline: coursecraft_course::Baseline::Normal,
                letter_spacing: 0.0,
                highlight: None,
                shadow: false,
                caps: coursecraft_course::TextCaps::None,
                underline_style: None,
                underline_color: None,
            });
        }
    }
    paragraphs
}

/// Superscript and subscript text draws at this fraction of its size.
pub const SCRIPT_SCALE: f32 = 0.65;

#[derive(Clone, Copy, PartialEq, Eq)]
struct LevelState {
    count: u32,
    scheme: NumberScheme,
    start_at: Option<u32>,
}

impl Default for LevelState {
    fn default() -> Self {
        Self {
            count: 0,
            scheme: NumberScheme::ArabicPeriod,
            start_at: None,
        }
    }
}

fn default_scheme_for_level(level: usize) -> NumberScheme {
    match level % 3 {
        0 => NumberScheme::ArabicPeriod,
        1 => NumberScheme::AlphaLcPeriod,
        _ => NumberScheme::RomanLcPeriod,
    }
}

fn marker_for(
    levels: &mut [LevelState; 5],
    previous_list: &mut Option<ListKind>,
    style: &Paragraph,
    level: u8,
) -> Option<String> {
    let level_idx = usize::from(level.min(4));
    match style.list {
        ListKind::None => {
            *levels = [LevelState::default(); 5];
            *previous_list = Some(ListKind::None);
            None
        }
        ListKind::Bullet => {
            *levels = [LevelState::default(); 5];
            *previous_list = Some(ListKind::Bullet);
            Some(if style.bullet_icon.is_some() {
                // The icon is drawn instead; the glyph only sizes and places the marker.
                "•".to_owned()
            } else if let Some(custom) = style.bullet.as_deref().filter(|b| !b.is_empty()) {
                cap_bullet(custom).to_owned()
            } else {
                match level_idx % 3 {
                    0 => "•",
                    1 => "◦",
                    _ => "▪",
                }
                .to_owned()
            })
        }
        ListKind::Number => {
            let scheme = style
                .number_scheme
                .unwrap_or_else(|| default_scheme_for_level(level_idx));
            let in_number_list = *previous_list == Some(ListKind::Number);
            let slot = levels.get_mut(level_idx)?;
            let same_list = in_number_list
                && slot.count > 0
                && slot.scheme == scheme
                && (style.start_at.is_none() || slot.start_at == style.start_at);
            if same_list {
                slot.count = slot.count.saturating_add(1);
            } else {
                slot.count = style.start_at.unwrap_or(1).max(1);
                slot.scheme = scheme;
                slot.start_at = style.start_at;
            }
            let number = slot.count;
            for deeper in levels.iter_mut().skip(level_idx.saturating_add(1)) {
                *deeper = LevelState::default();
            }
            *previous_list = Some(ListKind::Number);
            Some(format_number_scheme(number, scheme))
        }
    }
}

/// Where one paragraph sits, for placing its marker.
struct MarkerContext {
    rect: Rect,
    scale: f32,
    shrink: f32,
    text_indent: f32,
    top: f32,
    /// Whether the paragraph reads right to left: indents and the marker
    /// mirror to the right edge.
    rtl: bool,
}

/// Lay out the marker of one list paragraph: a text galley, a hand-drawn vector bullet or an
/// icon, placed on the first line's baseline. `None` when the paragraph's text is invisible.
fn build_marker(
    ctx: &Context,
    at: &MarkerContext,
    style: &Paragraph,
    marker_run: &ResolvedTextRun,
    text: &str,
    text_baseline: Option<f32>,
) -> Option<LaidMarker> {
    let MarkerContext {
        rect,
        scale,
        shrink,
        text_indent,
        top,
        rtl,
    } = *at;
    if marker_run.color.a() == 0 {
        return None;
    }
    let marker_color = style
        .bullet_color
        .as_ref()
        .and_then(crate::color::parse_color)
        .unwrap_or(marker_run.color);
    let marker_size = marker_size_for(style, marker_run.size);
    let (galley, width) = marker_text(
        ctx,
        text,
        marker_run,
        scale,
        shrink,
        marker_size,
        marker_color,
    )?;
    let screen_marker_size = (marker_size.clamp(1.0, 400.0) * scale * shrink).max(1.0);
    let icon_side = if style.list == ListKind::Bullet && style.bullet_icon.is_some() {
        Some(screen_marker_size)
    } else {
        None
    };
    let marker_width = icon_side.unwrap_or(width);
    // `right` is the marker's right edge (its galley is right-aligned). For a
    // right-to-left paragraph everything mirrors: the text margin is measured
    // from the right edge and the marker sits on the right of the text.
    let right = if rtl {
        match style.indent.filter(|i| i.is_finite()) {
            // An explicit indent puts the marker's right edge there, relative
            // to the text margin measured from the right.
            Some(i) => {
                let i = i.clamp(
                    -coursecraft_course::PARAGRAPH_MARGIN_MAX,
                    coursecraft_course::PARAGRAPH_MARGIN_MAX,
                );
                rect.right() - text_indent - i * scale * shrink
            }
            None => rect.right() - text_indent + (6.0 * scale * shrink).max(1.0) + marker_width,
        }
    } else {
        match style.indent.filter(|i| i.is_finite()) {
            // An explicit indent puts the marker's left edge there, relative to the text margin.
            Some(i) => {
                let i = i.clamp(
                    -coursecraft_course::PARAGRAPH_MARGIN_MAX,
                    coursecraft_course::PARAGRAPH_MARGIN_MAX,
                );
                rect.left() + text_indent + i * scale * shrink + marker_width
            }
            None => rect.left() + text_indent - (6.0 * scale * shrink).max(1.0),
        }
    };
    // Sit the marker on the first line's baseline. Line spacing makes the
    // paragraph's rows taller than the marker's, so equal tops would
    // leave the marker floating above the text.
    let shift = match (text_baseline, first_baseline(&galley)) {
        (Some(text), Some(mark)) => text - mark,
        _ => 0.0,
    };
    // A row with no glyphs has no text baseline: fall back to the marker's
    // own baseline (the marker sits at the same top), then to 0.8 of the
    // marker size, so the bullet never jumps above the line.
    let baseline_y = text_baseline
        .or_else(|| first_baseline(&galley))
        .map_or_else(
            || rect.top() + top + 0.8 * screen_marker_size,
            |base| rect.top() + top + base,
        );
    let text_size = (marker_run.size.clamp(1.0, 400.0) * scale * shrink).max(1.0);
    let mut chars = text.chars();
    let single = match (chars.next(), chars.next()) {
        (Some(ch), None) => Some(ch),
        _ => None,
    };
    let vector = match single {
        Some(ch)
            if style.list == ListKind::Bullet
                && icon_side.is_none()
                && marker_needs_vector(&galley, ch) =>
        {
            Some(VectorBullet {
                ch,
                size: screen_marker_size,
                color: marker_color,
                baseline_y,
                text_size,
            })
        }
        _ => None,
    };
    let icon = icon_side.and_then(|side| {
        let bullet = style.bullet_icon.as_ref()?;
        // The icon sits on the middle of the lower-case letters, like a vector bullet.
        let centre = pos2(right - side * 0.5, baseline_y - 0.27 * text_size);
        if !centre.x.is_finite() || !centre.y.is_finite() {
            return None;
        }
        Some(IconMarker {
            icon: Arc::new(crate::compose::ResolvedIcon {
                path: bullet.path.clone(),
                even_odd: bullet.even_odd,
                fill: marker_color,
                outline: None,
                background: None,
            }),
            rect: Rect::from_center_size(centre, egui::vec2(side, side)),
        })
    });
    // A symbol drawn from a font sits on its own baseline, which puts arrows and
    // shapes too low or high: move its ink to the middle of the lower-case letters.
    let ink_shift = match single {
        Some(ch)
            if style.list == ListKind::Bullet
                && vector.is_none()
                && icon.is_none()
                && !ch.is_alphanumeric() =>
        {
            font_bullet_ink_shift(&galley, text_size)
        }
        _ => 0.0,
    };
    Some(LaidMarker {
        galley,
        pos: pos2(right, rect.top() + top + shift + ink_shift),
        vector,
        icon,
    })
}

/// A paragraph's text indent and, for a paragraph without a marker, its first-line indent,
/// in screen points. `unit` is the slide scale times the autofit shrink.
fn paragraph_indents(style: &Paragraph, level: u8, unit: f32) -> (f32, f32) {
    let step = INDENT_STEP * unit;
    let level_indent = f32::from(level) * step;
    let text_indent = match style.margin_left.filter(|m| m.is_finite()) {
        // An explicit margin replaces the per-level indent.
        Some(margin) => margin.clamp(0.0, coursecraft_course::PARAGRAPH_MARGIN_MAX) * unit,
        None if style.list == ListKind::None => level_indent,
        None => level_indent + step,
    };
    // A first-line indent on a paragraph without a marker moves its first line right.
    let first_line = match style.indent.filter(|i| i.is_finite() && *i > 0.0) {
        Some(i) if style.list == ListKind::None => {
            i.min(coursecraft_course::PARAGRAPH_MARGIN_MAX) * unit
        }
        _ => 0.0,
    };
    (text_indent, first_line)
}

/// A marker's size in slide pixels: the relative size wins, then the absolute one, then the
/// first run's size.
fn marker_size_for(style: &Paragraph, run_size: f32) -> f32 {
    if let Some(scale) = style.bullet_scale.filter(|s| s.is_finite()) {
        return run_size
            * scale.clamp(
                coursecraft_course::BULLET_SCALE_MIN,
                coursecraft_course::BULLET_SCALE_MAX,
            );
    }
    style.bullet_size.unwrap_or(run_size)
}

/// How far to move a font-drawn bullet symbol down so the middle of its ink sits 0.27 of the
/// text size above the baseline, like a vector bullet. `0` when the glyph has no ink.
fn font_bullet_ink_shift(galley: &egui::Galley, text_size: f32) -> f32 {
    let Some(glyph) = galley.rows.first().and_then(|row| row.glyphs.first()) else {
        return 0.0;
    };
    if glyph.uv_rect.is_nothing() || glyph.uv_rect.size.y <= 0.0 {
        return 0.0;
    }
    let ink_centre = glyph.uv_rect.offset.y + glyph.uv_rect.size.y * 0.5;
    let shift = -0.27 * text_size - ink_centre;
    if shift.is_finite() {
        shift.clamp(-text_size, text_size)
    } else {
        0.0
    }
}

/// A custom bullet cut to [`coursecraft_course::BULLET_MAX_BYTES`] at a character boundary.
fn cap_bullet(bullet: &str) -> &str {
    let mut end = bullet.len().min(coursecraft_course::BULLET_MAX_BYTES);
    while !bullet.is_char_boundary(end) {
        end -= 1;
    }
    &bullet[..end]
}

/// Largest number written as a Roman numeral.
const ROMAN_MAX: u32 = 3999;

pub(crate) fn format_number_scheme(number: u32, scheme: NumberScheme) -> String {
    use NumberScheme as N;
    let value = number.max(1);
    // (counting system, text before, text after)
    let (system, before, after) = match scheme {
        N::ArabicPeriod => (Counting::Arabic, "", "."),
        N::ArabicParenR => (Counting::Arabic, "", ")"),
        N::ArabicParenBoth => (Counting::Arabic, "(", ")"),
        N::ArabicPlain => (Counting::Arabic, "", ""),
        N::AlphaLcPeriod => (Counting::AlphaLc, "", "."),
        N::AlphaLcParenR => (Counting::AlphaLc, "", ")"),
        N::AlphaLcParenBoth => (Counting::AlphaLc, "(", ")"),
        N::AlphaUcPeriod => (Counting::AlphaUc, "", "."),
        N::AlphaUcParenR => (Counting::AlphaUc, "", ")"),
        N::AlphaUcParenBoth => (Counting::AlphaUc, "(", ")"),
        N::RomanLcPeriod => (Counting::RomanLc, "", "."),
        N::RomanLcParenR => (Counting::RomanLc, "", ")"),
        N::RomanLcParenBoth => (Counting::RomanLc, "(", ")"),
        N::RomanUcPeriod => (Counting::RomanUc, "", "."),
        N::RomanUcParenR => (Counting::RomanUc, "", ")"),
        N::RomanUcParenBoth => (Counting::RomanUc, "(", ")"),
    };
    let body = match system {
        Counting::Arabic => value.to_string(),
        Counting::AlphaLc => alpha(value),
        Counting::AlphaUc => alpha(value).to_ascii_uppercase(),
        // Roman numerals stop at 3999; larger values fall back to digits so a
        // hostile `start_at` cannot build a megabyte of `m` (N77).
        Counting::RomanLc | Counting::RomanUc if value > ROMAN_MAX => value.to_string(),
        Counting::RomanLc => roman(value),
        Counting::RomanUc => roman(value).to_ascii_uppercase(),
    };
    format!("{before}{body}{after}")
}

#[derive(Clone, Copy)]
enum Counting {
    Arabic,
    AlphaLc,
    AlphaUc,
    RomanLc,
    RomanUc,
}

fn alpha(mut value: u32) -> String {
    let mut out = String::new();
    while value > 0 {
        let digit = ((value - 1) % 26) as u8;
        out.insert(0, char::from(b'a' + digit));
        value = (value - 1) / 26;
    }
    if out.is_empty() {
        out.push('a');
    }
    out
}

fn roman(value: u32) -> String {
    const PAIRS: &[(u32, &str)] = &[
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut value = value;
    let mut out = String::new();
    for (amount, glyph) in PAIRS {
        while value >= *amount {
            out.push_str(glyph);
            value -= amount;
        }
    }
    if out.is_empty() {
        out.push('i');
    }
    out
}

fn paragraph_alignment(align: Align, rtl: bool, wrap: bool) -> (egui::Align, bool, bool) {
    if !rtl {
        return (halign(align), true, false);
    }
    match align {
        Align::Left => (egui::Align::RIGHT, false, false),
        Align::Right => (egui::Align::LEFT, false, false),
        Align::Center => (egui::Align::Center, true, false),
        Align::Justify if wrap => (egui::Align::LEFT, true, true),
        Align::Justify => (egui::Align::RIGHT, false, false),
    }
}

fn paragraph_origin(
    align: Align,
    rtl: bool,
    wrap: bool,
    width: f32,
    indent: f32,
    laid: f32,
) -> f32 {
    let available = (width - indent).max(1.0);
    match (align, rtl) {
        (Align::Justify, true) if wrap => available - laid,
        (Align::Left | Align::Justify, true) => width - indent,
        (Align::Right, true) => 0.0,
        (Align::Center, true) => available * 0.5,
        (Align::Left | Align::Justify, false) => indent,
        (Align::Right, false) => width,
        (Align::Center, false) => indent + available * 0.5,
    }
}

fn halign(align: Align) -> egui::Align {
    match align {
        Align::Left | Align::Justify => egui::Align::LEFT,
        Align::Center => egui::Align::Center,
        Align::Right => egui::Align::RIGHT,
    }
}

/// Spread extra horizontal space on wrapped lines across inter-word spaces
/// so each non-final line fills `target_width`, snapping each word's start
/// to whole physical pixels for crisp rendering.
///
/// Updates both `row.glyphs` (for hit testing, cursor placement, underlines and
/// links) and `row.visuals.mesh` (which egui actually renders), plus the row
/// and galley bounding boxes.
/// Position tab-delimited segments on each row according to `tab_stops` and
/// `default_tab_stop` (both in slide pixels, scaled by `px_scale`).
fn apply_tab_stops(
    galley: &mut Arc<egui::Galley>,
    tab_stops: &[coursecraft_course::TabStop],
    default_tab_stop: Option<f32>,
    px_scale: f32,
) {
    if !galley
        .rows
        .iter()
        .any(|row| row.glyphs.iter().any(|gl| gl.chr == '\t'))
    {
        return;
    }
    let px_scale = if px_scale.is_finite() && px_scale > 0.0 {
        px_scale
    } else {
        1.0
    };
    let interval = default_tab_stop
        .filter(|v| v.is_finite())
        .unwrap_or(48.0)
        .clamp(1.0, 2000.0)
        * px_scale;
    if !interval.is_finite() || interval <= 0.0 {
        return;
    }
    let g = Arc::make_mut(galley);
    let halign = g.job.halign;
    for placed_row in &mut g.rows {
        if !placed_row.glyphs.iter().any(|gl| gl.chr == '\t') {
            continue;
        }
        let row = Arc::make_mut(&mut placed_row.row);
        let glyph_vertex_end = row
            .visuals
            .glyph_vertex_range
            .end
            .min(row.visuals.mesh.vertices.len());
        let len = row.glyphs.len();
        let mut i = 0usize;
        while i < len {
            if row.glyphs[i].chr != '\t' {
                i += 1;
                continue;
            }
            let x = if i == 0 {
                row.glyphs[0].pos.x.max(0.0)
            } else {
                (row.glyphs[i - 1].pos.x + row.glyphs[i - 1].advance_width).max(0.0)
            };
            if !x.is_finite() {
                break;
            }
            let (stop_pos, stop_kind) = tab_stops
                .iter()
                .filter(|s| s.pos.is_finite())
                .map(|s| (s.pos.clamp(0.0, 10_000.0) * px_scale, s.kind))
                .filter(|(pos, _)| pos.is_finite() && *pos > x + 0.5)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap_or_else(|| {
                    let next = ((x / interval).floor() + 1.0) * interval;
                    (next, coursecraft_course::TabStopKind::Left)
                });
            let seg_start = i + 1;
            let seg_end = row.glyphs[seg_start..]
                .iter()
                .position(|gl| gl.chr == '\t')
                .map_or(len, |p| seg_start + p);
            let (seg_w, dec_w, seg_orig_start_x) = if seg_start < seg_end {
                let start_x = row.glyphs[seg_start].pos.x;
                let end_x = row.glyphs[seg_start..seg_end]
                    .iter()
                    .map(|gl| gl.pos.x + gl.advance_width)
                    .fold(start_x, f32::max);
                let w = (end_x - start_x).max(0.0);
                let dw = row.glyphs[seg_start..seg_end]
                    .iter()
                    .find(|gl| gl.chr == '.')
                    .map_or(w, |dot| (dot.pos.x - start_x).max(0.0));
                (w, dw, start_x)
            } else {
                (0.0, 0.0, x)
            };
            let target_x = match stop_kind {
                coursecraft_course::TabStopKind::Left => stop_pos,
                coursecraft_course::TabStopKind::Center => (stop_pos - seg_w * 0.5).max(x + 2.0),
                coursecraft_course::TabStopKind::Right => (stop_pos - seg_w).max(x + 2.0),
                coursecraft_course::TabStopKind::Decimal => (stop_pos - dec_w).max(x + 2.0),
            };
            row.glyphs[i].pos.x = x;
            row.glyphs[i].advance_width = (target_x - x).max(0.0);
            if seg_start < seg_end {
                let shift = target_x - seg_orig_start_x;
                if shift.is_finite() && shift.abs() > 1e-4 {
                    for glyph in &mut row.glyphs[seg_start..seg_end] {
                        glyph.pos.x += shift;
                        if !glyph.uv_rect.is_nothing() {
                            let v_start = glyph.first_vertex as usize;
                            let v_end = v_start.saturating_add(4);
                            if v_end <= glyph_vertex_end {
                                for vertex in &mut row.visuals.mesh.vertices[v_start..v_end] {
                                    vertex.pos.x += shift;
                                }
                            }
                        }
                    }
                }
            }
            i = seg_end;
        }
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
        let row_w = row
            .glyphs
            .iter()
            .map(|gl| gl.pos.x + gl.advance_width)
            .fold(0.0f32, f32::max);
        if !row.glyphs.is_empty() && row_w.is_finite() {
            row.size.x = row_w;
        }
        let new_row_w = row.size.x;
        placed_row.pos.x = match halign {
            egui::Align::Min => 0.0,
            egui::Align::Center => -new_row_w * 0.5,
            egui::Align::Max => -new_row_w,
        };
    }
    let mut rect = egui::Rect::ZERO;
    let mut mesh_bounds = egui::Rect::NOTHING;
    for placed_row in &g.rows {
        rect |= placed_row.rect();
        mesh_bounds |= placed_row
            .visuals
            .mesh_bounds
            .translate(placed_row.pos.to_vec2());
    }
    g.rect = rect;
    g.mesh_bounds = mesh_bounds;
}

pub fn justify_galley(galley: &mut Arc<egui::Galley>, target_width: f32) {
    justify_galley_snapped(galley, target_width, 1.0, 0.0);
}

/// Like [`justify_galley`], but snaps each word's screen x
/// (`origin_x + row.pos.x + glyph.pos.x`) to `1.0 / pixels_per_point` so
/// glyphs land on whole physical pixels at any zoom or DPI scale.
pub fn justify_galley_snapped(
    galley: &mut Arc<egui::Galley>,
    target_width: f32,
    pixels_per_point: f32,
    origin_x: f32,
) {
    if !target_width.is_finite() || target_width <= 0.0 {
        return;
    }
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let origin_x = if origin_x.is_finite() { origin_x } else { 0.0 };

    let g = Arc::make_mut(galley);
    let row_count = g.rows.len();
    for (row_idx, placed_row) in g.rows.iter_mut().enumerate() {
        let is_last = row_idx + 1 == row_count;
        // The snapping stretcher below reads glyphs left to right; egui has
        // already stretched RTL rows, as the slide path leaves them.
        if is_last || placed_row.ends_with_newline || placed_row.rtl_paragraph {
            continue;
        }
        let glyphs = &placed_row.glyphs;
        let Some(first_non_ws) = glyphs.iter().position(|glyph| !glyph.chr.is_whitespace()) else {
            continue;
        };
        let Some(last_non_ws) = glyphs.iter().rposition(|glyph| !glyph.chr.is_whitespace()) else {
            continue;
        };
        let effective_end = last_non_ws + 1;
        let content_left_orig = glyphs[first_non_ws..effective_end]
            .iter()
            .map(|glyph| glyph.pos.x)
            .fold(f32::INFINITY, f32::min);
        let content_right = glyphs[..effective_end]
            .iter()
            .map(|glyph| glyph.pos.x + glyph.advance_width)
            .fold(0.0f32, f32::max);
        let extra = target_width - content_right;
        if extra <= 0.5 || !extra.is_finite() {
            continue;
        }
        let space_count = glyphs[first_non_ws..effective_end]
            .iter()
            .filter(|glyph| glyph.chr == ' ')
            .count();
        if space_count == 0 {
            continue;
        }
        let per_space = extra / space_count as f32;
        let row_origin_x = origin_x + placed_row.pos.x;
        let row = Arc::make_mut(&mut placed_row.row);
        let glyph_vertex_end = row
            .visuals
            .glyph_vertex_range
            .end
            .min(row.visuals.mesh.vertices.len());
        let mut ideal_shift = 0.0f32;
        let mut word_shift = 0.0f32;
        let mut in_word = false;
        for (idx, glyph) in row.glyphs.iter_mut().enumerate() {
            let is_ws = glyph.chr.is_whitespace();
            let active_shift = if idx >= first_non_ws && idx < effective_end && !is_ws {
                if !in_word {
                    in_word = true;
                    let screen_x = row_origin_x + glyph.pos.x + ideal_shift;
                    let snapped_screen_x = (screen_x * ppp).round() / ppp;
                    word_shift = snapped_screen_x - row_origin_x - glyph.pos.x;
                }
                word_shift
            } else {
                in_word = false;
                ideal_shift
            };
            glyph.pos.x += active_shift;
            if active_shift != 0.0 && !glyph.uv_rect.is_nothing() {
                let v_start = glyph.first_vertex as usize;
                let v_end = v_start.saturating_add(4);
                if v_end <= glyph_vertex_end {
                    for vertex in &mut row.visuals.mesh.vertices[v_start..v_end] {
                        vertex.pos.x += active_shift;
                    }
                }
            }
            if idx >= first_non_ws && idx < effective_end && glyph.chr == ' ' {
                ideal_shift += per_space;
            }
        }
        // Stretch any row-wide strikethrough/underline hline vertices that
        // epaint appended after the glyph vertices.
        if glyph_vertex_end < row.visuals.mesh.vertices.len() && content_right > 0.0 {
            let new_left = row.glyphs[first_non_ws..effective_end]
                .iter()
                .map(|glyph| glyph.pos.x)
                .fold(f32::INFINITY, f32::min);
            let new_right = row.glyphs[first_non_ws..effective_end]
                .iter()
                .map(|glyph| glyph.pos.x + glyph.advance_width)
                .fold(0.0f32, f32::max);
            let old_span = content_right - content_left_orig;
            if old_span > 0.5 && old_span.is_finite() {
                let scale_x = (new_right - new_left) / old_span;
                for vertex in &mut row.visuals.mesh.vertices[glyph_vertex_end..] {
                    vertex.pos.x = new_left + (vertex.pos.x - content_left_orig) * scale_x;
                }
            }
        }
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
        row.size.x = target_width;
    }

    let mut rect = egui::Rect::ZERO;
    let mut mesh_bounds = egui::Rect::NOTHING;
    for placed_row in &g.rows {
        rect |= placed_row.rect();
        mesh_bounds |= placed_row
            .visuals
            .mesh_bounds
            .translate(placed_row.pos.to_vec2());
    }
    g.rect = rect;
    g.mesh_bounds = mesh_bounds;
}

fn is_vector_bullet_char(ch: char) -> bool {
    matches!(
        ch,
        '★' | '☆'
            | '✔'
            | '✓'
            | '➤'
            | '➢'
            | '➔'
            | '→'
            | '◆'
            | '◇'
            | '►'
            | '▶'
            | '▪'
            | '■'
            | '□'
            | '●'
            | '○'
            | '•'
    )
}

fn marker_needs_vector(galley: &egui::Galley, ch: char) -> bool {
    if is_vector_bullet_char(ch) {
        return true;
    }
    galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .is_some_and(|glyph| glyph.chr == '\u{FFFD}' || glyph.uv_rect.size.x <= 0.0)
}

/// Where a vector bullet's centre sits: left of the marker's right edge and 0.27
/// of the text size above the baseline, which is the middle of the lower-case letters.
#[must_use]
pub fn vector_bullet_centre(marker: &LaidMarker) -> Option<Pos2> {
    let vb = marker.vector?;
    let r = (vb.size * 0.28).max(1.8);
    Some(pos2(
        marker.pos.x - r * 1.1,
        vb.baseline_y - 0.27 * vb.text_size,
    ))
}

/// Draw one bullet or number marker (vector symbol when the font lacks it,
/// otherwise the laid-out galley). Shared across text boxes, shapes and tables.
pub fn paint_marker(painter: &egui::Painter, marker: &LaidMarker, fallback_color: Color32) {
    if let Some(icon) = &marker.icon {
        crate::vector_icon::paint_icon(painter, icon.rect, 1.0, &icon.icon, |c| c);
        return;
    }
    if let Some(vb) = marker.vector {
        let r = (vb.size * 0.28).max(1.8);
        let Some(centre) = vector_bullet_centre(marker) else {
            return;
        };
        let (cx, cy) = (centre.x, centre.y);
        let color = vb.color;
        let stroke = Stroke::new((r * 0.35).max(1.0), color);
        match vb.ch {
            '★' | '☆' => {
                let mut pts = Vec::with_capacity(10);
                for i in 0..10 {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                    let rad = if i % 2 == 0 { r * 1.25 } else { r * 0.52 };
                    pts.push(pos2(cx + rad * angle.cos(), cy + rad * angle.sin()));
                }
                if vb.ch == '★' {
                    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
                } else {
                    painter.add(egui::Shape::closed_line(pts, stroke));
                }
            }
            '✔' | '✓' => {
                let pts = vec![
                    pos2(cx - r * 0.9, cy + r * 0.05),
                    pos2(cx - r * 0.2, cy + r * 0.75),
                    pos2(cx + r * 1.0, cy - r * 0.65),
                ];
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new((r * 0.45).max(1.2), color),
                ));
            }
            '➤' | '➢' | '►' | '▶' => {
                let pts = vec![
                    pos2(cx - r * 0.75, cy - r * 0.85),
                    pos2(cx + r * 0.95, cy),
                    pos2(cx - r * 0.75, cy + r * 0.85),
                ];
                painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            }
            '➔' | '→' => {
                let line_y = cy;
                painter.line_segment(
                    [pos2(cx - r * 0.95, line_y), pos2(cx + r * 0.5, line_y)],
                    stroke,
                );
                let head = vec![
                    pos2(cx + r * 0.2, cy - r * 0.6),
                    pos2(cx + r * 1.0, cy),
                    pos2(cx + r * 0.2, cy + r * 0.6),
                ];
                painter.add(egui::Shape::convex_polygon(head, color, Stroke::NONE));
            }
            '◆' | '◇' => {
                let pts = vec![
                    pos2(cx, cy - r),
                    pos2(cx + r, cy),
                    pos2(cx, cy + r),
                    pos2(cx - r, cy),
                ];
                if vb.ch == '◆' {
                    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
                } else {
                    painter.add(egui::Shape::closed_line(pts, stroke));
                }
            }
            '▪' | '■' | '□' => {
                let side = if vb.ch == '▪' { r * 0.72 } else { r * 0.9 };
                let rect = Rect::from_center_size(pos2(cx, cy), egui::vec2(side * 2.0, side * 2.0));
                if vb.ch == '□' {
                    painter.rect_stroke(
                        rect,
                        egui::CornerRadius::ZERO,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                } else {
                    painter.rect_filled(rect, egui::CornerRadius::ZERO, color);
                }
            }
            '○' => {
                painter.circle_stroke(pos2(cx, cy), r * 0.75, stroke);
            }
            _ => {
                let rad = if vb.ch == '•' { r * 0.65 } else { r * 0.8 };
                painter.circle_filled(pos2(cx, cy), rad, color);
            }
        }
    } else {
        painter.galley(marker.pos, marker.galley.clone(), fallback_color);
    }
}

/// Distance from a galley's top to the baseline of its first glyph.
pub(crate) fn first_baseline(galley: &egui::Galley) -> Option<f32> {
    let row = galley.rows.first()?;
    let glyph = row.glyphs.first()?;
    let y = row.pos.y + glyph.pos.y;
    y.is_finite().then_some(y)
}

fn marker_text(
    ctx: &Context,
    text: &str,
    run: &ResolvedTextRun,
    scale: f32,
    shrink: f32,
    marker_size: f32,
    color: Color32,
) -> Option<(Arc<egui::Galley>, f32)> {
    let size = (marker_size.clamp(1.0, 400.0) * scale * shrink).max(1.0);
    let (font_id, slant) = crate::font::slide_font_styled(
        ctx,
        run.font.as_deref(),
        coursecraft_course::effective_weight(run.bold, run.weight),
        run.italic,
        size,
    );
    crate::font::ensure_family_coverage(ctx, &font_id.family, text);
    let mut job = LayoutJob {
        halign: egui::Align::RIGHT,
        break_on_newline: false,
        ..Default::default()
    };
    apply_text_language(ctx, &mut job);
    job.append(
        text,
        0.0,
        TextFormat {
            font_id,
            italics: slant,
            color,
            ..Default::default()
        },
    );
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let width = galley.size().x;
    Some((galley, width))
}

#[allow(clippy::too_many_arguments)]
/// A line's height for paragraph `style`: its exact or minimum height in slide
/// pixels times `px_scale`, else its multiple of the font's `row_height`.
fn paragraph_line_height(style: &Paragraph, row_height: f32, size: f32, px_scale: f32) -> f32 {
    if let Some(height) = style.line_height {
        return height.line(row_height, px_scale).max(1.0);
    }
    let spacing = if style.line_spacing.is_finite() {
        style.line_spacing.clamp(0.8, 3.0)
    } else {
        1.0
    };
    (row_height * spacing).max(size * 0.5)
}

#[allow(clippy::too_many_arguments)]
fn layout_at(
    ctx: &Context,
    rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    valign: VAlign,
    shrink: f32,
    wrap: bool,
    columns: u8,
    column_gap: f32,
    justify_x_offset: f32,
) -> LaidText {
    let shrink = if shrink.is_finite() {
        shrink.clamp(AUTOFIT_MIN_SCALE, 1.0)
    } else {
        1.0
    };
    let cols = columns.clamp(1, coursecraft_course::MAX_TEXT_COLUMNS) as usize;
    let gap_px = if cols > 1 && column_gap.is_finite() {
        column_gap.clamp(0.0, coursecraft_course::MAX_COLUMN_GAP) * scale
    } else {
        0.0
    };
    let col_w = if cols > 1 {
        ((rect.width() - gap_px * (cols - 1) as f32) / cols as f32).max(1.0)
    } else {
        rect.width()
    };
    let split = split_paragraphs(runs);
    let mut laid = Vec::with_capacity(split.len());
    let mut links = Vec::new();
    let mut link_groups = LinkGroups::default();
    let mut col = 0usize;
    let mut col_y = 0.0f32;
    let mut max_col_y = 0.0f32;
    let mut max_width = 0.0f32;
    let mut levels = [LevelState::default(); 5];
    let mut previous_list: Option<ListKind> = None;
    let mut previous_rtl = false;

    for (index, paragraph_runs) in split.iter().enumerate() {
        let style = paragraphs.get(index).cloned().unwrap_or_default();
        let level = style.level.min(4);
        // Spaces are slide pixels, so they scale with the slide like the font sizes.
        let space_before = if style.space_before.is_finite() {
            style.space_before.clamp(0.0, 200.0) * scale * shrink
        } else {
            0.0
        };
        let space_after = if style.space_after.is_finite() {
            style.space_after.clamp(0.0, 200.0) * scale * shrink
        } else {
            0.0
        };
        let (text_indent, first_line) = paragraph_indents(&style, level, scale * shrink);
        let content_width = (col_w - text_indent).max(1.0);
        let marker = marker_for(&mut levels, &mut previous_list, &style, level);
        let paragraph_text: String = paragraph_runs.iter().map(|r| r.text.as_str()).collect();
        let resolved = resolve_paragraph_direction(&style, &paragraph_text, previous_rtl);
        let rtl = resolved.rtl;
        previous_rtl = rtl;

        let (job_halign, halign_min_is_start, job_justify) = paragraph_alignment(align, rtl, wrap);
        let mut job = LayoutJob {
            halign: job_halign,
            halign_min_is_start,
            justify: job_justify,
            direction: resolved.job_direction,
            wrap: TextWrapping {
                max_width: if wrap { content_width } else { f32::INFINITY },
                ..Default::default()
            },
            break_on_newline: false,
            ..Default::default()
        };
        apply_text_language(ctx, &mut job);
        let mut shadow_job: Option<LayoutJob> =
            paragraph_runs.iter().any(|r| r.shadow).then(|| LayoutJob {
                halign: job.halign,
                halign_min_is_start: job.halign_min_is_start,
                justify: job.justify,
                direction: job.direction,
                wrap: job.wrap.clone(),
                break_on_newline: false,
                language: job.language.clone(),
                ..Default::default()
            });
        let RunBatchOutput {
            spans,
            underlines,
            highlights,
            paragraph_shift,
            shadow_offset,
        } = append_paragraph_runs(
            ctx,
            paragraph_runs,
            &style,
            scale,
            shrink,
            first_line,
            &mut job,
            shadow_job.as_mut(),
            &mut link_groups,
        );
        let mut galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        apply_rtl_first_line_indent(&mut galley, align, rtl, wrap, first_line);
        let origin = paragraph_origin(align, rtl, wrap, col_w, text_indent, galley.rect.width());
        let align_x_in_col = |col_x: f32| rect.left() + col_x + origin;
        let x = align_x_in_col(0.0);
        // Tab stops are positioned from the left in glyph order; they do not
        // apply to a right-to-left paragraph (its tabs keep their advance).
        if !rtl {
            apply_tab_stops(
                &mut galley,
                &style.tab_stops,
                style.default_tab_stop,
                scale * shrink,
            );
        }
        // Justified right-to-left rows are stretched by egui (`job.justify`
        // above); the snapping stretcher here reads glyphs left to right.
        if align == Align::Justify && wrap && !rtl {
            justify_galley_snapped(
                &mut galley,
                content_width,
                ctx.pixels_per_point(),
                x + justify_x_offset,
            );
        }
        let shadow = shadow_job.map(|job| {
            let mut shadow_galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
            apply_rtl_first_line_indent(&mut shadow_galley, align, rtl, wrap, first_line);
            if !rtl {
                apply_tab_stops(
                    &mut shadow_galley,
                    &style.tab_stops,
                    style.default_tab_stop,
                    scale * shrink,
                );
            }
            if align == Align::Justify && wrap && !rtl {
                justify_galley_snapped(
                    &mut shadow_galley,
                    content_width,
                    ctx.pixels_per_point(),
                    x + justify_x_offset,
                );
            }
            (shadow_galley, egui::vec2(shadow_offset, shadow_offset))
        });
        let shift_y = paragraph_shift.unwrap_or(0.0);
        if cols <= 1 {
            let galley_h = galley.size().y;
            let indent_width = text_indent + galley.size().x;
            max_width = max_width.max(indent_width);

            let top = col_y + space_before + shift_y;
            let paragraph_pos = pos2(x, rect.top() + top);
            let paragraph_galley = galley.clone();
            let marker = marker.and_then(|text| {
                build_marker(
                    ctx,
                    &MarkerContext {
                        rect,
                        scale,
                        shrink,
                        text_indent,
                        top,
                        rtl,
                    },
                    &style,
                    paragraph_runs.first()?,
                    &text,
                    first_baseline(&paragraph_galley),
                )
            });
            laid.push(LaidParagraph {
                galley: galley.clone(),
                pos: paragraph_pos,
                marker,
                indent: text_indent,
                height: space_before + galley_h + space_after,
                underlines,
                highlights,
                shadow,
            });

            links.extend(collect_links(&galley, paragraph_pos, &spans));
            col_y = col_y + space_before + galley_h + space_after;
            max_col_y = max_col_y.max(col_y);
        } else {
            let mut flow = ColumnFlowState {
                ctx,
                rect,
                scale,
                shrink,
                cols,
                col_w,
                gap_px,
                text_indent,
                rtl,
                space_before,
                space_after,
                shift_y,
                align_x_in_col: &align_x_in_col,
                style: &style,
                first_run: paragraph_runs.first(),
                marker: marker.as_deref(),
                galley: &galley,
                shadow: shadow.as_ref(),
                underlines: &underlines,
                highlights: &highlights,
                spans: &spans,
                col: &mut col,
                col_y: &mut col_y,
                max_col_y: &mut max_col_y,
                max_width: &mut max_width,
                laid: &mut laid,
                links: &mut links,
            };
            flow.push_paragraph(index == 0);
        }
    }

    let y_offset = if cols > 1 && col > 0 {
        0.0
    } else {
        match valign {
            VAlign::Top => 0.0,
            // Text taller than its box stays centred and spills out evenly above and below.
            VAlign::Middle => (rect.height() - max_col_y) * 0.5,
            VAlign::Bottom => (rect.height() - max_col_y).max(0.0),
        }
    };
    if y_offset != 0.0 {
        for paragraph in &mut laid {
            paragraph.pos.y += y_offset;
            if let Some(marker) = &mut paragraph.marker {
                marker.pos.y += y_offset;
                if let Some(vb) = &mut marker.vector {
                    vb.baseline_y += y_offset;
                }
                if let Some(icon) = &mut marker.icon {
                    icon.rect = icon.rect.translate(egui::vec2(0.0, y_offset));
                }
            }
        }
        for link in &mut links {
            link.rect = link.rect.translate(egui::vec2(0.0, y_offset));
        }
    }

    LaidText {
        paragraphs: laid,
        links,
        height: max_col_y,
        width: max_width,
        shrink,
    }
}

struct RunBatchOutput {
    spans: Vec<(usize, usize, Link, String, usize)>,
    underlines: Vec<(usize, usize, UnderlineSpec)>,
    highlights: Vec<(usize, usize, Color32)>,
    paragraph_shift: Option<f32>,
    shadow_offset: f32,
}

#[allow(clippy::too_many_arguments)]
fn append_paragraph_runs(
    ctx: &Context,
    paragraph_runs: &[ResolvedTextRun],
    style: &Paragraph,
    scale: f32,
    shrink: f32,
    first_line: f32,
    job: &mut LayoutJob,
    mut shadow_job: Option<&mut LayoutJob>,
    link_groups: &mut LinkGroups,
) -> RunBatchOutput {
    let mut spans: Vec<(usize, usize, Link, String, usize)> = Vec::new();
    let mut underlines: Vec<(usize, usize, UnderlineSpec)> = Vec::new();
    let mut highlights: Vec<(usize, usize, Color32)> = Vec::new();
    let mut paragraph_shift: Option<f32> = None;
    let mut shadow_offset = 0.0f32;
    let mut char_count = 0usize;
    for (run_index, run) in paragraph_runs.iter().enumerate() {
        let leading = first_line * f32::from(u8::from(run_index == 0));
        let start = char_count;
        let size = (run.size.clamp(1.0, 400.0) * scale * shrink).max(1.0);
        let (size, valign) = match run.baseline {
            coursecraft_course::Baseline::Normal => (size, egui::Align::BOTTOM),
            coursecraft_course::Baseline::Superscript => {
                ((size * SCRIPT_SCALE).max(1.0), egui::Align::TOP)
            }
            coursecraft_course::Baseline::Subscript => {
                ((size * SCRIPT_SCALE).max(1.0), egui::Align::BOTTOM)
            }
        };
        let letter_spacing =
            coursecraft_course::clamp_letter_spacing(run.letter_spacing) * scale * shrink;
        let strike = if run.strikethrough {
            Stroke::new((scale * shrink).max(1.0), run.color)
        } else {
            Stroke::NONE
        };
        let (font_id, slant) = crate::font::slide_font_styled(
            ctx,
            run.font.as_deref(),
            coursecraft_course::effective_weight(run.bold, run.weight),
            run.italic,
            size,
        );
        crate::font::ensure_family_coverage(ctx, &font_id.family, &run.text);
        let run_shift = crate::font::baseline_shift(ctx, &font_id);
        paragraph_shift = Some(paragraph_shift.map_or(run_shift, |s| s.min(run_shift)));
        let row_height = ctx.fonts_mut(|fonts| fonts.row_height(&font_id));
        let line_height = paragraph_line_height(style, row_height, size, scale * shrink);
        let underline_spec = (run.underline || run.link.is_some()).then(|| UnderlineSpec {
            style: run
                .underline_style
                .unwrap_or(coursecraft_course::UnderlineStyle::Single),
            color: run.underline_color.unwrap_or(run.color),
            width: (scale * shrink).max(1.0),
        });
        let cap_spans = caps_display_spans(ctx, &font_id, &run.text, size, run.caps, false);
        for (span_idx, (span_text, span_size)) in cap_spans.iter().enumerate() {
            let span_leading = if span_idx == 0 { leading } else { 0.0 };
            let span_font_id = if (*span_size - size).abs() > 0.01 {
                let mut f = font_id.clone();
                f.size = *span_size;
                f
            } else {
                font_id.clone()
            };
            char_count = char_count.saturating_add(span_text.chars().count());
            if let Some(s_job) = shadow_job.as_deref_mut() {
                let shadow_color = if run.shadow {
                    shadow_color_for(run.color)
                } else {
                    Color32::TRANSPARENT
                };
                if run.shadow {
                    shadow_offset = shadow_offset.max(shadow_offset_for(size));
                }
                s_job.append(
                    span_text,
                    span_leading,
                    TextFormat {
                        font_id: span_font_id.clone(),
                        italics: slant,
                        color: shadow_color,
                        line_height: Some(line_height),
                        extra_letter_spacing: letter_spacing,
                        valign,
                        ..Default::default()
                    },
                );
            }
            job.append(
                span_text,
                span_leading,
                TextFormat {
                    font_id: span_font_id,
                    italics: slant,
                    color: run.color,
                    line_height: Some(line_height),
                    strikethrough: strike,
                    extra_letter_spacing: letter_spacing,
                    valign,
                    ..Default::default()
                },
            );
        }
        if let Some(spec) = underline_spec {
            underlines.push((start, char_count, spec));
        }
        if let Some(highlight) = run.highlight {
            highlights.push((start, char_count, highlight));
        }
        if let Some(link) = &run.link {
            let group = link_groups.link_run(link, &run.text);
            spans.push((start, char_count, link.clone(), run.text.clone(), group));
        } else {
            link_groups.plain_run(&run.text);
        }
    }
    RunBatchOutput {
        spans,
        underlines,
        highlights,
        paragraph_shift,
        shadow_offset,
    }
}

struct ColumnFlowState<'a> {
    ctx: &'a Context,
    rect: Rect,
    scale: f32,
    shrink: f32,
    cols: usize,
    col_w: f32,
    gap_px: f32,
    text_indent: f32,
    rtl: bool,
    space_before: f32,
    space_after: f32,
    shift_y: f32,
    align_x_in_col: &'a dyn Fn(f32) -> f32,
    style: &'a Paragraph,
    first_run: Option<&'a ResolvedTextRun>,
    marker: Option<&'a str>,
    galley: &'a Arc<egui::Galley>,
    shadow: Option<&'a (Arc<egui::Galley>, egui::Vec2)>,
    underlines: &'a [(usize, usize, UnderlineSpec)],
    highlights: &'a [(usize, usize, Color32)],
    spans: &'a [(usize, usize, Link, String, usize)],
    col: &'a mut usize,
    col_y: &'a mut f32,
    max_col_y: &'a mut f32,
    max_width: &'a mut f32,
    laid: &'a mut Vec<LaidParagraph>,
    links: &'a mut Vec<LaidLink>,
}

impl ColumnFlowState<'_> {
    fn push_paragraph(&mut self, is_first_paragraph: bool) {
        let pre_space_y = *self.col_y;
        if (*self.col_y > 0.0 || is_first_paragraph) && self.space_before > 0.0 {
            *self.col_y += self.space_before;
        }
        if self.galley.rows.is_empty() {
            *self.col_y += self.galley.size().y + self.space_after;
            *self.max_col_y = self.max_col_y.max(*self.col_y);
            return;
        }
        let mut slice_start_row = 0usize;
        let mut slice_char_offset = 0usize;
        let mut slice_start_y = *self.col_y;
        let mut is_first_slice = true;
        for row_idx in 0..self.galley.rows.len() {
            let row_h =
                self.galley.rows[row_idx].size.y + if row_idx == 0 { self.shift_y } else { 0.0 };
            if *self.col + 1 < self.cols
                && *self.col_y > 0.0
                && *self.col_y + row_h > self.rect.height() + 0.5
            {
                if row_idx > slice_start_row {
                    slice_char_offset = self.emit_slice(
                        slice_start_row,
                        row_idx,
                        slice_char_offset,
                        slice_start_y,
                        is_first_slice,
                    );
                    is_first_slice = false;
                }
                let col_used_y = if row_idx == slice_start_row && row_idx == 0 {
                    pre_space_y
                } else {
                    *self.col_y
                };
                *self.max_col_y = self.max_col_y.max(col_used_y);
                *self.col += 1;
                *self.col_y = 0.0;
                slice_start_row = row_idx;
                slice_start_y = 0.0;
            }
            *self.col_y += row_h;
        }
        self.emit_slice(
            slice_start_row,
            self.galley.rows.len(),
            slice_char_offset,
            slice_start_y,
            is_first_slice,
        );
        *self.col_y += self.space_after;
        *self.max_col_y = self.max_col_y.max(*self.col_y);
    }

    fn emit_slice(
        &mut self,
        row_start: usize,
        row_end: usize,
        char_offset: usize,
        slice_y: f32,
        is_first_slice: bool,
    ) -> usize {
        let col_x = *self.col as f32 * (self.col_w + self.gap_px);
        let top = slice_y + if is_first_slice { self.shift_y } else { 0.0 };
        let pos = pos2((self.align_x_in_col)(col_x), self.rect.top() + top);
        let sliced_galley = slice_galley(self.galley, row_start, row_end);
        let sliced_shadow = self
            .shadow
            .map(|(sg, off)| (slice_galley(sg, row_start, row_end), *off));
        let slice_chars: usize = self
            .galley
            .rows
            .get(row_start..row_end)
            .unwrap_or_default()
            .iter()
            .map(|r| r.glyphs.len())
            .sum();
        let char_end = char_offset + slice_chars;
        let slice_underlines: Vec<(usize, usize, UnderlineSpec)> = self
            .underlines
            .iter()
            .filter_map(|(s, e, spec)| {
                let lo = (*s).max(char_offset);
                let hi = (*e).min(char_end);
                (lo < hi).then(|| (lo - char_offset, hi - char_offset, *spec))
            })
            .collect();
        let slice_highlights: Vec<(usize, usize, Color32)> = self
            .highlights
            .iter()
            .filter_map(|(s, e, c)| {
                let lo = (*s).max(char_offset);
                let hi = (*e).min(char_end);
                (lo < hi).then(|| (lo - char_offset, hi - char_offset, *c))
            })
            .collect();
        let slice_spans: Vec<(usize, usize, Link, String, usize)> = self
            .spans
            .iter()
            .filter_map(|(s, e, link, txt, grp)| {
                let lo = (*s).max(char_offset);
                let hi = (*e).min(char_end);
                (lo < hi).then(|| {
                    (
                        lo - char_offset,
                        hi - char_offset,
                        link.clone(),
                        txt.clone(),
                        *grp,
                    )
                })
            })
            .collect();
        let marker = if is_first_slice {
            self.marker.and_then(|text| {
                let col_rect = Rect::from_min_size(
                    pos2(self.rect.left() + col_x, self.rect.top()),
                    egui::vec2(self.col_w, self.rect.height()),
                );
                build_marker(
                    self.ctx,
                    &MarkerContext {
                        rect: col_rect,
                        scale: self.scale,
                        shrink: self.shrink,
                        text_indent: self.text_indent,
                        top,
                        rtl: self.rtl,
                    },
                    self.style,
                    self.first_run?,
                    text,
                    first_baseline(&sliced_galley),
                )
            })
        } else {
            None
        };
        let slice_h = sliced_galley.size().y;
        // The used extent of a right-to-left slice is measured from its
        // column's start (right) edge, then offset by the columns to its
        // right, so `fits` against the full box width fails exactly when the
        // extent spills out of its own column to the left. Left-to-right
        // slices keep the extent from the box's left edge, as before.
        let slice_used = if self.rtl {
            (self.text_indent + sliced_galley.size().x) + (self.rect.width() - self.col_w).max(0.0)
        } else {
            col_x + self.text_indent + sliced_galley.size().x
        };
        *self.max_width = self.max_width.max(slice_used);
        self.links
            .extend(collect_links(&sliced_galley, pos, &slice_spans));
        self.laid.push(LaidParagraph {
            galley: sliced_galley,
            pos,
            marker,
            indent: self.text_indent,
            height: slice_h,
            underlines: slice_underlines,
            highlights: slice_highlights,
            shadow: sliced_shadow,
        });
        char_end
    }
}

fn slice_galley(galley: &Arc<egui::Galley>, row_start: usize, row_end: usize) -> Arc<egui::Galley> {
    let mut sliced = Arc::clone(galley);
    let g = Arc::make_mut(&mut sliced);
    let len = g.rows.len();
    let start = row_start.min(len);
    let end = row_end.clamp(start, len);
    g.rows = g.rows[start..end].to_vec();
    let base_y = g.rows.first().map_or(0.0, |r| r.pos.y);
    let mut rect = egui::Rect::ZERO;
    let mut mesh_bounds = egui::Rect::NOTHING;
    for row in &mut g.rows {
        row.pos.y -= base_y;
        rect |= row.rect();
        mesh_bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
    }
    g.rect = rect;
    g.mesh_bounds = mesh_bounds;
    sliced
}

fn uppercase_char_preserving_len(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

fn caps_display_spans(
    ctx: &Context,
    font_id: &egui::FontId,
    text: &str,
    size: f32,
    caps: coursecraft_course::TextCaps,
    preserve_char_len: bool,
) -> Vec<(String, f32)> {
    match caps {
        coursecraft_course::TextCaps::None => vec![(text.to_owned(), size)],
        coursecraft_course::TextCaps::AllCaps => {
            let out = if preserve_char_len {
                text.chars().map(uppercase_char_preserving_len).collect()
            } else {
                text.to_uppercase()
            };
            vec![(out, size)]
        }
        coursecraft_course::TextCaps::SmallCaps => {
            if text.is_empty() {
                return vec![(String::new(), size)];
            }
            let (has_smcp, smcp_scale, encoded) =
                crate::font::with_font_bytes(ctx, font_id, |bytes| {
                    let info = coursecraft_media::text_metrics::font_small_caps_info(bytes);
                    let encoded: Vec<Option<char>> = if info.has_smcp {
                        text.chars()
                            .map(|c| {
                                if c.is_lowercase() {
                                    coursecraft_media::text_metrics::smcp_encoded_char(bytes, c)
                                } else {
                                    None
                                }
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    (info.has_smcp, info.scale, encoded)
                })
                .unwrap_or((false, 0.75, Vec::new()));
            let small_size = (size * smcp_scale).max(1.0);
            let mut spans: Vec<(String, f32)> = Vec::new();
            let mut buf = String::new();
            let mut cur_size = size;
            for (idx, c) in text.chars().enumerate() {
                let (out_ch, target_size) = if c.is_lowercase() {
                    if has_smcp && let Some(Some(sc)) = encoded.get(idx) {
                        (*sc, size)
                    } else if preserve_char_len {
                        (uppercase_char_preserving_len(c), small_size)
                    } else {
                        let upper = c.to_uppercase().to_string();
                        if !buf.is_empty() && (cur_size - small_size).abs() > 0.01 {
                            spans.push((std::mem::take(&mut buf), cur_size));
                        }
                        cur_size = small_size;
                        buf.push_str(&upper);
                        continue;
                    }
                } else {
                    (c, size)
                };
                if !buf.is_empty() && (cur_size - target_size).abs() > 0.01 {
                    spans.push((std::mem::take(&mut buf), cur_size));
                }
                cur_size = target_size;
                buf.push(out_ch);
            }
            if !buf.is_empty() {
                spans.push((buf, cur_size));
            }
            if spans.is_empty() {
                spans.push((String::new(), size));
            }
            spans
        }
    }
}

/// The shadow colour of a run drawn in `color`: black at 45% of the run's own opacity, so a
/// faded or dimmed run fades its shadow too.
fn shadow_color_for(color: Color32) -> Color32 {
    let alpha = (f32::from(color.a()) * 0.45).round().clamp(0.0, 255.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Color32::from_rgba_unmultiplied(0, 0, 0, alpha as u8)
}

/// Shadow offset for text drawn at `size` screen points: 1.5% of the size, at least 1.
fn shadow_offset_for(size: f32) -> f32 {
    (size * 0.015).max(1.0)
}

/// Paint what goes behind a laid paragraph's glyphs: the highlights, then the shadow.
/// Call before painting `paragraph.galley`.
pub fn paint_paragraph_backdrop(painter: &egui::Painter, paragraph: &LaidParagraph) {
    for (rect, color) in highlight_rects(paragraph, paragraph.pos) {
        painter.rect_filled(rect, 0.0, color);
    }
    if let Some((galley, offset)) = &paragraph.shadow {
        painter.galley(
            paragraph.pos + *offset,
            Arc::clone(galley),
            Color32::TRANSPARENT,
        );
    }
}

/// Screen-space highlight rectangles for a laid paragraph drawn at `origin`: one per run of
/// highlighted glyphs of one colour on a row, covering the row's full height.
#[must_use]
pub fn highlight_rects(paragraph: &LaidParagraph, origin: Pos2) -> Vec<(Rect, Color32)> {
    let mut out = Vec::new();
    if paragraph.highlights.is_empty() {
        return out;
    }
    let mut char_index = 0usize;
    for row in &paragraph.galley.rows {
        let mut active: Option<(Rect, Color32)> = None;
        for glyph in &row.glyphs {
            let color = paragraph
                .highlights
                .iter()
                .find(|(start, end, _)| char_index >= *start && char_index < *end)
                .map(|(_, _, color)| *color);
            let left = origin.x + row.pos.x + glyph.pos.x;
            let cell = Rect::from_min_size(
                pos2(left, origin.y + row.pos.y),
                egui::vec2(glyph.advance_width, row.size.y),
            );
            match (color, &mut active) {
                (Some(color), Some((rect, current))) if *current == color => {
                    *rect = rect.union(cell);
                }
                (Some(color), _) => {
                    if let Some(done) = active.take() {
                        out.push(done);
                    }
                    active = Some((cell, color));
                }
                (None, _) => {
                    if let Some(done) = active.take() {
                        out.push(done);
                    }
                }
            }
            char_index = char_index.saturating_add(1);
        }
        if let Some(done) = active.take() {
            out.push(done);
        }
    }
    out
}

/// Turn per-character glyph boxes into one rect per linked span per row.
/// Screen-space underline primitives for a laid paragraph drawn at `origin`,
/// supporting all 6 [`coursecraft_course::UnderlineStyle`] variants.
#[must_use]
pub fn underline_primitives(paragraph: &LaidParagraph, origin: Pos2) -> Vec<UnderlinePrimitive> {
    let mut out = Vec::new();
    if paragraph.underlines.is_empty() {
        return out;
    }
    let mut char_index = 0usize;
    for row in &paragraph.galley.rows {
        let mut active: Option<(f32, f32, f32, UnderlineSpec)> = None;
        for glyph in &row.glyphs {
            let spec = paragraph
                .underlines
                .iter()
                .find(|(start, end, _)| char_index >= *start && char_index < *end)
                .map(|(_, _, spec)| *spec);
            let left = origin.x + row.pos.x + glyph.pos.x;
            let right = left + glyph.advance_width;
            let descent = (glyph.font_height - glyph.font_ascent).max(0.0);
            let y = origin.y + row.pos.y + glyph.pos.y + (descent * 0.45).max(1.0);
            match (spec, &mut active) {
                // Track both edges: in a right-to-left run the glyphs do not
                // march left to right, so the run's span is min..max.
                (Some(spec), Some((start, end, _, current))) if *current == spec => {
                    *start = start.min(left);
                    *end = end.max(right);
                }
                (Some(spec), _) => {
                    if let Some((start, end, y0, s0)) = active.take() {
                        emit_underline_primitives(&mut out, start, end, y0, s0);
                    }
                    active = Some((left, right, y, spec));
                }
                (None, _) => {
                    if let Some((start, end, y0, s0)) = active.take() {
                        emit_underline_primitives(&mut out, start, end, y0, s0);
                    }
                }
            }
            char_index = char_index.saturating_add(1);
        }
        if let Some((start, end, y0, s0)) = active.take() {
            emit_underline_primitives(&mut out, start, end, y0, s0);
        }
    }
    out
}

const MAX_UNDERLINE_STEPS: usize = 4096;

fn emit_underline_primitives(
    out: &mut Vec<UnderlinePrimitive>,
    left: f32,
    right: f32,
    y: f32,
    spec: UnderlineSpec,
) {
    if !left.is_finite()
        || !right.is_finite()
        || !y.is_finite()
        || !spec.width.is_finite()
        || right <= left
    {
        return;
    }
    let w = spec.width.clamp(0.5, 64.0);
    match spec.style {
        coursecraft_course::UnderlineStyle::Single => {
            out.push(UnderlinePrimitive::Segment(
                [pos2(left, y), pos2(right, y)],
                Stroke::new(w, spec.color),
            ));
        }
        coursecraft_course::UnderlineStyle::Double => {
            let line_w = (w * 0.7).max(0.75);
            let gap = (w * 1.6).max(2.0);
            let stroke = Stroke::new(line_w, spec.color);
            out.push(UnderlinePrimitive::Segment(
                [pos2(left, y), pos2(right, y)],
                stroke,
            ));
            out.push(UnderlinePrimitive::Segment(
                [pos2(left, y + gap), pos2(right, y + gap)],
                stroke,
            ));
        }
        coursecraft_course::UnderlineStyle::Dotted => {
            let dash = w.max(1.2);
            let gap = (w * 2.0).max(2.4);
            emit_dashed_underline(out, left, right, y, dash, gap, Stroke::new(w, spec.color));
        }
        coursecraft_course::UnderlineStyle::Dashed => {
            let dash = (w * 4.5).max(4.5);
            let gap = (w * 2.5).max(2.5);
            emit_dashed_underline(out, left, right, y, dash, gap, Stroke::new(w, spec.color));
        }
        coursecraft_course::UnderlineStyle::Thick => {
            out.push(UnderlinePrimitive::Segment(
                [pos2(left, y), pos2(right, y)],
                Stroke::new((w * 2.0).max(2.0), spec.color),
            ));
        }
        coursecraft_course::UnderlineStyle::Wavy => {
            let amp = (w * 1.1).max(1.2);
            let period = (w * 4.0).max(4.0);
            let half = period * 0.5;
            let mut points = Vec::new();
            let mut x = left;
            let mut up = true;
            points.push(pos2(left, y));
            let mut steps = 0usize;
            while steps < MAX_UNDERLINE_STEPS {
                let next_x = x + half;
                if !next_x.is_finite() || next_x <= x || next_x >= right {
                    break;
                }
                x = next_x;
                points.push(pos2(x, y + if up { -amp } else { amp }));
                up = !up;
                steps += 1;
            }
            points.push(pos2(right, y));
            if points.len() >= 2 {
                out.push(UnderlinePrimitive::Polyline(
                    points,
                    Stroke::new(w, spec.color),
                ));
            }
        }
    }
}

fn emit_dashed_underline(
    out: &mut Vec<UnderlinePrimitive>,
    left: f32,
    right: f32,
    y: f32,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    let step = (dash + gap).max(0.5);
    let mut x = left;
    let mut steps = 0usize;
    while x < right && steps < MAX_UNDERLINE_STEPS {
        let end = (x + dash).min(right);
        if end.is_finite() && end > x {
            out.push(UnderlinePrimitive::Segment(
                [pos2(x, y), pos2(end, y)],
                stroke,
            ));
        }
        let next_x = x + step;
        if !next_x.is_finite() || next_x <= x {
            break;
        }
        x = next_x;
        steps += 1;
    }
}

/// Paint all underlines for a laid paragraph drawn at `origin`.
pub fn paint_underlines(painter: &egui::Painter, paragraph: &LaidParagraph, origin: Pos2) {
    for prim in underline_primitives(paragraph, origin) {
        match prim {
            UnderlinePrimitive::Segment(points, stroke) => {
                painter.line_segment(points, stroke);
            }
            UnderlinePrimitive::Polyline(points, stroke) => {
                if points.len() >= 2 {
                    painter.add(egui::Shape::line(points, stroke));
                }
            }
        }
    }
}

/// Screen-space underline strokes for a laid paragraph drawn at `origin`:
/// one segment per run of underlined glyphs on a row, just below the baseline.
#[must_use]
pub fn underline_segments(paragraph: &LaidParagraph, origin: Pos2) -> Vec<([Pos2; 2], Stroke)> {
    underline_primitives(paragraph, origin)
        .into_iter()
        .filter_map(|prim| match prim {
            UnderlinePrimitive::Segment(pts, stroke) => Some((pts, stroke)),
            UnderlinePrimitive::Polyline(_, _) => None,
        })
        .collect()
}

fn collect_links(
    galley: &egui::Galley,
    origin: Pos2,
    spans: &[(usize, usize, Link, String, usize)],
) -> Vec<LaidLink> {
    let mut out: Vec<LaidLink> = Vec::new();
    let mut char_index = 0usize;
    for row in &galley.rows {
        let mut active: Option<(usize, Rect)> = None;
        for glyph in &row.glyphs {
            let span = spans
                .iter()
                .position(|(start, end, _, _, _)| char_index >= *start && char_index < *end);
            if let Some(span_index) = span {
                let rect = Rect::from_min_size(
                    pos2(origin.x + row.pos.x + glyph.pos.x, origin.y + row.pos.y),
                    egui::vec2(glyph.advance_width, row.size.y),
                );
                match &mut active {
                    Some((index, current)) if *index == span_index => {
                        *current = current.union(rect);
                    }
                    _ => {
                        flush_link(&mut out, &mut active, spans);
                        active = Some((span_index, rect));
                    }
                }
            } else {
                flush_link(&mut out, &mut active, spans);
            }
            char_index = char_index.saturating_add(1);
        }
        flush_link(&mut out, &mut active, spans);
    }
    out
}

fn flush_link(
    out: &mut Vec<LaidLink>,
    active: &mut Option<(usize, Rect)>,
    spans: &[(usize, usize, Link, String, usize)],
) {
    if let Some((index, rect)) = active.take()
        && let Some((_, _, link, text, group)) = spans.get(index)
    {
        out.push(LaidLink {
            link: link.clone(),
            text: text.clone(),
            rect,
            group: *group,
        });
    }
}

/// Where the text of a box goes: the inset text rect, the rect the text is laid out in
/// (the inset rect turned on its side for vertical text) and the quarter turn to
/// draw it with. The painter, the text effects and the link regions all use this,
/// so they agree. `None` when the inset rect is empty.
pub(crate) fn text_box_layout(
    frame: Rect,
    scale: f32,
    insets: Option<coursecraft_course::TextInsets>,
    direction: coursecraft_course::TextDirection,
) -> Option<(Rect, Rect, f32)> {
    let text_rect = if let Some(ins) = insets {
        let l = (ins.left.max(0.0) * scale).min(frame.width() * 0.45);
        let r = (ins.right.max(0.0) * scale).min(frame.width() * 0.45);
        let t = (ins.top.max(0.0) * scale).min(frame.height() * 0.45);
        let b = (ins.bottom.max(0.0) * scale).min(frame.height() * 0.45);
        Rect::from_min_max(
            pos2(frame.min.x + l, frame.min.y + t),
            pos2(frame.max.x - r, frame.max.y - b),
        )
    } else {
        frame
    };
    if !text_rect.is_positive() {
        return None;
    }
    let (layout_rect, rot_deg) = match direction {
        coursecraft_course::TextDirection::Horizontal => (text_rect, 0.0f32),
        coursecraft_course::TextDirection::Vertical => (
            Rect::from_center_size(
                text_rect.center(),
                egui::vec2(text_rect.height(), text_rect.width()),
            ),
            90.0,
        ),
        coursecraft_course::TextDirection::Vertical270 => (
            Rect::from_center_size(
                text_rect.center(),
                egui::vec2(text_rect.height(), text_rect.width()),
            ),
            270.0,
        ),
    };
    Some((text_rect, layout_rect, rot_deg))
}

/// The link regions of one text box, in slide coordinates (`scale` 1), laid out with
/// the box's wrap, insets and direction exactly as it is painted.
#[allow(clippy::too_many_arguments)]
fn box_links(
    ctx: &Context,
    frame: Rect,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    (align, valign, autofit): (Align, VAlign, Autofit),
    (wrap, insets, direction, columns, column_gap): (
        bool,
        Option<coursecraft_course::TextInsets>,
        coursecraft_course::TextDirection,
        u8,
        f32,
    ),
) -> Vec<LaidLink> {
    let Some((text_rect, layout_rect, rot_deg)) = text_box_layout(frame, 1.0, insets, direction)
    else {
        return Vec::new();
    };
    let laid = layout_text_with_columns(
        ctx,
        layout_rect,
        1.0,
        runs,
        paragraphs,
        align,
        valign,
        autofit,
        wrap,
        columns,
        column_gap,
    );
    let centre = text_rect.center();
    laid.links
        .into_iter()
        .map(|mut link| {
            if rot_deg != 0.0 {
                let corners = [
                    link.rect.left_top(),
                    link.rect.right_top(),
                    link.rect.right_bottom(),
                    link.rect.left_bottom(),
                ]
                .map(|corner| crate::compose::rotate_point(corner, centre, rot_deg));
                link.rect = Rect::from_points(&corners);
            }
            link
        })
        .collect()
}

/// Whether any run carries a link. Only linked runs make link regions.
fn has_link(runs: &[ResolvedTextRun]) -> bool {
    runs.iter().any(|run| run.link.is_some())
}

/// Fill each text item's link regions from the same layout the painter uses.
///
/// Runs in slide coordinates with `scale = 1`, then converts the screen-space
/// result back to fractions of the item frame so hit testing, rotation and the
/// focus ring all agree with what is drawn. No play-time decision is made here.
pub fn fill_item_links(ctx: &Context, items: &mut [DrawItem]) {
    for item in items {
        let mut found = Vec::new();
        let frame = if item.rect.is_positive() {
            item.rect
        } else {
            validate_frame(&coursecraft_course::Rect {
                x: item.rect.min.x,
                y: item.rect.min.y,
                w: item.rect.width(),
                h: item.rect.height(),
            })
            .unwrap_or(Rect::NOTHING)
        };
        if !frame.is_positive() {
            item.links = Vec::new();
            continue;
        }
        match &item.visual {
            // Text with no link anywhere cannot have a link region, so skip the layout.
            Visual::Text { runs, .. } if !has_link(runs) => {}
            Visual::Path(path) if path.text.as_ref().is_none_or(|t| !has_link(&t.runs)) => {}
            Visual::Shape {
                text: Some(text), ..
            } if !has_link(&text.runs) => {}
            Visual::Table(table)
                if !table
                    .rows
                    .iter()
                    .any(|row| row.cells.iter().any(|cell| has_link(&cell.text.runs))) => {}
            Visual::Text {
                runs,
                align,
                valign,
                paragraphs,
                autofit,
                wrap,
                insets,
                direction,
                columns,
                column_gap,
                ..
            } => {
                let links = box_links(
                    ctx,
                    frame,
                    runs,
                    paragraphs,
                    (*align, *valign, *autofit),
                    (*wrap, *insets, *direction, *columns, *column_gap),
                );
                found.extend(to_fractions(frame, links, next_link_group(&found)));
            }
            Visual::Path(path) if path.text.is_some() => {
                if let Some(text) = &path.text {
                    let inner = frame.shrink((4.0f32).min(frame.width() * 0.25));
                    let links = box_links(
                        ctx,
                        inner,
                        &text.runs,
                        &text.paragraphs,
                        (text.align, text.valign, text.autofit),
                        (
                            text.wrap,
                            text.insets,
                            text.direction,
                            text.columns,
                            text.column_gap,
                        ),
                    );
                    found.extend(to_fractions(frame, links, next_link_group(&found)));
                }
            }
            Visual::Shape {
                shape,
                adjust,
                text: Some(text),
                ..
            } => {
                let (tx, ty, tw, th) = crate::shape_geometry::shape_text_rect(
                    *shape,
                    frame.width(),
                    frame.height(),
                    adjust,
                );
                let text_rect = Rect::from_min_size(
                    pos2(frame.min.x + tx, frame.min.y + ty),
                    egui::vec2(tw, th),
                );
                if text_rect.is_positive() {
                    let links = box_links(
                        ctx,
                        text_rect,
                        &text.runs,
                        &text.paragraphs,
                        (text.align, text.valign, text.autofit),
                        (
                            text.wrap,
                            text.insets,
                            text.direction,
                            text.columns,
                            text.column_gap,
                        ),
                    );
                    found.extend(to_fractions(frame, links, next_link_group(&found)));
                }
            }
            Visual::Table(table) if !table.columns.is_empty() && !table.rows.is_empty() => {
                let col_offsets = coursecraft_course::table_fraction_offsets(&table.columns);
                let heights: Vec<f32> = table.rows.iter().map(|row| row.height).collect();
                let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
                let owners = crate::paint::table_owner_grid(table);
                for (row_index, row) in table.rows.iter().enumerate() {
                    for (column, cell) in row.cells.iter().enumerate() {
                        let owner = owners
                            .get(row_index)
                            .and_then(|line| line.get(column))
                            .copied()
                            .flatten();
                        if owner != Some((row_index, column)) {
                            continue;
                        }
                        let Some(rect) = crate::paint::fraction_rect(
                            frame,
                            &col_offsets,
                            &row_offsets,
                            row_index,
                            column,
                            usize::from(cell.row_span.max(1)),
                            usize::from(cell.col_span.max(1)),
                        ) else {
                            continue;
                        };
                        if !has_link(&cell.text.runs) {
                            continue;
                        }
                        let inner = crate::paint::cell_text_rect(rect, cell.margins, 1.0);
                        if !inner.is_positive() {
                            continue;
                        }
                        let laid = layout_text(
                            ctx,
                            inner,
                            1.0,
                            &cell.text.runs,
                            &cell.text.paragraphs,
                            cell.text.align,
                            cell.text.valign,
                            Autofit::None,
                        );
                        let clipped_links = laid
                            .links
                            .into_iter()
                            .filter_map(|mut link| {
                                link.rect = link.rect.intersect(rect);
                                link.rect.is_positive().then_some(link)
                            })
                            .collect();
                        found.extend(to_fractions(frame, clipped_links, next_link_group(&found)));
                    }
                }
            }
            _ => {}
        }
        item.links = found;
    }
}

/// The first group number not used by `found`, so links laid out separately
/// (table cells) never share a group.
fn next_link_group(found: &[ResolvedLinkRect]) -> usize {
    found
        .iter()
        .map(|l| l.group)
        .max()
        .map_or(0, |g| g.saturating_add(1))
}

fn to_fractions(frame: Rect, links: Vec<LaidLink>, group_base: usize) -> Vec<ResolvedLinkRect> {
    let width = frame.width();
    let height = frame.height();
    links
        .into_iter()
        .filter_map(|link| {
            if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
                return None;
            }
            let rect = Rect::from_min_max(
                pos2(
                    ((link.rect.min.x - frame.min.x) / width).clamp(0.0, 1.0),
                    ((link.rect.min.y - frame.min.y) / height).clamp(0.0, 1.0),
                ),
                pos2(
                    ((link.rect.max.x - frame.min.x) / width).clamp(0.0, 1.0),
                    ((link.rect.max.y - frame.min.y) / height).clamp(0.0, 1.0),
                ),
            );
            rect.is_positive().then_some(ResolvedLinkRect {
                link: link.link,
                rect,
                text: link.text,
                group: link.group.saturating_add(group_base),
            })
        })
        .collect()
}

/// Build an [`egui::text::LayoutJob`] for inline text editing that preserves
/// per-run fonts, sizes, colours, bold/italic, underline, strikethrough,
/// superscript/subscript, letter spacing, and paragraph alignment/line spacing
/// while keeping `job.text` character-for-character identical to the buffer.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn inline_edit_layout_job(
    ctx: &Context,
    scale: f32,
    shrink: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    wrap_width: f32,
    multiline: bool,
) -> LayoutJob {
    inline_edit_layout_job_with_wrap(
        ctx, scale, shrink, runs, paragraphs, align, wrap_width, multiline, true,
    )
}

/// Like [`inline_edit_layout_job`], with explicit `wrap` control.
///
/// When `wrap` is `false`, `TextWrapping::max_width` is set to `f32::INFINITY`
/// so unwrapped point text stays on a single line while preserving explicit
/// newline breaks when `multiline` is `true`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn inline_edit_layout_job_with_wrap(
    ctx: &Context,
    scale: f32,
    shrink: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
    wrap_width: f32,
    multiline: bool,
    wrap: bool,
) -> LayoutJob {
    let shrink = if shrink.is_finite() {
        shrink.clamp(AUTOFIT_MIN_SCALE, 1.0)
    } else {
        1.0
    };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    // The full job retains the edit buffer. inline_edit_galley shapes the
    // rows independently when paragraphs have explicit directions.
    let inline_direction = {
        let mut agreed: Option<ParagraphDirection> = None;
        let mut mixed = false;
        for style in paragraphs {
            match agreed {
                None => agreed = Some(style.direction),
                Some(dir) if dir != style.direction => mixed = true,
                Some(_) => {}
            }
        }
        if mixed {
            JobDirection::Auto
        } else {
            job_direction(agreed.unwrap_or_default())
        }
    };
    let mut job = LayoutJob {
        halign: halign(align),
        direction: inline_direction,
        wrap: TextWrapping {
            max_width: if multiline && wrap && wrap_width.is_finite() {
                wrap_width.max(1.0)
            } else {
                f32::INFINITY
            },
            ..Default::default()
        },
        break_on_newline: multiline,
        ..Default::default()
    };
    apply_text_language(ctx, &mut job);
    let mut paragraph_index = 0usize;
    let mut paragraph_start = true;
    let indent_unit = scale * shrink;
    for run in runs {
        let size = (run.size.clamp(1.0, 400.0) * scale * shrink).max(1.0);
        let (size, valign) = match run.baseline {
            coursecraft_course::Baseline::Normal => (size, egui::Align::BOTTOM),
            coursecraft_course::Baseline::Superscript => {
                ((size * SCRIPT_SCALE).max(1.0), egui::Align::TOP)
            }
            coursecraft_course::Baseline::Subscript => {
                ((size * SCRIPT_SCALE).max(1.0), egui::Align::BOTTOM)
            }
        };
        let letter_spacing =
            coursecraft_course::clamp_letter_spacing(run.letter_spacing) * scale * shrink;
        let strike = if run.strikethrough {
            Stroke::new((scale * shrink).max(1.0), run.color)
        } else {
            Stroke::NONE
        };
        let underline = if run.underline || run.link.is_some() {
            Stroke::new(
                (scale * shrink).max(1.0),
                run.underline_color.unwrap_or(run.color),
            )
        } else {
            Stroke::NONE
        };
        let (font_id, slant) = crate::font::slide_font_styled(
            ctx,
            run.font.as_deref(),
            coursecraft_course::effective_weight(run.bold, run.weight),
            run.italic,
            size,
        );
        crate::font::ensure_family_coverage(ctx, &font_id.family, &run.text);
        let row_height = ctx.fonts_mut(|fonts| fonts.row_height(&font_id));

        if run.text.is_empty() {
            let style = paragraphs.get(paragraph_index).cloned().unwrap_or_default();
            let line_height = paragraph_line_height(&style, row_height, size, scale * shrink);
            job.append(
                "",
                0.0,
                TextFormat {
                    font_id,
                    italics: slant,
                    color: run.color,
                    background: run.highlight.unwrap_or(Color32::TRANSPARENT),
                    line_height: Some(line_height),
                    strikethrough: strike,
                    underline,
                    extra_letter_spacing: letter_spacing,
                    valign,
                    ..Default::default()
                },
            );
            continue;
        }

        for piece in run.text.split_inclusive('\n') {
            let style = paragraphs.get(paragraph_index).cloned().unwrap_or_default();
            let line_height = paragraph_line_height(&style, row_height, size, scale * shrink);
            let leading = if paragraph_start && matches!(align, Align::Left | Align::Justify) {
                let (text_indent, first_line) =
                    paragraph_indents(&style, style.level.min(4), indent_unit);
                text_indent + first_line
            } else {
                0.0
            };
            paragraph_start = false;
            let mut first_span = true;
            for (span_text, span_size) in
                caps_display_spans(ctx, &font_id, piece, size, run.caps, true)
            {
                let span_leading = if first_span { leading } else { 0.0 };
                first_span = false;
                let span_font_id = if (span_size - size).abs() > 0.01 {
                    let mut f = font_id.clone();
                    f.size = span_size;
                    f
                } else {
                    font_id.clone()
                };
                job.append(
                    &span_text,
                    span_leading,
                    TextFormat {
                        font_id: span_font_id,
                        italics: slant,
                        color: run.color,
                        background: run.highlight.unwrap_or(Color32::TRANSPARENT),
                        line_height: Some(line_height),
                        strikethrough: strike,
                        underline,
                        extra_letter_spacing: letter_spacing,
                        valign,
                        ..Default::default()
                    },
                );
            }
            if piece.ends_with('\n') {
                paragraph_index = paragraph_index.saturating_add(1);
                paragraph_start = true;
            }
        }
    }
    job
}

/// Keep the original edit buffer (including newlines) for selection and clipboard
/// operations, but shape each directed paragraph with its own base direction.
/// TextEdit derives both cursor offsets and selection geometry from these rows.
pub fn inline_edit_galley(
    ctx: &Context,
    job: LayoutJob,
    paragraphs: &[Paragraph],
    align: Align,
    width: f32,
    unit: f32,
) -> Arc<egui::Galley> {
    inline_edit_galley_at(ctx, job, paragraphs, align, width, unit, 0.0)
}

/// Lay out at the editor's screen origin for pixel-snapped justification.
#[must_use]
pub fn inline_edit_galley_at(
    ctx: &Context,
    job: LayoutJob,
    paragraphs: &[Paragraph],
    align: Align,
    width: f32,
    unit: f32,
    origin_x: f32,
) -> Arc<egui::Galley> {
    // Rebuild per paragraph when any paragraph carries an explicit direction
    // or resolves (Auto included, by the same rule the slide uses) to RTL, so
    // the editor mirrors alignment, indents and markers exactly like the slide.
    let separator = if job.break_on_newline {
        Some('\n')
    } else {
        None
    };
    let split = |c| Some(c) == separator;
    let needs_rebuild = width.is_finite() && {
        let mut needed = paragraphs.iter().any(|p| {
            p.direction != ParagraphDirection::Auto
                || (matches!(align, Align::Center | Align::Right) && p.list != ListKind::None)
        });
        if !needed {
            let mut previous_rtl = false;
            for (index, text) in job.text.split(split).enumerate() {
                let style = paragraphs.get(index).cloned().unwrap_or_default();
                let rtl = effective_paragraph_rtl(&style, text, previous_rtl);
                previous_rtl = rtl;
                if rtl {
                    needed = true;
                    break;
                }
            }
        }
        needed
    };
    if !needs_rebuild {
        let justify = align == Align::Justify && job.wrap.max_width.is_finite();
        let mut galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        if justify {
            justify_galley_snapped(
                &mut galley,
                width.max(1.0),
                ctx.pixels_per_point(),
                origin_x,
            );
        }
        return galley;
    }
    let width = width.max(1.0);
    let mut result = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let g = Arc::make_mut(&mut result);
    g.rows.clear();
    g.num_vertices = 0;
    g.num_indices = 0;
    g.mesh_bounds = Rect::NOTHING;
    // `LayoutJob::append` merges same-format pieces across newlines, so one
    // section can span several paragraphs. Keep every section and slice it
    // at each paragraph boundary below instead of consuming it whole.
    let all_sections = g.job.sections.clone();
    let mut top = 0.0;
    let mut previous_rtl = false;
    let mut start = 0;
    for (index, text) in g.job.text.split(split).enumerate() {
        let style = paragraphs.get(index).cloned().unwrap_or_default();
        let resolved = resolve_paragraph_direction(&style, text, previous_rtl);
        let rtl = resolved.rtl;
        previous_rtl = rtl;
        let (indent, first) = paragraph_indents(&style, style.level.min(4), unit);
        let available = (width - indent).max(1.0);
        let wrap = g.job.wrap.max_width.is_finite();
        let (halign, halign_min_is_start, justify) = paragraph_alignment(align, rtl, wrap);
        let mut part = LayoutJob {
            text: text.to_owned(),
            halign,
            halign_min_is_start,
            justify,
            break_on_newline: false,
            language: g.job.language.clone(),
            direction: resolved.job_direction,
            wrap: g.job.wrap.clone(),
            ..Default::default()
        };
        if part.wrap.max_width.is_finite() {
            part.wrap.max_width = available;
        }
        let end = start + text.len();
        // Slice every section overlapping this paragraph's byte range. A
        // section that spans a newline contributes one slice to each
        // paragraph it covers, rebased to the paragraph's own text.
        let mut slices = Vec::new();
        if !text.is_empty() {
            for section in &all_sections {
                let section_start = section.byte_range.start.0;
                let section_end = section.byte_range.end.0;
                if section_end > start && section_start < end {
                    let mut slice = section.clone();
                    slice.byte_range.start.0 = section_start.max(start) - start;
                    slice.byte_range.end.0 = section_end.min(end) - start;
                    slice.leading_space = if slices.is_empty() { first } else { 0.0 };
                    slices.push(slice);
                }
            }
        }
        if slices.is_empty() {
            // An empty paragraph (or, defensively, one no section covers)
            // still needs one section covering its text. Build it on a fresh
            // job so `append` starts at byte 0 rather than at `part.text`'s end.
            let format = all_sections
                .iter()
                .find(|s| s.byte_range.start.0 <= start && start < s.byte_range.end.0)
                .or_else(|| {
                    all_sections
                        .iter()
                        .rev()
                        .find(|s| s.byte_range.end.0 <= start)
                })
                .or_else(|| all_sections.last())
                .map(|s| s.format.clone())
                .unwrap_or_default();
            let mut fresh = LayoutJob::default();
            fresh.append(text, first, format);
            part.sections = fresh.sections;
        } else {
            // Sections must partition the paragraph text contiguously from
            // byte 0. Overlapping slices already do; this only closes any
            // gap left by bytes no slice covered.
            let starts: Vec<usize> = slices.iter().map(|s| s.byte_range.start.0).collect();
            for (i, slice) in slices.iter_mut().enumerate() {
                slice.byte_range.start.0 = if i == 0 { 0 } else { starts[i] };
                slice.byte_range.end.0 = if i + 1 < starts.len() {
                    starts[i + 1]
                } else {
                    text.len()
                };
            }
            part.sections = slices;
        }
        let mut laid = ctx.fonts_mut(|fonts| fonts.layout_job(part));
        apply_rtl_first_line_indent(&mut laid, align, rtl, wrap, first);
        let x = paragraph_origin(align, rtl, wrap, width, indent, laid.rect.width());
        if align == Align::Justify && wrap && !rtl {
            justify_galley_snapped(&mut laid, available, ctx.pixels_per_point(), origin_x + x);
        }
        for mut row in laid.rows.iter().cloned() {
            row.pos += egui::vec2(x, top);
            g.mesh_bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
            g.rows.push(row);
        }
        if let Some(last) = g.rows.last_mut() {
            last.ends_with_newline = end < g.job.text.len();
        }
        g.num_vertices += laid.num_vertices;
        g.num_indices += laid.num_indices;
        top += laid.rect.height();
        start = end.saturating_add(1);
    }
    g.rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, top));
    result
}

/// The list markers to draw over the in-place editor, one per list paragraph. `galley` is the
/// editor's laid-out text at `galley_pos`; each marker sits on its paragraph's first row.
/// Aligned lists use a full-width galley anchored at the text box's left edge.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn inline_edit_markers(
    ctx: &Context,
    scale: f32,
    shrink: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    _align: Align,
    galley: &egui::Galley,
    galley_pos: Pos2,
) -> Vec<LaidMarker> {
    let shrink = if shrink.is_finite() {
        shrink.clamp(AUTOFIT_MIN_SCALE, 1.0)
    } else {
        1.0
    };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let split = split_paragraphs(runs);
    // The row each paragraph starts on: the first, then the one after a row ending in a newline.
    let mut starts = vec![0usize];
    for (index, row) in galley.rows.iter().enumerate() {
        if row.ends_with_newline {
            starts.push(index.saturating_add(1));
        }
    }
    // The width the editor laid the text out at (its wrap width, else the
    // widest row): a right-to-left marker is placed from the right edge of
    // that width. Left-to-right markers only read the left edge.
    let wrap_width = galley.job.wrap.max_width;
    let content_width = if wrap_width.is_finite() && wrap_width > 0.0 {
        wrap_width
    } else {
        galley.size().x
    }
    .max(1.0);
    let rect = Rect::from_min_size(galley_pos, egui::vec2(content_width, 1.0));
    let mut levels = [LevelState::default(); 5];
    let mut previous_list: Option<ListKind> = None;
    let mut previous_rtl = false;
    let mut markers = Vec::new();
    for (index, paragraph_runs) in split.iter().enumerate() {
        let style = paragraphs.get(index).cloned().unwrap_or_default();
        let level = style.level.min(4);
        let paragraph_text: String = paragraph_runs.iter().map(|r| r.text.as_str()).collect();
        let rtl = effective_paragraph_rtl(&style, &paragraph_text, previous_rtl);
        previous_rtl = rtl;
        let Some(text) = marker_for(&mut levels, &mut previous_list, &style, level) else {
            continue;
        };
        let (text_indent, _) = paragraph_indents(&style, level, scale * shrink);
        let baseline = starts
            .get(index)
            .and_then(|row| galley.rows.get(*row))
            .and_then(|row| {
                let glyph = row.glyphs.first()?;
                Some(row.pos.y + glyph.pos.y)
            })
            .filter(|y| y.is_finite());
        let Some(first) = paragraph_runs.first() else {
            continue;
        };
        if let Some(marker) = build_marker(
            ctx,
            &MarkerContext {
                rect,
                scale,
                shrink,
                text_indent,
                top: 0.0,
                rtl,
            },
            &style,
            first,
            &text,
            baseline,
        ) {
            markers.push(marker);
        }
    }
    markers
}
