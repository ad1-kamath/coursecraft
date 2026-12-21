//! Parakeet TDT 0.6B v2 on candle: the model configuration, the
//! FastConformer audio encoder (NeMo 128-mel frontend integration,
//! 8x depthwise-separable subsampling, relative positional
//! attention), the LSTM prediction network and joint network, the
//! greedy TDT decoder with native frame-accurate word timestamps,
//! and SentencePiece word grouping behind [`ParakeetTranscriber`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::Device;

use crate::TranscribeError;
use crate::device::strict_device;
use crate::qlinear::QuantizedWeights;
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};

pub mod config;
pub mod decoder;
pub mod encoder;
pub mod tokenizer;

pub use config::ParakeetConfig;
pub use decoder::{JointNet, PredictionNet, decode_encoder_output};
pub use encoder::FastConformerEncoder;
pub use tokenizer::{ParakeetVocab, tokens_to_words};

use config::MAX_CONFIG_BYTES;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn weight_err(e: impl std::fmt::Display) -> TranscribeError {
    model_err(format!("The Parakeet weights do not match the config: {e}"))
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TranscribeError> {
    if cancel.load(Ordering::Relaxed) {
        Err(TranscribeError::Cancelled)
    } else {
        Ok(())
    }
}

/// Milliseconds per encoder frame for `config` (80 ms for the
/// published model), falling back to 80 for a degenerate config.
fn frame_ms(config: &ParakeetConfig) -> u64 {
    let ms = config.encoder_frame_ms();
    if ms.is_finite() && ms > 0.0 {
        ms.round() as u64
    } else {
        80
    }
}

/// A loaded Parakeet TDT 0.6B v2 model: FastConformer encoder,
/// LSTM prediction network, joint network and SentencePiece
/// vocabulary.
pub struct ParakeetTranscriber {
    encoder: FastConformerEncoder,
    pred_net: PredictionNet,
    joint: JointNet,
    vocab: ParakeetVocab,
    config: ParakeetConfig,
}

impl ParakeetTranscriber {
    /// Loads the model from `model_dir` (`config.json`,
    /// `model.safetensors` or a sharded set, and a tokenizer
    /// vocabulary file) with safe loading.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the files are missing,
    /// damaged, or do not match the config.
    pub fn load(model_dir: &Path, use_metal: bool) -> Result<Self, TranscribeError> {
        let dir = model_dir.to_path_buf();
        let loaded =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load_inner(&dir, use_metal)));
        match loaded {
            Ok(result) => result,
            Err(_) => Err(model_err(
                "The Parakeet model files could not be read.".to_owned(),
            )),
        }
    }

    /// Builds the transcriber from already-loaded tensors (the root
    /// `VarBuilder`; the `encoder.` / `decoder.` / `joint.` prefixes
    /// are applied by the parts) and an already-loaded vocabulary.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the config is invalid or the
    /// tensors are missing or do not match it.
    pub fn new(
        vb: &candle_nn::VarBuilder,
        config: &ParakeetConfig,
        vocab: ParakeetVocab,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        Self::new_with_quantized(vb, &QuantizedWeights::default(), config, vocab, device)
    }

    /// [`Self::new`] with Q8_0 encoder/joint linears from a streamed
    /// CPU load. The LSTM prediction net stays dense: its `Wx`/`Wh`
    /// weights are not `.weight` tensors, so the streaming loader
    /// never quantizes them.
    pub(crate) fn new_with_quantized(
        vb: &candle_nn::VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
        vocab: ParakeetVocab,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        if vocab.is_empty() || vocab.len() != config.vocab_size {
            return Err(model_err(format!(
                "The Parakeet tokenizer vocabulary has {} pieces, expected {}.",
                vocab.len(),
                config.vocab_size
            )));
        }
        vocab.validate_pieces()?;
        Ok(Self {
            encoder: FastConformerEncoder::new_with_quantized(vb, quantized, config, device)?,
            pred_net: PredictionNet::load(vb, config)?,
            joint: JointNet::load_with_quantized(vb, quantized, config)?,
            vocab,
            config: config.clone(),
        })
    }

    /// The config this model was built from.
    #[must_use]
    pub fn config(&self) -> &ParakeetConfig {
        &self.config
    }
}

