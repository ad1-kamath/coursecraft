//! The Parakeet TDT prediction network (stacked LSTM), joint network
//! and the greedy Token-and-Duration Transducer (TDT) decoder.
//!
//! Tensor names and shapes follow the mlx-community safetensors
//! conversion verified in the t0 spike
//! (`docs/testing/m101-t0-transcription-findings.md`):
//! `decoder.prediction.embed.weight` `[vocab + 1, pred_hidden]` (the
//! extra row is the blank token), fused-bias LSTM layers
//! `decoder.prediction.dec_rnn.lstm.{i}.{Wx, Wh, bias}` with
//! `4 * pred_hidden` gate rows in input/forget/cell/output order, and
//! `joint.enc`, `joint.pred` projections into `joint_hidden` followed
//! by `joint.joint_net.2` producing `(vocab + 1) + durations.len()`
//! logits (token classes first, blank last, then one logit per TDT
//! duration symbol).
//!
//! The prediction network's LSTM state is carried explicitly and is
//! updated only when a non-blank token is emitted, per RNN-T/TDT
//! rules. The greedy loop never stalls: a blank always advances at
//! least one frame, and at most [`MAX_SYMBOLS_PER_STEP`] non-blank
//! symbols may be emitted at one frame with duration 0 before the
//! frame is forced forward, so hostile logits cannot loop forever.

use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Linear, Module, VarBuilder};

use crate::TranscribeError;

use super::config::ParakeetConfig;

/// Maximum number of non-blank symbols emitted at one encoder frame
/// with a zero duration before the decoder forces the frame forward.
pub const MAX_SYMBOLS_PER_STEP: usize = 10;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn weight_err(e: impl std::fmt::Display) -> TranscribeError {
    model_err(format!(
        "The Parakeet decoder weights do not match the config: {e}"
    ))
}

fn run_err(msg: impl std::fmt::Display) -> TranscribeError {
    TranscribeError::Run(format!("The Parakeet TDT decoder failed: {msg}"))
}

/// One non-blank token emitted by the TDT decoder, with its native
/// frame timing and softmax confidence.
#[derive(Debug, Clone, PartialEq)]
pub struct EmittedToken {
    /// Token class id (the blank id is never emitted).
    pub id: usize,
    /// Encoder frame at which the token was emitted.
    pub start_frame: usize,
    /// Duration in encoder frames claimed for this token (at least 1;
    /// a predicted duration of 0 is stored as 1 frame).
    pub dur_frames: u32,
    /// Softmax probability of the emitted token, in `0.0..=1.0`.
    pub confidence: f32,
}

/// Replaces any non-finite value with 0 so hostile weights or encoder
/// states can never propagate NaNs through the decoder state.
fn sanitize_tensor(tensor: Tensor) -> Result<Tensor, TranscribeError> {
    let dims = tensor.dims().to_vec();
    let count = dims
        .iter()
        .try_fold(1usize, |n, &dim| n.checked_mul(dim))
        .ok_or_else(|| run_err("decoder tensor size overflow"))?;
    if count == 0 {
        return Err(run_err("decoder tensor is empty"));
    }
    let mut values = tensor
        .reshape((count,))
        .map_err(run_err)?
        .to_vec1::<f32>()
        .map_err(run_err)?;
    let mut dirty = false;
    for value in &mut values {
        if !value.is_finite() {
            *value = 0.0;
            dirty = true;
        }
    }
    if !dirty {
        return Ok(tensor);
    }
    Tensor::from_vec(values, dims.as_slice(), tensor.device()).map_err(run_err)
}

fn sigmoid(tensor: &Tensor) -> Result<Tensor, TranscribeError> {
    candle_nn::ops::sigmoid(tensor).map_err(run_err)
}

/// Explicit hidden/cell state of the prediction LSTM, one pair per
/// layer, each `[1, pred_hidden]`.
pub type LstmState = Vec<(Tensor, Tensor)>;

#[derive(Debug)]
struct LstmLayer {
    input: Linear,
    hidden: Linear,
    hidden_size: usize,
}

/// The LSTM prediction network: a token embedding (including the
/// blank row) feeding `pred_layers` stacked LSTM layers. The output
/// is the top layer's hidden state, ready for the joint network.
#[derive(Debug)]
pub struct PredictionNet {
    embedding: Tensor,
    layers: Vec<LstmLayer>,
    pred_hidden: usize,
    vocab_size: usize,
    device: Device,
}

