//! Cohere Transcribe 2 (Nano 450M and Full 2B) on candle: configuration,
//! the safe sharded safetensors path, the audio encoder and projector,
//! the autoregressive decoder with greedy decoding, and the native
//! (`aux_ctc`) word-alignment heads behind [`CohereTranscriber`].

pub mod config;
pub mod decoder;
pub mod encoder;

pub use config::{CohereTranscribeConfig, full_config, nano_config};
pub use decoder::CohereTranscriber;
pub use encoder::{CohereAudioEncoder, CohereEncoding};
