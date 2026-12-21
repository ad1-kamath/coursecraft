//! Pure-Rust log-space CTC forced alignment.
//!
//! Given per-frame log-probabilities `[T, V]` from the wav2vec2 model and a
//! known word list, this finds the highest-scoring CTC path (Viterbi in log
//! space) and converts it to one time span per word. Hostile or degenerate
//! inputs (no frames, too-few frames, all `-inf` scores, oversized problems)
//! never panic: they fall back to proportional spans with zero confidence.

use coursecraft_course::TranscriptWord;

use super::config::CtcVocab;

use std::sync::atomic::{AtomicBool, Ordering};

// 15 minutes at 50 Hz, with headroom for nonstandard strides.
const MAX_FRAMES: usize = 50_000;
const BLOCK: usize = 448;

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
            // spoken number rather than isolated digits. A run longer than
            // one digit that starts with zero is a code, not a quantity:
            // it is read digit by digit, so `007` matches spoken
            // "zero zero seven" (step b2).
            const DIGIT_NAMES: [&str; 10] = [
                "ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE",
            ];
            let mut value: u64 = 0;
            let mut run: Vec<char> = Vec::new();
            while i < chars.len() && chars[i].is_ascii_digit() {
                value = value
                    .saturating_mul(10)
                    .saturating_add(u64::from(chars[i] as u32 - '0' as u32));
                run.push(chars[i]);
                i += 1;
            }
            let digits = run.len();
            let last_digit = run.last().copied().unwrap_or('0');
            if digits == 1
                && vocab.token_to_id("ZERO").is_none()
                && let Some(digit_id) = vocab.token_to_id(&last_digit.to_string())
            {
                out.push(digit_id);
            } else {
                let spelled: Vec<&'static str> = if digits > 1 && run.first() == Some(&'0') {
                    // Leading zero: read every digit as written.
                    run.iter()
                        .filter_map(|d| d.to_digit(10))
                        .map(|n| DIGIT_NAMES[n as usize])
                        .collect()
                } else if value <= 999 {
                    number_words(value as u32)
                } else {
                    // Very long runs: speak digit by digit, as written.
                    run.iter()
                        .filter_map(|d| d.to_digit(10))
                        .map(|n| DIGIT_NAMES[n as usize])
                        .collect()
                };
                for name in spelled {
                    for letter in name.chars() {
                        push_char_token(&mut out, letter, vocab);
                        if out.len() >= 256 {
                            out.truncate(256);
                            return out;
                        }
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
    // A slice's length and each weight fit usize, so their sum fits u128.
    let weight = |i| token_counts.get(i).copied().unwrap_or(0) as u128;
    let total: u128 = (0..n).map(weight).sum();
    let boundary = |part: u128, index: u64| -> u64 {
        let (part, whole) = if total == 0 {
            (u128::from(index), n as u128)
        } else {
            (part, total)
        };
        if let Some(product) = part.checked_mul(u128::from(audio_duration_ms)) {
            return (product / whole) as u64;
        }
        // Divide the product one duration bit at a time. The remainder
        // stays below whole, itself bounded by the length of a String slice
        // times usize::MAX, so doubling and adding part fits u128.
        let (mut quotient, mut rem) = (0u128, 0u128);
        for bit in (0..64).rev() {
            rem = rem * 2 + part * u128::from((audio_duration_ms >> bit) & 1);
            quotient = quotient * 2 + rem / whole;
            rem %= whole;
        }
        quotient as u64
    };
    let mut out: Vec<TranscriptWord> = Vec::with_capacity(n);
    let mut cumulative = 0u128;
    for (i, text) in words.iter().enumerate() {
        let start_ms = boundary(cumulative, i as u64);
        cumulative += weight(i);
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

// Count first, including mandatory blanks between repeated letters. Never
// retain expanded digits for an infeasible transcript.
fn plan(
    words: &[String],
    vocab: &CtcVocab,
    frames: usize,
    cancel: &AtomicBool,
) -> (Vec<usize>, bool) {
    let mut counts = Vec::with_capacity(words.len());
    let mut required = 0usize;
    let mut previous = None;
    for word in words {
        if cancel.load(Ordering::Relaxed) {
            return (counts, false);
        }
        let tokens = normalize_word_to_tokens(word, vocab);
        counts.push(tokens.len());
        if tokens.is_empty() {
            continue;
        }
        if previous.is_some() && vocab.delimiter_id().is_some() {
            required = required.saturating_add(1);
            previous = None;
        }
        for token in tokens {
            required = required.saturating_add(1 + usize::from(previous == Some(token)));
            previous = Some(token);
        }
    }
    (
        counts,
        required > 0 && required <= frames && frames <= MAX_FRAMES,
    )
}

fn build_extended_sequence(words: &[String], vocab: &CtcVocab) -> (Vec<usize>, Vec<Option<usize>>) {
    let blank = vocab.blank_id();
    let mut seq = vec![blank];
    let mut owner = vec![None];
    for (wi, word) in words.iter().enumerate() {
        let tokens = normalize_word_to_tokens(word, vocab);
        if tokens.is_empty() {
            continue;
        }
        if seq.len() > 1
            && let Some(delim) = vocab.delimiter_id()
        {
            seq.extend([delim, blank]);
            owner.extend([None, None]);
        }
        for token in tokens {
            seq.extend([token, blank]);
            owner.extend([Some(wi), None]);
        }
    }
    (seq, owner)
}

/// Save only score rows at block boundaries. Replay each block once in
/// reverse block order to reconstruct its local backpointers.
fn viterbi_path(
    seq: &[usize],
    blank: usize,
    log_probs: &[Vec<f32>],
    cancel: &AtomicBool,
) -> Option<Vec<usize>> {
    let n = seq.len();
    let frames = log_probs.len();
    let mut prev = vec![f32::NEG_INFINITY; n];
    prev[0] = 0.0;
    let mut curr = prev.clone();
    let mut back = vec![0u8; n.checked_mul(BLOCK.min(frames))?];
    let mut advance = |t: usize, prev: &mut Vec<f32>, back: &mut [u8]| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        // At most two states per frame in either direction.
        let lo = n.saturating_sub(2 * (frames - t));
        let hi = n.min(2 * (t + 1));
        curr.fill(f32::NEG_INFINITY);
        for s in lo..hi {
            let emit = logp_at(log_probs, t, seq[s]);
            if !emit.is_finite() {
                continue;
            }
            let mut best = prev[s];
            let mut choice = 0;
            if s >= 1 && prev[s - 1] > best {
                best = prev[s - 1];
                choice = 1;
            }
            if s >= 2 && seq[s] != blank && seq[s] != seq[s - 2] && prev[s - 2] > best {
                best = prev[s - 2];
                choice = 2;
            }
            curr[s] = best + emit;
            if !back.is_empty() {
                back[(t % BLOCK) * n + s] = choice;
            }
        }
        std::mem::swap(prev, &mut curr);
        Some(())
    };
    let mut checkpoints = Vec::new();
    for t in 0..frames {
        if t % BLOCK == 0 {
            checkpoints.push(prev.clone());
        }
        advance(t, &mut prev, &mut [])?;
    }
    let mut state = if prev[n - 2] > prev[n - 1] {
        n - 2
    } else {
        n - 1
    };
    if !prev[state].is_finite() {
        return None;
    }
    let mut path = vec![0; frames];
    for (block, mut scores) in checkpoints.into_iter().enumerate().rev() {
        let start = block * BLOCK;
        let end = frames.min(start + BLOCK);
        for t in start..end {
            advance(t, &mut scores, &mut back)?;
        }
        for t in (start..end).rev() {
            path[t] = state;
            state = state.checked_sub(usize::from(back[(t % BLOCK) * n + state]))?;
        }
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
    align_checked(
        log_probs,
        words,
        vocab,
        stride,
        audio_duration_ms,
        &AtomicBool::new(false),
    )
}

pub(super) fn align_checked(
    log_probs: &[Vec<f32>],
    words: &[String],
    vocab: &CtcVocab,
    stride: u32,
    audio_duration_ms: u64,
    cancel: &AtomicBool,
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

    let (counts, feasible) = plan(words, vocab, log_probs.len(), cancel);
    let fallback = || {
        if cancel.load(Ordering::Relaxed) {
            Vec::new()
        } else {
            proportional_align(words, &counts, duration_ms)
        }
    };
    if !feasible {
        return fallback();
    }
    let (seq, owner) = build_extended_sequence(words, vocab);
    let Some(path) = viterbi_path(&seq, vocab.blank_id(), log_probs, cancel) else {
        return fallback();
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
    let mut boundary = spans
        .iter()
        .position(Option::is_some)
        .map_or(0, |i| out[i].start_ms);
    for (word, span) in out.iter_mut().zip(spans) {
        if span.is_none() {
            word.start_ms = boundary;
            word.end_ms = boundary;
        } else {
            boundary = word.end_ms;
        }
    }
    out
}

#[cfg(test)]
fn spelled(word: &str) -> String {
    let mut tokens = vec!["<pad>".to_string(), "|".to_string(), "<unk>".to_string()];
    for c in 'A'..='Z' {
        tokens.push(c.to_string());
    }
    tokens.extend(["0".to_string(), "1".to_string(), "2".to_string()]);
    let vocab = CtcVocab::from_tokens(tokens).expect("vocab");
    normalize_word_to_tokens(word, &vocab)
        .iter()
        .filter_map(|id| vocab.id_to_token(*id))
        .collect()
}

#[test]
fn m107_b2_leading_zero_numbers_read_digit_by_digit() {
    assert_eq!(spelled("000123"), "ZEROZEROZEROONETWOTHREE");
    assert_eq!(spelled("007"), "ZEROZEROSEVEN");
    assert_eq!(spelled("00"), "ZEROZERO");
    assert_eq!(spelled("0123"), "ZEROONETWOTHREE");
    assert_eq!(spelled("010"), "ZEROONEZERO");
    assert_eq!(spelled("00000012"), "ZEROZEROZEROZEROZEROZEROONETWO");
    assert_eq!(spelled("080012345"), "ZEROEIGHTZEROZEROONETWOTHREEFOURFIVE");
}

#[test]
fn m107_b2_plain_numbers_still_read_as_cardinals() {
    assert_eq!(spelled("123"), "ONEHUNDREDTWENTYTHREE");
    assert_eq!(spelled("12"), "TWELVE");
    // A lone 0 uses the digit token when the vocabulary has no ZERO
    // token (this scratch vocab spells words letter by letter).
    assert_eq!(spelled("0"), "0");
    assert_eq!(spelled("1000"), "ONEZEROZEROZERO");
}

#[test]
fn m101_t3_infeasible_digit_script_skips_state_table() {
    let vocab = CtcVocab::from_tokens(["<pad>", "<unk>", "|"].map(String::from).into()).unwrap();
    let (counts, feasible) = plan(
        &vec!["9".repeat(128); 2000],
        &vocab,
        3,
        &AtomicBool::new(false),
    );
    assert!(!feasible);
    assert_eq!(counts, vec![256; 2000]);
}
