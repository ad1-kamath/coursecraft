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
/// A full stop inside a number such as `3.5` does not split.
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
            if j >= chars.len() || chars[j].is_whitespace() {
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
