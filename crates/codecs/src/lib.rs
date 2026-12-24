//! CourseCraft codecs: output quality settings and presets, audio decode and re-encode, and
//! package size estimates.
//!
//! Every codec is a pure-Rust craft-libs crate. There is no file access, thread or platform
//! API here, so this crate also builds for `wasm32-unknown-unknown`. Input bytes are hostile:
//! a file that cannot be decoded, or decodes to more than the limits allow, is shipped as it is.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod audio;
pub mod edit;
pub mod estimate;
pub mod settings;
mod start_delay;

pub use audio::{
    CodecError, MAX_MONO_RESAMPLE_SECS, Pcm, decode_mono_resampled, decode_pcm, decode_pcm_limited,
    header_duration_ms, reencode_audio, reencode_audio_with_cuts,
};
pub use edit::{AudioEditOp, apply_audio_edits, edit_audio_bytes, encode_pcm_wav};
pub use estimate::{EstimateItem, MediaKind, estimate, estimate_one};

pub use settings::{
    AudioCodec, AudioSettings, Channels, MaxSide, OutputQuality, PictureCodec, PictureSettings,
    Preset, VideoCodec, VideoQuality, VideoSettings,
};

#[cfg(test)]
mod m101_t1b_tests;
#[cfg(test)]
mod m109_start_delay_tests;
#[cfg(test)]
mod m85_edit_tests;
#[cfg(test)]
mod tests;

/// A re-encoded file: its bytes and the extension it is written with (lower case, no dot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// The extension, such as `"m4a"`.
    pub ext: &'static str,
}