fn load_inner(model_dir: &Path, use_metal: bool) -> Result<ParakeetTranscriber, TranscribeError> {
    let config_text =
        String::from_utf8(read_model_json(model_dir, "config.json", MAX_CONFIG_BYTES)?)
            .map_err(weight_err)?;
    let config = ParakeetConfig::parse(&config_text)?;
    let vocab = ParakeetVocab::load(model_dir, config.vocab_size)?;
    let device = strict_device(use_metal)?;
    // One streamed load shared by encoder, prediction net and joint
    // net (the 2.5 GB checkpoint is never read twice), bounded by this
    // model's own registered resident size. The compute dtype is
    // F16 on Metal and F32 on the CPU (step s8), so the encoder and
    // the TDT decoder run on the same device and dtype.
    let dtype = encoder::parakeet_compute_dtype(&device);
    let options = options_for_model(crate::ModelId::ParakeetTdt06bV2, dtype, &device);
    let (vb, quantized) = load_registered_weights_with_options(
        crate::ModelId::ParakeetTdt06bV2,
        model_dir,
        options,
        &device,
    )?
    .into_parts(dtype, &device)?;
    ParakeetTranscriber::new_with_quantized(
        &vb,
        &QuantizedWeights::new(quantized),
        &config,
        vocab,
        device,
    )
}

impl crate::Transcriber for ParakeetTranscriber {
    fn model_id(&self) -> crate::ModelId {
        crate::ModelId::ParakeetTdt06bV2
    }

