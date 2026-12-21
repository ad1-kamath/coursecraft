//! KModel — the top-level Kokoro TTS model.
//!
//! Ported from kokoro/model.py

use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Error, Module, Result, Tensor};
use candle_nn::{self as nn, VarBuilder};

/// Fail fast when the caller cancelled, checked between model stages so
/// one stage's work is the most a cancel can wait for.
pub(crate) fn check_not_cancelled(cancel: Option<&AtomicBool>) -> Result<()> {
    match cancel {
        Some(flag) if flag.load(Ordering::Relaxed) => Err(Error::Msg("cancelled".to_string())),
        _ => Ok(()),
    }
}

use super::albert::CustomAlbert;
use super::config::ModelConfig;
use super::istftnet::{Decoder, SynthesisMode};
use super::modules::{ProsodyPredictor, TextEncoder};

/// The top-level Kokoro-82M model.
pub struct KModel {
    bert: CustomAlbert,
    bert_encoder: nn::Linear,
    predictor: ProsodyPredictor,
    text_encoder: TextEncoder,
    decoder: Decoder,
    context_length: usize,
}

impl KModel {
    /// Load model weights from a VarBuilder (typically backed by safetensors).
    pub fn load(config: &ModelConfig, vb: VarBuilder) -> Result<Self> {
        let bert = CustomAlbert::load(&config.plbert, config.n_token, vb.pp("bert"))?;

        let bert_encoder = nn::linear(
            config.plbert.hidden_size,
            config.hidden_dim,
            vb.pp("bert_encoder"),
        )?;

        let predictor = ProsodyPredictor::load(
            config.style_dim,
            config.hidden_dim,
            config.n_layer,
            config.max_dur,
            vb.pp("predictor"),
        )?;

        let text_encoder = TextEncoder::load(
            config.hidden_dim,
            config.text_encoder_kernel_size,
            config.n_layer,
            config.n_token,
            vb.pp("text_encoder"),
        )?;

        let istft = &config.istftnet;
        let decoder = Decoder::load(
            config.hidden_dim,
            config.style_dim,
            config.n_mels,
            &istft.resblock_kernel_sizes,
            &istft.upsample_rates,
            istft.upsample_initial_channel,
            &istft.resblock_dilation_sizes,
            &istft.upsample_kernel_sizes,
            istft.gen_istft_n_fft,
            istft.gen_istft_hop_size,
            vb.pp("decoder"),
        )?;

        Ok(Self {
            bert,
            bert_encoder,
            predictor,
            text_encoder,
            decoder,
            context_length: config.plbert.max_position_embeddings,
        })
    }

    /// Run inference.
    ///
    /// * `input_ids` - phoneme token IDs (without BOS/EOS padding; the model adds [0, ..., 0])
    /// * `ref_s` - reference style tensor [1, 256] (first 128 = acoustic style, last 128 = prosody style)
    /// * `speed` - speed factor (1.0 = normal)
    ///
    /// Returns: audio waveform tensor [samples]
    pub fn forward(
        &self,
        input_ids: &[i64],
        ref_s: &Tensor,
        speed: f32,
        device: &Device,
    ) -> Result<Tensor> {
        self.forward_with_mode(input_ids, ref_s, speed, device, SynthesisMode::Stochastic)
    }

    /// Run inference with explicit synthesis-mode control.
    ///
    /// Deterministic mode removes the decoder's random harmonic phase and noise
    /// sources, making output reproducible on CPU and GPU backends.
    pub fn forward_with_mode(
        &self,
        input_ids: &[i64],
        ref_s: &Tensor,
        speed: f32,
        device: &Device,
        mode: SynthesisMode,
    ) -> Result<Tensor> {
        self.forward_with_durations(input_ids, ref_s, speed, device, mode)
            .map(|(audio, _)| audio)
    }

    /// Run inference and also return the predicted per-token durations.
    ///
    /// The returned vector has `input_ids.len() + 2` entries: index `0` is
    /// BOS, `1..=input_ids.len()` are the input tokens in order, and the
    /// last entry is EOS. Values are the normalized durations actually used
    /// for the alignment (BOS capped, EOS suppressed), in acoustic frames.
    pub fn forward_with_durations(
        &self,
        input_ids: &[i64],
        ref_s: &Tensor,
        speed: f32,
        device: &Device,
        mode: SynthesisMode,
    ) -> Result<(Tensor, Vec<i64>)> {
        self.forward_with_durations_cancelled(input_ids, ref_s, speed, device, mode, None)
    }

