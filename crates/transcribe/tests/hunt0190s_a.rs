//! M107 break-it hunt, area A: overlap dedup and aligner fallback ordering.

use std::sync::atomic::AtomicBool;

use coursecraft_course::TranscriptWord;
use coursecraft_transcribe::chunk::merge_chunk_words;
use coursecraft_transcribe::{
    ForcedAligner, ModelId, TranscribeError, TranscribeOptions, Transcriber, transcribe_samples,
};

fn word(text: &str, start_ms: u64, end_ms: u64, confidence: Option<f32>) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence,
    }
}

#[test]
#[ignore = "M107 Part B b1: break-it hunt finding"]
fn hunt0190s_a_overlap_dedup_ignores_punctuation_difference() {
    // Two overlapping chunks both hear the same spoken word: the first chunk
    // ends there and writes "9.", the second chunk is mid-sentence and writes
    // "9". Their intervals overlap almost completely, so it is one occurrence.
    let first = vec![word("9.", 28628, 29000, Some(0.9))];
    let second = vec![word("9", 1260, 1560, Some(0.9))]; // chunk starts at 27350 ms
    let merged = merge_chunk_words(&[(0, first), (27350, second)], 2000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        texts,
        ["9."],
        "duplicate word kept at chunk overlap: {merged:?}"
    );
}

#[test]
#[ignore = "M107 Part B b1: break-it hunt finding"]
fn hunt0190s_a_overlap_dedup_drops_abutting_duplicate_words() {
    // In the real CLI pipeline on sample B, chunk 0 aligns "to" to
    // 27180-27340 ms and chunk 1 starts at 27350 ms with its own "to" at
    // 27350-27390 ms. The intervals abut (10 ms apart) rather than overlap,
    // so the duplicate check misses the repeated word and users see "to to".
    let first = vec![word("to", 27180, 27340, Some(0.99))];
    let second = vec![word("to", 0, 40, Some(0.0))]; // chunk starts at 27350 ms
    let merged = merge_chunk_words(&[(0, first), (27350, second)], 2000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        texts,
        ["to"],
        "duplicate word kept at chunk overlap: {merged:?}"
    );
}

struct FixedTranscriber;

impl Transcriber for FixedTranscriber {
    fn model_id(&self) -> ModelId {
        ModelId::WhisperTinyEn
    }

    fn transcribe_chunk(
        &self,
        _samples: &[f32],
        _cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        Ok(vec![
            word("slide", 100, 200, Some(0.9)),
            word("you", 150, 200, Some(0.8)),
            word("nine", 300, 400, Some(0.9)),
        ])
    }
}

struct FixedAligner;

impl ForcedAligner for FixedAligner {
    fn align(
        &self,
        _samples: &[f32],
        words: &[String],
        _cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        // "you" was not found by the aligner (confidence 0.0); the caller
        // falls back to the transcriber's raw time for it.
        assert_eq!(words, ["slide", "you", "nine"]);
        Ok(vec![
            word("slide", 300, 400, Some(0.9)),
            word("you", 0, 0, Some(0.0)),
            word("nine", 420, 500, Some(0.9)),
        ])
    }
}

#[test]
#[ignore = "M107 Part B b1: break-it hunt finding"]
fn hunt0190s_a_sharpen_fallback_keeps_word_order() {
    let transcriber = FixedTranscriber;
    let aligner = FixedAligner;
    let samples = vec![0.1f32; 1600];
    let options = TranscribeOptions {
        script_hint: None,
        ..TranscribeOptions::default()
    };
    let cancel = AtomicBool::new(false);
    let mut progress = |_: usize, _: usize| {};
    let transcript = transcribe_samples(
        &samples,
        Some(&transcriber),
        Some(&aligner),
        &options,
        &cancel,
        &mut progress,
    )
    .expect("transcription");
    let texts: Vec<&str> = transcript.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        texts,
        ["slide", "you", "nine"],
        "sharpen fallback reordered words: {transcript:?}"
    );
}
