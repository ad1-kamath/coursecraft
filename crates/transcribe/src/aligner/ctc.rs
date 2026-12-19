//! Pure-Rust log-space CTC forced alignment.
//!
//! Given per-frame log-probabilities `[T, V]` from the wav2vec2 model and a
//! known word list, this finds the highest-scoring CTC path (Viterbi in log
//! space) and converts it to one time span per word. Hostile or degenerate
//! inputs (no frames, too-few frames, all `-inf` scores, oversized problems)
//! never panic: they fall back to proportional spans with zero confidence.

use coursecraft_course::TranscriptWord;

use super::config::CtcVocab;

/// Hard cap on Viterbi cells (`T * S`) for one alignment. Above this the
/// proportional fallback is used so a multi-hour hostile input stays bounded.
const MAX_VITERBI_CELLS: usize = 120_000_000;

/// English names used to speak simple integers with a letter-only vocabulary.
fn number_words(mut n: u32) -> Vec<&'static str> {
    const ONES: [&str; 20] = [
        "ZERO",
        "ONE",
        "TWO",
        "THREE",
        "FOUR",
        "FIVE",
        "SIX",
        "SEVEN",
        "EIGHT",
        "NINE",
        "TEN",
        "ELEVEN",
        "TWELVE",
        "THIRTEEN",
        "FOURTEEN",
        "FIFTEEN",
        "SIXTEEN",
        "SEVENTEEN",
        "EIGHTEEN",
        "NINETEEN",
    ];
    const TENS: [&str; 10] = [
        "", "", "TWENTY", "THIRTY", "FORTY", "FIFTY", "SIXTY", "SEVENTY", "EIGHTY", "NINETY",
    ];
    let mut out = Vec::new();
    if n >= 100 {
        out.push(ONES[(n / 100) as usize]);
        out.push("HUNDRED");
        n %= 100;
        if n == 0 {
            return out;
        }
    }
    if n < 20 {
        out.push(ONES[n as usize]);
    } else {
        out.push(TENS[(n / 10) as usize]);
        if !n.is_multiple_of(10) {
            out.push(ONES[(n % 10) as usize]);
        }
    }
    out
}

fn push_char_token(out: &mut Vec<usize>, ch: char, vocab: &CtcVocab) {
    let token = ch.to_string();
    if let Some(id) = vocab.token_to_id(&token) {
        out.push(id);
    } else if let Some(unk) = vocab.unk_id() {
        out.push(unk);
    }
    // Without an <unk> fallback the character is simply unpronounceable in
    // this vocabulary and is dropped from the token stream.
}

/// Normalizes one display word to CTC token ids: ASCII letters are
/// uppercased, apostrophes are kept when the vocabulary has one, simple
/// integers are spelled out (`12` -> `TWELVE`), and other punctuation is
/// stripped. The original display text is never touched here.
#[must_use]
pub fn normalize_word_to_tokens(word: &str, vocab: &CtcVocab) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let chars: Vec<char> = word.chars().take(1024).collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_ascii_digit() {
            // Gather the whole digit run so 0..=99 (and beyond) reads as a
            // spoken number rather than isolated digits.
            let mut value: u64 = 0;
            let mut digits = 0usize;
            while i < chars.len() && chars[i].is_ascii_digit() {
                value = value
                    .saturating_mul(10)
                    .saturating_add(u64::from(chars[i] as u32 - '0' as u32));
                digits += 1;
                i += 1;
                if digits >= 6 {
                    break;
                }
            }
            let last_digit = chars[i.saturating_sub(1)];
            if digits == 1
                && vocab.token_to_id("ZERO").is_none()
                && let Some(digit_id) = vocab.token_to_id(&last_digit.to_string())
            {
                out.push(digit_id);
            } else {
                let spelled: Vec<&'static str> = if value <= 999 {
                    number_words(value as u32)
                } else {
                    // Very long runs: speak digit by digit.
                    const DIGIT_NAMES: [&str; 10] = [
                        "ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT",
                        "NINE",
                    ];
                    let mut v = Vec::new();
                    for d in value.to_string().chars() {
                        if let Some(n) = d.to_digit(10) {
                            v.push(DIGIT_NAMES[n as usize]);
                        }
                    }
                    v
                };
                for name in spelled {
                    for letter in name.chars() {
                        push_char_token(&mut out, letter, vocab);
                    }
                }
            }
            if out.len() > 256 {
                out.truncate(256);
                return out;
            }
            continue;
        }
        i += 1;
        if ch.is_ascii_alphabetic() {
            push_char_token(&mut out, ch.to_ascii_uppercase(), vocab);
        } else if ch == '\'' || ch == '\u{2019}' {
            push_char_token(&mut out, '\'', vocab);
        }
        // All other punctuation, symbols and emoji are stripped.
        if out.len() > 256 {
            out.truncate(256);
            return out;
        }
    }
    out
}

fn frame_ms(stride: u32) -> f64 {
    let stride = if stride == 0 { 320 } else { stride };
    f64::from(stride) * 1000.0 / 16_000.0
}

