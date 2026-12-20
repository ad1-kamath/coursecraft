//! The Parakeet SentencePiece vocabulary and the conversion of
//! emitted TDT tokens into whole, word-timed transcript words.
//!
//! The published `vocab.txt` lacks the unknown token and uses ##
//! continuations. Use `tokenizer.vocab` for SentencePiece ids and
//! boundaries. The model also ships `tokenizer.model`; a fast-tokenizer
//! `tokenizer.json` is also accepted when present. Every source is
//! size-capped and validated against the configured vocabulary size
//! before use, and every failure is a plain
//! [`TranscribeError::Model`].

use std::path::Path;

use coursecraft_course::TranscriptWord;
use tokenizers::Tokenizer;

use crate::TranscribeError;
use crate::safetensors_safe::read_model_json;

use super::decoder::EmittedToken;

/// Upper bound on a tokenizer vocabulary file we will read.
pub const MAX_VOCAB_BYTES: u64 = 16 * 1024 * 1024;

/// SentencePiece word-start marker (`▁`).
const WORD_START: char = '\u{2581}';

// Match the configuration limit and bound text copied per emission.
const MAX_PIECE_BYTES: usize = 256;

fn check_limits(bytes: usize, size: usize) -> Result<(), TranscribeError> {
    if bytes > MAX_VOCAB_BYTES as usize || !(1..=1_000_000).contains(&size) {
        return Err(model_err("Invalid Parakeet vocabulary size.".to_owned()));
    }
    Ok(())
}

fn check_piece(piece: &str) -> Result<(), TranscribeError> {
    if piece.len() > MAX_PIECE_BYTES || piece.trim().is_empty() {
        return Err(model_err("Invalid Parakeet vocabulary piece.".to_owned()));
    }
    Ok(())
}

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

/// The SentencePiece piece list, indexed by token id (the blank id
/// `vocab_size` has no piece and is never looked up here).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParakeetVocab {
    pieces: Vec<String>,
}

impl ParakeetVocab {
    /// Builds a vocabulary from pieces in token id order.
    #[must_use]
    pub fn new(pieces: Vec<String>) -> Self {
        Self { pieces }
    }

    pub(super) fn validate_pieces(&self) -> Result<(), TranscribeError> {
        self.pieces.iter().try_for_each(|piece| check_piece(piece))
    }

    /// The piece for `id`, when the vocabulary covers it.
    #[must_use]
    pub fn piece(&self, id: usize) -> Option<&str> {
        self.pieces.get(id).map(String::as_str)
    }

    /// How many pieces the vocabulary holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    /// Whether the vocabulary holds no pieces.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Prefer the published SentencePiece vocabulary, then a fast
    /// tokenizer or a plain SentencePiece list.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when no vocabulary file exists, a
    /// file is oversized or damaged, or the piece count does not
    /// match `vocab_size`.
    pub fn load(model_dir: &Path, vocab_size: usize) -> Result<Self, TranscribeError> {
        for name in ["tokenizer.vocab", "tokenizer.json", "vocab.txt"] {
            if model_dir.join(name).symlink_metadata().is_err() {
                continue;
            }
            let bytes = read_model_json(model_dir, name, MAX_VOCAB_BYTES)?;
            return if name == "tokenizer.json" {
                Self::from_tokenizer_json(&bytes, vocab_size)
            } else if name == "tokenizer.vocab" {
                let text = String::from_utf8(bytes).map_err(|_| {
                    model_err("The Parakeet tokenizer vocabulary is not UTF-8.".to_owned())
                })?;
                Self::from_scored_vocab_text(&text, vocab_size)
            } else {
                let text = String::from_utf8(bytes).map_err(|_| {
                    model_err("The Parakeet tokenizer vocabulary is not UTF-8.".to_owned())
                })?;
                Self::from_vocab_text(&text, vocab_size)
            };
        }
        Err(model_err(
            "The Parakeet model is missing its tokenizer vocabulary.".to_owned(),
        ))
    }

    /// Parses `vocab.txt` contents: one piece per line, in id order.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the piece count differs from
    /// `vocab_size`.
    pub fn from_vocab_text(text: &str, vocab_size: usize) -> Result<Self, TranscribeError> {
        Self::from_lines(text, vocab_size, false)
    }

    /// Parses `tokenizer.vocab` contents: `piece<TAB>score` per line,
    /// in id order. Lines without a tab are taken whole.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the piece count differs from
    /// `vocab_size`.
    pub fn from_scored_vocab_text(text: &str, vocab_size: usize) -> Result<Self, TranscribeError> {
        Self::from_lines(text, vocab_size, true)
    }

    fn from_lines(text: &str, size: usize, scored: bool) -> Result<Self, TranscribeError> {
        check_limits(text.len(), size)?;
        let mut pieces = Vec::new();
        for line in text.lines() {
            if pieces.len() == size {
                return Err(model_err("Too many Parakeet vocabulary rows.".to_owned()));
            }
            let piece = if scored {
                line.split_once('\t').map_or(line, |(piece, _)| piece)
            } else {
                line
            };
            check_piece(piece)?;
            pieces.push(piece.to_owned());
        }
        if pieces.len() != size {
            return Err(model_err("Incomplete Parakeet vocabulary.".to_owned()));
        }
        Ok(Self { pieces })
    }

