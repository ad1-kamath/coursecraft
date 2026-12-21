//! Text preparation: cleaning, sentence splitting and packing phoneme tokens
//! into chunks the model handles well. Pure functions, no model needed.

/// Most phoneme tokens the model accepts in one run (512 positions, minus the
/// two boundary tokens it adds).
pub const MAX_CHUNK_TOKENS: usize = 510;

/// Chunks are packed up to about this many tokens. The voices are weak under
/// 10 to 20 tokens and rush past about 400 (see VOICES.md in the model card),
/// so short sentences are bundled and the target stays well below the limit.
pub const TARGET_CHUNK_TOKENS: usize = 220;

/// The id of the space token in the Kokoro vocabulary.
pub const SPACE_TOKEN: i64 = 16;

/// Remove control characters and collapse runs of white space into one space,
/// keeping line breaks as single `\n` so they can end a sentence.
#[must_use]
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    let mut pending_newline = false;
    for c in text.chars() {
        if c == '\n' || c == '\r' {
            pending_newline = true;
        } else if c.is_whitespace() {
            pending_space = true;
        } else if c.is_control() || c == '\u{feff}' || c == '\u{200b}' {
            // dropped
        } else {
            if !out.is_empty() {
                if pending_newline {
                    out.push('\n');
                } else if pending_space {
                    out.push(' ');
                }
            }
            pending_space = false;
            pending_newline = false;
            out.push(c);
        }
    }
    out
}

/// Split cleaned text into sentences: after `.`, `!`, `?` or `…` (and any
/// closing quotes or brackets) when white space follows, and at line breaks.
/// A full stop inside a number such as `3.5` does not split, and neither
/// does the dot of a title, dotted initialism, initial or common shortening
/// that the sentence plainly continues after (`Dr. Smith`, `U.S. Army`,
/// `etc. and so on`).
#[must_use]
pub fn split_sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut sentences = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            push_sentence(&mut sentences, &mut current);
            i += 1;
            continue;
        }
        current.push(c);
        if matches!(c, '.' | '!' | '?' | '…') {
            let mut j = i + 1;
            while j < chars.len()
                && matches!(
                    chars[j],
                    '.' | '!' | '?' | '…' | '"' | '\'' | '”' | '’' | ')' | ']'
                )
            {
                current.push(chars[j]);
                j += 1;
            }
            if (j >= chars.len() || chars[j].is_whitespace())
                && !is_single_dot_abbreviation(&chars, i, j)
            {
                push_sentence(&mut sentences, &mut current);
            }
            i = j;
            continue;
        }
        i += 1;
    }
    push_sentence(&mut sentences, &mut current);
    sentences
}

/// Whether the single full stop at `dot` (its sentence-punctuation run
/// ending at `run_end`) is an abbreviation dot rather than a sentence end:
/// a title (`Dr.`, `Mr.`), a dotted initialism (`U.S.`, `e.g.`, `Ph.D.`),
/// a lone initial (`J.`), or a common shortening (`etc.`, `vs.`) when the
/// sentence continues in lower case or with a number. A run of dots
/// (`...`) and other sentence punctuation always ends a sentence.
fn is_single_dot_abbreviation(chars: &[char], dot: usize, run_end: usize) -> bool {
    if chars.get(dot) != Some(&'.') {
        return false;
    }
    // Only closers may follow the dot inside the run.
    if chars[dot + 1..run_end]
        .iter()
        .any(|c| !matches!(c, '"' | '\'' | '”' | '’' | ')' | ']'))
    {
        return false;
    }
    // The token the dot belongs to: back to the previous white space.
    let mut start = dot;
    while start > 0 && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    let token: String = chars[start..dot].iter().collect();
    let core: String = token
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .to_string();
    if core.is_empty() {
        return false;
    }
    let lower = core.to_lowercase();
    // Titles are always followed by the name they belong to.
    const TITLES: &[&str] = &[
        "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "rev", "hon", "gen", "col", "maj",
        "capt", "lt", "sgt", "sen", "rep", "gov", "pres", "supt", "det", "insp", "ph.d", "m.d",
        "ed.d",
    ];
    if TITLES.contains(&lower.as_str()) {
        return true;
    }
    // Dotted initialisms: every part one letter (`U.S`, `e.g`, `i.e`).
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() >= 2
        && parts
            .iter()
            .all(|p| p.chars().count() == 1 && p.chars().next().is_some_and(|c| c.is_alphabetic()))
    {
        return true;
    }
    // A lone uppercase initial (`J. Smith`); lowercase single letters like
    // `"option a. Then..."` end the sentence normally.
    if core.chars().count() == 1 && core.chars().next().is_some_and(|c| c.is_uppercase()) {
        return true;
    }
    // Shortenings only hold the sentence open while it plainly continues.
    let mut next = run_end;
    while next < chars.len() && chars[next].is_whitespace() {
        next += 1;
    }
    let continues = chars
        .get(next)
        .is_some_and(|c| c.is_lowercase() || c.is_numeric());
    continues
        && matches!(
            lower.as_str(),
            "etc"
                | "vs"
                | "cf"
                | "ca"
                | "approx"
                | "dept"
                | "est"
                | "fig"
                | "vol"
                | "pp"
                | "ed"
                | "eds"
                | "no"
                | "al"
                | "inc"
                | "ltd"
                | "corp"
                | "univ"
                | "assn"
                | "bros"
                | "jan"
                | "feb"
                | "mar"
                | "apr"
                | "jun"
                | "jul"
                | "aug"
                | "sep"
                | "sept"
                | "oct"
                | "nov"
                | "dec"
        )
}

