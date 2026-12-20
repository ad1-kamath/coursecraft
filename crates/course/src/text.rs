//! Rich text run helpers: normalization, text edits, and range styling.

use crate::{Color, Link, Paragraph, TextRun};

/// Weight words a font family name may end with, and the weight each names.
/// Longer words come before the words they end with.
const WEIGHT_WORDS: [(&str, u16); 16] = [
    ("ExtraBold", 800),
    ("Extra Bold", 800),
    ("UltraBold", 800),
    ("SemiBold", 600),
    ("Semi Bold", 600),
    ("DemiBold", 600),
    ("Black", 900),
    ("Heavy", 900),
    ("Bold", 700),
    ("ExtraLight", 200),
    ("Extra Light", 200),
    ("UltraLight", 200),
    ("Light", 300),
    ("Medium", 500),
    ("Thin", 100),
    ("Regular", 400),
];

/// Split a weight word off a family name: `Montserrat ExtraBold` gives
/// `("Montserrat", 800)`, `Lato Light` gives `("Lato", 300)`. Decks and
/// projects often name one weight of a family as a family of its own; when no
/// font has that name, the base family with the weight as bold is the closest
/// match. `None` when the name ends in no weight word, or the word is the whole
/// name. Callers try the full name first, so families such as `Arial Black`
/// still match an installed font of that name.
#[must_use]
pub fn split_font_weight(family: &str) -> Option<(&str, u16)> {
    let family = family.trim();
    WEIGHT_WORDS.iter().find_map(|(word, weight)| {
        let base = family
            .strip_suffix(word)?
            .strip_suffix([' ', '-'])?
            .trim_end();
        (!base.is_empty()).then_some((base, *weight))
    })
}

/// Normalize a list of text runs:
/// - drops empty runs (`text.is_empty()`)
/// - merges adjacent runs that have identical overrides.
#[must_use]
pub fn normalize_runs(runs: &[TextRun]) -> Vec<TextRun> {
    let mut result: Vec<TextRun> = Vec::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        if let Some(last) = result.last_mut()
            && last.bold == run.bold
            && last.weight == run.weight
            && last.italic == run.italic
            && last.underline == run.underline
            && last.strikethrough == run.strikethrough
            && last.baseline == run.baseline
            && last.letter_spacing == run.letter_spacing
            && last.size == run.size
            && last.color == run.color
            && last.link == run.link
            && last.font == run.font
            && last.highlight == run.highlight
            && last.shadow == run.shadow
            && last.caps == run.caps
            && last.underline_style == run.underline_style
            && last.underline_color == run.underline_color
        {
            last.text.push_str(&run.text);
            continue;
        }
        result.push(run.clone());
    }
    result
}

/// Patch of overrides to apply to a range of text runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextRunPatch {
    pub bold: Option<bool>,
    /// A font weight `100..=900`. `None` leaves it alone; `Some(None)` removes
    /// the run's own weight.
    pub weight: Option<Option<u16>>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
    pub baseline: Option<crate::Baseline>,
    pub letter_spacing: Option<f32>,
    pub size: Option<f32>,
    pub color: Option<Color>,
    /// A font family name. `None` leaves the run's font alone.
    pub font: Option<String>,
    /// `None` leaves links alone. `Some(None)` removes a link.
    pub link: Option<Option<Link>>,
    /// `None` leaves the highlight alone. `Some(None)` removes it.
    pub highlight: Option<Option<Color>>,
    /// `None` leaves the shadow alone.
    pub shadow: Option<bool>,
    /// Display-only capitalization. `None` leaves it alone.
    pub caps: Option<crate::TextCaps>,
    /// Underline stroke style. `None` leaves it alone; `Some(None)` resets to default.
    pub underline_style: Option<Option<crate::UnderlineStyle>>,
    /// Underline colour. `None` leaves it alone; `Some(None)` clears custom colour.
    pub underline_color: Option<Option<Color>>,
}