    /// Parses a fast-tokenizer `tokenizer.json` through the
    /// `tokenizers` crate and rebuilds the id-ordered piece list.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the JSON cannot be read or
    /// does not cover exactly `vocab_size` token ids.
    pub fn from_tokenizer_json(bytes: &[u8], vocab_size: usize) -> Result<Self, TranscribeError> {
        check_limits(bytes.len(), vocab_size)?;
        let tokenizer = Tokenizer::from_bytes(bytes)
            .map_err(|e| model_err(format!("Couldn't read the Parakeet tokenizer: {e}")))?;
        let mut pieces = vec![String::new(); vocab_size];
        for (piece, id) in tokenizer.get_vocab(true) {
            check_piece(&piece)?;
            let slot = pieces
                .get_mut(id as usize)
                .filter(|slot| slot.is_empty())
                .ok_or_else(|| model_err("Invalid Parakeet token id.".to_owned()))?;
            *slot = piece;
        }
        if pieces.iter().any(String::is_empty) {
            return Err(model_err("Incomplete Parakeet vocabulary.".to_owned()));
        }
        Ok(Self { pieces })
    }
}

/// Special pieces (`<unk>`, byte pieces such as `<0x0A>`, …) carry no
/// transcript text and never start or extend a word.
fn is_special_piece(piece: &str) -> bool {
    piece.len() >= 3 && piece.starts_with('<') && piece.ends_with('>')
}

struct WordBuilder {
    text: String,
    start_frame: usize,
    end_frame: usize,
    log_prob_sum: f64,
    pieces: usize,
}

impl WordBuilder {
    fn finish(self, frame_ms: u64, max_ms: u64) -> Option<TranscriptWord> {
        let text = self.text.trim().to_owned();
        if text.is_empty() {
            return None;
        }
        let start_ms = self
            .start_frame
            .saturating_mul(frame_ms as usize)
            .min(max_ms as usize) as u64;
        let end_ms = (self
            .end_frame
            .saturating_mul(frame_ms as usize)
            .min(max_ms as usize) as u64)
            .max(start_ms);
        let confidence = if self.pieces > 0 {
            let mean = self.log_prob_sum / self.pieces as f64;
            Some((mean.exp() as f32).clamp(0.0, 1.0))
        } else {
            None
        };
        Some(TranscriptWord {
            text,
            start_ms,
            end_ms,
            confidence: confidence.filter(|c| c.is_finite()),
        })
    }
}

