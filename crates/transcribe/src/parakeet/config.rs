//! Parsing and validation of the Parakeet TDT 0.6B v2 `config.json`
//! (dimensions measured in the t0 spike:
//! `docs/testing/m101-t0-transcription-findings.md`).
//!
//! The published file may nest the sizes under encoder / decoder /
//! preprocessor sections or spell a few of them differently; this parser
//! accepts the verified spellings and flat root keys, fills every missing
//! field with the verified Parakeet values, and validates every dimension
//! before any tensor is allocated. A hostile or damaged config produces a
//! plain [`TranscribeError::Model`], never a panic or a giant allocation.
//! The frontend is the verified NeMo one (512-point FFTs of 400-sample
//! windows every 160 samples at 16 kHz, 128 mel bins, pre-emphasis 0.97),
//! so other frontend sizes are rejected instead of being silently
//! approximated by the fixed-size mel code in `crate::mel`.

use serde_json::Value;

use crate::TranscribeError;

/// Upper bound on a `config.json` we will read.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

fn model_err(msg: &str) -> TranscribeError {
    TranscribeError::Model(format!("Invalid Parakeet config: {msg}"))
}

/// The dimensions of Parakeet TDT 0.6B v2 (encoder used here; the
/// decoder/joint sizes are validated here and consumed by the TDT
/// decoder step).
#[derive(Debug, Clone, PartialEq)]
pub struct ParakeetConfig {
    /// Audio sample rate the frontend expects (16 000).
    pub sample_rate: u32,
    /// Mel bins of the audio frontend (128).
    pub n_mels: usize,
    /// FFT size of the audio frontend (512).
    pub n_fft: usize,
    /// Window length in samples (400 = 25 ms at 16 kHz).
    pub win_length: usize,
    /// Hop between mel frames in samples (160 = 10 ms).
    pub hop_length: usize,
    /// Pre-emphasis coefficient of the frontend (0.97).
    pub preemph: f64,
    /// Encoder hidden size (1024).
    pub d_model: usize,
    /// FastConformer encoder layers (24).
    pub n_layers: usize,
    /// Encoder attention heads (8).
    pub n_heads: usize,
    /// Feed-forward expansion factor over `d_model` (4, so 4096 wide).
    pub ff_expansion_factor: usize,
    /// Depthwise convolution kernel size of the conformer module (9).
    pub conv_kernel_size: usize,
    /// Mel subsampling factor of `DwStridingSubsampling` (8, three
    /// stride-2 stages, so 80 ms encoder frames).
    pub subsampling_factor: usize,
    /// Channels after subsampling (256).
    pub subsampling_conv_channels: usize,
    /// Scale the subsampling projection by `sqrt(d_model)` before the
    /// encoder blocks (false in the published model).
    pub xscaling: bool,
    /// LSTM prediction-network hidden size (640).
    pub pred_hidden: usize,
    /// LSTM prediction-network layers (2).
    pub pred_layers: usize,
    /// Joint-network hidden size (640).
    pub joint_hidden: usize,
    /// SentencePiece vocabulary size (1024, excluding the blank token).
    pub vocab_size: usize,
    /// TDT duration symbols (`[0, 1, 2, 3, 4]` encoder frames).
    pub durations: Vec<u32>,
}

impl Default for ParakeetConfig {
    fn default() -> Self {
        Self::standard()
    }
}