fn push_sentence(sentences: &mut Vec<String>, current: &mut String) {
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        sentences.push(trimmed.to_string());
    }
    current.clear();
}

/// Cut a token run that is longer than `limit` into pieces of at most `limit`
/// tokens, preferring to cut at a space token in the last quarter of a piece.
#[must_use]
pub fn split_long(tokens: &[i64], limit: usize) -> Vec<Vec<i64>> {
    let limit = limit.max(1);
    let mut pieces = Vec::new();
    let mut rest = tokens;
    while !rest.is_empty() {
        if rest.len() <= limit {
            pieces.push(rest.to_vec());
            break;
        }
        let window = &rest[..limit];
        let floor = limit - limit / 4;
        let cut = window
            .iter()
            .rposition(|t| *t == SPACE_TOKEN)
            .filter(|p| *p >= floor)
            .unwrap_or(limit);
        let (head, tail) = rest.split_at(cut);
        pieces.push(head.to_vec());
        // Drop the space the cut landed on.
        rest = match tail.split_first() {
            Some((first, after)) if *first == SPACE_TOKEN => after,
            _ => tail,
        };
    }
    pieces.retain(|p| !p.is_empty());
    pieces
}

/// One synthesis chunk with the exact token span of each display word.
///
/// `word_spans` entries are `(text, tok_start, tok_end)` where the token
/// range is half-open (`tok_start..tok_end`) inside [`ChunkPlan::tokens`].
/// A zero-token word (for example punctuation that phonemizes to nothing)
/// has `tok_start == tok_end`. Display text keeps its punctuation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChunkPlan {
    /// Phoneme token ids for this chunk (at most [`MAX_CHUNK_TOKENS`]).
    pub tokens: Vec<i64>,
    /// `(display word, tok_start, tok_end)` for each word in this chunk.
    ///
    /// A single word too long for one chunk appears only in its last
    /// piece (see [`ChunkPlan::split_word_span_index`]), so it gets one
    /// timing; the earlier pieces carry no span for it.
    pub word_spans: Vec<(String, usize, usize)>,
    /// Index into [`ChunkPlan::word_spans`] of the span for a word split
    /// across chunks, present on the chunk holding its last piece.
    pub split_word_span_index: Option<usize>,
    /// This chunk starts in the middle of a word split across chunks:
    /// its [`ChunkPlan::split_word_span_index`] timing began in an
    /// earlier chunk.
    pub continues_split_word: bool,
    /// This chunk ends in the middle of a word split across chunks, so
    /// it carries no span for that word yet.
    pub split_word_unfinished: bool,
}