impl PredictionNet {
    /// Loads the prediction network from the root `VarBuilder` (the
    /// `decoder.prediction.` prefix is applied here).
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the tensors are missing or do
    /// not match `config`.
    pub fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        config.validate()?;
        let prediction = vb.pp("decoder").pp("prediction");
        let hidden = config.pred_hidden;
        let embedding = prediction
            .pp("embed")
            .get((config.vocab_size + 1, hidden), "weight")
            .map_err(weight_err)?;
        let lstm = prediction.pp("dec_rnn").pp("lstm");
        let mut layers = Vec::with_capacity(config.pred_layers);
        for i in 0..config.pred_layers {
            let layer_vb = lstm.pp(i.to_string());
            // Layer 0 reads the embedding; every layer reads the
            // `pred_hidden`-wide output of the layer below.
            let input_linear = Linear::new(
                layer_vb
                    .get((4 * hidden, hidden), "Wx")
                    .map_err(weight_err)?,
                Some(layer_vb.get(4 * hidden, "bias").map_err(weight_err)?),
            );
            let hidden_linear = Linear::new(
                layer_vb
                    .get((4 * hidden, hidden), "Wh")
                    .map_err(weight_err)?,
                None,
            );
            layers.push(LstmLayer {
                input: input_linear,
                hidden: hidden_linear,
                hidden_size: hidden,
            });
        }
        Ok(Self {
            device: embedding.device().clone(),
            embedding,
            layers,
            pred_hidden: hidden,
            vocab_size: config.vocab_size,
        })
    }

    /// Zero hidden/cell state for every prediction layer.
    ///
    /// # Errors
    /// [`TranscribeError::Run`] when the zero tensors cannot be built.
    pub fn initial_state(&self) -> Result<LstmState, TranscribeError> {
        let mut state = Vec::with_capacity(self.layers.len());
        for _ in &self.layers {
            let h =
                Tensor::zeros((1, self.pred_hidden), DType::F32, &self.device).map_err(run_err)?;
            let c =
                Tensor::zeros((1, self.pred_hidden), DType::F32, &self.device).map_err(run_err)?;
            state.push((h, c));
        }
        Ok(state)
    }

    /// Advances the prediction network by one token: embeds
    /// `token_id`, runs every LSTM layer in turn, and returns the top
    /// hidden state together with the new carried state.
    ///
    /// # Errors
    /// [`TranscribeError::Run`] when the token id or the state does
    /// not match this network, or the LSTM step itself fails.
    pub fn step(
        &self,
        token_id: usize,
        state: &[(Tensor, Tensor)],
    ) -> Result<(Tensor, LstmState), TranscribeError> {
        if token_id > self.vocab_size {
            return Err(run_err("prediction token id is out of range"));
        }
        if state.len() != self.layers.len() {
            return Err(run_err("prediction state does not match the network"));
        }
        let mut x = self
            .embedding
            .narrow(0, token_id, 1)
            .map_err(run_err)?
            .reshape((1, self.pred_hidden))
            .map_err(run_err)?;
        let mut next_state: LstmState = Vec::with_capacity(self.layers.len());
        for (layer, (h_prev, c_prev)) in self.layers.iter().zip(state.iter()) {
            let hidden = layer.hidden_size;
            let from_input = layer.input.forward(&x).map_err(run_err)?;
            let from_hidden = layer.hidden.forward(h_prev).map_err(run_err)?;
            let gates = sanitize_tensor(from_input.broadcast_add(&from_hidden).map_err(run_err)?)?;
            let input_gate = sigmoid(&gates.narrow(1, 0, hidden).map_err(run_err)?)?;
            let forget_gate = sigmoid(&gates.narrow(1, hidden, hidden).map_err(run_err)?)?;
            let cell_gate = gates
                .narrow(1, 2 * hidden, hidden)
                .map_err(run_err)?
                .tanh()
                .map_err(run_err)?;
            let output_gate = sigmoid(&gates.narrow(1, 3 * hidden, hidden).map_err(run_err)?)?;
            let cell = forget_gate
                .broadcast_mul(c_prev)
                .map_err(run_err)?
                .broadcast_add(&input_gate.broadcast_mul(&cell_gate).map_err(run_err)?)
                .map_err(run_err)?;
            let cell = sanitize_tensor(cell)?;
            let h = sanitize_tensor(
                output_gate
                    .broadcast_mul(&cell.tanh().map_err(run_err)?)
                    .map_err(run_err)?,
            )?;
            next_state.push((h.clone(), cell));
            x = h;
        }
        Ok((x, next_state))
    }
}

