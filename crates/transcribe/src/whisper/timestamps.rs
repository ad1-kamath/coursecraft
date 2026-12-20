//! Turning decoded tokens into timestamped words.
//!
//! A decoded chunk is a sequence of timestamp tokens (`<|0.00|>` …
//! `<|30.00|>`, 20 ms resolution), ordinary BPE pieces, and special tokens.
//! Timestamps pair up as segment opening/closing bounds; the words inside a
//! segment share its span, weighted by their character counts. When
//! cross-attention weights were captured for configured alignment heads they
//! would refine those boundaries monotonically (see
//! [`attention_boundaries`]); candle's Whisper does not expose them, so the
//! proportional path below is the one used in practice, and the aligner
//! sharpens the result afterwards.

use std::collections::HashMap;

use coursecraft_course::TranscriptWord;

/// One decoded token: its id, its BPE text, and the softmax probability the
/// decoder assigned to it.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedToken {
    pub id: u32,
    pub text: String,
    pub prob: f32,
}

fn clamp_prob(p: f32) -> f32 {
    if p.is_finite() {
        p.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

const WORD_SEPARATORS: [char; 7] = ['Ġ', ' ', 'Ċ', 'ĉ', '\n', '\r', '\t'];

/// Whether `text` starts a new word: BPE pieces for a word beginning carry a
/// `Ġ`, plain space, or GPT-2 newline/tab prefix.
fn starts_word(text: &str) -> bool {
    text.starts_with(WORD_SEPARATORS)
}

/// Whether `text` ends with a word separator so the following piece begins a
/// new word.
fn ends_word(text: &str) -> bool {
    text.ends_with(WORD_SEPARATORS)
}

fn clean_piece(text: &str) -> &str {
    text.trim_matches(WORD_SEPARATORS)
}

fn trim_word(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || WORD_SEPARATORS.contains(&c))
}

/// Optional callback that decodes a grouped word's token ids through the
/// tokenizer (handling GPT-2 `ByteLevel` UTF-8 byte sequences cleanly).
pub type WordIdDecoder<'a> = &'a dyn Fn(&[u32]) -> Option<String>;

/// Groups the BPE pieces of one segment into words. A piece with a space or
/// newline prefix (or arriving after a purely-separator token) starts a new
/// word; any other piece continues the current word (or starts one when the
/// segment opens mid-word, as Whisper sometimes does).
fn group_words(
    pieces: &[DecodedToken],
    decode_ids: Option<WordIdDecoder<'_>>,
) -> Vec<(String, Vec<f32>)> {
    struct RawGroup {
        ids: Vec<u32>,
        fallback: String,
        probs: Vec<f32>,
    }

    let mut groups: Vec<RawGroup> = Vec::new();
    let mut pending_break = false;
    for piece in pieces {
        if piece.text.is_empty() {
            continue;
        }
        let cleaned = clean_piece(&piece.text);
        if cleaned.is_empty() {
            // Purely-separator piece (e.g. bare `"Ġ"`, `" "`, `"Ċ"`, `"ĉ"`):
            // remember the break so the next non-empty piece starts a new word.
            pending_break = true;
            continue;
        }
        let prob = clamp_prob(piece.prob);
        if pending_break || starts_word(&piece.text) || groups.is_empty() {
            groups.push(RawGroup {
                ids: vec![piece.id],
                fallback: cleaned.to_owned(),
                probs: vec![prob],
            });
        } else if let Some(last) = groups.last_mut() {
            last.ids.push(piece.id);
            last.fallback.push_str(cleaned);
            last.probs.push(prob);
        }
        pending_break = ends_word(&piece.text);
    }

    let mut words = Vec::with_capacity(groups.len());
    for group in groups {
        let text = match decode_ids.and_then(|f| f(&group.ids)) {
            Some(decoded) => trim_word(&decoded).to_owned(),
            None => trim_word(&group.fallback).to_owned(),
        };
        if !text.is_empty() {
            words.push((text, group.probs));
        }
    }
    words
}

/// Character-weighted proportional word boundaries inside `[start_ms,
/// end_ms]`: each word gets a slice proportional to its character count.
fn proportional_boundaries(weights: &[f64], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let total: f64 = weights.iter().sum();
    let span = end_ms.saturating_sub(start_ms) as f64;
    let mut out = Vec::with_capacity(weights.len());
    let mut done = 0.0f64;
    for &w in weights {
        let frac0 = if total > 0.0 { done / total } else { 0.0 };
        done += w.max(0.0);
        let frac1 = if total > 0.0 { done / total } else { 1.0 };
        let s = start_ms.saturating_add((span * frac0).round() as u64);
        let e = start_ms.saturating_add((span * frac1).round() as u64);
        out.push((s, e.max(s)));
    }
    out
}

/// Monotonic boundaries derived from per-token cross-attention mass: token
/// boundaries land where the cumulative attention mass crosses evenly spaced
/// fractions. Degenerate input (empty, wrong length, zero/non-finite mass)
/// falls back to [`proportional_boundaries`].
fn attention_boundaries(
    mass: &[f64],
    weights: &[f64],
    start_ms: u64,
    end_ms: u64,
) -> Vec<(u64, u64)> {
    if mass.len() != weights.len() || mass.is_empty() {
        return proportional_boundaries(weights, start_ms, end_ms);
    }
    let total_mass: f64 = mass
        .iter()
        .map(|m| if m.is_finite() && *m > 0.0 { *m } else { 0.0 })
        .sum();
    if total_mass.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || !total_mass.is_finite()
    {
        return proportional_boundaries(weights, start_ms, end_ms);
    }
    // Cumulative token edges in mass space, normalised to 0..=1.
    let mut edges = Vec::with_capacity(mass.len() + 1);
    let mut acc = 0.0f64;
    edges.push(0.0);
    for m in mass {
        let v = if m.is_finite() && *m > 0.0 { *m } else { 0.0 };
        acc += v;
        edges.push(acc / total_mass);
    }
    let span = end_ms.saturating_sub(start_ms) as f64;
    let mut out = Vec::with_capacity(weights.len());
    for i in 0..weights.len() {
        let f0 = edges.get(i).copied().unwrap_or(0.0);
        let f1 = edges.get(i + 1).copied().unwrap_or(1.0);
        let s = start_ms.saturating_add((span * f0).round() as u64);
        let e = start_ms.saturating_add((span * f1).round() as u64);
        out.push((s, e.max(s)));
    }
    // Enforce monotonicity defensively (rounding can only disturb by 1 ms,
    // but a hostile mass vector must never produce a backwards word).
    let mut prev_end = start_ms;
    for slot in &mut out {
        if slot.0 < prev_end {
            slot.0 = prev_end;
        }
        if slot.1 < slot.0 {
            slot.1 = slot.0;
        }
        prev_end = slot.1;
    }
    out
}

/// Assigns times to the grouped words of one segment.
fn segment_words(
    start_ms: u64,
    end_ms: u64,
    pieces: &[DecodedToken],
    attention_mass: Option<&[f64]>,
    chunk_duration_ms: u64,
    decode_ids: Option<WordIdDecoder<'_>>,
) -> Vec<TranscriptWord> {
    let grouped = group_words(pieces, decode_ids);
    if grouped.is_empty() {
        return Vec::new();
    }
    let start = start_ms.min(chunk_duration_ms);
    let end = end_ms.min(chunk_duration_ms).max(start);
    let weights: Vec<f64> = grouped
        .iter()
        .map(|(text, _)| text.chars().count().max(1) as f64)
        .collect();
    let bounds = match attention_mass {
        // Per-token mass is flattened back to per-word mass first.
        Some(mass) if !mass.is_empty() => {
            let word_mass = word_attention_mass(pieces, mass, grouped.len());
            match word_mass {
                Some(wm) => attention_boundaries(&wm, &weights, start, end),
                None => proportional_boundaries(&weights, start, end),
            }
        }
        _ => proportional_boundaries(&weights, start, end),
    };
    let mut out = Vec::with_capacity(grouped.len());
    for ((text, probs), &(s, e)) in grouped.into_iter().zip(bounds.iter()) {
        let confidence = if probs.is_empty() {
            0.0
        } else {
            clamp_prob(probs.iter().map(|p| clamp_prob(*p)).sum::<f32>() / probs.len() as f32)
        };
        let text: String = text.chars().take(128).collect();
        out.push(TranscriptWord {
            text,
            start_ms: s.min(chunk_duration_ms),
            end_ms: e.min(chunk_duration_ms).max(s.min(chunk_duration_ms)),
            confidence: Some(confidence),
        });
    }
    out
}

/// Collapses per-piece attention mass to per-word mass using the same
/// separator grouping as the words themselves.
fn word_attention_mass(
    pieces: &[DecodedToken],
    mass: &[f64],
    word_count: usize,
) -> Option<Vec<f64>> {
    if pieces.len() != mass.len() || word_count == 0 {
        return None;
    }
    let mut out: Vec<f64> = Vec::with_capacity(word_count);
    let mut pending_break = false;
    for (piece, &m) in pieces.iter().zip(mass.iter()) {
        if piece.text.is_empty() {
            continue;
        }
        if clean_piece(&piece.text).is_empty() {
            pending_break = true;
            continue;
        }
        let v = if m.is_finite() && m > 0.0 { m } else { 0.0 };
        if pending_break || starts_word(&piece.text) || out.is_empty() {
            out.push(v);
        } else if let Some(last) = out.last_mut() {
            *last += v;
        }
        pending_break = ends_word(&piece.text);
    }
    if out.len() == word_count {
        Some(out)
    } else {
        None
    }
}

/// Extracts timestamped words from one decoded chunk.
///
/// `timestamp_ms` maps a timestamp-token id to its time in milliseconds.
/// `attention` optionally holds, per content token of the whole chunk, a
/// cross-attention mass (see the module docs); it is applied per segment
/// when the lengths line up, and ignored otherwise.
pub fn extract_words(
    tokens: &[DecodedToken],
    timestamp_ms: &HashMap<u32, u64>,
    chunk_duration_ms: u64,
    attention: Option<&[f64]>,
) -> Vec<TranscriptWord> {
    extract_words_with_decoder(tokens, timestamp_ms, chunk_duration_ms, attention, None)
}

/// Same as [`extract_words`], with an optional `decode_ids` callback that
/// turns each grouped word's token ids into decoded UTF-8 text (preventing
/// GPT-2 `ByteLevel` BPE mojibake on multi-byte characters).
pub fn extract_words_with_decoder(
    tokens: &[DecodedToken],
    timestamp_ms: &HashMap<u32, u64>,
    chunk_duration_ms: u64,
    attention: Option<&[f64]>,
    decode_ids: Option<WordIdDecoder<'_>>,
) -> Vec<TranscriptWord> {
    let mut words: Vec<TranscriptWord> = Vec::new();
    let mut open: Option<u64> = None;
    let mut buffer: Vec<DecodedToken> = Vec::new();
    // Index of `buffer[0]` inside `tokens`, for attentionMass slicing.
    let mut buffer_start = 0usize;

    let flush = |words: &mut Vec<TranscriptWord>,
                 start: u64,
                 end: u64,
                 buffer: &[DecodedToken],
                 buffer_start: usize| {
        let mass = attention
            .and_then(|all| all.get(buffer_start..buffer_start.saturating_add(buffer.len())));
        words.extend(segment_words(
            start,
            end,
            buffer,
            mass,
            chunk_duration_ms,
            decode_ids,
        ));
    };

    for (index, token) in tokens.iter().enumerate() {
        let Some(&ts) = timestamp_ms.get(&token.id) else {
            // Ordinary piece: belongs to the open segment. Pieces seen
            // before any opening timestamp are flushed into `[0, ts]` when
            // the first timestamp arrives (or `[0, chunk_duration_ms]` at EOF).
            if buffer.is_empty() {
                buffer_start = index;
            }
            buffer.push(token.clone());
            continue;
        };
        let ts = ts.min(chunk_duration_ms);
        match open {
            None => {
                if !buffer.is_empty() {
                    flush(&mut words, 0, ts, &buffer, buffer_start);
                    buffer.clear();
                }
                open = Some(ts);
                buffer_start = index + 1;
            }
            Some(start) => {
                let end = ts.max(start);
                flush(&mut words, start, end, &buffer, buffer_start);
                buffer.clear();
                open = None;
            }
        }
    }
    if !buffer.is_empty() {
        let start = open.unwrap_or(0);
        flush(&mut words, start, chunk_duration_ms, &buffer, buffer_start);
    }
    // A final monotonic pass: starts never go backwards, ends never precede
    // starts, everything stays inside the chunk.
    let mut prev_start = 0u64;
    for w in &mut words {
        w.start_ms = w.start_ms.min(chunk_duration_ms).max(prev_start);
        w.end_ms = w.end_ms.min(chunk_duration_ms).max(w.start_ms);
        prev_start = w.start_ms;
        if let Some(c) = w.confidence {
            w.confidence = Some(clamp_prob(c));
        }
    }
    words
}