fn frame_to_ms(frame: usize, per_frame_ms: f64, duration_ms: u64) -> u64 {
    let ms = (frame as f64 * per_frame_ms).round();
    let ms = if ms.is_finite() && ms > 0.0 {
        ms as u64
    } else {
        0
    };
    if duration_ms > 0 {
        ms.min(duration_ms)
    } else {
        ms
    }
}

/// Distributes word spans proportionally to token counts across
/// `[0, audio_duration_ms]`. Zero-token words get an empty span at the
/// neighbouring boundary. Confidence is `Some(0.0)` for every word.
#[must_use]
pub fn proportional_align(
    words: &[String],
    token_counts: &[usize],
    audio_duration_ms: u64,
) -> Vec<TranscriptWord> {
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }
    let weights: Vec<u64> = (0..n)
        .map(|i| u64::try_from(token_counts.get(i).copied().unwrap_or(0)).unwrap_or(0))
        .collect();
    let total_weight: u64 = weights.iter().sum();
    let boundary = |cumulative: u64, index: u64| -> u64 {
        audio_duration_ms
            .saturating_mul(cumulative)
            .checked_div(total_weight)
            .unwrap_or_else(|| {
                audio_duration_ms
                    .saturating_mul(index)
                    .checked_div(n as u64)
                    .unwrap_or(0)
            })
    };
    let mut out: Vec<TranscriptWord> = Vec::with_capacity(n);
    let mut cumulative: u64 = 0;
    for (i, text) in words.iter().enumerate() {
        let start_ms = boundary(cumulative, i as u64);
        cumulative = cumulative.saturating_add(weights[i]);
        let end_ms = boundary(cumulative, (i as u64) + 1);
        out.push(TranscriptWord {
            text: text.clone(),
            start_ms,
            end_ms: end_ms.max(start_ms),
            confidence: Some(0.0),
        });
    }
    out
}

fn logp_at(log_probs: &[Vec<f32>], frame: usize, token: usize) -> f32 {
    log_probs
        .get(frame)
        .and_then(|row| row.get(token))
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(f32::NEG_INFINITY)
        .min(0.0)
}

/// Builds the extended CTC sequence `[blank, c0, blank, c1, ..., blank]`
/// with `"|"` between words, recording which word (if any) owns each state.
fn build_extended_sequence(
    word_tokens: &[Vec<usize>],
    vocab: &CtcVocab,
) -> (Vec<usize>, Vec<Option<usize>>) {
    let blank = vocab.blank_id();
    let mut seq: Vec<usize> = vec![blank];
    let mut owner: Vec<Option<usize>> = vec![None];
    for (wi, tokens) in word_tokens.iter().enumerate() {
        if wi > 0
            && let Some(delim) = vocab.delimiter_id()
        {
            seq.push(delim);
            owner.push(None);
            seq.push(blank);
            owner.push(None);
        }
        for &tok in tokens {
            seq.push(tok);
            owner.push(Some(wi));
            seq.push(blank);
            owner.push(None);
        }
    }
    (seq, owner)
}