/// The TDT joint network: encoder and prediction projections into
/// `joint_hidden`, summed, ReLU-activated, and mapped to token and
/// duration logits.
#[derive(Debug)]
pub struct JointNet {
    enc: crate::qlinear::QLinear,
    pred: crate::qlinear::QLinear,
    out: crate::qlinear::QLinear,
    joint_hidden: usize,
}

impl JointNet {
    /// Loads the joint network from the root `VarBuilder` (the
    /// `joint.` prefix is applied here).
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the tensors are missing or do
    /// not match `config`.
    pub fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        Self::load_with_quantized(vb, &crate::qlinear::QuantizedWeights::default(), config)
    }

    /// [`Self::load`] with Q8_0 linears from a streamed CPU load.
    pub(crate) fn load_with_quantized(
        vb: &VarBuilder,
        quantized: &crate::qlinear::QuantizedWeights,
        config: &ParakeetConfig,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        let joint = vb.pp("joint");
        let qjoint = quantized.pp("joint");
        let out_dim = config
            .vocab_size
            .checked_add(1)
            .and_then(|n| n.checked_add(config.durations.len()))
            .ok_or_else(|| weight_err("joint output size overflow"))?;
        Ok(Self {
            enc: crate::qlinear::QLinear::load(
                &joint.pp("enc"),
                &qjoint.pp("enc"),
                config.d_model,
                config.joint_hidden,
                true,
            )
            .map_err(weight_err)?,
            pred: crate::qlinear::QLinear::load(
                &joint.pp("pred"),
                &qjoint.pp("pred"),
                config.pred_hidden,
                config.joint_hidden,
                true,
            )
            .map_err(weight_err)?,
            out: crate::qlinear::QLinear::load(
                &joint.pp("joint_net").pp("2"),
                &qjoint.pp("joint_net").pp("2"),
                config.joint_hidden,
                out_dim,
                true,
            )
            .map_err(weight_err)?,
            joint_hidden: config.joint_hidden,
        })
    }

    /// Projects every encoder frame `[1, frames, d_model]` to the
    /// joint hidden space `[1, frames, joint_hidden]`.
    ///
    /// # Errors
    /// [`TranscribeError::Run`] when the projection fails.
    pub fn project_encoder(&self, encoder_out: &Tensor) -> Result<Tensor, TranscribeError> {
        sanitize_tensor(self.enc.forward(encoder_out).map_err(run_err)?)
    }

    /// Computes the token + duration logits for one encoder frame
    /// (already projected, `[1, joint_hidden]`) and one prediction
    /// output (`[1, pred_hidden]`).
    ///
    /// # Errors
    /// [`TranscribeError::Run`] when the joint computation fails.
    pub fn logits(
        &self,
        encoder_frame: &Tensor,
        prediction: &Tensor,
    ) -> Result<Tensor, TranscribeError> {
        let pred = self.pred.forward(prediction).map_err(run_err)?;
        let summed = encoder_frame.broadcast_add(&pred).map_err(run_err)?;
        let activated = summed.relu().map_err(run_err)?;
        sanitize_tensor(self.out.forward(&activated).map_err(run_err)?)
    }

    /// The joint hidden width.
    #[must_use]
    pub fn joint_hidden(&self) -> usize {
        self.joint_hidden
    }
}

/// Index of the largest finite value in `logits[from..to]`, if any.
fn argmax_finite(logits: &[f32], from: usize, to: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_value = f32::NEG_INFINITY;
    for index in from..to {
        let value = logits.get(index).copied().unwrap_or(f32::NAN);
        if value.is_finite() && (best.is_none() || value > best_value) {
            best = Some(index);
            best_value = value;
        }
    }
    best
}

/// Softmax probability of `index` within `logits[from..to]`: stable
/// (max-subtracted), non-finite entries count as zero, and the result
/// is clamped to `0.0..=1.0`.
fn softmax_probability(logits: &[f32], from: usize, to: usize, index: usize) -> f32 {
    let Some(winner) = logits.get(index).copied().filter(|v| v.is_finite()) else {
        return 0.0;
    };
    let peak = logits[from..to]
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !peak.is_finite() {
        return 0.0;
    }
    let denom: f32 = logits[from..to]
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| (v - peak).exp())
        .sum();
    if !denom.is_finite() || denom <= 0.0 {
        return 0.0;
    }
    ((winner - peak).exp() / denom).clamp(0.0, 1.0)
}