/// Maps a plain-text edit onto existing runs by common prefix/suffix (in chars,
/// never splitting a UTF-8 character).
///
/// Deleted characters are removed from their runs; inserted characters take the overrides
/// of the run at the insertion point (the run before the insertion point; at position 0
/// the first run). The result is normalized.
#[must_use]
pub fn apply_text_edit(runs: &[TextRun], old_plain: &str, new_plain: &str) -> Vec<TextRun> {
    if runs.is_empty() || new_plain.is_empty() {
        return Vec::new();
    }

    let old_chars: Vec<char> = old_plain.chars().collect();
    let new_chars: Vec<char> = new_plain.chars().collect();

    // Find common prefix length in characters
    let mut prefix_len = 0;
    while prefix_len < old_chars.len()
        && prefix_len < new_chars.len()
        && old_chars.get(prefix_len) == new_chars.get(prefix_len)
    {
        prefix_len = prefix_len.saturating_add(1);
    }

    // Find common suffix length in characters (non-overlapping with prefix)
    let max_suffix = old_chars
        .len()
        .saturating_sub(prefix_len)
        .min(new_chars.len().saturating_sub(prefix_len));
    let mut suffix_len = 0;
    while suffix_len < max_suffix {
        let old_idx = old_chars.len().saturating_sub(1).saturating_sub(suffix_len);
        let new_idx = new_chars.len().saturating_sub(1).saturating_sub(suffix_len);
        if old_chars.get(old_idx) == new_chars.get(new_idx) {
            suffix_len = suffix_len.saturating_add(1);
        } else {
            break;
        }
    }

    // Determine overrides for inserted chars:
    // "inserted chars take the overrides of the run at the insertion point
    // (the run before the insertion point; at position 0 the first run)"
    let insert_run_idx = if prefix_len == 0 {
        0
    } else {
        let target_char = prefix_len.saturating_sub(1);
        let mut char_count: usize = 0;
        let mut found = 0;
        for (i, run) in runs.iter().enumerate() {
            let next_count = char_count.saturating_add(run.text.chars().count());
            if target_char < next_count {
                found = i;
                break;
            }
            char_count = next_count;
            found = i;
        }
        found
    };

    let inserted_overrides = runs
        .get(insert_run_idx)
        .cloned()
        .unwrap_or_else(|| plain_run(String::new()));

    let suffix_start_char = old_chars.len().saturating_sub(suffix_len);

    let mut prefix_runs = Vec::new();
    let mut cur: usize = 0;
    for run in runs {
        let count = run.text.chars().count();
        let next = cur.saturating_add(count);
        if cur < prefix_len {
            let take_count = (prefix_len.saturating_sub(cur)).min(count);
            let chars: String = run.text.chars().take(take_count).collect();
            if !chars.is_empty() {
                prefix_runs.push(TextRun {
                    text: chars,
                    ..run.clone()
                });
            }
        }
        cur = next;
    }

    let inserted_end = new_chars.len().saturating_sub(suffix_len);
    if prefix_len < inserted_end {
        let inserted_chars: String = new_chars
            .get(prefix_len..inserted_end)
            .unwrap_or(&[])
            .iter()
            .collect();
        if !inserted_chars.is_empty() {
            prefix_runs.push(TextRun {
                text: inserted_chars,
                ..inserted_overrides
            });
        }
    }

    let mut suffix_runs = Vec::new();
    let mut cur_s: usize = 0;
    for run in runs {
        let count = run.text.chars().count();
        let next = cur_s.saturating_add(count);
        if next > suffix_start_char {
            let skip_count = suffix_start_char.saturating_sub(cur_s);
            let chars: String = run.text.chars().skip(skip_count).collect();
            if !chars.is_empty() {
                suffix_runs.push(TextRun {
                    text: chars,
                    ..run.clone()
                });
            }
        }
        cur_s = next;
    }

    prefix_runs.extend(suffix_runs);
    normalize_runs(&prefix_runs)
}