    fn transcribe_chunk(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<coursecraft_course::TranscriptWord>, TranscribeError> {
        check_cancel(cancel)?;
        if samples_16k.is_empty() || crate::audio::is_silence(samples_16k) {
            check_cancel(cancel)?;
            return Ok(Vec::new());
        }
        // The encoder builds the NeMo-style mel spectrogram itself
        // (10 ms frames) and checks cancellation per block.
        let encoded = self.encoder.encode(samples_16k, cancel)?;
        check_cancel(cancel)?;
        let tokens = decode_encoder_output(
            &encoded,
            &self.pred_net,
            &self.joint,
            &self.config.durations,
            self.config.vocab_size,
            cancel,
        )?;
        check_cancel(cancel)?;
        let max_ms = crate::duration_ms(samples_16k);
        Ok(tokens_to_words(
            &tokens,
            &self.vocab,
            frame_ms(&self.config),
            max_ms,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    use safetensors::tensor::{Dtype, TensorView};

    use super::ParakeetTranscriber;
    use crate::{ModelId, TranscribeError, Transcriber, load_transcriber};

    // Tiny synthetic dimensions: 8 mel bins, 4 subsampling channels,
    // d_model 8, one encoder layer with 2 heads, kernel 3, a 2-layer
    // LSTM prediction net (hidden 8), joint hidden 8, vocab 8.
    const N_MELS: usize = 8;
    const SUB: usize = 4;
    const D: usize = 8;
    const HEADS: usize = 2;
    const KERNEL: usize = 3;
    const FF: usize = 16;
    const PRED: usize = 8;
    const JOINT: usize = 8;
    const VOCAB: usize = 8;
    const DURATIONS: usize = 5;

    struct Lcg(u64);

    impl Lcg {
        fn next_f32(&mut self, scale: f32) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695000888963407);
            let unit = ((self.0 >> 32) as u32) as f32 / u32::MAX as f32;
            (unit * 2.0 - 1.0) * scale
        }

        fn vec(&mut self, n: usize, scale: f32) -> Vec<f32> {
            (0..n).map(|_| self.next_f32(scale)).collect()
        }
    }

    fn tiny_config_json() -> serde_json::Value {
        serde_json::json!({
            "sample_rate": 16000, "n_mels": N_MELS, "n_fft": 512,
            "win_length": 400, "hop_length": 160, "preemph": 0.97,
            "d_model": D, "n_layers": 1, "n_heads": HEADS,
            "ff_expansion_factor": 2, "conv_kernel_size": KERNEL,
            "subsampling_factor": 8, "subsampling_conv_channels": SUB,
            "xscaling": false, "pred_hidden": PRED, "pred_layers": 2,
            "joint_hidden": JOINT, "vocab_size": VOCAB,
            "durations": [0, 1, 2, 3, 4],
        })
    }

    fn tiny_vocab_text() -> String {
        "▁Hel\nlo\n▁wor\nld\n▁a\ngain\n<unk>\n▁test\n".to_owned()
    }

    fn parakeet_temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cc-parakeet-t4b-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    /// Writes a tiny complete synthetic Parakeet TDT model folder:
    /// encoder (MLX channels-last convolution layout), 2-layer LSTM
    /// prediction net, joint net, config and `vocab.txt`. `omit`
    /// skips one tensor name; `write_vocab` controls `vocab.txt`.
    fn write_synthetic_parakeet(dir: &std::path::Path, omit: Option<&str>, write_vocab: bool) {
        std::fs::create_dir_all(dir).expect("dir");
        std::fs::write(
            dir.join("config.json"),
            serde_json::to_string(&tiny_config_json()).expect("config json"),
        )
        .expect("write config");
        if write_vocab {
            std::fs::write(dir.join("vocab.txt"), tiny_vocab_text()).expect("write vocab");
        }

        let mut rng = Lcg(0x2545_F491_4F6C_DD1D);
        let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
        let put = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
                   name: &str,
                   shape: Vec<usize>,
                   data: Vec<f32>| {
            if omit != Some(name) {
                let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
                tensors.push((name.to_owned(), shape, bytes));
            }
        };
        let rand = |rng: &mut Lcg, shape: Vec<usize>| {
            let n: usize = shape.iter().product();
            let values = rng.vec(n, 0.08);
            (shape, values)
        };

        // Subsampling (MLX OHWI layout: [out, kH, kW, in]).
        for (suffix, shape) in [
            ("0", vec![SUB, 3, 3, 1]),
            ("2", vec![SUB, 3, 3, 1]),
            ("3", vec![SUB, 1, 1, SUB]),
            ("5", vec![SUB, 3, 3, 1]),
            ("6", vec![SUB, 1, 1, SUB]),
        ] {
            let (s, v) = rand(&mut rng, shape);
            put(
                &mut tensors,
                &format!("encoder.pre_encode.conv.{suffix}.weight"),
                s,
                v,
            );
            put(
                &mut tensors,
                &format!("encoder.pre_encode.conv.{suffix}.bias"),
                vec![SUB],
                rng.vec(SUB, 0.01),
            );
        }
        let freq_out = 1usize; // 8 -> 4 -> 2 -> 1
        let (s, v) = rand(&mut rng, vec![D, SUB * freq_out]);
        put(&mut tensors, "encoder.pre_encode.out.weight", s, v);
        put(
            &mut tensors,
            "encoder.pre_encode.out.bias",
            vec![D],
            rng.vec(D, 0.01),
        );

        // The single FastConformer layer.
        let base = "encoder.layers.0";
        for norm in [
            "norm_feed_forward1",
            "norm_self_att",
            "norm_conv",
            "norm_feed_forward2",
            "norm_out",
        ] {
            put(
                &mut tensors,
                &format!("{base}.{norm}.weight"),
                vec![D],
                vec![1.0f32; D],
            );
            put(
                &mut tensors,
                &format!("{base}.{norm}.bias"),
                vec![D],
                vec![0.0f32; D],
            );
        }
        for ff in ["feed_forward1", "feed_forward2"] {
            let (s, v) = rand(&mut rng, vec![FF, D]);
            put(&mut tensors, &format!("{base}.{ff}.linear1.weight"), s, v);
            let (s, v) = rand(&mut rng, vec![D, FF]);
            put(&mut tensors, &format!("{base}.{ff}.linear2.weight"), s, v);
        }
        for proj in [
            "linear_q",
            "linear_k",
            "linear_v",
            "linear_pos",
            "linear_out",
        ] {
            let (s, v) = rand(&mut rng, vec![D, D]);
            put(
                &mut tensors,
                &format!("{base}.self_attn.{proj}.weight"),
                s,
                v,
            );
        }
        for bias in ["pos_bias_u", "pos_bias_v"] {
            let (s, v) = rand(&mut rng, vec![HEADS, D / HEADS]);
            put(&mut tensors, &format!("{base}.self_attn.{bias}"), s, v);
        }
        // Conformer convolution (MLX OKI layout: [out, k, in]).
        let (s, v) = rand(&mut rng, vec![2 * D, 1, D]);
        put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv1.weight"),
            s,
            v,
        );
        let (s, v) = rand(&mut rng, vec![D, KERNEL, 1]);
        put(
            &mut tensors,
            &format!("{base}.conv.depthwise_conv.weight"),
            s,
            v,
        );
        let (s, v) = rand(&mut rng, vec![D, 1, D]);
        put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv2.weight"),
            s,
            v,
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.weight"),
            vec![D],
            vec![1.0f32; D],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.bias"),
            vec![D],
            vec![0.0f32; D],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.running_mean"),
            vec![D],
            vec![0.0f32; D],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.running_var"),
            vec![D],
            vec![1.0f32; D],
        );

        // Prediction network: embedding (vocab + blank) and two
        // fused-bias LSTM layers (MLX Wx/Wh layout).
        let (s, v) = rand(&mut rng, vec![VOCAB + 1, PRED]);
        put(&mut tensors, "decoder.prediction.embed.weight", s, v);
        for layer in 0..2 {
            let lstm_base = format!("decoder.prediction.dec_rnn.lstm.{layer}");
            let (s, v) = rand(&mut rng, vec![4 * PRED, PRED]);
            put(&mut tensors, &format!("{lstm_base}.Wx"), s, v);
            let (s, v) = rand(&mut rng, vec![4 * PRED, PRED]);
            put(&mut tensors, &format!("{lstm_base}.Wh"), s, v);
            put(
                &mut tensors,
                &format!("{lstm_base}.bias"),
                vec![4 * PRED],
                rng.vec(4 * PRED, 0.01),
            );
        }

        // Joint network: encoder/prediction projections and the
        // output linear at joint_net.2.
        let (s, v) = rand(&mut rng, vec![JOINT, D]);
        put(&mut tensors, "joint.enc.weight", s, v);
        put(
            &mut tensors,
            "joint.enc.bias",
            vec![JOINT],
            rng.vec(JOINT, 0.01),
        );
        let (s, v) = rand(&mut rng, vec![JOINT, PRED]);
        put(&mut tensors, "joint.pred.weight", s, v);
        put(
            &mut tensors,
            "joint.pred.bias",
            vec![JOINT],
            rng.vec(JOINT, 0.01),
        );
        let out_dim = VOCAB + 1 + DURATIONS;
        put(
            &mut tensors,
            "joint.joint_net.2.weight",
            vec![out_dim, JOINT],
            vec![0.0; out_dim * JOINT],
        );
        let mut bias = vec![0.0; out_dim];
        bias[7] = 4.0; // ▁test
        bias[VOCAB + 1 + 4] = 4.0; // four frames
        put(&mut tensors, "joint.joint_net.2.bias", vec![out_dim], bias);

        let views: Vec<(String, TensorView<'_>)> = tensors
            .iter()
            .map(|(name, shape, bytes)| {
                (
                    name.clone(),
                    TensorView::new(Dtype::F32, shape.clone(), bytes).expect("tensor view"),
                )
            })
            .collect();
        let encoded = safetensors::serialize(views, None).expect("serialize safetensors");
        std::fs::write(dir.join("model.safetensors"), encoded).expect("write weights");
    }

    fn sine_samples(seconds: f32) -> Vec<f32> {
        let n = (seconds * 16_000.0) as usize;
        (0..n).map(|i| (i as f32 * 0.05).sin() * 0.3).collect()
    }

    #[test]
    fn m101_t4b_published_vocabulary_pair_loads_through_registry() {
        let dir = parakeet_temp_dir("published");
        write_synthetic_parakeet(&dir, None, false);
        std::fs::write(dir.join("vocab.txt"), "t\nth\na\n##in\nthe\n##s\ntest\n").expect("plain");
        std::fs::write(
            dir.join("tokenizer.vocab"),
            "<unk>\t0\n▁t\t-0\n▁th\t-1\n▁a\t-2\nin\t-3\n▁the\t-4\ns\t-5\n▁test\t-6\n",
        )
        .expect("scored");
        load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false).expect("registry load");
        let vocab = super::ParakeetVocab::load(&dir, VOCAB).expect("vocab");
        assert_eq!(vocab.piece(0), Some("<unk>"));
        assert_eq!(vocab.piece(1), Some("▁t"));
        assert_eq!(vocab.piece(4), Some("in"));
        let tokens = [0, 1, 4, 3].map(|id| super::decoder::EmittedToken {
            id,
            start_frame: 0,
            dur_frames: 1,
            confidence: 1.0,
        });
        let words = super::tokens_to_words(&tokens, &vocab, 80, 1000);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "tin");
        assert_eq!(words[1].text, "a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4b_parakeet_full_synthetic_load_run_and_cancel() {
        let dir = parakeet_temp_dir("full");
        write_synthetic_parakeet(&dir, None, true);

        let transcriber = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false)
            .expect("synthetic Parakeet loads through the registry");
        assert_eq!(transcriber.model_id(), ModelId::ParakeetTdt06bV2);