/// Pack per-sentence display words (each with its phoneme token ids) into
/// chunks of at most [`MAX_CHUNK_TOKENS`] tokens, aiming for `target` tokens
/// per chunk while preserving sentence boundaries.
///
/// Mirrors [`pack_chunks`]: consecutive sentences of at most
/// [`MAX_CHUNK_TOKENS`] tokens are bundled into a chunk while they stay
/// within `target` and flushed *before* a sentence that would exceed `target`,
/// so inter-chunk pauses never land mid-sentence. A single sentence up to
/// [`MAX_CHUNK_TOKENS`] stays unbroken in one chunk; only a sentence longer
/// than [`MAX_CHUNK_TOKENS`] is split across chunks on word boundaries (and a
/// single word longer than [`MAX_CHUNK_TOKENS`] is split across chunks, with
/// only its last piece carrying the display word: see
/// [`ChunkPlan::split_word_span_index`]). Inside a chunk,
/// consecutive non-empty words are separated by one [`SPACE_TOKEN`], which
/// belongs to no word span. Zero-token words are recorded at the current
/// position without forcing a new chunk, and a chunk holding only zero-token
/// words is dropped (it would make no audio).
#[must_use]
pub fn pack_word_chunks(sentences: &[Vec<(String, Vec<i64>)>], target: usize) -> Vec<ChunkPlan> {
    let target = target.clamp(1, MAX_CHUNK_TOKENS);
    let mut chunks: Vec<ChunkPlan> = Vec::new();
    let mut current = ChunkPlan::default();
    for sentence in sentences {
        let mut sentence_tokens: usize = 0;
        let mut non_empty_words: usize = 0;
        for (_, word_tokens) in sentence {
            if !word_tokens.is_empty() {
                if non_empty_words > 0 {
                    sentence_tokens = sentence_tokens.saturating_add(1);
                }
                sentence_tokens = sentence_tokens.saturating_add(word_tokens.len());
                non_empty_words += 1;
            }
        }
        if sentence_tokens == 0 {
            let at = current.tokens.len();
            for (word_text, _) in sentence {
                current.word_spans.push((word_text.clone(), at, at));
            }
            continue;
        }
        if sentence_tokens <= MAX_CHUNK_TOKENS {
            if !current.tokens.is_empty()
                && current
                    .tokens
                    .len()
                    .saturating_add(1)
                    .saturating_add(sentence_tokens)
                    > target
            {
                chunks.push(std::mem::take(&mut current));
            }
            for (word_text, word_tokens) in sentence {
                if word_tokens.is_empty() {
                    let at = current.tokens.len();
                    current.word_spans.push((word_text.clone(), at, at));
                    continue;
                }
                if !current.tokens.is_empty() {
                    current.tokens.push(SPACE_TOKEN);
                }
                let start = current.tokens.len();
                current.tokens.extend_from_slice(word_tokens);
                let end = current.tokens.len();
                current.word_spans.push((word_text.clone(), start, end));
            }
            continue;
        }
        // Sentence exceeds MAX_CHUNK_TOKENS: flush any prior chunk, then split
        // this overlong sentence across chunks on word boundaries.
        if !current.tokens.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        for (word_text, word_tokens) in sentence {
            if word_tokens.is_empty() {
                let at = current.tokens.len();
                current.word_spans.push((word_text.clone(), at, at));
                continue;
            }
            if word_tokens.len() > MAX_CHUNK_TOKENS {
                // Flush what we have (zero-token spans ride along in it).
                if !current.tokens.is_empty() {
                    chunks.push(std::mem::take(&mut current));
                }
                // Pending zero-token spans sit at position 0 of the next chunk.
                let pending = std::mem::take(&mut current.word_spans);
                let pieces: Vec<&[i64]> = word_tokens.chunks(MAX_CHUNK_TOKENS).collect();
                let piece_count = pieces.len();
                for (index, piece) in pieces.into_iter().enumerate() {
                    let is_last = index + 1 == piece_count;
                    let mut plan = ChunkPlan {
                        tokens: piece.to_vec(),
                        word_spans: Vec::new(),
                        split_word_span_index: None,
                        continues_split_word: index > 0,
                        split_word_unfinished: !is_last,
                    };
                    if index == 0 {
                        plan.word_spans.extend(pending.iter().cloned());
                    }
                    if is_last {
                        // The word's one span rides on its last piece;
                        // synthesis stretches its start back to the
                        // first piece (see `continues_split_word`).
                        plan.split_word_span_index = Some(plan.word_spans.len());
                        plan.word_spans.push((word_text.clone(), 0, piece.len()));
                        current = plan;
                    } else {
                        chunks.push(plan);
                    }
                }
                continue;
            }
            if !current.tokens.is_empty()
                && current
                    .tokens
                    .len()
                    .saturating_add(1)
                    .saturating_add(word_tokens.len())
                    > target
            {
                chunks.push(std::mem::take(&mut current));
            }
            if !current.tokens.is_empty() {
                current.tokens.push(SPACE_TOKEN);
            }
            let start = current.tokens.len();
            current.tokens.extend_from_slice(word_tokens);
            let end = current.tokens.len();
            current.word_spans.push((word_text.clone(), start, end));
        }
    }
    if !current.tokens.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Strictly linear scanner for inline pronunciation annotations
/// `[text](/phonemes/)` when called at strictly increasing `start` indexes.
///
/// Tracks the earliest `']'` and `')'` seen so far; because both cursors
/// only ever move forward, repeated unclosed `'['` or `"[a]("` runs never
/// rescan the tail of the slice.
struct MarkupScanner {
    next_close: usize,
    next_paren: usize,
}

impl MarkupScanner {
    fn new() -> Self {
        Self {
            next_close: 0,
            next_paren: 0,
        }
    }

    fn span(&mut self, chars: &[char], start: usize) -> Option<(usize, usize, usize)> {
        if chars.get(start) != Some(&'[') {
            return None;
        }
        if self.next_close <= start {
            let mut close = start + 1;
            while close < chars.len() && chars[close] != ']' {
                close += 1;
            }
            self.next_close = close;
        }
        let close = self.next_close;
        if close >= chars.len() || close == start + 1 || chars.get(close + 1) != Some(&'(') {
            return None;
        }
        let paren_start = close + 2;
        if self.next_paren < paren_start {
            let mut after = paren_start;
            while after < chars.len() && chars[after] != ')' {
                after += 1;
            }
            self.next_paren = after;
        }
        let after = self.next_paren;
        if after >= chars.len() {
            return None;
        }
        Some((start + 1, close, after + 1))
    }
}

/// Split a sentence into display words at white space, keeping inline
/// pronunciation markup (`[hello world](/hɛloʊ wɜrld/)`) together as one
/// word even when the bracketed or phoneme part holds spaces. A `[`
/// that does not open a complete annotation is ordinary text.
#[must_use]
pub fn display_words(sentence: &str) -> Vec<String> {
    let chars: Vec<char> = sentence.chars().collect();
    let mut scanner = MarkupScanner::new();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            i += 1;
            continue;
        }
        if c == '[' {
            if let Some((_, _, after)) = scanner.span(&chars, i) {
                current.extend(&chars[i..after]);
                i = after;
                continue;
            }
        }
        current.push(c);
        i += 1;
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The plain text a display word is spoken as: each inline pronunciation
/// annotation replaced by its bracketed text, everything else (leading
/// quotes, trailing punctuation) kept. Sentence-level phoneme tokens
/// carry this text, never the annotation syntax.
#[must_use]
pub fn display_match_text(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let mut scanner = MarkupScanner::new();
    let mut out = String::with_capacity(word.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some((text_start, text_end, after)) = scanner.span(&chars, i) {
                out.extend(&chars[text_start..text_end]);
                i = after;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Splits a single display unit into pieces of at most `max_chars`
/// characters for bounded G2P calls: plain runs before, between and after
/// markup spans are chunked to `max_chars`, markup spans up to `max_chars`
/// stay unbroken, and an oversized single markup span is itself cut to
/// `max_chars` so G2P never receives an unbounded run of punctuation.
#[must_use]
pub fn split_unit_for_g2p(unit: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let chars: Vec<char> = unit.chars().collect();
    if chars.len() <= max_chars {
        return if chars.is_empty() {
            Vec::new()
        } else {
            vec![unit.to_string()]
        };
    }
    let mut scanner = MarkupScanner::new();
    let mut pieces: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len = 0_usize;
    let flush = |pieces: &mut Vec<String>, current: &mut String, current_len: &mut usize| {
        if !current.is_empty() {
            pieces.push(std::mem::take(current));
            *current_len = 0;
        }
    };
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some((_, _, after)) = scanner.span(&chars, i) {
                let span_len = after - i;
                if span_len <= max_chars {
                    if current_len + span_len > max_chars {
                        flush(&mut pieces, &mut current, &mut current_len);
                    }
                    current.extend(&chars[i..after]);
                    current_len += span_len;
                } else {
                    flush(&mut pieces, &mut current, &mut current_len);
                    for chunk in chars[i..after].chunks(max_chars) {
                        pieces.push(chunk.iter().collect());
                    }
                }
                i = after;
                continue;
            }
        }
        if current_len == max_chars {
            flush(&mut pieces, &mut current, &mut current_len);
        }
        current.push(chars[i]);
        current_len += 1;
        i += 1;
    }
    flush(&mut pieces, &mut current, &mut current_len);
    pieces
}

/// Assign whole-sentence phoneme tokens to display words (which may hold
/// inline pronunciation markup; see [`display_words`]).
///
/// Like [`assign_sentence_tokens`], but each word is matched by its
/// [`display_match_text`], so the stripped text the phoneme tokens carry
/// lines up with the word the annotation belongs to. Returns one
/// phoneme string per display word, or `None` when the tokens do not
/// line up character for character (ignoring white space).
#[must_use]
pub fn assign_display_tokens(words: &[String], tokens: &[(String, String)]) -> Option<Vec<String>> {
    let mut expected: Vec<(char, usize)> = Vec::new();
    for (word_index, word) in words.iter().enumerate() {
        expected.extend(
            display_match_text(word)
                .chars()
                .filter(|c| !c.is_whitespace())
                .map(|c| (c, word_index)),
        );
    }
    assign_expected(expected, words.len(), tokens)
}

fn assign_expected(
    expected: Vec<(char, usize)>,
    word_count: usize,
    tokens: &[(String, String)],
) -> Option<Vec<String>> {
    if word_count == 0 {
        return tokens.is_empty().then(Vec::new);
    }
    let mut out: Vec<String> = vec![String::new(); word_count];
    let mut matched = 0_usize;
    for (token_text, token_phonemes) in tokens {
        let mut token_start: Option<usize> = None;
        for c in token_text.chars().filter(|c| !c.is_whitespace()) {
            let (want, word_index) = expected.get(matched)?;
            if *want != c {
                return None;
            }
            if token_start.is_none() {
                token_start = Some(*word_index);
            }
            matched = matched.saturating_add(1);
        }
        match token_start {
            Some(word_index) => {
                if let Some(slot) = out.get_mut(word_index) {
                    slot.push_str(token_phonemes);
                }
            }
            // Phonemes with no text behind them cannot be placed.
            None if !token_phonemes.is_empty() => return None,
            None => {}
        }
    }
    (matched == expected.len()).then_some(out)
}

/// Assign whole-sentence phoneme tokens to the display words they came from.
///
/// `words` are the sentence's whitespace-separated display words;
/// `tokens` are `(text, phonemes)` pairs from the sentence-level G2P, in
/// order. A display word's phonemes are the concatenation of the phonemes
/// of every token that starts inside it (a token never contributes to two
/// words: if one token spans a word boundary, all its phonemes go to the
/// word it starts in). Returns one phoneme string per display word, or
/// `None` when the tokens do not line up with the words character for
/// character (ignoring white space), carry phonemes for no text, or leave
/// display text unmatched; callers fall back to per-word phonemization
/// for the sentence then.
#[must_use]
pub fn assign_sentence_tokens(words: &[&str], tokens: &[(String, String)]) -> Option<Vec<String>> {
    // The expected character stream: each character of the display
    // words, tagged with the word it belongs to.
    let mut expected: Vec<(char, usize)> = Vec::new();
    for (word_index, word) in words.iter().enumerate() {
        expected.extend(word.chars().map(|c| (c, word_index)));
    }
    assign_expected(expected, words.len(), tokens)
}

/// Pack per-sentence token runs into chunks: consecutive sentences are joined
/// with a space token while the chunk stays within `target`; a sentence longer
/// than [`MAX_CHUNK_TOKENS`] is cut with [`split_long`]. Empty runs are skipped.
#[must_use]
pub fn pack_chunks(sentences: &[Vec<i64>], target: usize) -> Vec<Vec<i64>> {
    let target = target.clamp(1, MAX_CHUNK_TOKENS);
    let mut chunks: Vec<Vec<i64>> = Vec::new();
    let mut current: Vec<i64> = Vec::new();
    for sentence in sentences.iter().filter(|s| !s.is_empty()) {
        for piece in split_long(sentence, MAX_CHUNK_TOKENS) {
            let joined = if current.is_empty() {
                piece.len()
            } else {
                current.len() + 1 + piece.len()
            };
            if !current.is_empty() && joined > target {
                chunks.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(SPACE_TOKEN);
            }
            current.extend_from_slice(&piece);
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_control_characters_and_spaces() {
        assert_eq!(clean_text("  a \t b\u{0}c \r\n\n d  "), "a bc\nd");
        assert_eq!(clean_text("\u{feff}\u{200b}"), "");
        assert_eq!(clean_text(""), "");
    }

    #[test]
    fn splits_sentences_and_keeps_numbers() {
        let s = split_sentences("Hello there. It costs 3.5 dollars! Really?\nYes…");
        assert_eq!(
            s,
            vec!["Hello there.", "It costs 3.5 dollars!", "Really?", "Yes…"]
        );
        assert!(split_sentences("   ").is_empty());
        assert_eq!(split_sentences("no end"), vec!["no end"]);
        assert_eq!(
            split_sentences("He said \"stop.\" Then left."),
            vec!["He said \"stop.\"", "Then left."]
        );
    }

    #[test]
    fn long_runs_are_cut_within_the_limit() {
        let mut tokens = vec![5_i64; 1_200];
        tokens[450] = SPACE_TOKEN;
        let pieces = split_long(&tokens, 510);
        assert!(pieces.iter().all(|p| !p.is_empty() && p.len() <= 510));
        assert_eq!(removed(&pieces, 1_200), 1);
        assert!(split_long(&[], 10).is_empty());
    }

    fn removed(pieces: &[Vec<i64>], total: usize) -> usize {
        // Every cut that lands on a space drops it; there is one space token.
        let kept: usize = pieces.iter().map(Vec::len).sum();
        total - kept
    }

    #[test]
    fn m101_t10_kokoro_word_chunk_packing_preserves_word_spans() {
        // Three sentences of display words, each word with its own token run
        // (ids deliberately never the space token 16).
        let word = |text: &str, tokens: usize, seed: i64| (text.to_string(), vec![seed; tokens]);
        let sentences = vec![
            vec![word("Hello", 3, 1), word("world.", 4, 2)],
            vec![
                ("—".to_string(), Vec::new()),
                word("This", 2, 3),
                word("is", 1, 4),
                word("a", 1, 5),
                word("test!", 3, 6),
            ],
            (0..40)
                .map(|i| word(&format!("w{i}"), 12, 7))
                .collect::<Vec<_>>(),
        ];
        let expected: Vec<String> = sentences
            .iter()
            .flat_map(|s| s.iter().map(|(t, _)| t.clone()))
            .collect();
        let token_len: std::collections::HashMap<&str, usize> = sentences
            .iter()
            .flat_map(|s| s.iter())
            .map(|(t, toks)| (t.as_str(), toks.len()))
            .collect();

        let chunks = pack_word_chunks(&sentences, TARGET_CHUNK_TOKENS);
        assert!(chunks.len() > 1, "long input splits into several chunks");
        let mut seen: Vec<String> = Vec::new();
        for chunk in &chunks {
            assert!(!chunk.tokens.is_empty());
            assert!(
                chunk.tokens.len() <= MAX_CHUNK_TOKENS,
                "chunk of {} tokens exceeds the limit",
                chunk.tokens.len()
            );
            for (text, tok_start, tok_end) in &chunk.word_spans {
                assert!(*tok_start <= *tok_end);
                // Display words keep punctuation and stay in order.
                seen.push(text.clone());
                // The span covers exactly this word's tokens (the zero-token
                // punctuation word covers none its neighbours own).
                if text != "\u{2014}" {
                    assert_eq!(
                        tok_end - tok_start,
                        token_len.get(text.as_str()).copied().unwrap_or(usize::MAX),
                        "span for {text}"
                    );
                } else {
                    assert_eq!(tok_start, tok_end);
                }
            }
        }
        assert_eq!(seen, expected, "every display word kept, in order");

        // A single word longer than the limit is split across chunks, still
        // within the limit, and only its last piece carries the word.
        let huge = vec![vec![(
            "supercalifragilistic".to_string(),
            vec![9_i64; 1_200],
        )]];
        let chunks = pack_word_chunks(&huge, TARGET_CHUNK_TOKENS);
        assert!(chunks.iter().all(|c| c.tokens.len() <= MAX_CHUNK_TOKENS));
        let named: Vec<_> = chunks
            .iter()
            .flat_map(|c| c.word_spans.iter())
            .filter(|(t, _, _)| t == "supercalifragilistic")
            .collect();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].1, 0);
        assert!(pack_word_chunks(&[], TARGET_CHUNK_TOKENS).is_empty());
        assert!(pack_word_chunks(&[Vec::new()], TARGET_CHUNK_TOKENS).is_empty());
    }

    #[test]
    fn m101_t10_kokoro_word_chunk_packing_preserves_sentence_boundaries() {
        let word = |text: &str, tokens: usize, seed: i64| (text.to_string(), vec![seed; tokens]);

        // Two ~150-token sentences (each 15 words * 9 tokens + 14 spaces = 149)
        // exceed TARGET_CHUNK_TOKENS (220) together, so they must split strictly
        // at the sentence boundary with no words from sentence 2 in chunk 0.
        let s1: Vec<_> = (0..15).map(|i| word(&format!("s1_{i}"), 9, 1)).collect();
        let s2: Vec<_> = (0..15).map(|i| word(&format!("s2_{i}"), 9, 2)).collect();
        let chunks = pack_word_chunks(&[s1, s2], TARGET_CHUNK_TOKENS);
        assert_eq!(chunks.len(), 2, "splits strictly at sentence boundary");
        assert!(
            chunks[0]
                .word_spans
                .iter()
                .all(|(t, _, _)| t.starts_with("s1_")),
            "chunk 0 must contain only sentence 1 words"
        );
        assert_eq!(chunks[0].word_spans.len(), 15);
        assert!(
            chunks[1]
                .word_spans
                .iter()
                .all(|(t, _, _)| t.starts_with("s2_")),
            "chunk 1 must contain only sentence 2 words"
        );
        assert_eq!(chunks[1].word_spans.len(), 15);

        // One ~300-token sentence (30 words * 9 tokens + 29 spaces = 299) is
        // above TARGET_CHUNK_TOKENS (220) but within MAX_CHUNK_TOKENS (510),
        // so it must remain in a single unbroken chunk.
        let long_sentence: Vec<_> = (0..30).map(|i| word(&format!("w{i}"), 9, 3)).collect();
        let chunks = pack_word_chunks(&[long_sentence], TARGET_CHUNK_TOKENS);
        assert_eq!(
            chunks.len(),
            1,
            "single sentence <= MAX_CHUNK_TOKENS stays unbroken"
        );
        assert_eq!(chunks[0].tokens.len(), 299);
        assert_eq!(chunks[0].word_spans.len(), 30);
    }

    #[test]
    fn m107_s11_sentence_tokens_map_to_their_display_words() {
        let own = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(t, p)| (t.to_string(), p.to_string()))
                .collect()
        };
        // Punctuation split into its own token joins the word it follows.
        let words: Vec<&str> = ["Hello", "world."].into_iter().collect();
        let got = assign_sentence_tokens(
            &words,
            &own(&[("Hello", "həlˈO"), ("world", "wˈɜɹld"), (".", ".")]),
        );
        assert_eq!(got, Some(vec!["həlˈO".to_string(), "wˈɜɹld.".to_string()]));

        // A silent token ($ has no phonemes) does not disturb its neighbours.
        let words: Vec<&str> = ["It", "costs", "$5.50,", "today."].into_iter().collect();
        let got = assign_sentence_tokens(
            &words,
            &own(&[
                ("It", "ɪt"),
                ("costs", "kɔsts"),
                ("$", ""),
                ("5.50", "fIv"),
                (",", ","),
                ("today", "tədA"),
                (".", "."),
            ]),
        );
        assert_eq!(
            got,
            Some(vec![
                "ɪt".to_string(),
                "kɔsts".to_string(),
                "fIv,".to_string(),
                "tədA.".to_string(),
            ])
        );

        // One token spanning two words gives all its phonemes to the first.
        let words: Vec<&str> = ["dash-word—", "here"].into_iter().collect();
        let got = assign_sentence_tokens(&words, &own(&[("dash-word—here", "dæʃ"), ("!", "")]));
        // The "!" is not in the display text, so this must refuse.
        assert_eq!(got, None);
        let got = assign_sentence_tokens(&words, &own(&[("dash-word—here", "dæʃ")]));
        assert_eq!(got, Some(vec!["dæʃ".to_string(), String::new()]));

        // A zero-token word keeps an empty slot between its neighbours.
        let words: Vec<&str> = ["a", "😀", "word"].into_iter().collect();
        let got = assign_sentence_tokens(&words, &own(&[("a", "ə"), ("😀", ""), ("word", "wɜɹd")]));
        assert_eq!(
            got,
            Some(vec!["ə".to_string(), String::new(), "wɜɹd".to_string()])
        );
    }

    #[test]
    fn m107_s11_sentence_token_mismatches_refuse_assignment() {
        let own = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(t, p)| (t.to_string(), p.to_string()))
                .collect()
        };
        let words: Vec<&str> = ["Hello", "world."].into_iter().collect();
        // Text the display words do not have.
        assert_eq!(
            assign_sentence_tokens(
                &words,
                &own(&[("Hello", "h"), ("earth", "ɜɹθ"), (".", ".")])
            ),
            None
        );
        // Display text left unmatched.
        assert_eq!(
            assign_sentence_tokens(&words, &own(&[("Hello", "h")])),
            None
        );
        assert_eq!(assign_sentence_tokens(&words, &[]), None);
        // Phonemes with no text to place them on.
        assert_eq!(
            assign_sentence_tokens(
                &words,
                &own(&[("Hello", "h"), ("world.", "w"), ("", "zzz")])
            ),
            None
        );
        // More token text than display text.
        assert_eq!(
            assign_sentence_tokens(&words, &own(&[("Hello", "h"), ("world.!", "w")])),
            None
        );
        // Empty inputs line up only with each other.
        let no_words: Vec<&str> = Vec::new();
        assert_eq!(assign_sentence_tokens(&no_words, &[]), Some(Vec::new()));
        assert_eq!(assign_sentence_tokens(&no_words, &own(&[("x", "y")])), None);
        // Markup-style text that differs from the display words refuses.
        let marked: Vec<&str> = ["[read](/ɹɛd/)", "today."].into_iter().collect();
        assert_eq!(
            assign_sentence_tokens(
                &marked,
                &own(&[("read", "ɹɛd"), ("today", "tə"), (".", ".")])
            ),
            None
        );
    }

    #[test]
    fn m107_b3_abbreviations_and_titles_do_not_end_sentences() {
        let one = |s: &str| assert_eq!(split_sentences(s), vec![s.to_string()], "{s:?}");
        one("Dr. Smith went home.");
        one("Mr. Smith and Mrs. Jones met Prof. Lee.");
        one("The U.S. Army held its parade.");
        one("Use e.g. this one, i.e. the red one.");
        one("Cats, dogs, etc. and so on.");
        one("J. R. R. Tolkien wrote it.");
        // A plain full stop still ends the sentence, and a shortening at
        // a real sentence end followed by a capital still splits.
        assert_eq!(
            split_sentences("First one. Second one."),
            vec!["First one.", "Second one."]
        );
        assert_eq!(
            split_sentences("He packed pens, paper, etc. Then he left."),
            vec!["He packed pens, paper, etc.", "Then he left."]
        );
        assert_eq!(
            split_sentences("It costs 3.5 dollars. Really?"),
            vec!["It costs 3.5 dollars.", "Really?"]
        );
        assert_eq!(
            split_sentences("Choose option a. Then click submit."),
            vec!["Choose option a.", "Then click submit."]
        );
    }

    #[test]
    fn m107_b3_markup_stays_one_display_word_and_matches_its_text() {
        assert_eq!(
            display_words("I read [hello world](/hɛloʊ wɜrld/) today."),
            vec![
                "I".to_string(),
                "read".to_string(),
                "[hello world](/hɛloʊ wɜrld/)".to_string(),
                "today.".to_string()
            ]
        );
        assert_eq!(
            display_words("Say [read](/ɹɛd/), please."),
            vec![
                "Say".to_string(),
                "[read](/ɹɛd/),".to_string(),
                "please.".to_string()
            ]
        );
        // An unclosed bracket is ordinary text and splits normally.
        assert_eq!(
            display_words("A [broken thing here."),
            vec![
                "A".to_string(),
                "[broken".to_string(),
                "thing".to_string(),
                "here.".to_string()
            ]
        );
        assert_eq!(
            display_match_text("[hello world](/hɛloʊ wɜrld/)"),
            "hello world"
        );
        assert_eq!(display_match_text("\"[read](/ɹɛd/)\""), "\"read\"");
        assert_eq!(display_match_text("plain."), "plain.");

        let words = display_words("I read [hello world](/hɛloʊ wɜrld/) today.");
        let own = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(t, p)| (t.to_string(), p.to_string()))
                .collect()
        };
        let got = assign_display_tokens(
            &words,
            &own(&[
                ("I", "ˌI"),
                ("read", "ɹˈɛd"),
                ("hello world", "hɛloʊ wɜrld"),
                ("today", "tədA"),
                (".", "."),
            ]),
        );
        assert_eq!(
            got,
            Some(vec![
                "ˌI".to_string(),
                "ɹˈɛd".to_string(),
                "hɛloʊ wɜrld".to_string(),
                "tədA.".to_string()
            ])
        );
    }

    #[test]
    fn short_sentences_are_bundled_and_chunks_stay_under_the_limit() {
        let sentences: Vec<Vec<i64>> = (0..30).map(|_| vec![7_i64; 40]).collect();
        let chunks = pack_chunks(&sentences, TARGET_CHUNK_TOKENS);
        assert!(chunks.len() > 1 && chunks.len() < 30);
        assert!(chunks.iter().all(|c| c.len() <= TARGET_CHUNK_TOKENS));
        let huge = vec![vec![9_i64; 5_000], Vec::new()];
        let chunks = pack_chunks(&huge, TARGET_CHUNK_TOKENS);
        assert!(chunks
            .iter()
            .all(|c| !c.is_empty() && c.len() <= MAX_CHUNK_TOKENS));
        assert!(pack_chunks(&[], 100).is_empty());
    }
}