/// Clear any override on `run` that already matches `base` so adjacent runs
/// can merge back together after toggling a style off.
fn strip_redundant_overrides(run: &mut TextRun, base: &crate::TextStyle) {
    if run.bold == Some(base.bold) {
        run.bold = None;
    }
    if run.weight.is_some() && run.weight == base.weight {
        run.weight = None;
    }
    if run.italic == Some(base.italic) {
        run.italic = None;
    }
    if run.underline == Some(base.underline) {
        run.underline = None;
    }
    if run.strikethrough == Some(base.strikethrough) {
        run.strikethrough = None;
    }
    if run.baseline == Some(base.baseline) {
        run.baseline = None;
    }
    if run
        .letter_spacing
        .is_some_and(|ls| (ls - base.letter_spacing).abs() <= f32::EPSILON)
    {
        run.letter_spacing = None;
    }
    if run
        .size
        .is_some_and(|sz| (sz - base.size).abs() <= f32::EPSILON)
    {
        run.size = None;
    }
    if run.color.as_ref() == Some(&base.color) {
        run.color = None;
    }
    if run.font.as_deref() == Some(base.font.as_str()) {
        run.font = None;
    }
    // A shadow that is switched off matches the (shadow-free) style.
    if run.shadow == Some(false) {
        run.shadow = None;
    }
    if run.caps == Some(base.caps) {
        run.caps = None;
    }
    if run.underline_style.is_some() && run.underline_style == base.underline_style {
        run.underline_style = None;
    }
    if run.underline_color.is_some() && run.underline_color == base.underline_color {
        run.underline_color = None;
    }
}

/// A run of `text` with no overrides.
fn plain_run(text: String) -> TextRun {
    TextRun {
        weight: None,
        text,
        bold: None,
        italic: None,
        underline: None,
        strikethrough: None,
        baseline: None,
        letter_spacing: None,
        size: None,
        color: None,
        link: None,
        font: None,
        highlight: None,
        shadow: None,
        caps: None,
        underline_style: None,
        underline_color: None,
    }
}

/// Splits runs at the range edges and sets the given overrides on the covered part.
///
/// An empty range applies to the whole text. If every run ends up with no overrides,
/// returns an empty vec (plain text).
#[must_use]
pub fn apply_style_to_range(
    runs_or_plain: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
    patch: &TextRunPatch,
) -> Vec<TextRun> {
    apply_style_to_range_with_base(runs_or_plain, plain_text, char_range, patch, None)
}

/// Like [`apply_style_to_range`], but also strips overrides that match `base`
/// so toggling a style on and back off merges runs cleanly.
#[must_use]
pub fn apply_style_to_range_with_base(
    runs_or_plain: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
    patch: &TextRunPatch,
    base: Option<&crate::TextStyle>,
) -> Vec<TextRun> {
    edit_range(runs_or_plain, plain_text, char_range, base, |styled| {
        apply_patch(styled, patch);
    })
}

/// Set the overrides of `patch` on `styled`.
fn apply_patch(styled: &mut TextRun, patch: &TextRunPatch) {
    if let Some(b) = patch.bold {
        styled.bold = Some(b);
    }
    if let Some(w) = patch.weight {
        styled.weight = w;
    }
    if let Some(it) = patch.italic {
        styled.italic = Some(it);
    }
    if let Some(u) = patch.underline {
        styled.underline = Some(u);
    }
    if let Some(v) = patch.strikethrough {
        styled.strikethrough = Some(v);
    }
    if let Some(v) = patch.baseline {
        styled.baseline = Some(v);
    }
    if let Some(v) = patch.letter_spacing {
        styled.letter_spacing = Some(crate::clamp_letter_spacing(v));
    }
    if let Some(sz) = patch.size {
        styled.size = Some(sz);
    }
    if let Some(ref c) = patch.color {
        styled.color = Some(c.clone());
    }
    if let Some(ref link) = patch.link {
        styled.link = link.clone();
    }
    if let Some(ref font) = patch.font {
        styled.font = Some(font.clone());
    }
    if let Some(ref highlight) = patch.highlight {
        styled.highlight = highlight.clone();
    }
    if let Some(v) = patch.shadow {
        styled.shadow = Some(v);
    }
    if let Some(c) = patch.caps {
        styled.caps = Some(c);
    }
    if let Some(us) = patch.underline_style {
        styled.underline_style = us;
    }
    if let Some(ref uc) = patch.underline_color {
        styled.underline_color = uc.clone();
    }
}