impl ParakeetConfig {
    /// The verified Parakeet TDT 0.6B v2 dimensions.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            sample_rate: 16_000,
            n_mels: 128,
            n_fft: 512,
            win_length: 400,
            hop_length: 160,
            preemph: 0.97,
            d_model: 1024,
            n_layers: 24,
            n_heads: 8,
            ff_expansion_factor: 4,
            conv_kernel_size: 9,
            subsampling_factor: 8,
            subsampling_conv_channels: 256,
            xscaling: false,
            pred_hidden: 640,
            pred_layers: 2,
            joint_hidden: 640,
            vocab_size: 1024,
            durations: vec![0, 1, 2, 3, 4],
        }
    }

    /// Per-head encoder dimension (`d_model / n_heads`, 128 in the
    /// published model); zero for an invalid (zero-head) config.
    #[must_use]
    pub fn head_dim(&self) -> usize {
        self.d_model.checked_div(self.n_heads).unwrap_or(0)
    }

    /// Feed-forward width (`d_model * ff_expansion_factor`, 4096 in the
    /// published model); zero when the sizes overflow.
    #[must_use]
    pub fn ff_dim(&self) -> usize {
        self.d_model
            .checked_mul(self.ff_expansion_factor)
            .unwrap_or(0)
    }

    /// Frequency bins left after the stride-2 subsampling stages
    /// (16 for 128 mel bins at factor 8, counting each stage's
    /// `ceil(bins / 2)` output).
    #[must_use]
    pub fn subsampled_freq(&self) -> usize {
        let mut freq = self.n_mels;
        let mut factor = self.subsampling_factor.max(1);
        let mut stages = 0usize;
        while factor > 1 {
            factor >>= 1;
            stages += 1;
            if stages > 16 {
                break;
            }
        }
        for _ in 0..stages {
            freq = freq.div_ceil(2);
        }
        freq
    }

    /// Input width of the encoder pre-encode projection: subsampling
    /// channels times the remaining frequency bins (256 x 16 = 4096 in
    /// the published model); zero when the sizes overflow.
    #[must_use]
    pub fn pre_encode_in_features(&self) -> usize {
        self.subsampling_conv_channels
            .checked_mul(self.subsampled_freq())
            .unwrap_or(0)
    }

    /// Milliseconds per encoder frame (80 ms for the published model:
    /// 10 ms mel hop times the factor-8 subsampling).
    #[must_use]
    pub fn encoder_frame_ms(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.subsampling_factor as f64 * self.hop_length as f64 * 1000.0
            / f64::from(self.sample_rate)
    }

    /// Checks every dimension for sanity before any allocation.
    pub fn validate(&self) -> Result<(), TranscribeError> {
        if self.sample_rate != 16_000 {
            return Err(model_err("sample_rate must be 16000"));
        }
        if self.n_mels == 0 || self.n_mels > 256 || !self.n_mels.is_multiple_of(8) {
            return Err(model_err("n_mels is out of range"));
        }
        if self.n_fft != 512 {
            return Err(model_err("n_fft must be 512"));
        }
        if self.win_length != 400 {
            return Err(model_err("win_length must be 400"));
        }
        if self.hop_length != 160 {
            return Err(model_err("hop_length must be 160"));
        }
        if !self.preemph.is_finite() || self.preemph != 0.97 {
            return Err(model_err("preemph must be 0.97"));
        }
        if self.d_model == 0 || self.d_model > 8192 {
            return Err(model_err("d_model is out of range"));
        }
        if self.n_heads == 0 || self.n_heads > 128 {
            return Err(model_err("n_heads is out of range"));
        }
        if !self.d_model.is_multiple_of(self.n_heads) {
            return Err(model_err("n_heads does not divide d_model"));
        }
        let head_dim = self.head_dim();
        if head_dim == 0 || head_dim > 512 {
            return Err(model_err("the encoder head dimension is out of range"));
        }
        if self.n_layers == 0 || self.n_layers > 128 {
            return Err(model_err("n_layers is out of range"));
        }
        if self.ff_expansion_factor == 0 || self.ff_expansion_factor > 16 {
            return Err(model_err("ff_expansion_factor is out of range"));
        }
        if self.ff_dim() == 0 || self.ff_dim() > 65536 {
            return Err(model_err("the feed-forward width is out of range"));
        }
        if !(3..=31).contains(&self.conv_kernel_size) || self.conv_kernel_size.is_multiple_of(2) {
            return Err(model_err("conv_kernel_size must be odd and in 3..=31"));
        }
        if !self.subsampling_factor.is_power_of_two() || self.subsampling_factor > 64 {
            return Err(model_err("subsampling_factor must be a power of two"));
        }
        if self.subsampling_factor != 8 {
            return Err(model_err(
                "subsampling_factor must be 8 (three stride-2 stages)",
            ));
        }
        if self.subsampling_conv_channels == 0 || self.subsampling_conv_channels > 2048 {
            return Err(model_err("subsampling_conv_channels is out of range"));
        }
        if self.pre_encode_in_features() == 0 || self.pre_encode_in_features() > 65_536 {
            return Err(model_err("the subsampled feature width is out of range"));
        }
        if self.pred_hidden == 0 || self.pred_hidden > 8192 {
            return Err(model_err("pred_hidden is out of range"));
        }
        if self.pred_layers == 0 || self.pred_layers > 16 {
            return Err(model_err("pred_layers is out of range"));
        }
        if self.joint_hidden == 0 || self.joint_hidden > 8192 {
            return Err(model_err("joint_hidden is out of range"));
        }
        if self.vocab_size == 0 || self.vocab_size > 1_000_000 {
            return Err(model_err("vocab_size is out of range"));
        }
        if self.durations.is_empty() || self.durations.len() > 64 {
            return Err(model_err("durations is out of range"));
        }
        if self.durations.windows(2).any(|pair| pair[1] <= pair[0]) {
            return Err(model_err("durations must strictly increase"));
        }
        if self.durations.iter().any(|duration| *duration > 4096) {
            return Err(model_err("a duration is out of range"));
        }
        Ok(())
    }

    /// Parses `text` (the contents of `config.json`) and validates it.
    /// Missing fields take the verified Parakeet values.
    pub fn parse(text: &str) -> Result<Self, TranscribeError> {
        let root: Value = serde_json::from_str(text)
            .map_err(|e| model_err(&format!("config.json is not valid JSON ({e})")))?;
        if !root.is_object() {
            return Err(model_err("config.json must be a JSON object"));
        }
        let encoder = section(
            &root,
            &["encoder_config", "encoder", "audio_encoder_config"],
        )?;
        let audio = section(&root, &["audio_config", "frontend_config"])?;
        let preproc = section(
            &root,
            &[
                "preprocessor_config",
                "preprocessor",
                "audio_to_mel_spectrogram_preprocessor",
                "feature_extractor_config",
                "processor_config",
            ],
        )?;
        let encoder_preproc = match encoder {
            Some(enc) => section(enc, &["preprocessor"])?,
            None => None,
        };
        let decoder = section(&root, &["decoder_config", "decoder", "text_config"])?;
        let joint = section(&root, &["joint_config", "joint"])?;
        let prednet = match decoder {
            Some(dec) => section(dec, &["prednet"])?,
            None => None,
        };
        let jointnet = match joint {
            Some(jnt) => section(jnt, &["jointnet"])?,
            None => None,
        };
        let defaults = section(&root, &["model_defaults"])?;
        let decoding = section(&root, &["decoding"])?;
        let prediction = section(
            &root,
            &["prediction_config", "prediction_net_config", "pred_config"],
        )?;

        let front_secs: Vec<&Value> = [preproc, encoder_preproc, audio, encoder, Some(&root)]
            .into_iter()
            .flatten()
            .collect();
        let enc_secs: Vec<&Value> = [encoder, audio, defaults, jointnet, Some(&root)]
            .into_iter()
            .flatten()
            .collect();
        let dec_secs: Vec<&Value> = [
            prednet,
            prediction,
            decoder,
            jointnet,
            joint,
            decoding,
            defaults,
            Some(&root),
        ]
        .into_iter()
        .flatten()
        .collect();

        let d_model = get_usize(&enc_secs, D_MODEL, 1024)?;
        let ff_factor = match get_optional_usize(&enc_secs, FF_EXPANSION)? {
            Some(factor) => factor,
            None => match get_optional_usize(&enc_secs, FF_DIM)? {
                // `d_model` is validated below; 0 divides nothing.
                Some(dim) => {
                    if d_model == 0 || !dim.is_multiple_of(d_model) {
                        return Err(model_err("the feed-forward width is out of range"));
                    }
                    dim / d_model
                }
                None => 4,
            },
        };
        let duration_count = get_optional_usize(&dec_secs, NUM_EXTRA)?;
        if duration_count.is_some_and(|count| !(1..=64).contains(&count)) {
            return Err(model_err("the duration count is out of range"));
        }
        let durations = get_durations(&dec_secs)?
            .unwrap_or_else(|| (0..duration_count.unwrap_or(5) as u32).collect());
        if duration_count.is_some_and(|count| count != durations.len()) {
            return Err(model_err("the duration count does not match durations"));
        }
        let sample_rate = get_u32(&front_secs, SAMPLE_RATE, 16_000)?;
        if sample_rate != 16_000 {
            return Err(model_err("sample_rate must be 16000"));
        }
        let cfg = Self {
            sample_rate,
            n_mels: get_usize(&front_secs, N_MELS, 128)?,
            n_fft: get_usize(&front_secs, N_FFT, 512)?,
            win_length: get_window_samples(&front_secs, WIN, "window_size", sample_rate, 400)?,
            hop_length: get_window_samples(&front_secs, HOP, "window_stride", sample_rate, 160)?,
            preemph: get_f64(&front_secs, PREEMPH, 0.97)?,
            d_model,
            n_layers: get_usize(&enc_secs, N_LAYERS, 24)?,
            n_heads: get_usize(&enc_secs, N_HEADS, 8)?,
            ff_expansion_factor: ff_factor,
            conv_kernel_size: get_usize(&enc_secs, CONV_KERNEL, 9)?,
            subsampling_factor: get_usize(&enc_secs, SUB_FACTOR, 8)?,
            subsampling_conv_channels: get_usize(&enc_secs, SUB_CHANNELS, 256)?,
            xscaling: get_bool(&enc_secs, XSCALING, false)?,
            pred_hidden: get_usize(&dec_secs, PRED_HIDDEN, 640)?,
            pred_layers: get_usize(&dec_secs, PRED_LAYERS, 2)?,
            joint_hidden: get_usize(&dec_secs, JOINT_HIDDEN, 640)?,
            vocab_size: get_usize(&dec_secs, VOCAB, 1024)?,
            durations,
        };
        cfg.validate()?;
        Ok(cfg)
    }
}