/// Log-space Viterbi forward pass plus backtrack. Returns the winning state
/// per frame, or `None` when every path scores `-inf`.
fn viterbi_path(
    seq: &[usize],
    blank: usize,
    log_probs: &[Vec<f32>],
    cells: usize,
) -> Option<Vec<usize>> {
    let s_len = seq.len();
    let t_len = log_probs.len();
    if s_len == 0 || t_len == 0 {
        return None;
    }
    let neg_inf = f32::NEG_INFINITY;
    let mut backptr: Vec<u8> = vec![0u8; cells];
    let mut prev: Vec<f32> = vec![neg_inf; s_len];
    let mut curr: Vec<f32> = vec![neg_inf; s_len];
    prev[0] = logp_at(log_probs, 0, seq[0]);
    if s_len > 1 {
        prev[1] = logp_at(log_probs, 0, seq[1]);
    }
    for t in 1..t_len {
        curr.fill(neg_inf);
        for s in 0..s_len {
            let emit = logp_at(log_probs, t, seq[s]);
            if emit == neg_inf {
                continue;
            }
            // Candidates: stay (s), move (s-1), skip (s-2) when legal.
            let mut best = prev[s];
            let mut choice: u8 = 0;
            if s >= 1 && prev[s - 1] > best {
                best = prev[s - 1];
                choice = 1;
            }
            if s >= 2 && seq[s] != blank && seq[s] != seq[s - 2] && prev[s - 2] > best {
                best = prev[s - 2];
                choice = 2;
            }
            if best == neg_inf {
                continue;
            }
            curr[s] = best + emit;
            if let Some(slot) = backptr.get_mut(t * s_len + s) {
                *slot = choice;
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    // End states are the trailing blank (S-1) and the last token (S-2).
    let mut end_state = s_len - 1;
    let mut end_score = prev[s_len - 1];
    if s_len >= 2 && prev[s_len - 2] > end_score {
        end_state = s_len - 2;
        end_score = prev[s_len - 2];
    }
    if !end_score.is_finite() {
        return None;
    }

    let mut path: Vec<usize> = vec![0; t_len];
    let mut state = end_state;
    for t in (0..t_len).rev() {
        path[t] = state;
        if t == 0 {
            break;
        }
        let choice = backptr.get(t * s_len + state).copied().unwrap_or(0);
        state = match choice {
            1 if state >= 1 => state - 1,
            2 if state >= 2 => state - 2,
            _ => state,
        };
    }
    Some(path)
}

/// Aligns `words` to per-frame log-probabilities `[T, V]`.
///
/// Returns one [`TranscriptWord`] per input word, in order, with the original
/// display text preserved. `stride` is the CNN total stride in samples (320
/// for the real model: 20 ms frames). When `audio_duration_ms` is 0 the total
/// span is derived from the frame count. See the module docs for the
/// fallback rules.
#[must_use]
pub fn align_emissions(
    log_probs: &[Vec<f32>],
    words: &[String],
    vocab: &CtcVocab,
    stride: u32,
    audio_duration_ms: u64,
) -> Vec<TranscriptWord> {
    if words.is_empty() || log_probs.is_empty() {
        return Vec::new();
    }
    let per_frame = frame_ms(stride);
    let duration_ms = if audio_duration_ms > 0 {
        audio_duration_ms
    } else {
        let total = log_probs.len() as f64 * per_frame;
        if total.is_finite() && total > 0.0 {
            total.round() as u64
        } else {
            0
        }
    };

    let word_tokens: Vec<Vec<usize>> = words
        .iter()
        .map(|w| normalize_word_to_tokens(w, vocab))
        .collect();
    let token_counts: Vec<usize> = word_tokens.iter().map(Vec::len).collect();
    let speakable: usize = token_counts.iter().sum();

    let (seq, owner) = build_extended_sequence(&word_tokens, vocab);
    let s_len = seq.len();
    let t_len = log_probs.len();

    // Hostile/short-audio fallbacks.
    if speakable == 0 || t_len < speakable || s_len == 0 {
        return proportional_align(words, &token_counts, duration_ms);
    }
    let cells = t_len.saturating_mul(s_len);
    if cells > MAX_VITERBI_CELLS {
        return proportional_align(words, &token_counts, duration_ms);
    }

    let Some(path) = viterbi_path(&seq, vocab.blank_id(), log_probs, cells) else {
        return proportional_align(words, &token_counts, duration_ms);
    };

    // Per-word spans and geometric-mean confidence ----------------------------------
    let mut spans: Vec<Option<(usize, usize)>> = vec![None; words.len()];
    let mut conf_sum: Vec<f64> = vec![0.0; words.len()];
    let mut conf_frames: Vec<usize> = vec![0; words.len()];
    for (t, &s) in path.iter().enumerate() {
        let Some(wi) = owner.get(s).copied().flatten() else {
            continue;
        };
        match &mut spans[wi] {
            Some((first, last)) => {
                if t < *first {
                    *first = t;
                }
                *last = t;
            }
            None => spans[wi] = Some((t, t)),
        }
        conf_sum[wi] += f64::from(logp_at(log_probs, t, seq[s]));
        conf_frames[wi] += 1;
    }

    let mut out: Vec<TranscriptWord> = Vec::with_capacity(words.len());
    for (wi, text) in words.iter().enumerate() {
        let (start_ms, end_ms, confidence) = match spans[wi] {
            Some((first, last)) => {
                let start = frame_to_ms(first, per_frame, duration_ms);
                let end = frame_to_ms(last + 1, per_frame, duration_ms);
                let conf = if conf_frames[wi] > 0 {
                    let mean = conf_sum[wi] / conf_frames[wi] as f64;
                    mean.exp().clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                (start, end.max(start), conf)
            }
            None => (0, 0, 0.0), // filled from neighbours below
        };
        out.push(TranscriptWord {
            text: text.clone(),
            start_ms,
            end_ms,
            confidence: Some(confidence),
        });
    }

    // Zero-token words (and any word the path never visited) inherit the
    // neighbouring boundary without dropping or scrambling order.
    let missing: Vec<bool> = spans.iter().map(|s| s.is_none()).collect();
    for wi in 0..words.len() {
        if !missing[wi] {
            continue;
        }
        let prev_end = (0..wi)
            .rev()
            .find(|&j| !missing[j])
            .map_or(0, |j| out[j].end_ms);
        let next_start = ((wi + 1)..words.len())
            .find(|&j| !missing[j])
            .map_or(duration_ms, |j| out[j].start_ms);
        let boundary = if (0..wi).any(|j| !missing[j]) {
            prev_end
        } else {
            next_start
        };
        out[wi].start_ms = boundary;
        out[wi].end_ms = boundary;
        out[wi].confidence = Some(0.0);
    }
    out
}
