//! Parakeet TDT 0.6B v2 on candle: the model configuration and the
//! FastConformer audio encoder (NeMo 128-mel frontend integration,
//! 8x depthwise-separable subsampling, relative positional attention).
//! The TDT prediction/joint decoder follows in the next step.

pub mod config;
pub mod encoder;

pub use config::ParakeetConfig;
pub use encoder::FastConformerEncoder;