/// Splits runs at the range edges and calls `edit` on every run inside the range.
/// An empty range covers the whole text. Redundant overrides that match `base` are
/// stripped. When no run has an override left, returns an empty vec (plain text).
fn edit_range(
    runs_or_plain: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
    base: Option<&crate::TextStyle>,
    edit: impl Fn(&mut TextRun),
) -> Vec<TextRun> {
    if plain_text.is_empty() {
        return Vec::new();
    }
    let total_chars = plain_text.chars().count();
    let (mut start, mut end) = char_range;
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    let (start, end) = if start == end {
        (0, total_chars)
    } else {
        (start.min(total_chars), end.min(total_chars))
    };

    let base_runs: Vec<TextRun> = if runs_or_plain.is_empty() {
        vec![plain_run(plain_text.to_owned())]
    } else {
        runs_or_plain.to_vec()
    };

    let mut split_runs = Vec::new();
    let mut cur_pos: usize = 0;

    for run in base_runs {
        let run_chars: Vec<char> = run.text.chars().collect();
        let run_len = run_chars.len();
        let run_start = cur_pos;
        let run_end = cur_pos.saturating_add(run_len);

        let seg1_end = run_start.max(start.min(run_end));
        let seg2_start = seg1_end;
        let seg2_end = run_end.min(end).max(run_start);
        let seg3_start = run_start.max(end).min(run_end);

        let slice = |from: usize, to: usize| -> String {
            run_chars
                .get(from.saturating_sub(run_start)..to.saturating_sub(run_start))
                .unwrap_or(&[])
                .iter()
                .collect()
        };

        if seg1_end > run_start {
            let s = slice(run_start, seg1_end);
            if !s.is_empty() {
                split_runs.push(TextRun {
                    text: s,
                    ..run.clone()
                });
            }
        }

        if seg2_end > seg2_start {
            let s = slice(seg2_start, seg2_end);
            if !s.is_empty() {
                let mut styled = run.clone();
                styled.text = s;
                edit(&mut styled);
                split_runs.push(styled);
            }
        }

        if run_end > seg3_start {
            let s = slice(seg3_start, run_end);
            if !s.is_empty() {
                split_runs.push(TextRun {
                    text: s,
                    ..run.clone()
                });
            }
        }

        cur_pos = run_end;
    }

    if let Some(base_style) = base {
        for run in &mut split_runs {
            strip_redundant_overrides(run, base_style);
        }
    }

    let normalized = normalize_runs(&split_runs);

    if normalized.iter().all(TextRun::is_plain) {
        Vec::new()
    } else {
        normalized
    }
}

/// Remove every run override in the range except links. An empty range covers the
/// whole text. Returns an empty vec when nothing but plain text is left.
#[must_use]
pub fn clear_formatting_in_range(
    runs_or_plain: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
) -> Vec<TextRun> {
    edit_range(runs_or_plain, plain_text, char_range, None, |run| {
        *run = TextRun {
            link: run.link.take(),
            ..plain_run(std::mem::take(&mut run.text))
        };
    })
}

/// How [`change_case_in_range`] rewrites letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseChange {
    /// First letter of each sentence upper case, the rest lower case.
    Sentence,
    Lower,
    Upper,
    /// First letter of each word upper case, the rest lower case.
    Title,
    /// Upper case letters become lower case and the reverse.
    Toggle,
}

/// Map one character. A mapping that changes the length (such as `ß` to `SS`)
/// stays inside the run of that character.
fn change_case_of(
    ch: char,
    change: CaseChange,
    at_word_start: bool,
    at_sentence_start: bool,
) -> String {
    let upper = |c: char| c.to_uppercase().collect::<String>();
    let lower = |c: char| c.to_lowercase().collect::<String>();
    match change {
        CaseChange::Lower => lower(ch),
        CaseChange::Upper => upper(ch),
        CaseChange::Title => {
            if at_word_start {
                upper(ch)
            } else {
                lower(ch)
            }
        }
        CaseChange::Sentence => {
            if at_sentence_start {
                upper(ch)
            } else {
                lower(ch)
            }
        }
        CaseChange::Toggle => {
            if ch.is_uppercase() {
                lower(ch)
            } else if ch.is_lowercase() {
                upper(ch)
            } else {
                ch.to_string()
            }
        }
    }
}

/// Whether `ch` is an apostrophe that joins the letters of a word ("don't", "don’t").
fn is_apostrophe(ch: char) -> bool {
    matches!(ch, '\'' | '\u{2019}' | '\u{02BC}')
}

