//! Narration with the downloaded Kokoro voice (desktop only).
//!
//! Runs on a worker thread started by [`crate::ai::AiClient::begin_kokoro_speech`].
//! The model is loaded for each narration and dropped afterwards, so the
//! roughly 650 MB it needs while loading is not held while the author edits.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use coursecraft_kokoro::{Kokoro, KokoroError, SAMPLE_RATE, encode_wav};

/// The text limit, the same one the other narration sources use.
const MAX_TEXT_CHARS: usize = coursecraft_ai::MAX_SPEECH_CHARS;

/// Make a WAV file (16-bit, 24 kHz, mono) from text.
///
/// `progress(done, total)` is called before the first part and after each one.
///
/// # Errors
/// A plain sentence. A cancelled run says "Cancelled.".
pub fn synthesize_wav(
    model_dir: &Path,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, String> {
    if text.trim().is_empty() {
        return Err("Type the words to speak.".to_string());
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err("Shorten the text to fit the character limit".to_string());
    }
    let run = || -> Result<Vec<u8>, KokoroError> {
        let kokoro = Kokoro::load(model_dir)?;
        let samples = kokoro.synthesize_with_progress(text, voice, speed, cancel, progress)?;
        Ok(encode_wav(&samples, SAMPLE_RATE))
    };
    // The engine already turns panics into errors; this is the second net, so a
    // surprise can never take the editor down.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| {
            Err(KokoroError::Run(
                "The Kokoro voice stopped unexpectedly. Try again.".to_string(),
            ))
        })
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_is_a_sentence_before_any_model_is_loaded() {
        let never = AtomicBool::new(false);
        let dir = Path::new("/definitely/not/here");
        let mut ignore = |_: usize, _: usize| {};
        assert!(synthesize_wav(dir, "  ", "af_heart", 1.0, &never, &mut ignore).is_err());
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        assert!(synthesize_wav(dir, &long, "af_heart", 1.0, &never, &mut ignore).is_err());
        let err = synthesize_wav(dir, "Hello", "af_heart", 1.0, &never, &mut ignore).unwrap_err();
        assert!(err.contains("voice files"), "{err}");
    }
}
