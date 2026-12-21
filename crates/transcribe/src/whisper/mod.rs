//! Whisper on candle: config parsing/validation, model loading, greedy
//! decoding with word times, and timestamp extraction. Supports all five
//! Whisper models (`tiny.en` … `medium.en`, `large-v3-turbo`).

pub mod config;
pub mod decode;
pub(crate) mod fast_model;
pub mod model;
pub mod timestamps;

pub use config::WhisperConfig;
pub use model::WhisperTranscriber;
