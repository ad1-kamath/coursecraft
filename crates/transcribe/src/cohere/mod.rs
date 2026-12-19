//! Cohere Transcribe 2 (Nano 450M and Full 2B) on candle: configuration,
//! the safe sharded safetensors path, the audio encoder and projector.
//! The autoregressive decoder and word-timestamp heads follow in t5b.

pub mod config;
pub mod encoder;

pub use config::{CohereTranscribeConfig, full_config, nano_config};
pub use encoder::CohereAudioEncoder;