        let no_cancel = AtomicBool::new(false);
        let words = transcriber
            .transcribe_chunk(&sine_samples(1.0), &no_cancel)
            .expect("synthetic audio runs end to end");
        assert_eq!(words.len(), 4, "{words:?}");
        let expected = 4.0_f32.exp() / (4.0_f32.exp() + VOCAB as f32);
        for (word, start) in words.iter().zip([0, 320, 640, 960]) {
            assert_eq!(word.text, "test");
            assert_eq!(word.start_ms, start);
            assert_eq!(word.end_ms, (start + 320).min(1000));
            assert!((word.confidence.expect("confidence") - expected).abs() < 1e-6);
        }

        // Silence short-circuits to no words.
        let silence = transcriber
            .transcribe_chunk(&vec![0.0f32; 16_000], &no_cancel)
            .expect("silence runs");
        assert!(silence.is_empty(), "{silence:?}");
        let empty = transcriber
            .transcribe_chunk(&[], &no_cancel)
            .expect("empty input runs");
        assert!(empty.is_empty());

        // A pre-set cancel flag aborts cleanly.
        let cancelled = transcriber.transcribe_chunk(&sine_samples(1.0), &AtomicBool::new(true));
        assert!(
            matches!(cancelled, Err(TranscribeError::Cancelled)),
            "{cancelled:?}"
        );