    /// Like [`Self::forward_with_durations`], returning a `cancelled`
    /// error between model stages when `cancel` is set, so a caller can
    /// stop a chunk that is already being spoken.
    #[allow(clippy::too_many_arguments)]
    pub fn forward_with_durations_cancelled(
        &self,
        input_ids: &[i64],
        ref_s: &Tensor,
        speed: f32,
        device: &Device,
        mode: SynthesisMode,
        cancel: Option<&AtomicBool>,
    ) -> Result<(Tensor, Vec<i64>)> {
        check_not_cancelled(cancel)?;
        // Pad with BOS=0 and EOS=0
        let mut padded = Vec::with_capacity(input_ids.len() + 2);
        padded.push(0i64);
        padded.extend_from_slice(input_ids);
        padded.push(0i64);

        let seq_len = padded.len();
        validate_context_length(seq_len, self.context_length)?;

        let input_ids_t = Tensor::new(&padded[..], device)?.unsqueeze(0)?; // [1, T]
        let input_lengths = Tensor::new(&[seq_len as i64][..], device)?; // [1]

        // Text mask: [1, T], true where position >= length (i.e., padding)
        // Python: mask = torch.gt(mask+1, lengths.unsqueeze(1))
        // For single-sequence inference with no padding, this is all false (0).
        // For single-sequence inference with no padding, mask is all false
        let mask_data: Vec<f32> = (0..seq_len)
            .map(|i| if i + 1 > seq_len { 1.0 } else { 0.0 })
            .collect();
        let text_mask = Tensor::new(&mask_data[..], device)?.unsqueeze(0)?; // [1, T]
        let text_mask = text_mask.gt(0.5)?; // [1, T] u8
        let text_mask_f = text_mask.to_dtype(ref_s.dtype())?;

        // BERT: attention_mask is 1=attend, 0=pad (inverse of text_mask)
        let attention_mask = (1.0 - &text_mask_f)?;

        // ALBERT forward
        let bert_dur = self
            .bert
            .forward(&input_ids_t.to_dtype(DType::U32)?, &attention_mask)?; // [1, T, hidden_size]
        check_not_cancelled(cancel)?;

        // bert_encoder: project hidden_size -> hidden_dim
        let d_en = self.bert_encoder.forward(&bert_dur)?; // [1, T, hidden_dim]
        let d_en = d_en.transpose(1, 2)?; // [1, hidden_dim, T]

        // Style split: ref_s[:, 128:] = prosody style, ref_s[:, :128] = acoustic style
        let s = ref_s.narrow(1, 128, 128)?; // [1, 128] prosody style

        // Duration encoder
        let d = self
            .predictor
            .text_encoder
            .forward(&d_en, &s, &input_lengths, &text_mask)?; // [1, T, hidden_dim]
        check_not_cancelled(cancel)?;

        // Duration LSTM: needs [1, T, hidden_dim + style_dim]
        let (b, t_dur, _) = d.dims3()?;
        let s_exp = s.unsqueeze(1)?.expand(&[b, t_dur, 128])?;
        let d_cat = Tensor::cat(&[&d, &s_exp], 2)?; // [1, T, hidden_dim + 128]
        let x = self.predictor.lstm.forward(&d_cat)?; // [1, T, hidden_dim]
        check_not_cancelled(cancel)?;

        // Duration projection
        let duration = self.predictor.duration_proj.forward(&x)?; // [1, T, max_dur]
        let duration = candle_nn::ops::sigmoid(&duration)?;
        let duration = duration.sum(2)?; // [1, T]
        let speed_t = Tensor::new(speed, device)?.to_dtype(duration.dtype())?;
        let duration = duration.broadcast_div(&speed_t)?;
        let pred_dur = duration.round()?.clamp(1.0f32, f32::MAX)?;

        // Build alignment matrix on GPU via repeat_interleave-style expansion.
        //
        // The alignment matrix is a [T, total_frames] binary matrix where each
        // token row has 1s in the frame columns it occupies. Instead of building
        // this with a CPU loop (which requires GPU→CPU→GPU round-trip), we:
        //   1. Download durations once (small: ~100 i64 values)
        //   2. Build per-row one-hot slices and concatenate on GPU
        //
        // For typical phoneme counts (50-150 tokens), the duration download is
        // ~400 bytes — negligible vs the old approach which also downloaded them.
        let pred_dur_vec: Vec<i64> = pred_dur
            .squeeze(0)?
            .to_dtype(DType::F32)?
            .to_vec1::<f32>()?
            .iter()
            .map(|&v| v.max(1.0) as i64)
            .collect();
        let pred_dur_vec = normalize_boundary_token_durations(pred_dur_vec);
        let total_frames: usize = pred_dur_vec.iter().sum::<i64>() as usize;

        // Repeat-interleave alignment with one index_select instead of a
        // dense [T, total_frames] binary matrix and two matmuls: frame f
        // takes the features of the token that owns it.
        let mut aln_indices: Vec<u32> = Vec::with_capacity(total_frames);
        for (token_idx, &dur) in pred_dur_vec.iter().enumerate() {
            if token_idx < seq_len && dur > 0 {
                aln_indices.extend(std::iter::repeat_n(token_idx as u32, dur as usize));
            }
        }
        let aln_idx = Tensor::from_vec(aln_indices, total_frames, device)?;

        // en: [1, hidden_dim, total_frames]
        let d_t = d.transpose(1, 2)?.contiguous()?;
        let en = d_t.index_select(&aln_idx, 2)?;

        check_not_cancelled(cancel)?;
        // F0 and N prediction
        let (f0_pred, n_pred) = self.predictor.f0_n_train(&en, &s)?;
        check_not_cancelled(cancel)?;

        // Text encoder
        let t_en = self.text_encoder.forward(
            &input_ids_t.to_dtype(DType::U32)?,
            &input_lengths,
            &text_mask,
        )?; // [1, hidden_dim, T]
        check_not_cancelled(cancel)?;

        // asr: [1, hidden_dim, total_frames]
        let asr = t_en.contiguous()?.index_select(&aln_idx, 2)?;

        // Decoder
        let s_acoustic = ref_s.narrow(1, 0, 128)?; // [1, 128]
        let audio = self.decoder.forward_with_mode_cancelled(
            &asr,
            &f0_pred,
            &n_pred,
            &s_acoustic,
            mode,
            cancel,
        )?;

        // audio: [1, 1, samples] -> [samples]
        Ok((audio.squeeze(0)?.squeeze(0)?, pred_dur_vec))
    }
}

