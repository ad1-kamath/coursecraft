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

/// Whether `text` starts a new word: BPE pieces for a word beginning carry a
/// `Ġ` (or a plain space) prefix.
fn starts_word(text: &str) -> bool {
    text.starts_with('Ġ') || text.starts_with(' ')
}

fn clean_piece(text: &str) -> &str {
    text.trim_start_matches(['Ġ', ' '])
}

/// Groups the BPE pieces of one segment into words. A piece with a space
/// prefix starts a new word; any other piece continues the current word (or
/// starts one when the segment opens mid-word, as Whisper sometimes does).
fn group_words(pieces: &[DecodedToken]) -> Vec<(String, Vec<f32>)> {
    let mut words: Vec<(String, Vec<f32>)> = Vec::new();
    for piece in pieces {
        let cleaned = clean_piece(&piece.text);
        if cleaned.is_empty() {
            continue;
        }
        let prob = clamp_prob(piece.prob);
        if starts_word(&piece.text) || words.is_empty() {
            words.push((cleaned.to_owned(), vec![prob]));
        } else if let Some(last) = words.last_mut() {
            last.0.push_str(cleaned);
            last.1.push(prob);
        }
    }
    // Drop words that are nothing but whitespace/punctuation-free debris.
    words.retain(|(text, _)| !text.trim().is_empty());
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
) -> Vec<TranscriptWord> {
    let grouped = group_words(pieces);
    if grouped.is_empty() {
        return Vec::new();
    }
    let end = end_ms.min(chunk_duration_ms.max(start_ms.min(chunk_duration_ms)));
    let weights: Vec<f64> = grouped
        .iter()
        .map(|(text, _)| text.chars().count().max(1) as f64)
        .collect();
    let bounds = match attention_mass {
        // Per-token mass is flattened back to per-word mass first.
        Some(mass) if !mass.is_empty() => {
            let word_mass = word_attention_mass(pieces, mass, grouped.len());
            match word_mass {
                Some(wm) => attention_boundaries(&wm, &weights, start_ms, end),
                None => proportional_boundaries(&weights, start_ms, end),
            }
        }
        _ => proportional_boundaries(&weights, start_ms, end),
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
/// space-prefix grouping as the words themselves.
fn word_attention_mass(
    pieces: &[DecodedToken],
    mass: &[f64],
    word_count: usize,
) -> Option<Vec<f64>> {
    if pieces.len() != mass.len() || word_count == 0 {
        return None;
    }
    let mut out: Vec<f64> = Vec::with_capacity(word_count);
    for (piece, &m) in pieces.iter().zip(mass.iter()) {
        let v = if m.is_finite() && m > 0.0 { m } else { 0.0 };
        if clean_piece(&piece.text).is_empty() {
            continue;
        }
        if starts_word(&piece.text) || out.is_empty() {
            out.push(v);
        } else if let Some(last) = out.last_mut() {
            *last += v;
        }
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
        words.extend(segment_words(start, end, buffer, mass, chunk_duration_ms));
    };

    for (index, token) in tokens.iter().enumerate() {
        let Some(&ts) = timestamp_ms.get(&token.id) else {
            // Ordinary piece: belongs to the open segment. Pieces seen
            // before any opening timestamp are kept too (the final flush
            // spans them from 0), which keeps untimestamped output usable.
            if buffer.is_empty() {
                buffer_start = index;
            }
            buffer.push(token.clone());
            continue;
        };
        let ts = ts.min(chunk_duration_ms.max(ts));
        match open {
            None => {
                open = Some(ts);
                if buffer.is_empty() {
                    buffer_start = index + 1;
                }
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
