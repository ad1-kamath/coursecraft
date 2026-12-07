//! The Kokoro-82M network on candle, vendored from `voice-kokoro` 0.1.0
//! (MIT, Copyright (c) 2026 Kyle Kelley; see `LICENSE-voice-kokoro` in the
//! crate root and the row in `ATTRIBUTION.md`).
//!
//! Changes from upstream: the Metal target dependencies are gone (CPU only),
//! the crate-level `lib.rs` became this file, one `unwrap` in the decoder
//! became an error, `crate::` paths became `super::`, and the code is
//! formatted by `cargo fmt`. The model code is otherwise as published.

pub mod albert;
pub mod bilstm;
pub mod config;
pub mod istftnet;
pub mod model;
pub mod modules;

pub use config::ModelConfig;
pub use istftnet::SynthesisMode;
pub use model::KModel;