const SAMPLE_RATE: &[&str] = &["sample_rate", "sampling_rate"];
const N_MELS: &[&str] = &[
    "n_mels",
    "num_mel_bins",
    "n_mel_bins",
    "mel_bins",
    "features",
    "feat_in",
];
const N_FFT: &[&str] = &["n_fft", "fft_size", "n_fft_size"];
const WIN: &[&str] = &["win_length", "window_length", "win_size"];
const HOP: &[&str] = &["hop_length", "hop_size"];
const PREEMPH: &[&str] = &["preemph", "pre_emphasis", "preemphasis"];
const D_MODEL: &[&str] = &[
    "d_model",
    "hidden_size",
    "hidden_dim",
    "enc_hidden",
    "encoder_hidden",
];
const N_LAYERS: &[&str] = &[
    "n_layers",
    "encoder_layers",
    "num_layers",
    "num_hidden_layers",
];
const N_HEADS: &[&str] = &["n_heads", "num_heads", "num_attention_heads", "heads"];
const FF_EXPANSION: &[&str] = &[
    "ff_expansion_factor",
    "ffn_expansion_factor",
    "expansion_factor",
];
const FF_DIM: &[&str] = &["ffn_dim", "d_ff", "feed_forward_dim", "intermediate_size"];
const CONV_KERNEL: &[&str] = &["conv_kernel_size", "depthwise_kernel_size", "conv_kernel"];
const SUB_FACTOR: &[&str] = &["subsampling_factor", "subsample_factor"];
const SUB_CHANNELS: &[&str] = &[
    "subsampling_conv_channels",
    "subsampling_channels",
    "subsample_conv_channels",
];
const XSCALING: &[&str] = &["xscaling", "encoder_xscaling", "x_scaling"];
const PRED_HIDDEN: &[&str] = &[
    "pred_hidden",
    "prediction_hidden",
    "pred_hidden_size",
    "prediction_net_hidden",
    "pred_net_hidden_size",
];
const PRED_LAYERS: &[&str] = &[
    "pred_layers",
    "pred_rnn_layers",
    "prediction_layers",
    "prediction_net_layers",
    "num_lstm_layers",
];
const JOINT_HIDDEN: &[&str] = &["joint_hidden", "joint_hidden_size"];
const VOCAB: &[&str] = &["vocab_size", "num_classes"];
const NUM_EXTRA: &[&str] = &["num_extra_outputs", "num_tdt_durations"];