fn validate_context_length(seq_len: usize, context_length: usize) -> Result<()> {
    if seq_len > context_length {
        return Err(Error::Msg(format!(
            "Input too long: {seq_len} > {context_length}"
        )));
    }
    Ok(())
}

const MAX_BOS_DURATION_FRAMES: i64 = 16;

fn normalize_boundary_token_durations(mut durations: Vec<i64>) -> Vec<i64> {
    // The Python reference keeps BOS/EOS durations in the alignment. Keeping a
    // bounded BOS duration gives the first real token enough onset context,
    // while suppressing EOS avoids long synthesized tails for short utterances.
    if let Some(first) = durations.first_mut() {
        *first = (*first).min(MAX_BOS_DURATION_FRAMES);
    }
    if durations.len() > 1 {
        let last_idx = durations.len() - 1;
        durations[last_idx] = 0;
    }
    durations
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_boundary_token_durations, validate_context_length, MAX_BOS_DURATION_FRAMES,
    };

    #[test]
    fn context_length_allows_equal_length() {
        assert!(validate_context_length(510, 510).is_ok());
    }

    #[test]
    fn context_length_rejects_overlong_input() {
        let err = validate_context_length(511, 510).unwrap_err();
        assert!(err.to_string().contains("Input too long: 511 > 510"));
    }

    #[test]
    fn boundary_duration_normalization_preserves_capped_bos_and_suppresses_eos() {
        let durations = normalize_boundary_token_durations(vec![4, 7, 9, 3]);
        assert_eq!(durations, vec![4, 7, 9, 0]);

        let capped = normalize_boundary_token_durations(vec![40, 7, 9, 3]);
        assert_eq!(capped, vec![MAX_BOS_DURATION_FRAMES, 7, 9, 0]);
    }

    /// Diagnostic for step s10: run each stage on CPU and Metal with the
    /// same input values (the CPU stage's output copied across) and print
    /// the largest output difference per stage. The first stage that
    /// diverges is where the Metal output leaves the CPU reference.
    #[test]
    #[ignore = "needs the downloaded Kokoro files and a Metal device"]
    #[cfg(target_os = "macos")]
    fn m107_s10_probe_cpu_vs_metal_stage_diffs() {
        use super::{KModel, SynthesisMode};
        use candle_core::{DType, Device, Module, Tensor};
        use candle_nn::VarBuilder;

        fn cmp(label: &str, cpu: &Tensor, metal: &Tensor) {
            let a = cpu
                .to_dtype(DType::F32)
                .and_then(|t| t.flatten_all())
                .and_then(|t| t.to_vec1::<f32>());
            let b = metal
                .to_dtype(DType::F32)
                .and_then(|t| t.flatten_all())
                .and_then(|t| t.to_vec1::<f32>());
            match (a, b) {
                (Ok(a), Ok(b)) => {
                    let mut max = 0.0f32;
                    let mut sum = 0.0f64;
                    for (x, y) in a.iter().zip(b.iter()) {
                        let d = (x - y).abs();
                        if d > max {
                            max = d;
                        }
                        sum += f64::from(d);
                    }
                    let mean = if a.is_empty() {
                        0.0
                    } else {
                        sum / a.len() as f64
                    };
                    println!("{label}: max {max:.6} mean {mean:.8} n {}", a.len());
                }
                (a, b) => println!("{label}: readback failed cpu={a:?} metal={b:?}"),
            }
        }

        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let config_text = std::fs::read_to_string(format!("{dir}/config.json")).expect("config");
        let config: super::super::config::ModelConfig =
            serde_json::from_str(&config_text).expect("parse config");
        let weights = std::fs::read(format!("{dir}/kokoro-v1_0.safetensors")).expect("weights");
        let cpu_dev = Device::Cpu;
        let metal_dev = Device::new_metal(0).expect("metal device");
        let cpu = KModel::load(
            &config,
            VarBuilder::from_buffered_safetensors(weights.clone(), DType::F32, &cpu_dev)
                .expect("cpu vb"),
        )
        .expect("load cpu model");
        let metal = KModel::load(
            &config,
            VarBuilder::from_buffered_safetensors(weights, DType::F32, &metal_dev)
                .expect("metal vb"),
        )
        .expect("load metal model");

        let seq = 49usize;
        let mut padded: Vec<i64> = vec![0];
        padded.extend((0..47).map(|i| ((i * 37) % 150 + 10) as i64));
        padded.push(0);
        assert_eq!(padded.len(), seq);
        let style_vals: Vec<f32> = (0..256)
            .map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5)
            .collect();

        let ids_cpu = Tensor::new(&padded[..], &cpu_dev)
            .and_then(|t| t.unsqueeze(0))
            .and_then(|t| t.to_dtype(DType::U32))
            .expect("ids cpu");
        let ids_metal = ids_cpu.to_device(&metal_dev).expect("ids copy");
        let attn_cpu = Tensor::ones((1, seq), DType::F32, &cpu_dev).expect("attn");
        let attn_metal = attn_cpu.to_device(&metal_dev).expect("attn copy");
        let mask_cpu = Tensor::zeros((1, seq), DType::U8, &cpu_dev).expect("mask");
        let mask_metal = mask_cpu.to_device(&metal_dev).expect("mask copy");
        let lengths_cpu = Tensor::new(&[seq as i64][..], &cpu_dev).expect("lengths");
        let lengths_metal = lengths_cpu.to_device(&metal_dev).expect("lengths copy");
        let ref_cpu = Tensor::from_vec(style_vals.clone(), (1, 256), &cpu_dev).expect("ref cpu");
        let ref_metal = ref_cpu.to_device(&metal_dev).expect("ref copy");
        let s_cpu = ref_cpu.narrow(1, 128, 128).expect("s cpu");
        let s_metal = s_cpu.to_device(&metal_dev).expect("s copy");

        // 1. ALBERT
        let bert_cpu = cpu.bert.forward(&ids_cpu, &attn_cpu).expect("bert cpu");
        let bert_metal = metal
            .bert
            .forward(&ids_metal, &attn_metal)
            .expect("bert metal");
        cmp("1_bert(same input)", &bert_cpu, &bert_metal);

        // 2. bert_encoder on the CPU BERT output copied to Metal
        let den_cpu = cpu
            .bert_encoder
            .forward(&bert_cpu)
            .expect("bert_encoder cpu");
        let den_metal = metal
            .bert_encoder
            .forward(&bert_cpu.to_device(&metal_dev).expect("copy"))
            .expect("bert_encoder metal");
        cmp("2_bert_encoder", &den_cpu, &den_metal);
        let den_metal_in = den_cpu
            .transpose(1, 2)
            .expect("transpose")
            .contiguous()
            .expect("contig");

        // 3. Duration encoder
        let d_cpu = cpu
            .predictor
            .text_encoder
            .forward(
                &den_cpu.transpose(1, 2).expect("t").contiguous().expect("c"),
                &s_cpu,
                &lengths_cpu,
                &mask_cpu,
            )
            .expect("duration encoder cpu");
        let d_metal = metal
            .predictor
            .text_encoder
            .forward(
                &den_metal_in.to_device(&metal_dev).expect("copy"),
                &s_metal,
                &lengths_metal,
                &mask_metal,
            )
            .expect("duration encoder metal");
        cmp("3_duration_encoder", &d_cpu, &d_metal);

        // 5. F0/N predictor on a fixed repeat-aligned input
        let idx_vals: Vec<u32> = (0..seq).flat_map(|t| [t as u32; 3]).collect();
        let total = idx_vals.len();
        let idx_cpu = Tensor::from_vec(idx_vals, total, &cpu_dev).expect("idx cpu");
        let en_cpu = d_cpu
            .transpose(1, 2)
            .expect("t")
            .contiguous()
            .expect("c")
            .index_select(&idx_cpu, 2)
            .expect("en");
        let en_metal = en_cpu.to_device(&metal_dev).expect("en copy");
        let (f0_cpu, n_cpu) = cpu.predictor.f0_n_train(&en_cpu, &s_cpu).expect("f0n cpu");
        let (f0_metal, n_metal) = metal
            .predictor
            .f0_n_train(&en_metal, &s_metal)
            .expect("f0n metal");
        cmp("5_f0", &f0_cpu, &f0_metal);
        cmp("5_n", &n_cpu, &n_metal);

        // 6. Text encoder
        let ten_cpu = cpu
            .text_encoder
            .forward(&ids_cpu, &lengths_cpu, &mask_cpu)
            .expect("text encoder cpu");
        let ten_metal = metal
            .text_encoder
            .forward(&ids_metal, &lengths_metal, &mask_metal)
            .expect("text encoder metal");
        cmp("6_text_encoder", &ten_cpu, &ten_metal);

        // 7. Decoder (includes the vocoder) on CPU outputs copied across
        let asr_cpu = ten_cpu
            .contiguous()
            .expect("c")
            .index_select(
                &Tensor::from_vec(
                    (0..seq).flat_map(|t| [t as u32; 3]).collect::<Vec<u32>>(),
                    total,
                    &cpu_dev,
                )
                .expect("idx2"),
                2,
            )
            .expect("asr");
        let s_ac_cpu = ref_cpu.narrow(1, 0, 128).expect("s ac");
        let audio_cpu = cpu
            .decoder
            .forward_with_mode(
                &asr_cpu,
                &f0_cpu,
                &n_cpu,
                &s_ac_cpu,
                SynthesisMode::Deterministic,
            )
            .expect("decoder cpu");
        let audio_metal = metal
            .decoder
            .forward_with_mode(
                &asr_cpu.to_device(&metal_dev).expect("asr copy"),
                &f0_cpu.to_device(&metal_dev).expect("f0 copy"),
                &n_cpu.to_device(&metal_dev).expect("n copy"),
                &s_ac_cpu.to_device(&metal_dev).expect("sac copy"),
                SynthesisMode::Deterministic,
            )
            .expect("decoder metal");
        cmp("7_decoder", &audio_cpu, &audio_metal);

        // Parallel trajectory inside the decoder with the same real inputs.
        match cpu.decoder.parallel_stage_diffs(
            &metal.decoder,
            &metal_dev,
            &asr_cpu,
            &f0_cpu,
            &n_cpu,
            &s_ac_cpu,
        ) {
            Ok(diffs) => {
                for (label, max, mean) in diffs {
                    println!("par {label}: max {max:.6} mean {mean:.8}");
                }
            }
            Err(e) => println!("par: failed: {e}"),
        }
        println!("done");
    }

    #[test]
    fn boundary_duration_normalization_caps_single_boundary_duration() {
        assert_eq!(normalize_boundary_token_durations(vec![2]), vec![2]);
        assert_eq!(
            normalize_boundary_token_durations(vec![40]),
            vec![MAX_BOS_DURATION_FRAMES]
        );
        assert_eq!(
            normalize_boundary_token_durations(Vec::new()),
            Vec::<i64>::new()
        );
    }
}