/// Whether the sentence-ending mark at `index` starts a new sentence.
///
/// Rules: `\n` always does. `.`, `!` and `?` do when whitespace (or the end of
/// the text) follows them, except a `.` that ends a dotted abbreviation of single
/// letters such as "e.g." or "i.e." (a letter after a `.` before the mark).
fn ends_sentence(chars: &[char], index: usize) -> bool {
    let Some(&ch) = chars.get(index) else {
        return false;
    };
    if ch == '\n' {
        return true;
    }
    if !matches!(ch, '.' | '!' | '?') {
        return false;
    }
    if chars
        .get(index + 1)
        .is_some_and(|next| !next.is_whitespace())
    {
        return false;
    }
    let dotted_abbreviation = ch == '.'
        && index >= 2
        && chars.get(index - 1).is_some_and(|c| c.is_alphabetic())
        && chars.get(index - 2) == Some(&'.');
    !dotted_abbreviation
}

/// Change the case of the characters in `char_range` (an empty range, `start ==
/// end`, covers all of `plain_text`), run by run. Run formatting and line breaks stay where they are.
/// `plain_text` must be the text of `runs` when there are runs. Returns the new
/// plain text and the new runs (empty when `runs` was empty).
#[must_use]
pub fn change_case_in_range(
    runs: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
    change: CaseChange,
) -> (String, Vec<TextRun>) {
    let chars: Vec<char> = plain_text.chars().collect();
    let total = chars.len();
    let (mut start, mut end) = char_range;
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    let (start, end) = if start == end {
        (0, total)
    } else {
        (start.min(total), end.min(total))
    };
    // Word and sentence starts depend on the characters before, also outside the range.
    let mut word_start = vec![false; total];
    let mut sentence_start = vec![false; total];
    let mut in_word = false;
    let mut new_sentence = true;
    for (index, ch) in chars.iter().enumerate() {
        let is_word_char = ch.is_alphanumeric() || (is_apostrophe(*ch) && in_word);
        if is_word_char {
            if let Some(slot) = word_start.get_mut(index) {
                *slot = !in_word;
            }
            if new_sentence
                && ch.is_alphabetic()
                && let Some(slot) = sentence_start.get_mut(index)
            {
                *slot = true;
            }
            if ch.is_alphanumeric() {
                new_sentence = false;
            }
        }
        in_word = is_word_char;
        if ends_sentence(&chars, index) {
            new_sentence = true;
        }
    }
    let map_piece = |piece: &str, first_index: usize| -> String {
        let mut out = String::with_capacity(piece.len());
        for (offset, ch) in piece.chars().enumerate() {
            let index = first_index.saturating_add(offset);
            if index >= start && index < end {
                out.push_str(&change_case_of(
                    ch,
                    change,
                    word_start.get(index).copied().unwrap_or(false),
                    sentence_start.get(index).copied().unwrap_or(false),
                ));
            } else {
                out.push(ch);
            }
        }
        out
    };
    if runs.is_empty() {
        return (map_piece(plain_text, 0), Vec::new());
    }
    let mut position = 0usize;
    let mut new_runs = Vec::with_capacity(runs.len());
    for run in runs {
        let count = run.text.chars().count();
        new_runs.push(TextRun {
            text: map_piece(&run.text, position),
            ..run.clone()
        });
        position = position.saturating_add(count);
    }
    let new_plain: String = new_runs.iter().map(|r| r.text.as_str()).collect();
    (new_plain, normalize_runs(&new_runs))
}

/// The number of `\n`-separated paragraphs in `text`.
#[must_use]
pub fn paragraph_count(text: &str) -> usize {
    text.chars()
        .filter(|c| *c == '\n')
        .count()
        .saturating_add(1)
}

/// Most animation units in a sequenced entrance.
pub const MAX_BULLET_PARAGRAPHS: usize = 200;
/// Most explicit starts accepted in a course.
pub const MAX_PARAGRAPH_STARTS: usize = 2000;

/// Map each line to its animation unit, keeping blank lines with the preceding unit.
pub fn bullet_paragraph_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut index = 0usize;
    let mut seen_text = false;
    text.split('\n').map(move |line| {
        if !line.trim().is_empty() {
            if seen_text {
                index = (index + 1).min(MAX_BULLET_PARAGRAPHS - 1);
            }
            seen_text = true;
        }
        (index, line)
    })
}

