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
    pub word_spans: Vec<(String, usize, usize)>,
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
/// only its first piece carrying the display word). Inside a chunk,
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
                    let mut plan = ChunkPlan {
                        tokens: piece.to_vec(),
                        word_spans: Vec::new(),
                    };
                    if index == 0 {
                        plan.word_spans.extend(pending.iter().cloned());
                        plan.word_spans.push((word_text.clone(), 0, piece.len()));
                    }
                    if index + 1 == piece_count {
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
    if words.is_empty() {
        // An empty sentence only lines up with no tokens at all.
        return tokens.is_empty().then(Vec::new);
    }
    // The expected character stream: each non-space character of the
    // display words, tagged with the word it belongs to.
    let mut expected: Vec<(char, usize)> = Vec::new();
    for (word_index, word) in words.iter().enumerate() {
        expected.extend(word.chars().map(|c| (c, word_index)));
    }
    let mut out: Vec<String> = vec![String::new(); words.len()];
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
        // within the limit, and only its first piece carries the word.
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