/// The greedy TDT loop over `t_enc` encoder frames.
///
/// `next_logits(frame, emitted)` returns the joint logits for
/// `frame`; `emitted` is the non-blank token emitted by the previous
/// iteration (which the prediction network must consume before
/// computing new logits), or `None` at the start and after a blank.
/// The logit vector must hold `blank_id + 1` token logits (blank
/// last) followed by `durations.len()` duration logits.
///
/// Termination is guaranteed: blanks and positive durations always
/// advance the frame, and zero-duration emissions are capped at
/// [`MAX_SYMBOLS_PER_STEP`] per frame before the frame advances.
///
/// # Errors
/// [`TranscribeError::Cancelled`] when `cancel` is set;
/// [`TranscribeError::Run`] for an empty duration table, a wrong
/// logit width, non-finite logits, or a closure failure.
pub fn tdt_greedy_decode<F>(
    t_enc: usize,
    durations: &[u32],
    blank_id: usize,
    cancel: &AtomicBool,
    mut next_logits: F,
) -> Result<Vec<EmittedToken>, TranscribeError>
where
    F: FnMut(usize, Option<usize>) -> Result<Vec<f32>, TranscribeError>,
{
    if durations.is_empty() || durations.len() > 64 {
        return Err(run_err("the TDT duration table is out of range"));
    }
    let token_count = blank_id
        .checked_add(1)
        .ok_or_else(|| run_err("the blank token id is out of range"))?;
    let expected_width = token_count
        .checked_add(durations.len())
        .ok_or_else(|| run_err("the joint logit width overflows"))?;
    let mut emitted: Vec<EmittedToken> = Vec::new();
    let mut frame = 0usize;
    let mut symbols_at_frame = 0usize;
    let mut pending_token: Option<usize> = None;
    while frame < t_enc {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let logits = next_logits(frame, pending_token.take())?;
        if logits.len() != expected_width {
            return Err(run_err("the joint logits do not match the vocabulary"));
        }
        let Some(token) = argmax_finite(&logits, 0, token_count) else {
            return Err(run_err("the joint token logits are not finite"));
        };
        let confidence = softmax_probability(&logits, 0, token_count, token);
        let Some(duration_index) = argmax_finite(&logits, token_count, expected_width) else {
            return Err(run_err("the joint duration logits are not finite"));
        };
        let step = durations
            .get(duration_index - token_count)
            .copied()
            .unwrap_or(0);
        if token == blank_id {
            // A blank with duration 0 must still move forward.
            frame = frame.saturating_add(step.max(1) as usize);
            symbols_at_frame = 0;
        } else {
            emitted.push(EmittedToken {
                id: token,
                start_frame: frame,
                dur_frames: step.max(1),
                confidence,
            });
            pending_token = Some(token);
            if step == 0 {
                symbols_at_frame = symbols_at_frame.saturating_add(1);
                if symbols_at_frame >= MAX_SYMBOLS_PER_STEP {
                    frame = frame.saturating_add(1);
                    symbols_at_frame = 0;
                }
            } else {
                frame = frame.saturating_add(step as usize);
                symbols_at_frame = 0;
            }
        }
    }
    Ok(emitted)
}

