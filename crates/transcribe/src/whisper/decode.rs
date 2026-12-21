//! Greedy decoding for one 30-second chunk: prompt handling, the timestamp
//! grammar, the `no_speech` skip, a repetition-loop guard, per-token
//! softmax confidences, and a cancellation check before every token.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{Device, Tensor};

use crate::TranscribeError;

use super::fast_model::FastWhisper;
use super::timestamps::DecodedToken;

/// Hard cap on generated tokens per chunk, whatever the model config says.
pub const MAX_DECODE_TOKENS: usize = 448;
/// Probability above which the chunk is treated as having no speech.
pub const NO_SPEECH_THRESHOLD: f64 = 0.6;
/// Longest repeating n-gram the loop guard watches for.
pub const MAX_REPEAT_NGRAM: usize = 8;
/// How many consecutive repeats of an n-gram end the chunk.
pub const REPEAT_LIMIT: usize = 4;

/// Special-token ids the decoder needs.
#[derive(Debug, Clone, Copy)]
pub struct SpecialTokens {
    pub sot: u32,
    pub eot: u32,
    pub transcribe: u32,
    pub translate: Option<u32>,
    pub no_timestamps: Option<u32>,
    pub en: Option<u32>,
    pub nospeech: Option<u32>,
    pub nocaptions: Option<u32>,
}

/// Builds the prompt token ids for one chunk:
/// - English-only `.en` models: `[SOT]` (`<|transcribe|>` is suppressed and
///   untrained on `.en` models).
/// - Multilingual models (`large-v3-turbo`): `[SOT, EN, TRANSCRIBE]`.
#[must_use]
pub fn prompt_tokens(specials: &SpecialTokens, multilingual: bool) -> Vec<u32> {
    if multilingual {
        let mut prompt = vec![specials.sot];
        if let Some(en) = specials.en {
            prompt.push(en);
        }
        prompt.push(specials.transcribe);
        prompt
    } else {
        vec![specials.sot]
    }
}

/// If the tail of `tokens` is an n-gram (`1..=MAX_REPEAT_NGRAM`) repeated at
/// least `REPEAT_LIMIT` times consecutively, returns the length to truncate
/// back to (keeping one copy of the pattern).
#[must_use]
pub fn repetition_truncation(tokens: &[u32]) -> Option<usize> {
    for n in 1..=MAX_REPEAT_NGRAM {
        let block = n * REPEAT_LIMIT;
        if tokens.len() < block {
            continue;
        }
        let tail = &tokens[tokens.len() - block..];
        let pattern = &tail[..n];
        if (0..REPEAT_LIMIT).all(|r| &tail[r * n..(r + 1) * n] == pattern) {
            return Some(tokens.len() - block + n);
        }
    }
    None
}

/// Stable softmax probabilities for one logit row (hostile values included).
fn softmax(logits: &[f32]) -> Vec<f32> {
    if logits.is_empty() {
        return Vec::new();
    }
    let max = logits
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return vec![0.0; logits.len()];
    }
    let mut out: Vec<f32> = logits
        .iter()
        .map(|&v| if v.is_finite() { (v - max).exp() } else { 0.0 })
        .collect();
    let sum: f32 = out.iter().sum();
    if sum > 0.0 && sum.is_finite() {
        for v in &mut out {
            *v /= sum;
        }
    }
    out
}

/// Grammar state for timestamp pairing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GrammarState {
    pub(crate) has_timestamps: bool,
    pub(crate) open_segment: Option<u64>,
    pub(crate) last_timestamp_ms: Option<u64>,
    pub(crate) segment_has_text: bool,
}

/// Masks `logits` in place so the next token keeps the timestamp grammar:
/// a segment opens with a monotonic timestamp, must contain at least one
/// non-timestamp token before closing with a timestamp at or after its
/// opening time, and never steps backwards across segments. Prompt/special
/// tokens are never generated.
pub(crate) fn apply_grammar(
    logits: &mut [f32],
    state: &GrammarState,
    timestamp_ms: &HashMap<u32, u64>,
    specials: &SpecialTokens,
    suppress: &[u32],
) {
    let neg = f32::NEG_INFINITY;
    for &id in suppress {
        if let Some(slot) = logits.get_mut(id as usize) {
            *slot = neg;
        }
    }
    let never: [Option<u32>; 6] = [
        Some(specials.sot),
        Some(specials.transcribe),
        specials.translate,
        specials.no_timestamps,
        specials.en,
        specials.nospeech,
    ];
    for id in never.into_iter().flatten() {
        if let Some(slot) = logits.get_mut(id as usize) {
            *slot = neg;
        }
    }
    if let Some(id) = specials.nocaptions
        && let Some(slot) = logits.get_mut(id as usize)
    {
        *slot = neg;
    }
    if !state.has_timestamps {
        return;
    }
    match state.open_segment {
        // No segment open: the next token must open one at or after the
        // previous timestamp, or end the chunk.
        None => {
            let min_ms = state.last_timestamp_ms.unwrap_or(0);
            for (i, slot) in logits.iter_mut().enumerate() {
                let id = u32::try_from(i).unwrap_or(u32::MAX);
                let allowed_ts = timestamp_ms.get(&id).is_some_and(|&ms| ms >= min_ms);
                if id != specials.eot && !allowed_ts {
                    *slot = neg;
                }
            }
        }
        // Segment just opened with no text yet: forbid empty `<|t|><|t|>`
        // segments by masking every timestamp until a text token appears.
        Some(_) if !state.segment_has_text => {
            for &id in timestamp_ms.keys() {
                if let Some(slot) = logits.get_mut(id as usize) {
                    *slot = neg;
                }
            }
        }
        // Segment open with text: more words, or a closing timestamp not
        // before the opening.
        Some(open_ms) => {
            for (id, &ms) in timestamp_ms.iter() {
                if ms < open_ms
                    && let Some(slot) = logits.get_mut(*id as usize)
                {
                    *slot = neg;
                }
            }
        }
    }
}

