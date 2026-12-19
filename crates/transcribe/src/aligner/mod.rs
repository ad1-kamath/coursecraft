//! The wav2vec2 word-timing helper: config/vocab parsing, the CTC model on
//! candle, and log-space CTC forced alignment.

pub mod config;
pub mod ctc;
pub mod model;

pub use config::{CtcVocab, Wav2Vec2Config};
pub use model::Wav2Vec2Aligner;