/// The nested section named by one of `keys`, when present (it must be an
/// object; anything else is a damaged config).
fn section<'a>(root: &'a Value, keys: &[&str]) -> Result<Option<&'a Value>, TranscribeError> {
    for key in keys {
        if let Some(value) = root.get(*key) {
            if value.is_object() {
                return Ok(Some(value));
            }
            return Err(model_err(&format!("{key} must be an object")));
        }
    }
    Ok(None)
}

/// Read all occurrences of a dimension, corroborating repeated values in
/// the frontend, encoder, decoder and model defaults.
fn get_optional_usize(
    sections: &[&Value],
    keys: &[&str],
) -> Result<Option<usize>, TranscribeError> {
    let mut found = None;
    for section in sections {
        for key in keys {
            if let Some(value) = section.get(*key) {
                let size = value
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| model_err(&format!("{key} must be a non-negative integer")))?;
                if found.is_some_and(|previous| previous != size) {
                    return Err(model_err(&format!(
                        "{key} does not match the other dimensions"
                    )));
                }
                found = Some(size);
            }
        }
    }
    Ok(found)
}

fn get_usize(sections: &[&Value], keys: &[&str], default: usize) -> Result<usize, TranscribeError> {
    Ok(get_optional_usize(sections, keys)?.unwrap_or(default))
}