fn argmax(logits: &[f32]) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_val = f32::NEG_INFINITY;
    for (i, &v) in logits.iter().enumerate() {
        if v.is_finite() && (best.is_none() || v > best_val) {
            best = Some(i);
            best_val = v;
        }
    }
    best
}

/// Everything [`decode_chunk`] needs besides the model itself.
pub struct DecodeParams<'a> {
    pub encoder_out: &'a Tensor,
    pub prompt: &'a [u32],
    pub timestamp_ms: &'a HashMap<u32, u64>,
    pub specials: &'a SpecialTokens,
    pub suppress: &'a [u32],
    pub device: &'a Device,
    pub cancel: &'a AtomicBool,
    /// Maps a token id to its BPE text (empty for unknown/special ids).
    pub resolve_text: &'a dyn Fn(u32) -> String,
}

/// Decodes one chunk greedily with the incremental decoder: the prompt
/// is fed once, then one token per step, and only the last hidden row
/// goes through the vocabulary head. Returns the generated tokens with
/// their probabilities, excluding the prompt and the end token. The
/// caller must have reset the model caches for this chunk.
pub fn decode_chunk(
    model: &mut FastWhisper,
    params: &DecodeParams<'_>,
) -> Result<Vec<DecodedToken>, TranscribeError> {
    let DecodeParams {
        encoder_out,
        prompt,
        timestamp_ms,
        specials,
        suppress,
        device,
        cancel,
        resolve_text,
    } = params;
    if prompt.is_empty() {
        return Err(TranscribeError::Run(
            "Whisper decoding failed: empty prompt.".to_owned(),
        ));
    }
    let run_err =
        |e: candle_core::Error| TranscribeError::Run(format!("Whisper decoding failed: {e}"));
    let budget = MAX_DECODE_TOKENS.min(model.max_target_positions.saturating_sub(prompt.len()));
    // Rows still to feed: the whole prompt on the first step, then the
    // one generated token per step. `past_len` counts rows already fed.
    let mut past_len = 0usize;
    let mut next_input: Vec<u32> = prompt.to_vec();
    let mut generated: Vec<(u32, f32)> = Vec::new();
    let mut state = GrammarState {
        has_timestamps: !timestamp_ms.is_empty(),
        open_segment: None,
        last_timestamp_ms: None,
        segment_has_text: false,
    };

    for step in 0..budget {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let input = match Tensor::new(next_input.as_slice(), device).and_then(|t| t.unsqueeze(0)) {
            Ok(t) => t,
            Err(e) => return Err(run_err(e)),
        };
        let hidden = match model
            .decoder
            .forward_step(&input, encoder_out, past_len, step == 0)
        {
            Ok(h) => h,
            Err(e) => return Err(run_err(e)),
        };
        let t_new = next_input.len();
        past_len += t_new;
        let last_hidden = if t_new == 1 {
            hidden.clone()
        } else {
            match hidden.narrow(1, t_new - 1, 1) {
                Ok(t) => t,
                Err(e) => return Err(run_err(e)),
            }
        };
        let mut row: Vec<f32> = match model.decoder.project_single(&last_hidden) {
            Ok(v) => v,
            Err(e) => return Err(run_err(e)),
        };
        // no_speech skip: judged on the raw distribution right after
        // `<|startoftranscript|>` (position 0) for both `.en` (`<|nocaptions|>`)
        // and multilingual (`<|nospeech|>`) models. On a multi-token prompt
        // that row is projected separately; otherwise it is `row` itself.
        if step == 0
            && let Some(id) = specials.nospeech.or(specials.nocaptions)
        {
            let sot_row: Vec<f32> = if t_new == 1 {
                row.clone()
            } else {
                let sot_hidden = match hidden.narrow(1, 0, 1) {
                    Ok(t) => t,
                    Err(e) => return Err(run_err(e)),
                };
                match model.decoder.project_single(&sot_hidden) {
                    Ok(v) => v,
                    Err(e) => return Err(run_err(e)),
                }
            };
            let probs = softmax(&sot_row);
            let p = probs.get(id as usize).copied().unwrap_or(0.0);
            if f64::from(p) > NO_SPEECH_THRESHOLD {
                return Ok(Vec::new());
            }
        }
        if row.is_empty() {
            break;
        }
        apply_grammar(&mut row, &state, timestamp_ms, specials, suppress);
        let probs = softmax(&row);
        let Some(next) = argmax(&row) else {
            break;
        };
        let next_id = u32::try_from(next).unwrap_or(u32::MAX);
        if next_id == specials.eot {
            break;
        }
        let prob = probs.get(next).copied().unwrap_or(0.0);
        generated.push((next_id, prob));
        if let Some(&ms) = timestamp_ms.get(&next_id) {
            state.last_timestamp_ms = Some(ms);
            state.segment_has_text = false;
            state.open_segment = match state.open_segment {
                None => Some(ms),
                Some(_) => None,
            };
        } else {
            state.segment_has_text = true;
        }
        // Repetition-loop guard: cut the loop off, keeping one copy of the
        // pattern, so silence/noise can never hang or flood the transcript.
        let ids: Vec<u32> = generated.iter().map(|(id, _)| *id).collect();
        if let Some(keep) = repetition_truncation(&ids) {
            generated.truncate(keep);
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        next_input.clear();
        next_input.push(next_id);
    }

    let mut out = Vec::with_capacity(generated.len());
    for (id, prob) in generated {
        out.push(DecodedToken {
            id,
            text: resolve_text(id),
            prob,
        });
    }
    Ok(out)
}