/// Trimmed text for each animation unit.
#[must_use]
pub fn bullet_paragraph_texts(text: &str) -> Vec<String> {
    let mut units = Vec::<String>::new();
    for (index, line) in bullet_paragraph_lines(text) {
        if index == units.len() {
            units.push(String::new());
        }
        if let Some(unit) = units.get_mut(index) {
            let line = line.trim();
            if !line.is_empty() {
                if !unit.is_empty() {
                    unit.push('\n');
                }
                unit.push_str(line);
            }
        }
    }
    units
}

#[must_use]
pub fn bullet_paragraph_count(text: &str) -> usize {
    text.split('\n')
        .filter(|line| !line.trim().is_empty())
        .take(MAX_BULLET_PARAGRAPHS)
        .count()
        .max(1)
}

#[must_use]
pub fn even_paragraph_starts_ms(count: usize, duration_ms: u32) -> Vec<u32> {
    let count = count.min(MAX_BULLET_PARAGRAPHS) as u64;
    (0..count)
        .map(|index| (index * u64::from(duration_ms) / count) as u32)
        .collect()
}

#[must_use]
pub fn resolve_paragraph_start_ms(starts: &[u32], index: usize, duration_ms: u32) -> u32 {
    if !starts.is_sorted() {
        let mut sorted = starts.to_vec();
        sorted.sort_unstable();
        return resolve_paragraph_start_ms(&sorted, index, duration_ms);
    }
    starts.get(index).copied().unwrap_or_else(|| {
        starts.last().map_or(0, |last| {
            let missing = index.saturating_sub(starts.len()).saturating_add(1);
            last.saturating_add(
                u32::try_from(missing)
                    .unwrap_or(u32::MAX)
                    .saturating_mul(duration_ms),
            )
        })
    })
}