        // The typed loader agrees with the registry path.
        let typed = ParakeetTranscriber::load(&dir, false).expect("typed load");
        assert_eq!(typed.config().vocab_size, VOCAB);
        assert_eq!(typed.config().encoder_frame_ms(), 80.0);
        let typed_words = typed
            .transcribe_chunk(&sine_samples(0.5), &no_cancel)
            .expect("typed run");
        let repeat_words = transcriber
            .transcribe_chunk(&sine_samples(0.5), &no_cancel)
            .expect("repeat run");
        assert_eq!(typed_words.len(), 2);
        assert_eq!(typed_words, repeat_words);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4b_parakeet_damaged_weights_return_model_error() {
        // Missing joint output tensor.
        let dir = parakeet_temp_dir("damaged-joint");
        write_synthetic_parakeet(&dir, Some("joint.joint_net.2.weight"), true);
        let missing_joint = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
        assert!(matches!(&missing_joint, Err(TranscribeError::Model(_))));
        let _ = std::fs::remove_dir_all(&dir);

        // Missing prediction-network embedding.
        let dir = parakeet_temp_dir("damaged-pred");
        write_synthetic_parakeet(&dir, Some("decoder.prediction.embed.weight"), true);
        let missing_pred = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
        assert!(matches!(&missing_pred, Err(TranscribeError::Model(_))));
        let _ = std::fs::remove_dir_all(&dir);

        // Missing tokenizer vocabulary altogether.
        let dir = parakeet_temp_dir("damaged-vocab");
        write_synthetic_parakeet(&dir, None, false);
        let missing_vocab = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
        assert!(matches!(&missing_vocab, Err(TranscribeError::Model(_))));
        let _ = std::fs::remove_dir_all(&dir);

        // Corrupted safetensors payload.
        let dir = parakeet_temp_dir("damaged-bytes");
        write_synthetic_parakeet(&dir, None, true);
        std::fs::write(
            dir.join("model.safetensors"),
            b"not a safetensors file at all",
        )
        .expect("corrupt weights");
        let corrupted = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
        assert!(matches!(&corrupted, Err(TranscribeError::Model(_))));
        let _ = std::fs::remove_dir_all(&dir);

        // A folder with nothing in it.
        let dir = parakeet_temp_dir("damaged-empty");
        let empty = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
        assert!(matches!(&empty, Err(TranscribeError::Model(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "needs downloaded Parakeet TDT 0.6B v2 in COURSECRAFT_PARAKEET_DIR"]
    fn m101_t4b_parakeet_real_model_transcribes() {
        let dir = PathBuf::from(std::env::var_os("COURSECRAFT_PARAKEET_DIR").expect("model dir"));
        let sample = std::env::var_os("COURSECRAFT_PARAKEET_WAV")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("../../samples/A/spliced.wav"));
        let bytes = std::fs::read(sample).expect("set COURSECRAFT_PARAKEET_WAV to t0 sample A");
        let audio = crate::audio::decode_to_16k_mono(&bytes, Some("wav")).expect("speech");
        let transcriber =
            load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false).expect("real model loads");
        let words = transcriber
            .transcribe_chunk(&audio, &AtomicBool::new(false))
            .expect("real model runs");
        assert!(
            words.iter().any(|w| w.text.eq_ignore_ascii_case("welcome")),
            "{words:?}"
        );
        for word in &words {
            assert!(word.start_ms <= word.end_ms, "{word:?}");
            assert!(word.end_ms <= crate::duration_ms(&audio), "{word:?}");
            assert!((0.0..=1.0).contains(&word.confidence.expect("confidence")));
        }
    }
}