/// Groups emitted SentencePiece tokens into whole words: a piece
/// starting with `▁` starts a new word (the marker itself is
/// dropped), continuation pieces attach to the current word, and a
/// leading piece without the marker still starts a word. Word times
/// are `frame * frame_ms` (80 ms for the published model), clamped
/// so `start_ms <= end_ms <= max_ms`; confidence is the geometric
/// mean of the piece probabilities.
#[must_use]
pub fn tokens_to_words(
    tokens: &[EmittedToken],
    vocab: &ParakeetVocab,
    frame_ms: u64,
    max_ms: u64,
) -> Vec<TranscriptWord> {
    let frame_ms = if frame_ms == 0 { 80 } else { frame_ms };
    let mut words: Vec<TranscriptWord> = Vec::new();
    let mut current: Option<WordBuilder> = None;
    for token in tokens {
        let Some(piece) = vocab.piece(token.id) else {
            continue;
        };
        if piece.len() > MAX_PIECE_BYTES || is_special_piece(piece) {
            continue;
        }
        let starts_word = piece.starts_with(WORD_START);
        let body = piece.strip_prefix(WORD_START).unwrap_or(piece);
        let end_frame = token.start_frame.saturating_add(token.dur_frames as usize);
        let prob = if token.confidence.is_finite() {
            f64::from(token.confidence.clamp(0.0, 1.0))
        } else {
            0.0
        };
        let log_prob = prob.max(1e-12).ln();
        if starts_word || current.is_none() {
            if let Some(builder) = current.take()
                && let Some(word) = builder.finish(frame_ms, max_ms)
            {
                words.push(word);
            }
            current = Some(WordBuilder {
                text: body.to_owned(),
                start_frame: token.start_frame,
                end_frame,
                log_prob_sum: log_prob,
                pieces: 1,
            });
        } else if let Some(builder) = current.as_mut() {
            builder.text.push_str(body);
            builder.end_frame = end_frame;
            builder.log_prob_sum += log_prob;
            builder.pieces = builder.pieces.saturating_add(1);
        }
    }
    if let Some(builder) = current
        && let Some(word) = builder.finish(frame_ms, max_ms)
    {
        words.push(word);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::{ParakeetVocab, tokens_to_words};
    use crate::TranscribeError;
    use crate::parakeet::decoder::EmittedToken;

    fn token(id: usize, start: usize, dur: u32, confidence: f32) -> EmittedToken {
        EmittedToken {
            id,
            start_frame: start,
            dur_frames: dur,
            confidence,
        }
    }

    #[test]
    fn m101_t4b_rejects_invalid_vocabulary_allocations() {
        let huge = "x".repeat(super::MAX_PIECE_BYTES + 1);
        assert!(matches!(
            ParakeetVocab::new(vec![huge.clone()]).validate_pieces(),
            Err(TranscribeError::Model(_))
        ));
        for parse in [
            ParakeetVocab::from_vocab_text,
            ParakeetVocab::from_scored_vocab_text,
        ] {
            for text in ["\n\n", "a\nb\nc\n", &format!("{huge}\n{huge}")] {
                assert!(matches!(parse(text, 2), Err(TranscribeError::Model(_))));
            }
        }
        for (piece, size) in [("ok", usize::MAX), ("", 1), (huge.as_str(), 1)] {
            let json = serde_json::json!({
                "model": {"type": "WordLevel", "unk_token": "<unk>", "vocab": {(piece): 0}},
            });
            let bytes = serde_json::to_vec(&json).expect("json");
            assert!(matches!(
                ParakeetVocab::from_tokenizer_json(&bytes, size),
                Err(TranscribeError::Model(_))
            ));
        }
    }

    #[test]
    fn m101_t4b_tokenizer_sources_and_word_grouping_edges() {
        // vocab.txt: one piece per line, in id order.
        let vocab =
            ParakeetVocab::from_vocab_text("▁Hel\nlo\n<unk>\n▁\n", 4).expect("vocab.txt parses");
        assert_eq!(vocab.piece(0), Some("▁Hel"));
        assert_eq!(vocab.piece(9), None);
        // Wrong piece counts are model errors, never panics.
        assert!(matches!(
            ParakeetVocab::from_vocab_text("a\nb\n", 4),
            Err(TranscribeError::Model(_))
        ));
        assert!(matches!(
            ParakeetVocab::from_vocab_text("", 4),
            Err(TranscribeError::Model(_))
        ));

        // tokenizer.vocab: piece<TAB>score per line.
        let scored = ParakeetVocab::from_scored_vocab_text("▁Hel\t-1.5\nlo\t-2.25\n", 2)
            .expect("scored vocab parses");
        assert_eq!(scored.piece(1), Some("lo"));

        // tokenizer.json via the tokenizers crate.
        let json = serde_json::json!({
            "version": "1.0", "truncation": null, "padding": null,
            "added_tokens": [], "normalizer": null, "pre_tokenizer": null,
            "post_processor": null, "decoder": null,
            "model": {"type": "WordLevel", "unk_token": "<unk>",
                      "vocab": {"▁Hel": 0, "lo": 1}},
        });
        let bytes = serde_json::to_vec(&json).expect("json bytes");
        let from_json = ParakeetVocab::from_tokenizer_json(&bytes, 2).expect("json vocab parses");
        assert_eq!(from_json.piece(0), Some("▁Hel"));
        assert!(matches!(
            ParakeetVocab::from_tokenizer_json(&bytes, 3),
            Err(TranscribeError::Model(_))
        ));
        assert!(matches!(
            ParakeetVocab::from_tokenizer_json(b"not json", 2),
            Err(TranscribeError::Model(_))
        ));

        // Grouping edges: a leading continuation piece starts a word,
        // special pieces vanish (without breaking the word), an
        // out-of-vocab id is skipped, and a bare "▁" piece makes an
        // empty word that is dropped.
        let tokens = vec![
            token(1, 0, 2, 0.5),  // "lo" with no marker: starts "lo"
            token(2, 2, 1, 0.9),  // <unk>: skipped
            token(9, 3, 1, 0.9),  // out of vocab: skipped
            token(0, 4, 1, 0.25), // "▁Hel": new word
            token(3, 5, 1, 1.0),  // "▁": bare marker, empty word dropped
        ];
        let words = tokens_to_words(&tokens, &vocab, 80, 10_000);
        assert_eq!(words.len(), 2, "{words:?}");
        assert_eq!(words[0].text, "lo");
        assert_eq!((words[0].start_ms, words[0].end_ms), (0, 160));
        assert_eq!(words[1].text, "Hel");
        assert_eq!((words[1].start_ms, words[1].end_ms), (320, 400));
        assert!(
            (words[1].confidence.expect("conf") - 0.25).abs() < 1e-6,
            "single-piece confidence is the piece probability"
        );

        // Empty input and all-special input produce no words.
        assert!(tokens_to_words(&[], &vocab, 80, 1000).is_empty());
        let specials = vec![token(2, 0, 1, 0.9), token(3, 1, 1, 0.9)];
        assert!(tokens_to_words(&specials, &vocab, 80, 1000).is_empty());

        // A zero frame_ms falls back to the published 80 ms frame.
        let zero_frame = tokens_to_words(&[token(0, 1, 1, 0.5)], &vocab, 0, 10_000);
        assert_eq!((zero_frame[0].start_ms, zero_frame[0].end_ms), (80, 160));
    }
}