/// Keep exact matches in order. In the gaps, pair edits in order, including the
/// first line of a split, and schedule inserted lines between their neighbours.
#[must_use]
pub fn align_paragraph_starts(
    old_plain: &str,
    new_plain: &str,
    old_starts: &[u32],
    duration_ms: u32,
) -> Vec<u32> {
    let old = bullet_paragraph_texts(old_plain);
    let new = bullet_paragraph_texts(new_plain);
    let old_starts = &old_starts[..old_starts.len().min(MAX_PARAGRAPH_STARTS)];
    let mut sorted = Vec::new();
    let old_starts = if old_starts.is_sorted() {
        old_starts
    } else {
        sorted.extend_from_slice(old_starts);
        sorted.sort_unstable();
        &sorted
    };
    let mut lcs = vec![vec![0usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            lcs[i][j] = if old[i] == new[j] {
                1 + lcs[i + 1][j + 1]
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut anchors = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            anchors.push((i, j));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    anchors.push((old.len(), new.len()));
    let time = |index| resolve_paragraph_start_ms(old_starts, index, duration_ms);
    let mut starts = Vec::<u32>::with_capacity(new.len());
    let (mut old_index, mut new_index) = (0, 0);
    for (old_anchor, new_anchor) in anchors {
        while new_index < new_anchor {
            if old_index < old_anchor {
                starts.push(time(old_index));
                // A split can have several lines. Leave those lines available for
                // inserted times before pairing the next edited old paragraph.
                let mut rest = old[old_index].as_str();
                while new_index + 1 < new_anchor {
                    let Some(suffix) = rest.strip_prefix(&new[new_index]) else {
                        break;
                    };
                    if !suffix.starts_with(char::is_whitespace) {
                        break;
                    }
                    rest = suffix.trim_start();
                    let Some(after_next) = rest.strip_prefix(&new[new_index + 1]) else {
                        break;
                    };
                    if !after_next.is_empty() && !after_next.starts_with(char::is_whitespace) {
                        break;
                    }
                    new_index += 1;
                    let next = if old_index + 1 < old.len() {
                        time(old_index + 1)
                    } else {
                        u32::MAX
                    };
                    starts.push(starts[new_index - 1].saturating_add(duration_ms).min(next));
                    if rest == new[new_index] {
                        break;
                    }
                }
                old_index += 1;
            } else {
                let next = if old_anchor < old.len() {
                    time(old_anchor)
                } else {
                    u32::MAX
                };
                starts.push(
                    starts
                        .last()
                        .map_or(0, |prev| prev.saturating_add(duration_ms))
                        .min(next),
                );
            }
            new_index += 1;
        }
        if new_anchor < new.len() {
            starts.push(time(old_anchor));
        }
        old_index = old_anchor + 1;
        new_index = new_anchor + 1;
    }
    starts
}

/// Paragraph styles padded to one entry per paragraph in `text`.
#[must_use]
pub fn paragraphs_for(text: &str, paragraphs: &[Paragraph]) -> Vec<Paragraph> {
    (0..paragraph_count(text))
        .map(|index| paragraphs.get(index).cloned().unwrap_or_default())
        .collect()
}

/// The half-open paragraph index range touched by the character range
/// `start..end`. An empty range selects the paragraph at `start`; a selection
/// ending just after a newline includes the paragraph that newline ends (an
/// empty paragraph between two newlines included), but not the paragraph
/// after it.
#[must_use]
pub fn paragraph_range_at(text: &str, start: usize, end: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let clamp = |value: usize| value.min(chars.len());
    let (start, end) = (clamp(start.min(end)), clamp(start.max(end)));
    let index_at = |value: usize| {
        chars
            .iter()
            .take(value)
            .filter(|c| **c == '\n')
            .count()
            .min(paragraph_count(text).saturating_sub(1))
    };
    let first = index_at(start);
    if start == end {
        return (first, first.saturating_add(1));
    }
    // The last selected character's paragraph: a trailing newline belongs to
    // the paragraph it ends, so a selection ending just after an empty
    // paragraph's newline still includes that empty paragraph, and one ending
    // with a single newline does not spill into the next paragraph.
    let last_char = end.saturating_sub(1);
    let last = index_at(last_char);
    (first.min(last), last.saturating_add(1))
}

/// Keep paragraph styles aligned when `old_plain` becomes `new_plain`.
///
/// Inserted paragraphs copy the paragraph they split from; joining paragraphs
/// keeps the first one's style. Unchanged paragraphs keep theirs. Trailing
/// default paragraphs are dropped so a file stays short.
#[must_use]
pub fn align_paragraphs(
    old_plain: &str,
    old_paragraphs: &[Paragraph],
    new_plain: &str,
) -> Vec<Paragraph> {
    if new_plain.is_empty() {
        return Vec::new();
    }
    let old_chars: Vec<char> = old_plain.chars().collect();
    let new_chars: Vec<char> = new_plain.chars().collect();
    let old_styles = paragraphs_for(old_plain, old_paragraphs);

    let mut prefix = 0usize;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars.get(prefix) == new_chars.get(prefix)
    {
        prefix = prefix.saturating_add(1);
    }
    let max_suffix = old_chars
        .len()
        .saturating_sub(prefix)
        .min(new_chars.len().saturating_sub(prefix));
    let mut suffix = 0usize;
    while suffix < max_suffix {
        let old_idx = old_chars.len().saturating_sub(1).saturating_sub(suffix);
        let new_idx = new_chars.len().saturating_sub(1).saturating_sub(suffix);
        if old_chars.get(old_idx) == new_chars.get(new_idx) {
            suffix = suffix.saturating_add(1);
        } else {
            break;
        }
    }

    let old_len = old_chars.len();
    let new_len = new_chars.len();
    let suffix_start = new_len.saturating_sub(suffix);
    let map_char = |value: usize| -> usize {
        if value <= prefix {
            value.min(old_len)
        } else if suffix > 0 && value >= suffix_start {
            value
                .saturating_add(old_len)
                .saturating_sub(new_len)
                .min(old_len)
        } else {
            prefix.min(old_len)
        }
    };

    let mut result = Vec::new();
    let mut new_start = 0usize;
    for line in new_plain.split('\n') {
        let mapped = map_char(new_start);
        let old_para = old_chars
            .iter()
            .take(mapped)
            .filter(|c| **c == '\n')
            .count();
        result.push(old_styles.get(old_para).cloned().unwrap_or_default());
        new_start = new_start
            .saturating_add(line.chars().count())
            .saturating_add(1);
    }
    while result.last() == Some(&Paragraph::default()) {
        result.pop();
    }
    result
}

/// Apply `link` (or clear it when `None`) to the characters in `char_range`.
#[must_use]
pub fn apply_link_to_range(
    runs_or_plain: &[TextRun],
    plain_text: &str,
    char_range: (usize, usize),
    link: Option<Link>,
) -> Vec<TextRun> {
    let patch = TextRunPatch {
        link: Some(link),
        ..TextRunPatch::default()
    };
    apply_style_to_range(runs_or_plain, plain_text, char_range, &patch)
}

#[cfg(test)]
mod weight_tests {
    use super::split_font_weight;

    #[test]
    fn weight_words_split_off_family_names() {
        assert_eq!(
            split_font_weight("Montserrat ExtraBold"),
            Some(("Montserrat", 800))
        );
        assert_eq!(
            split_font_weight("Open Sans SemiBold"),
            Some(("Open Sans", 600))
        );
        assert_eq!(split_font_weight("Roboto-Black"), Some(("Roboto", 900)));
        assert_eq!(split_font_weight("Lato Light"), Some(("Lato", 300)));
        assert_eq!(split_font_weight("Bold"), None);
        assert_eq!(split_font_weight("Inter"), None);
        assert_eq!(split_font_weight("Playbold"), None);
    }
}

#[cfg(test)]
mod font_weight_tests {
    use crate::{
        TextRun, TextRunPatch, TextStyle, apply_style_to_range_with_base, effective_weight,
        nearest_weight, normalize_weight, run_weight,
    };

    fn run(text: &str) -> TextRun {
        TextRun {
            text: text.into(),
            ..super::plain_run(String::new())
        }
    }

    #[test]
    fn weights_round_to_steps_and_resolve() {
        assert_eq!(normalize_weight(350.0), Some(400));
        assert_eq!(normalize_weight(1000.0), Some(900));
        assert_eq!(normalize_weight(-5.0), Some(100));
        assert_eq!(normalize_weight(f64::NAN), None);
        assert_eq!(effective_weight(true, None), 700);
        assert_eq!(effective_weight(true, Some(300)), 300);
        assert_eq!(nearest_weight([300, 800], 400), Some(300));
        assert_eq!(nearest_weight([400, 600], 500), Some(400));
        assert_eq!(nearest_weight([400, 600], 700), Some(600));
        assert_eq!(nearest_weight([], 400), None);

        let light = TextStyle {
            weight: Some(300),
            ..TextStyle::default()
        };
        let mut r = run("a");
        assert_eq!(run_weight(&light, &r), Some(300));
        r.bold = Some(true);
        assert_eq!(
            run_weight(&light, &r),
            None,
            "bold over a Light style draws Bold"
        );
        r.weight = Some(900);
        assert_eq!(run_weight(&light, &r), Some(900));
    }

    #[test]
    fn weights_load_rounded_and_save_only_when_set() {
        let style: TextStyle = serde_json::from_str(r#"{"weight": 349}"#).expect("style");
        assert_eq!(style.weight, Some(300));
        let json = serde_json::to_string(&TextStyle::default()).expect("json");
        assert!(!json.contains("weight"));
        let r: TextRun = serde_json::from_str(r#"{"text": "x", "weight": 800}"#).expect("run");
        assert_eq!(r.weight, Some(800));
        assert!(!r.is_plain());
    }

    #[test]
    fn a_weight_patch_sets_and_clears_the_run_weight() {
        let style = TextStyle::default();
        let set = TextRunPatch {
            weight: Some(Some(300)),
            ..TextRunPatch::default()
        };
        let runs = apply_style_to_range_with_base(&[], "Hello", (0, 2), &set, Some(&style));
        assert_eq!(runs[0].weight, Some(300));
        assert_eq!(runs[1].weight, None);
        let clear = TextRunPatch {
            weight: Some(None),
            ..TextRunPatch::default()
        };
        let runs = apply_style_to_range_with_base(&runs, "Hello", (0, 0), &clear, Some(&style));
        assert!(runs.is_empty(), "clearing the weight leaves plain text");
    }
}