/// Runs the full TDT decoder over `[1, frames, d_model]` encoder
/// output: seeds the prediction network with the blank token, then
/// alternates joint evaluation and prediction-state updates (state
/// changes only on emitted non-blank tokens).
///
/// # Errors
/// Same as [`tdt_greedy_decode`], plus [`TranscribeError::Run`] when
/// the encoder tensor shape or the prediction network fails.
pub fn decode_encoder_output(
    encoder_out: &Tensor,
    pred_net: &PredictionNet,
    joint: &JointNet,
    durations: &[u32],
    blank_id: usize,
    cancel: &AtomicBool,
) -> Result<Vec<EmittedToken>, TranscribeError> {
    let dims = encoder_out.dims();
    if dims.len() != 3 || dims[0] != 1 {
        return Err(run_err("encoder output must be [1, frames, d_model]"));
    }
    let frames = dims[1];
    if frames == 0 {
        return Ok(Vec::new());
    }
    let projected = joint.project_encoder(encoder_out)?;
    let joint_hidden = joint.joint_hidden();
    let mut state = pred_net.initial_state()?;
    let (mut prediction, seeded) = pred_net.step(blank_id, &state)?;
    state = seeded;
    let projected_ref = &projected;
    let mut next_logits =
        |frame: usize, emitted: Option<usize>| -> Result<Vec<f32>, TranscribeError> {
            if let Some(token) = emitted {
                let (output, next) = pred_net.step(token, &state)?;
                prediction = output;
                state = next;
            }
            let encoder_frame = projected_ref
                .narrow(1, frame, 1)
                .map_err(run_err)?
                .contiguous()
                .map_err(run_err)?
                .reshape((1, joint_hidden))
                .map_err(run_err)?;
            let logits = joint.logits(&encoder_frame, &prediction)?;
            let count = logits
                .dims()
                .iter()
                .try_fold(1usize, |n, &dim| n.checked_mul(dim))
                .ok_or_else(|| run_err("joint logits size overflow"))?;
            logits
                .reshape((count,))
                .map_err(run_err)?
                .to_vec1::<f32>()
                .map_err(run_err)
        };
    tdt_greedy_decode(frames, durations, blank_id, cancel, &mut next_logits)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicBool;

    use super::{EmittedToken, MAX_SYMBOLS_PER_STEP, tdt_greedy_decode};
    use crate::TranscribeError;
    use crate::parakeet::tokenizer::{ParakeetVocab, tokens_to_words};

    /// Builds joint logits: a hot token class and a hot duration.
    fn logits(token_count: usize, durations: usize, token: usize, duration: usize) -> Vec<f32> {
        let mut values = vec![-4.0f32; token_count + durations];
        if token < token_count {
            values[token] = 4.0;
        }
        if token_count + duration < values.len() {
            values[token_count + duration] = 4.0;
        }
        values
    }

    #[test]
    fn m101_t4b_tdt_duration_skip_and_word_grouping() {
        // Vocab ids 0..4, blank = 4, durations [0, 1, 2, 3, 4].
        let durations = [0u32, 1, 2, 3, 4];
        let blank = 4usize;
        // Scripted joint outputs: (token, duration index) per step.
        let script: Vec<(usize, usize)> = vec![
            (0, 0),     // emit 0 at frame 0, duration 0 (stay at 0)
            (1, 1),     // emit 1 at frame 0, duration 1 -> frame 1
            (blank, 2), // blank at frame 1, duration 2 -> frame 3
            (2, 4),     // emit 2 at frame 3, duration 4 -> frame 7
            (3, 1),     // emit 3 at frame 7, duration 1 -> frame 8
            (blank, 0), // blank at frame 8, duration 0 -> frame 9 (never stalls)
            (blank, 2), // blank at frame 9, duration 2 -> frame 11 (done)
        ];
        let mut queue: VecDeque<(usize, usize)> = script.into_iter().collect();
        let mut fed: Vec<Option<usize>> = Vec::new();
        let mut frames_seen: Vec<usize> = Vec::new();
        let no_cancel = AtomicBool::new(false);
        let tokens = tdt_greedy_decode(10, &durations, blank, &no_cancel, |frame, emitted| {
            fed.push(emitted);
            frames_seen.push(frame);
            let (token, duration) = queue.pop_front().expect("scripted step");
            Ok(logits(blank + 1, durations.len(), token, duration))
        })
        .expect("scripted decode");
        assert!(queue.is_empty(), "every scripted step was consumed");

        // Exact frame skips and word timings (80 ms per frame).
        let summary: Vec<(usize, usize, u32)> = tokens
            .iter()
            .map(|t| (t.id, t.start_frame, t.dur_frames))
            .collect();
        assert_eq!(
            summary,
            vec![(0, 0, 1), (1, 0, 1), (2, 3, 4), (3, 7, 1)],
            "{tokens:?}"
        );
        for token in &tokens {
            assert!(
                token.confidence.is_finite() && (0.0..=1.0).contains(&token.confidence),
                "{token:?}"
            );
            assert!(
                token.confidence > 0.5,
                "hot logit should win clearly: {token:?}"
            );
        }
        // The prediction network is fed only emitted non-blank tokens:
        // after blanks the pending token is None again.
        assert_eq!(
            fed,
            vec![None, Some(0), Some(1), None, Some(2), Some(3), None]
        );
        assert_eq!(frames_seen, vec![0, 0, 1, 3, 7, 8, 9]);

        // SentencePiece grouping: "▁Hel" + "lo" = "Hello",
        // "▁wor" + "ld" = "world".
        let vocab = ParakeetVocab::new(vec![
            "▁Hel".to_owned(),
            "lo".to_owned(),
            "▁wor".to_owned(),
            "ld".to_owned(),
        ]);
        let words = tokens_to_words(&tokens, &vocab, 80, 800);
        assert_eq!(words.len(), 2, "{words:?}");
        assert_eq!(words[0].text, "Hello");
        assert_eq!((words[0].start_ms, words[0].end_ms), (0, 80));
        assert_eq!(words[1].text, "world");
        assert_eq!((words[1].start_ms, words[1].end_ms), (240, 640));
        for word in &words {
            let confidence = word.confidence.expect("word confidence");
            assert!(confidence.is_finite() && (0.0..=1.0).contains(&confidence));
        }

        assert_clamping_and_hostile(&vocab);
    }

    /// Geometric-mean confidence, time clamping, cancellation and
    /// hostile logits for the scripted-decode test above.
    fn assert_clamping_and_hostile(vocab: &ParakeetVocab) {
        let durations = [0u32, 1, 2, 3, 4];
        let blank = 4usize;
        // sqrt(0.25 * 1.0) = 0.5; times clamp to max_ms; a NaN
        // confidence never surfaces as a word confidence.
        let manual = vec![
            EmittedToken {
                id: 0,
                start_frame: 1,
                dur_frames: 2,
                confidence: 0.25,
            },
            EmittedToken {
                id: 1,
                start_frame: 3,
                dur_frames: 0,
                confidence: 1.0,
            },
            EmittedToken {
                id: 2,
                start_frame: 100,
                dur_frames: 50,
                confidence: f32::NAN,
            },
        ];
        let clamped = tokens_to_words(&manual, vocab, 80, 1000);
        assert_eq!(clamped.len(), 2, "{clamped:?}");
        assert_eq!(clamped[0].text, "Hello");
        assert_eq!((clamped[0].start_ms, clamped[0].end_ms), (80, 240));
        let confidence = clamped[0].confidence.expect("confidence");
        assert!((confidence - 0.5).abs() < 1e-6, "{confidence}");
        assert_eq!(clamped[1].text, "wor");
        assert_eq!((clamped[1].start_ms, clamped[1].end_ms), (1000, 1000));
        assert!(clamped[1].confidence.expect("confidence").is_finite());

        // Cancellation is honoured between steps.
        let cancelled = tdt_greedy_decode(10, &durations, blank, &AtomicBool::new(true), |_, _| {
            Ok(logits(blank + 1, durations.len(), 0, 1))
        });
        assert!(matches!(cancelled, Err(TranscribeError::Cancelled)));

        // A hostile width or non-finite logits fail cleanly.
        let no_cancel = AtomicBool::new(false);
        let wrong_width =
            tdt_greedy_decode(2, &durations, blank, &no_cancel, |_, _| Ok(vec![1.0, 2.0]));
        assert!(matches!(wrong_width, Err(TranscribeError::Run(_))));
        let hostile = tdt_greedy_decode(2, &durations, blank, &no_cancel, |_, _| {
            Ok(vec![f32::NAN; blank + 1 + durations.len()])
        });
        assert!(matches!(hostile, Err(TranscribeError::Run(_))));
    }

    #[test]
    fn m101_t4b_tdt_loop_guard_breaks_adversarial_zero_duration() {
        let durations = [0u32, 1, 2, 3, 4];
        let blank = 4usize;
        let t_enc = 3usize;
        let mut calls = 0usize;
        let no_cancel = AtomicBool::new(false);
        // The joint always predicts token 0 with duration 0: without
        // the per-frame cap this loop would never advance.
        let tokens = tdt_greedy_decode(t_enc, &durations, blank, &no_cancel, |_, _| {
            calls += 1;
            assert!(
                calls <= t_enc * MAX_SYMBOLS_PER_STEP + 2,
                "decoder is looping"
            );
            Ok(logits(blank + 1, durations.len(), 0, 0))
        })
        .expect("adversarial decode terminates");
        assert!(
            tokens.len() <= t_enc * MAX_SYMBOLS_PER_STEP,
            "token count {} exceeds the cap",
            tokens.len()
        );
        assert_eq!(tokens.len(), t_enc * MAX_SYMBOLS_PER_STEP);
        // Ten emissions per frame, frames in order.
        for (index, token) in tokens.iter().enumerate() {
            assert_eq!(token.id, 0);
            assert_eq!(token.start_frame, index / MAX_SYMBOLS_PER_STEP);
            assert_eq!(token.dur_frames, 1, "duration 0 is stored as one frame");
        }
        assert_eq!(calls, t_enc * MAX_SYMBOLS_PER_STEP);
    }
}