fn get_u32(sections: &[&Value], keys: &[&str], default: u32) -> Result<u32, TranscribeError> {
    let n = get_usize(sections, keys, usize::try_from(default).unwrap_or(0))?;
    u32::try_from(n).map_err(|_| model_err("sample_rate is out of range"))
}

/// The published NeMo config expresses windows in seconds. Validate the
/// supported sample count before any float-to-integer conversion.
fn get_window_samples(
    sections: &[&Value],
    sample_keys: &[&str],
    seconds_key: &str,
    sample_rate: u32,
    supported: usize,
) -> Result<usize, TranscribeError> {
    let samples = get_usize(sections, sample_keys, supported)?;
    for section in sections {
        if let Some(value) = section.get(seconds_key) {
            let count = value.as_f64().unwrap_or(f64::NAN) * f64::from(sample_rate);
            if !count.is_finite() || count <= 0.0 || (count - supported as f64).abs() > 1e-9 {
                return Err(model_err(&format!(
                    "{seconds_key} must represent {supported} samples"
                )));
            }
            if samples != supported {
                return Err(model_err(&format!(
                    "{seconds_key} does not match the sample count"
                )));
            }
        }
    }
    Ok(samples)
}

fn get_f64(sections: &[&Value], keys: &[&str], default: f64) -> Result<f64, TranscribeError> {
    for section in sections {
        for key in keys {
            if let Some(value) = section.get(*key) {
                return value
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| model_err(&format!("{key} must be a finite number")));
            }
        }
    }
    Ok(default)
}

fn get_bool(sections: &[&Value], keys: &[&str], default: bool) -> Result<bool, TranscribeError> {
    for section in sections {
        for key in keys {
            if let Some(value) = section.get(*key) {
                return value
                    .as_bool()
                    .ok_or_else(|| model_err(&format!("{key} must be a boolean")));
            }
        }
    }
    Ok(default)
}

