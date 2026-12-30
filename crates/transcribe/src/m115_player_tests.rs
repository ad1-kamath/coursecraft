//! The language a model is told to listen for.

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use coursecraft_course::TranscriptWord;

use crate::{ModelId, TranscribeError, TranscribeOptions, Transcriber, transcribe_samples};

struct Listening(Mutex<Vec<String>>);

impl Transcriber for Listening {
    fn model_id(&self) -> ModelId {
        ModelId::WhisperLargeV3Turbo
    }

    fn transcribe_chunk(
        &self,
        _: &[f32],
        _: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        Ok(Vec::new())
    }

    fn transcribe_chunk_in(
        &self,
        _: &[f32],
        language: &str,
        _: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        self.0.lock().unwrap().push(language.to_owned());
        Ok(Vec::new())
    }
}

#[test]
fn a_model_is_told_the_language_of_the_course() {
    let samples: Vec<f32> = (0..32_000).map(|i| (i as f32 * 0.2).sin() * 0.5).collect();
    for (tag, told) in [
        (Some("it-IT"), "it"),
        (Some("nb-NO"), "no"),
        (Some(""), "en"),
        (None, "en"),
    ] {
        let model = Listening(Mutex::new(Vec::new()));
        let options = TranscribeOptions {
            language: tag.map(str::to_owned),
            ..TranscribeOptions::default()
        };
        transcribe_samples(
            &samples,
            Some(&model),
            None,
            &options,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(model.0.lock().unwrap().as_slice(), [told]);
    }
}