fn get_durations(sections: &[&Value]) -> Result<Option<Vec<u32>>, TranscribeError> {
    let mut found = None;
    for section in sections {
        for key in ["durations", "tdt_durations"] {
            if let Some(value) = section.get(key) {
                let array = value
                    .as_array()
                    .ok_or_else(|| model_err("durations must be an array"))?;
                if !(1..=64).contains(&array.len()) {
                    return Err(model_err("durations is out of range"));
                }
                let mut out = Vec::with_capacity(array.len());
                for item in array {
                    let n = item
                        .as_u64()
                        .ok_or_else(|| model_err("durations must be non-negative integers"))?;
                    let n =
                        u32::try_from(n).map_err(|_| model_err("durations are out of range"))?;
                    out.push(n);
                }
                if found.as_ref().is_some_and(|previous| previous != &out) {
                    return Err(model_err("duration lists do not match"));
                }
                found = Some(out);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
#[test]
fn m101_t4a_parakeet_config_rejects_hostile_dimensions() {
    let base = serde_json::json!({
        "sample_rate": 16000,
        "n_mels": 16,
        "n_fft": 512,
        "win_length": 400,
        "hop_length": 160,
        "preemph": 0.97,
        "d_model": 16,
        "n_layers": 2,
        "n_heads": 2,
        "ff_expansion_factor": 4,
        "conv_kernel_size": 5,
        "subsampling_factor": 8,
        "subsampling_conv_channels": 8,
        "xscaling": false,
        "pred_hidden": 32,
        "pred_layers": 2,
        "joint_hidden": 32,
        "vocab_size": 64,
        "durations": [0, 1, 2, 3, 4],
    });
    let parsed = ParakeetConfig::parse(&base.to_string()).expect("valid tiny config");
    assert_eq!(parsed.head_dim(), 8);
    assert_eq!(parsed.ff_dim(), 64);
    assert_eq!(parsed.pre_encode_in_features(), 16);
    assert_eq!(parsed.encoder_frame_ms(), 80.0);
    assert_eq!(ParakeetConfig::standard().d_model, 1024);
    assert_eq!(ParakeetConfig::standard().n_layers, 24);
    assert_eq!(ParakeetConfig::standard().pre_encode_in_features(), 4096);

    // Nested published-style spelling parses to the verified dimensions.
    let nested = serde_json::json!({
        "encoder_config": {
            "d_model": 1024,
            "n_layers": 24,
            "n_heads": 8,
            "ff_expansion_factor": 4,
            "conv_kernel_size": 9,
            "subsampling_factor": 8,
            "subsampling_conv_channels": 256,
            "xscaling": false,
        },
        "preprocessor": {
            "sample_rate": 16000,
            "n_mels": 128,
            "n_fft": 512,
            "win_length": 400,
            "hop_length": 160,
            "preemph": 0.97,
        },
        "decoder_config": {
            "pred_hidden": 640,
            "pred_layers": 2,
            "joint_hidden": 640,
            "vocab_size": 1024,
            "durations": [0, 1, 2, 3, 4],
        },
    });
    assert_eq!(
        ParakeetConfig::parse(&nested.to_string()).expect("nested config"),
        ParakeetConfig::standard()
    );

    for (key, bad) in [
        ("d_model", serde_json::json!(0)),
        ("d_model", serde_json::json!(-16)),
        ("d_model", serde_json::json!(100000)),
        ("n_heads", serde_json::json!(0)),
        ("n_heads", serde_json::json!(3)), // 16 % 3 != 0
        ("n_layers", serde_json::json!(0)),
        ("n_layers", serde_json::json!(-2)),
        ("conv_kernel_size", serde_json::json!(4)), // even
        ("conv_kernel_size", serde_json::json!(0)),
        ("subsampling_factor", serde_json::json!(6)), // not a power of two
        ("subsampling_factor", serde_json::json!(0)),
        ("subsampling_conv_channels", serde_json::json!(0)),
        ("n_mels", serde_json::json!(0)),
        ("sample_rate", serde_json::json!(44100)),
        ("vocab_size", serde_json::json!(0)),
        ("pred_hidden", serde_json::json!(0)),
        ("joint_hidden", serde_json::json!(-1)),
        ("durations", serde_json::json!([])),
        ("durations", serde_json::json!([0, 0, 1])),
        ("durations", serde_json::json!([3, 2])),
        ("preemph", serde_json::json!(0.5)),
        ("ff_expansion_factor", serde_json::json!(0)),
        ("xscaling", serde_json::json!("yes")),
    ] {
        let mut hostile = base.clone();
        hostile[key] = bad;
        assert!(
            matches!(
                ParakeetConfig::parse(&hostile.to_string()),
                Err(TranscribeError::Model(_))
            ),
            "{key} = {} should be rejected",
            hostile[key]
        );
    }
    for text in ["not json", "[]", "42", "{\"d_model\": \"big\"}"] {
        assert!(matches!(
            ParakeetConfig::parse(text),
            Err(TranscribeError::Model(_))
        ));
    }
}

#[cfg(test)]
#[test]
fn m101_t4a_published_config_schema() {
    use serde_json::json;

    let published = json!({
        "sample_rate": 16000,
        "preprocessor": {
            "sample_rate": 16000, "window_size": 0.025, "window_stride": 0.01,
            "features": 128, "n_fft": 512,
        },
        "encoder": {
            "feat_in": 128, "d_model": 1024, "n_layers": 24, "n_heads": 8,
            "ff_expansion_factor": 4, "conv_kernel_size": 9, "subsampling_factor": 8,
            "subsampling_conv_channels": 256, "xscaling": false,
        },
        "decoder": {
            "prednet": {"pred_hidden": 640, "pred_rnn_layers": 2}, "vocab_size": 1024,
        },
        "joint": {
            "jointnet": {"joint_hidden": 640, "encoder_hidden": 1024, "pred_hidden": 640},
            "num_extra_outputs": 5, "num_classes": 1024,
        },
        "model_defaults": {
            "enc_hidden": 1024, "pred_hidden": 640, "joint_hidden": 640,
            "tdt_durations": [0, 1, 2, 3, 4], "num_tdt_durations": 5,
        },
        "decoding": {"durations": [0, 1, 2, 3, 4]},
    });
    let parsed = ParakeetConfig::parse(&published.to_string()).expect("published config");
    assert_eq!(parsed, ParakeetConfig::standard());
    assert_eq!(parsed.encoder_frame_ms(), 80.0);

    let mut tiny = published.clone();
    tiny["preprocessor"]["features"] = json!(16);
    tiny["encoder"] = json!({
        "feat_in": 16, "d_model": 16, "n_layers": 2, "n_heads": 2,
        "ff_expansion_factor": 2, "conv_kernel_size": 5, "subsampling_factor": 8,
        "subsampling_conv_channels": 8, "xscaling": true,
    });
    tiny["decoder"] =
        json!({"prednet": {"pred_hidden": 32, "pred_rnn_layers": 3}, "vocab_size": 64});
    tiny["joint"] = json!({
        "jointnet": {"joint_hidden": 24, "encoder_hidden": 16, "pred_hidden": 32},
        "num_extra_outputs": 3, "num_classes": 64,
    });
    tiny["model_defaults"] = json!({
        "enc_hidden": 16, "pred_hidden": 32, "joint_hidden": 24,
        "tdt_durations": [0, 2, 4], "num_tdt_durations": 3,
    });
    tiny["decoding"]["durations"] = json!([0, 2, 4]);
    let expected = ParakeetConfig {
        n_mels: 16,
        d_model: 16,
        n_layers: 2,
        n_heads: 2,
        ff_expansion_factor: 2,
        conv_kernel_size: 5,
        subsampling_conv_channels: 8,
        xscaling: true,
        pred_hidden: 32,
        pred_layers: 3,
        joint_hidden: 24,
        vocab_size: 64,
        durations: vec![0, 2, 4],
        ..ParakeetConfig::standard()
    };
    assert_eq!(
        ParakeetConfig::parse(&tiny.to_string()).expect("tiny"),
        expected
    );
    let mut defaults_only = tiny.clone();
    defaults_only["decoder"]
        .as_object_mut()
        .expect("decoder")
        .remove("prednet");
    defaults_only["joint"]
        .as_object_mut()
        .expect("joint")
        .remove("jointnet");
    defaults_only
        .as_object_mut()
        .expect("root")
        .remove("decoding");
    assert_eq!(
        ParakeetConfig::parse(&defaults_only.to_string()).expect("defaults"),
        ParakeetConfig {
            pred_layers: 2,
            ..expected.clone()
        }
    );
    let mut explicit_only = tiny.clone();
    explicit_only
        .as_object_mut()
        .expect("root")
        .remove("model_defaults");
    assert_eq!(
        ParakeetConfig::parse(&explicit_only.to_string()).expect("explicit"),
        expected
    );

    for path in [
        "/preprocessor/features",
        "/encoder/feat_in",
        "/encoder/d_model",
        "/decoder/prednet/pred_hidden",
        "/decoder/prednet/pred_rnn_layers",
        "/joint/jointnet/joint_hidden",
        "/joint/num_extra_outputs",
        "/model_defaults/pred_hidden",
        "/model_defaults/joint_hidden",
        "/model_defaults/num_tdt_durations",
    ] {
        for bad in [json!(0), json!(-1), json!(u64::MAX)] {
            let mut hostile = tiny.clone();
            *hostile.pointer_mut(path).expect("dimension") = bad;
            assert!(
                matches!(
                    ParakeetConfig::parse(&hostile.to_string()),
                    Err(TranscribeError::Model(_))
                ),
                "{path}: {hostile}"
            );
        }
    }
    for (path, bad) in [
        ("/preprocessor/window_size", json!(0)),
        ("/preprocessor/window_size", json!(-0.025)),
        ("/preprocessor/window_size", json!(1e100)),
        ("/preprocessor/window_stride", json!(0.011)),
        ("/preprocessor/window_stride", json!("0.01")),
        ("/encoder/feat_in", json!(128)),
        ("/decoder/prednet", json!(null)),
        ("/joint/jointnet", json!([])),
        ("/model_defaults", json!(false)),
        ("/decoding", json!("tdt")),
        ("/decoding/durations", json!([])),
        ("/decoding/durations", json!([0, -1, 4])),
        ("/decoding/durations", json!([0, 2.5, 4])),
        ("/decoding/durations", json!([0, 0, 4])),
        ("/decoding/durations", json!([0, 2, 4097])),
        ("/decoding/durations", json!((0..65).collect::<Vec<_>>())),
        ("/model_defaults/tdt_durations", json!([0, 1, 4])),
        ("/joint/num_extra_outputs", json!(65)),
        ("/joint/num_extra_outputs", json!(2)),
    ] {
        let mut hostile = tiny.clone();
        *hostile.pointer_mut(path).expect("field") = bad;
        assert!(
            matches!(
                ParakeetConfig::parse(&hostile.to_string()),
                Err(TranscribeError::Model(_))
            ),
            "{path}: {hostile}"
        );
    }
    let mut wide = tiny.clone();
    wide["preprocessor"]["features"] = json!(264);
    wide["encoder"]["feat_in"] = json!(264);
    assert!(matches!(
        ParakeetConfig::parse(&wide.to_string()),
        Err(TranscribeError::Model(_))
    ));
    assert!(matches!(
        ParakeetConfig::parse(r#"{"encoder":{"preprocessor":null}}"#),
        Err(TranscribeError::Model(_))
    ));
    for count in [0, 65] {
        assert!(matches!(
            ParakeetConfig::parse(&json!({"num_extra_outputs": count}).to_string()),
            Err(TranscribeError::Model(_))
        ));
    }
}
