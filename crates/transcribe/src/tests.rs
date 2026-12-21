//! m101_t1b tests for coursecraft-transcribe.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use coursecraft_course::TranscriptWord;

use crate::aligner::config::CtcVocab;
use crate::aligner::ctc::{align_emissions, normalize_word_to_tokens};
use crate::chunk::{merge_chunk_words, split_chunks};
use crate::download::{
    DownloadError, Fetch, ModelPaths, Opened, Progress, download_files, installed_dir,
    parse_content_range_start, partial_bytes, remove, sha256_file,
};
use crate::mel::{log_mel_nemo, log_mel_whisper};
use crate::registry::{
    MODELS, ManifestFile, ModelFamily, ModelId, ModelSpec, combined_download_bytes, model_by_slug,
    model_spec,
};
use crate::whisper::decode::{
    DecodeParams, GrammarState, SpecialTokens, apply_grammar, decode_chunk, prompt_tokens,
    repetition_truncation,
};
use crate::whisper::model::{WHISPER_MEL_FRAMES, build_whisper_mel_window};
use crate::whisper::timestamps::{DecodedToken, extract_words, extract_words_with_decoder};
use crate::{
    ForcedAligner, TranscribeError, TranscribeOptions, Transcriber, load_aligner, load_transcriber,
    transcribe_samples,
};

fn word(text: &str, start_ms: u64, end_ms: u64) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence: None,
    }
}

fn tone(seconds: f32, freq: f32) -> Vec<f32> {
    let n = (seconds * 16_000.0) as usize;
    (0..n)
        .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / 16_000.0).sin())
        .collect()
}

// ---------------------------------------------------------------- chunking

#[test]
fn m107_b2_default_overlap_uses_each_models_registry_value() {
    // The default options ask for the per-model registry overlap (zero
    // is the sentinel `transcribe_samples` resolves), and `for_model`
    // fills the measured value in explicitly.
    let options = TranscribeOptions::default();
    assert_eq!(options.chunk_secs, 30);
    assert_eq!(options.overlap_secs, 0);
    for spec in MODELS {
        assert!(
            (2..=5).contains(&spec.chunk_overlap_secs),
            "{}",
            spec.id.as_str()
        );
        assert_eq!(
            TranscribeOptions::for_model(spec.id).overlap_secs,
            spec.chunk_overlap_secs,
            "{}",
            spec.id.as_str()
        );
    }
}

#[test]
fn m101_t1b_chunk_split_and_overlap_merge_dedupes_words() {
    // Five seconds of tone with a silent gap straddling the 2 s boundary.
    let mut samples = tone(5.0, 440.0);
    for s in &mut samples[30_000..34_000] {
        *s = 0.0;
    }
    let chunks = split_chunks(&samples, 2, 0);
    assert!(
        chunks.len() >= 2,
        "expected several chunks, got {}",
        chunks.len()
    );
    let first_end = chunks[0].end_sample();
    assert!(
        (30_000..=34_000).contains(&first_end),
        "first cut should land in the quiet gap, got {first_end}"
    );
    assert_eq!(chunks.last().expect("last").end_sample(), samples.len());
    for pair in chunks.windows(2) {
        assert!(pair[1].start_sample > pair[0].start_sample);
    }

    // Overlapping chunks repeat "world"; merging keeps the first copy only,
    // while repeated identical words within chunk 0 are both kept.
    let chunks_words: Vec<(u64, Vec<TranscriptWord>)> = vec![
        (
            0,
            vec![
                word("no", 100, 300),
                word("no", 100, 300),
                word("wide", 400, 800),
                word("world", 800, 1200),
            ],
        ),
        (
            1000,
            vec![
                word("world", 0, 400),
                word("again", 400, 800),
                word("now", 900, 1300),
            ],
        ),
    ];
    let merged = merge_chunk_words(&chunks_words, 1000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["no", "no", "wide", "world", "again", "now"]);
    assert_eq!(merged[3].start_ms, 800);
    assert!(merged.windows(2).all(|p| p[1].start_ms >= p[0].start_ms));
}

#[test]
fn m107_b1_overlap_merge_ignores_case_and_punctuation() {
    // The second chunk hears the same word as "to," where the first wrote
    // "To", and the two timings abut with a 60 ms gap instead of
    // overlapping. It is still one spoken word.
    let chunks_words: Vec<(u64, Vec<TranscriptWord>)> = vec![
        (0, vec![word("To", 0, 200)]),
        (0, vec![word("to,", 260, 400)]),
    ];
    let merged = merge_chunk_words(&chunks_words, 2000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["To"]);
}

#[test]
fn m107_b1_overlap_merge_keeps_genuine_repeated_word_at_boundary() {
    // The speaker really says "very very" across the boundary: the second
    // chunk's first "very" repeats the kept one and is dropped, but its
    // second "very" is the genuine repeat and stays, even though it abuts
    // the kept word.
    let chunks_words: Vec<(u64, Vec<TranscriptWord>)> = vec![
        (0, vec![word("very", 1000, 1300)]),
        (1000, vec![word("very", 0, 300), word("very", 300, 600)]),
    ];
    let merged = merge_chunk_words(&chunks_words, 2000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["very", "very"]);
    let starts: Vec<u64> = merged.iter().map(|w| w.start_ms).collect();
    assert_eq!(starts, vec![1000, 1300]);
}

#[test]
fn m107_b1_place_fallback_words_stays_between_neighbours() {
    // Fallback at the start is pulled before the first aligned word.
    let mut words = vec![word("a", 500, 600), word("b", 200, 300)];
    crate::place_fallback_words(&mut words, &[true, false], 1000);
    let starts: Vec<u64> = words.iter().map(|w| w.start_ms).collect();
    assert_eq!(starts, vec![100, 200]);
    assert_eq!(words[0].end_ms, 200);

    // Two fallbacks that do not fit between their neighbours are squeezed
    // proportionally into the gap, in order.
    let mut words = vec![
        word("slide", 300, 400),
        word("x", 0, 50),
        word("y", 0, 50),
        word("nine", 420, 500),
    ];
    crate::place_fallback_words(&mut words, &[false, true, true, false], 1000);
    let spans: Vec<(u64, u64)> = words
        .iter()
        .map(|w| (w.start_ms, w.end_ms))
        .collect::<Vec<_>>();
    assert_eq!(spans, vec![(300, 400), (400, 410), (410, 420), (420, 500)]);

    // Fallback at the end is pushed after the previous word.
    let mut words = vec![word("a", 0, 100), word("b", 50, 150)];
    crate::place_fallback_words(&mut words, &[false, true], 1000);
    assert_eq!((words[1].start_ms, words[1].end_ms), (100, 200));

    // Abutting aligned neighbours (zero span): fallback words with non-zero
    // rough durations collapse cleanly onto the join without pushing past
    // the following aligned word.
    let mut words = vec![
        word("slide", 300, 400),
        word("x", 0, 50),
        word("y", 0, 50),
        word("nine", 400, 500),
    ];
    crate::place_fallback_words(&mut words, &[false, true, true, false], 1000);
    let spans: Vec<(u64, u64)> = words
        .iter()
        .map(|w| (w.start_ms, w.end_ms))
        .collect::<Vec<_>>();
    assert_eq!(spans, vec![(300, 400), (400, 400), (400, 400), (400, 500)]);
    assert!(
        words
            .windows(2)
            .all(|pair| pair[0].start_ms <= pair[1].start_ms)
    );
}

// ---------------------------------------------------------------- pipeline

struct MockTranscriber {
    id: ModelId,
    words: Vec<TranscriptWord>,
    calls: AtomicUsize,
    set_cancel: AtomicBool,
}

impl MockTranscriber {
    fn new(id: ModelId, words: Vec<TranscriptWord>) -> Self {
        Self {
            id,
            words,
            calls: AtomicUsize::new(0),
            set_cancel: AtomicBool::new(false),
        }
    }
}

impl Transcriber for MockTranscriber {
    fn model_id(&self) -> ModelId {
        self.id
    }
    fn transcribe_chunk(
        &self,
        _samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if self.set_cancel.load(Ordering::Relaxed) {
            cancel.store(true, Ordering::Relaxed);
        } else if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        Ok(self.words.clone())
    }
}

struct MockAligner {
    calls: AtomicUsize,
}

impl MockAligner {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
        }
    }
}

impl ForcedAligner for MockAligner {
    fn align(
        &self,
        _samples_16k: &[f32],
        words: &[String],
        _cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        // Distinct, evenly spaced times so tests can tell aligner output apart.
        Ok(words
            .iter()
            .enumerate()
            .map(|(i, text)| word(text, 100 + (i as u64) * 250, 300 + (i as u64) * 250))
            .collect())
    }
}

#[test]
fn m101_t1b_transcribe_pipeline_silence_cancel_and_aligner_rule() {
    let noop = &mut |_: usize, _: usize| {};
    let options = TranscribeOptions::default();

    // Silence short-circuits: neither model runs.
    let whisper = MockTranscriber::new(ModelId::WhisperSmallEn, vec![word("Hello", 0, 400)]);
    let aligner = MockAligner::new();
    let silent = transcribe_samples(
        &vec![0.0; 16_000],
        Some(&whisper),
        Some(&aligner),
        &options,
        &AtomicBool::new(false),
        noop,
    )
    .expect("silence");
    assert!(silent.words.is_empty());
    assert_eq!(whisper.calls.load(Ordering::Relaxed), 0);
    assert_eq!(aligner.calls.load(Ordering::Relaxed), 0);

    // Cancel raised during a chunk stops the run.
    let cancelling = MockTranscriber::new(ModelId::WhisperSmallEn, vec![word("Hello", 0, 400)]);
    cancelling.set_cancel.store(true, Ordering::Relaxed);
    let cancelled = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&cancelling),
        None,
        &options,
        &AtomicBool::new(false),
        noop,
    );
    assert!(matches!(cancelled, Err(TranscribeError::Cancelled)));

    // Whisper output is sharpened by the aligner, keeping confidences.
    let raw = vec![
        TranscriptWord {
            text: "Hello".to_owned(),
            start_ms: 0,
            end_ms: 500,
            confidence: Some(0.9),
        },
        TranscriptWord {
            text: "world".to_owned(),
            start_ms: 500,
            end_ms: 1000,
            confidence: Some(0.8),
        },
    ];
    let whisper = MockTranscriber::new(ModelId::WhisperSmallEn, raw);
    let aligner = MockAligner::new();
    let sharpened = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&whisper),
        Some(&aligner),
        &options,
        &AtomicBool::new(false),
        noop,
    )
    .expect("sharpened");
    let starts: Vec<u64> = sharpened.words.iter().map(|w| w.start_ms).collect();
    assert_eq!(starts, vec![100, 350]);
    assert_eq!(sharpened.words[0].confidence, Some(0.9));
    assert_eq!(sharpened.aligner.as_deref(), Some("wav2vec2-base-960h"));
    assert_eq!(aligner.calls.load(Ordering::Relaxed), 1);

    // Parakeet keeps its native times and never calls the aligner.
    let parakeet = MockTranscriber::new(
        ModelId::ParakeetTdt06bV2,
        vec![word("Hello", 10, 400), word("world", 400, 900)],
    );
    let aligner = MockAligner::new();
    let native = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&parakeet),
        Some(&aligner),
        &options,
        &AtomicBool::new(false),
        noop,
    )
    .expect("parakeet");
    let starts: Vec<u64> = native.words.iter().map(|w| w.start_ms).collect();
    assert_eq!(starts, vec![10, 400]);
    assert_eq!(aligner.calls.load(Ordering::Relaxed), 0);
    assert!(native.aligner.is_none());

    // A script hint takes the aligner path; the transcriber never runs.
    let whisper = MockTranscriber::new(ModelId::WhisperSmallEn, vec![word("Ignored", 0, 400)]);
    let aligner = MockAligner::new();
    let scripted_options = TranscribeOptions {
        script_hint: Some("Hello brave world".to_owned()),
        ..TranscribeOptions::default()
    };
    let scripted = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&whisper),
        Some(&aligner),
        &scripted_options,
        &AtomicBool::new(false),
        noop,
    )
    .expect("script");
    let texts: Vec<&str> = scripted.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["Hello", "brave", "world"]);
    assert_eq!(whisper.calls.load(Ordering::Relaxed), 0);
    assert_eq!(aligner.calls.load(Ordering::Relaxed), 1);
    assert_eq!(scripted.model, "wav2vec2-base-960h");
}

#[test]
fn m107_b1_near_empty_clip_returns_no_words_for_any_model() {
    // One non-zero sample, a 50 ms burst and a single click inside a second
    // of silence hold under 100 ms of audible signal: no model runs and no
    // words come back, whichever model was chosen.
    let mut click = vec![0.0f32; 16_000];
    click[8000] = 0.9;
    let cases: Vec<Vec<f32>> = vec![vec![0.9], vec![0.9; 800], click];
    for id in [
        ModelId::WhisperSmallEn,
        ModelId::ParakeetTdt06bV2,
        ModelId::CohereTranscribe2Nano,
        ModelId::CohereTranscribe2,
    ] {
        for samples in &cases {
            let model = MockTranscriber::new(id, vec![word("invented", 0, 100)]);
            let transcript = transcribe_samples(
                samples,
                Some(&model),
                None,
                &TranscribeOptions::default(),
                &AtomicBool::new(false),
                &mut |_: usize, _: usize| {},
            )
            .expect("near-empty clip");
            assert!(transcript.words.is_empty(), "{id:?} invented words");
            assert_eq!(model.calls.load(Ordering::Relaxed), 0, "{id:?} ran");
        }
    }

    // Exactly 100 ms of audible signal is not under the threshold: the
    // model runs as before.
    let model = MockTranscriber::new(ModelId::CohereTranscribe2Nano, vec![word("hi", 0, 100)]);
    let transcript = transcribe_samples(
        &tone(0.1, 440.0),
        Some(&model),
        None,
        &TranscribeOptions::default(),
        &AtomicBool::new(false),
        &mut |_: usize, _: usize| {},
    )
    .expect("100 ms clip");
    assert_eq!(transcript.words.len(), 1);
    assert_eq!(model.calls.load(Ordering::Relaxed), 1);
}

// ---------------------------------------------------------------- mel

#[test]
fn m101_t1b_mel_spectrogram_shapes_and_finiteness() {
    fn peak_mel_bin(mel: &[Vec<f32>], frame_start: usize, frame_end: usize) -> usize {
        mel.iter()
            .enumerate()
            .map(|(bin, row)| {
                let slice = &row[frame_start..frame_end.min(row.len())];
                let mean = slice.iter().copied().sum::<f32>() / slice.len().max(1) as f32;
                (bin, mean)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(bin, _)| bin)
    }

    let sine = tone(1.0, 440.0);
    let whisper80 = log_mel_whisper(&sine, 80);
    assert_eq!(whisper80.len(), 80);
    assert!(whisper80.iter().all(|row| row.len() == 100));
    assert!(whisper80.iter().flatten().all(|v| v.is_finite()));
    let peak_440 = peak_mel_bin(&whisper80, 20, 80);
    assert!(
        (8..=15).contains(&peak_440),
        "440 Hz peak in 80-mel Whisper should be in 8..=15, got {peak_440}"
    );

    let sine_2k = tone(1.0, 2000.0);
    let whisper80_2k = log_mel_whisper(&sine_2k, 80);
    let peak_2k = peak_mel_bin(&whisper80_2k, 20, 80);
    assert!(
        (38..=46).contains(&peak_2k),
        "2000 Hz peak in 80-mel Whisper should be in 38..=46, got {peak_2k}"
    );

    let whisper128 = log_mel_whisper(&sine, 128);
    assert_eq!(whisper128.len(), 128);
    assert!(whisper128.iter().all(|row| row.len() == 100));
    assert!(whisper128.iter().flatten().all(|v| v.is_finite()));

    let nemo = log_mel_nemo(&sine, 128);
    assert_eq!(nemo.len(), 128);
    assert!(nemo.iter().all(|row| row.len() == 100));
    assert!(nemo.iter().flatten().all(|v| v.is_finite()));
    let peak_nemo_440 = peak_mel_bin(&nemo, 20, 80);
    assert!(
        (20..=29).contains(&peak_nemo_440),
        "440 Hz peak in 128-mel NeMo should be in 20..=29, got {peak_nemo_440}"
    );

    let silence = vec![0.0f32; 16_000];
    let quiet = log_mel_whisper(&silence, 80);
    assert_eq!(quiet.len(), 80);
    assert!(quiet.iter().flatten().all(|v| v.is_finite()));
    let quiet_nemo = log_mel_nemo(&silence, 128);
    assert!(quiet_nemo.iter().flatten().all(|v| v.is_finite()));

    assert!(log_mel_whisper(&sine, 40).is_empty());
    assert!(log_mel_nemo(&sine, 0).is_empty());
}

// ---------------------------------------------------------------- registry

fn check_one_manifest(spec: &ModelSpec) {
    assert_eq!(spec.revision.len(), 40, "{}", spec.display_name);
    assert_ne!(spec.revision, "main");
    assert!(
        spec.revision.chars().all(|c| c.is_ascii_hexdigit()),
        "{} revision {}",
        spec.display_name,
        spec.revision
    );
    assert!(!spec.licence.is_empty());
    assert!(!spec.credit.is_empty());
    assert!(!spec.speed_note.is_empty());
    assert!(!spec.accuracy_note.is_empty());
    assert!(
        !spec.accuracy_note.contains("t0") && !spec.speed_note.contains("t0"),
        "{} leaks internal milestone jargon",
        spec.display_name
    );
    assert!(spec.repo.contains('/'), "{}", spec.repo);
    assert!(!spec.files.is_empty());
    let mut seen: Vec<&str> = Vec::new();
    for file in spec.files {
        assert_eq!(file.sha256.len(), 64, "{} {}", spec.repo, file.path);
        assert!(
            file.sha256
                .chars()
                .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{}",
            file.path
        );
        assert!(file.size > 0);
        assert!(!file.path.contains(".."), "{}", file.path);
        assert!(!file.path.starts_with('/'), "{}", file.path);
        assert!(!file.path.contains('\\'), "{}", file.path);
        assert!(!file.path.contains("://"), "{}", file.path);
        assert!(!seen.contains(&file.path), "duplicate {}", file.path);
        seen.push(file.path);
    }
    assert_eq!(model_by_slug(spec.id.as_str()).map(|s| s.id), Some(spec.id));
    assert_eq!(ModelId::from_slug(spec.id.as_str()), Some(spec.id));
    assert_eq!(
        model_spec(spec.id).map(|s| s.total_bytes()),
        Some(spec.total_bytes())
    );
}

#[test]
fn m101_t1b_registry_manifests_well_formed() {
    assert_eq!(MODELS.len(), 9);
    for spec in MODELS {
        check_one_manifest(spec);
    }
    assert!(model_by_slug("no-such-model").is_none());

    let whisper = model_spec(ModelId::WhisperSmallEn).expect("whisper spec");
    let aligner = model_spec(ModelId::Wav2vec2Base960h).expect("aligner spec");
    let parakeet = model_spec(ModelId::ParakeetTdt06bV2).expect("parakeet spec");
    let missing = |_id: ModelId| false;
    let aligner_in = |id: ModelId| id == ModelId::Wav2vec2Base960h;
    // Whisper pays for the aligner only when it is missing.
    assert_eq!(
        combined_download_bytes(ModelId::WhisperSmallEn, &missing),
        whisper.total_bytes() + aligner.total_bytes()
    );
    assert_eq!(
        combined_download_bytes(ModelId::WhisperSmallEn, &aligner_in),
        whisper.total_bytes()
    );
    // Non-Whisper models never add the aligner.
    assert_eq!(
        combined_download_bytes(ModelId::ParakeetTdt06bV2, &missing),
        parakeet.total_bytes()
    );
    assert_eq!(parakeet.family, ModelFamily::Parakeet);
}

// ---------------------------------------------------------------- download

struct MemFetch {
    bodies: HashMap<String, Vec<u8>>,
    supports_range: bool,
    flip_first_byte: bool,
    extra_bytes: usize,
    cancel_after_first_read: Option<Arc<Progress>>,
    calls: std::sync::Mutex<Vec<(String, u64)>>,
}

struct CancelReader {
    inner: Cursor<Vec<u8>>,
    progress: Option<Arc<Progress>>,
}

impl Read for CancelReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let take = buf.len().min(1000);
        let n = self.inner.read(&mut buf[..take])?;
        if let Some(p) = &self.progress {
            p.cancel.store(true, Ordering::Relaxed);
        }
        Ok(n)
    }
}

impl Fetch for MemFetch {
    fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
        self.calls
            .lock()
            .expect("lock")
            .push((url.to_owned(), offset));
        let key = self
            .bodies
            .keys()
            .find(|k| url.ends_with(k.as_str()))
            .cloned()
            .ok_or("no such file")?;
        let mut body = self.bodies.get(&key).cloned().ok_or("missing")?;
        if self.flip_first_byte && !body.is_empty() {
            body[0] ^= 0xff;
        }
        body.extend(std::iter::repeat_n(0, self.extra_bytes));
        let (data, resumed) = if offset > 0 && self.supports_range {
            (body[offset as usize..].to_vec(), true)
        } else {
            (body, false)
        };
        Ok(Opened {
            reader: Box::new(CancelReader {
                inner: Cursor::new(data),
                progress: self.cancel_after_first_read.clone(),
            }),
            resumed,
            complete: false,
        })
    }
}

fn temp_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cc-transcribe-dl-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn sha256_hex(bytes: &[u8]) -> String {
    use ring::digest::{Context, SHA256};
    let mut ctx = Context::new(&SHA256);
    ctx.update(bytes);
    ctx.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn test_spec(body: &[u8]) -> (ModelSpec, &'static [ManifestFile]) {
    let sha: &'static str = Box::leak(sha256_hex(body).into_boxed_str());
    let files: &'static [ManifestFile] = Box::leak(
        vec![ManifestFile {
            path: "weights/model.bin",
            size: body.len() as u64,
            sha256: sha,
        }]
        .into_boxed_slice(),
    );
    let spec = ModelSpec {
        id: ModelId::WhisperTinyEn,
        display_name: "Test model",
        repo: "test/repo",
        revision: "0123456789abcdef0123456789abcdef01234567",
        family: ModelFamily::Whisper,
        role: crate::registry::ModelRole::Transcriber,
        cpu_weights: crate::registry::CpuWeights::Dense,
        chunk_overlap_secs: 2,
        licence: "MIT",
        credit: "test",
        speed_note: "test",
        accuracy_note: "test",
        files,
    };
    (spec, files)
}

fn mem_fetch(body: Vec<u8>, flip: bool, extra: usize, cancel: Option<Arc<Progress>>) -> MemFetch {
    let mut bodies = HashMap::new();
    bodies.insert("weights/model.bin".to_owned(), body);
    MemFetch {
        bodies,
        supports_range: true,
        flip_first_byte: flip,
        extra_bytes: extra,
        cancel_after_first_read: cancel,
        calls: std::sync::Mutex::new(Vec::new()),
    }
}

#[test]
fn m101_t1b_download_resume_checksum_oversize_and_atomic_install() {
    assert_eq!(parse_content_range_start("bytes 100-199/200"), Some(100));
    assert_eq!(parse_content_range_start("bytes */10"), None);

    let body: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let (spec, files) = test_spec(&body);

    // Bad checksum: the part file is deleted and nothing installs.
    {
        let root = temp_root("checksum");
        let paths = ModelPaths::for_spec(&root, &spec);
        let fetch = mem_fetch(body.clone(), true, 0, None);
        let result = download_files(
            spec.repo,
            spec.revision,
            files,
            &paths,
            &fetch,
            &Progress::default(),
            &|| {},
        );
        assert!(matches!(result, Err(DownloadError::Failed(ref m)) if m.contains("checksum")));
        assert!(!paths.staging.join("weights/model.bin.part").exists());
        assert!(!paths.install.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // A server sending too many bytes is stopped and the part file removed.
    {
        let root = temp_root("oversize");
        let paths = ModelPaths::for_spec(&root, &spec);
        let fetch = mem_fetch(body.clone(), false, 4000, None);
        let result = download_files(
            spec.repo,
            spec.revision,
            files,
            &paths,
            &fetch,
            &Progress::default(),
            &|| {},
        );
        assert!(matches!(result, Err(DownloadError::Failed(ref m)) if m.contains("more data")));
        assert!(!paths.staging.join("weights/model.bin.part").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // Cancel keeps the partial file; resume asks for the rest; the install is
    // atomic (marker + rename), then remove clears everything.
    {
        let root = temp_root("resume");
        let paths = ModelPaths::for_spec(&root, &spec);
        let progress = Arc::new(Progress::default());
        let fetch = mem_fetch(body.clone(), false, 0, Some(Arc::clone(&progress)));
        let result = download_files(
            spec.repo,
            spec.revision,
            files,
            &paths,
            &fetch,
            &progress,
            &|| {},
        );
        assert_eq!(result, Err(DownloadError::Cancelled));
        assert!(!paths.install.exists());
        let kept = partial_bytes(&spec, &paths);
        assert!(kept > 0 && kept < body.len() as u64, "kept {kept}");

        let fetch2 = mem_fetch(body.clone(), false, 0, None);
        download_files(
            spec.repo,
            spec.revision,
            files,
            &paths,
            &fetch2,
            &Progress::default(),
            &|| {},
        )
        .expect("resume download");
        let calls = fetch2.calls.lock().expect("lock");
        assert_eq!(
            calls.first().map(|c| c.1),
            Some(kept),
            "Range resume offset"
        );
        drop(calls);
        assert!(paths.install.join("installed.json").exists());
        assert!(!paths.staging.exists(), "staging renamed into place");
        assert_eq!(installed_dir(&spec, &paths), Some(paths.install.clone()));
        assert_eq!(
            std::fs::read(paths.install.join("weights/model.bin")).expect("installed file"),
            body
        );
        assert_eq!(
            sha256_file(&paths.install.join("weights/model.bin")).expect("hash"),
            sha256_hex(&body)
        );

        remove(&paths).expect("remove");
        assert!(!paths.install.exists() && !paths.staging.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

// ---------------------------------------------------------------- whisper (t2)

struct Lcg(u64);

impl Lcg {
    fn next_f32(&mut self, scale: f32) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let unit = ((self.0 >> 33) as u32) as f32 / u32::MAX as f32;
        (unit * 2.0 - 1.0) * scale
    }
    fn vec(&mut self, n: usize, scale: f32) -> Vec<f32> {
        (0..n).map(|_| self.next_f32(scale)).collect()
    }
}

/// Synthetic Whisper vocab (64 ids): specials, a few word pieces, then
/// timestamp tokens every 0.5 s from id 16.
fn synthetic_vocab(include_nospeech: bool, extra_specials: bool) -> Vec<(String, u32)> {
    let mut vocab: Vec<(String, u32)> = [
        "<|endoftext|>",
        "<|startoftranscript|>",
        "<|transcribe|>",
        "<|en|>",
        if include_nospeech {
            "<|nospeech|>"
        } else {
            "<|unused_nospeech|>"
        },
        "<|nocaptions|>",
        "<|notimestamps|>",
        "<|translate|>",
        "<unk>",
        "ĠHello",
        "Ġworld",
        if extra_specials {
            "<|startofprev|>"
        } else {
            "Ġbrave"
        },
        if extra_specials { "<|de|>" } else { "Ġnew" },
        "Ġword",
        "Ġthe",
        "ing",
    ]
    .iter()
    .enumerate()
    .map(|(i, s)| (s.to_string(), i as u32))
    .collect();
    for k in 0..48u64 {
        let ms = k * 500;
        vocab.push((
            format!("<|{}.{:02}|>", ms / 1000, (ms % 1000) / 10),
            16 + k as u32,
        ));
    }
    vocab
}

fn write_synthetic_tokenizer(dir: &std::path::Path, include_nospeech: bool, extra_specials: bool) {
    let vocab: HashMap<String, u32> = synthetic_vocab(include_nospeech, extra_specials)
        .into_iter()
        .collect();
    let added: Vec<serde_json::Value> = vocab
        .iter()
        .filter(|(name, _)| {
            name.starts_with("<|") && !name.chars().nth(2).is_some_and(|c| c.is_ascii_digit())
        })
        .map(|(name, id)| {
            serde_json::json!({
                "id": id,
                "content": name,
                "single_word": false,
                "lstrip": false,
                "rstrip": false,
                "normalized": false,
                "special": true,
            })
        })
        .collect();
    let tokenizer = serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": added,
        "normalizer": null,
        "pre_tokenizer": {"type": "Whitespace"},
        "post_processor": null,
        "decoder": {"type": "BPEDecoder", "suffix": "Ġ"},
        "model": {
            "type": "WordLevel",
            "unk_token": "<unk>",
            "vocab": vocab,
        },
    });
    std::fs::write(
        dir.join("tokenizer.json"),
        serde_json::to_string(&tokenizer).expect("tokenizer json"),
    )
    .expect("write tokenizer");
}

/// Encodes an `f32` as little-endian IEEE 754 binary16 (`F16`) bytes for
/// testing `F16 -> F32` safetensors loading without extra crates.
fn f32_to_f16_le(v: f32) -> [u8; 2] {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x007f_ffff;
    let h = if exp == 0 {
        sign
    } else if exp == 0xff {
        sign | 0x7c00 | if frac != 0 { 0x0200 } else { 0 }
    } else {
        let new_exp = exp - 127 + 15;
        if new_exp >= 31 {
            sign | 0x7c00
        } else if new_exp <= 0 {
            if new_exp < -10 {
                sign
            } else {
                let mant = (frac | 0x0080_0000) >> (1 - new_exp + 13);
                sign | (mant as u16)
            }
        } else {
            sign | ((new_exp as u16) << 10) | ((frac >> 13) as u16)
        }
    };
    h.to_le_bytes()
}

#[derive(Clone)]
enum SyntheticBias {
    Random,
    /// Forces `decoder.layer_norm` output to `[1, 0, ...]` so every position
    /// gets `logits[id] = weight_col0[id]`.
    ConstantLogits(Vec<(u32, f32)>),
    /// Zeroes decoder blocks so `h[pos] = LayerNorm(embed_tokens[tok] +
    /// embed_positions[pos])`, giving orthogonal position-0 (`SOT`) and
    /// position-2+ (`TRANSCRIBE` / generated) winners.
    PositionalLogits {
        pos0_winner: Option<u32>,
        pos2_winner: u32,
        open_ts: u32,
    },
}

#[derive(Clone)]
struct SyntheticWhisperOpts {
    num_mel_bins: usize,
    encoder_layers: usize,
    decoder_layers: usize,
    use_f16: bool,
    include_nospeech: bool,
    extra_specials: bool,
    bias: SyntheticBias,
}

impl SyntheticWhisperOpts {
    fn random(num_mel_bins: usize, encoder_layers: usize, decoder_layers: usize) -> Self {
        Self {
            num_mel_bins,
            encoder_layers,
            decoder_layers,
            use_f16: false,
            include_nospeech: true,
            extra_specials: false,
            bias: SyntheticBias::Random,
        }
    }
}

fn write_synthetic_whisper_with_opts(dir: &std::path::Path, opts: &SyntheticWhisperOpts) {
    std::fs::create_dir_all(dir).expect("dir");
    let d_model = 16usize;
    let heads = 2usize;
    let ffn = d_model * 4;
    let vocab_size = 64usize;
    let max_target = 64usize;
    let config = serde_json::json!({
        "num_mel_bins": opts.num_mel_bins,
        "d_model": d_model,
        "encoder_layers": opts.encoder_layers,
        "encoder_attention_heads": heads,
        "encoder_ffn_dim": ffn,
        "decoder_layers": opts.decoder_layers,
        "decoder_attention_heads": heads,
        "decoder_ffn_dim": ffn,
        "vocab_size": vocab_size,
        "max_source_positions": 1500,
        "max_target_positions": max_target,
        "suppress_tokens": [],
    });
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string(&config).expect("config json"),
    )
    .expect("write config");
    write_synthetic_tokenizer(dir, opts.include_nospeech, opts.extra_specials);

    let mut rng = Lcg(0x1234_5678_9abc_def0);
    let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
    let use_f16 = opts.use_f16;
    let put_tensor = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
                      name: &str,
                      shape: Vec<usize>,
                      data: Vec<f32>| {
        let bytes: Vec<u8> = if use_f16 {
            data.iter().flat_map(|&v| f32_to_f16_le(v)).collect()
        } else {
            data.iter().flat_map(|v| v.to_le_bytes()).collect()
        };
        tensors.push((name.to_owned(), shape, bytes));
    };
    let rand = |rng: &mut Lcg, shape: Vec<usize>| {
        let n: usize = shape.iter().product();
        let values = rng.vec(n, 0.05);
        (shape, values)
    };
    let zero_block = matches!(opts.bias, SyntheticBias::PositionalLogits { .. });
    let maybe_rand = |rng: &mut Lcg, shape: Vec<usize>, zero: bool| {
        let n: usize = shape.iter().product();
        let values = if zero {
            vec![0.0f32; n]
        } else {
            rng.vec(n, 0.05)
        };
        (shape, values)
    };
    let ln = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>, prefix: &str| {
        put_tensor(
            tensors,
            &format!("{prefix}.weight"),
            vec![d_model],
            vec![1.0f32; d_model],
        );
        put_tensor(
            tensors,
            &format!("{prefix}.bias"),
            vec![d_model],
            vec![0.0f32; d_model],
        );
    };
    let attn_block = |rng: &mut Lcg,
                      tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
                      prefix: &str,
                      cross: bool,
                      zero: bool| {
        for part in ["q_proj", "v_proj", "out_proj"] {
            let (shape, values) = maybe_rand(rng, vec![d_model, d_model], zero);
            put_tensor(tensors, &format!("{prefix}.{part}.weight"), shape, values);
            let bias = if zero {
                vec![0.0f32; d_model]
            } else {
                rng.vec(d_model, 0.01)
            };
            put_tensor(
                tensors,
                &format!("{prefix}.{part}.bias"),
                vec![d_model],
                bias,
            );
        }
        let (shape, values) = maybe_rand(rng, vec![d_model, d_model], zero);
        put_tensor(tensors, &format!("{prefix}.k_proj.weight"), shape, values);
        if cross {
            ln(tensors, &format!("{prefix}_layer_norm"));
        }
    };

    // Encoder.
    let (s, v) = rand(&mut rng, vec![d_model, opts.num_mel_bins, 3]);
    put_tensor(&mut tensors, "model.encoder.conv1.weight", s, v);
    put_tensor(
        &mut tensors,
        "model.encoder.conv1.bias",
        vec![d_model],
        rng.vec(d_model, 0.01),
    );
    let (s, v) = rand(&mut rng, vec![d_model, d_model, 3]);
    put_tensor(&mut tensors, "model.encoder.conv2.weight", s, v);
    put_tensor(
        &mut tensors,
        "model.encoder.conv2.bias",
        vec![d_model],
        rng.vec(d_model, 0.01),
    );
    for i in 0..opts.encoder_layers {
        let base = format!("model.encoder.layers.{i}");
        attn_block(
            &mut rng,
            &mut tensors,
            &format!("{base}.self_attn"),
            false,
            false,
        );
        ln(&mut tensors, &format!("{base}.self_attn_layer_norm"));
        let (s, v) = rand(&mut rng, vec![ffn, d_model]);
        put_tensor(&mut tensors, &format!("{base}.fc1.weight"), s, v);
        put_tensor(
            &mut tensors,
            &format!("{base}.fc1.bias"),
            vec![ffn],
            rng.vec(ffn, 0.01),
        );
        let (s, v) = rand(&mut rng, vec![d_model, ffn]);
        put_tensor(&mut tensors, &format!("{base}.fc2.weight"), s, v);
        put_tensor(
            &mut tensors,
            &format!("{base}.fc2.bias"),
            vec![d_model],
            rng.vec(d_model, 0.01),
        );
        ln(&mut tensors, &format!("{base}.final_layer_norm"));
    }
    ln(&mut tensors, "model.encoder.layer_norm");

    // Decoder embeddings + final layer norm.
    let (embed_tokens, embed_positions, dec_ln_w, dec_ln_b) = match &opts.bias {
        SyntheticBias::Random => (
            rng.vec(vocab_size * d_model, 0.05),
            rng.vec(max_target * d_model, 0.05),
            vec![1.0f32; d_model],
            vec![0.0f32; d_model],
        ),
        SyntheticBias::ConstantLogits(entries) => {
            let mut emb = vec![0.0f32; vocab_size * d_model];
            for &(id, score) in entries {
                emb[id as usize * d_model] = score;
            }
            let mut b = vec![0.0f32; d_model];
            b[0] = 1.0;
            (
                emb,
                vec![0.0f32; max_target * d_model],
                vec![0.0f32; d_model],
                b,
            )
        }
        SyntheticBias::PositionalLogits {
            pos0_winner,
            pos2_winner,
            open_ts,
        } => {
            let half_a = [
                5.0, 5.0, 5.0, 5.0, -5.0, -5.0, -5.0, -5.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ];
            let half_b = [
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0, 5.0, 5.0, 5.0, -5.0, -5.0, -5.0, -5.0,
            ];
            let half_b_ts = [
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 3.0, 3.0, 3.0, -3.0, -3.0, -3.0, -3.0,
            ];
            let mut emb = vec![0.0f32; vocab_size * d_model];
            if let Some(id) = pos0_winner {
                emb[*id as usize * d_model..(*id as usize + 1) * d_model].copy_from_slice(&half_a);
            }
            emb[*pos2_winner as usize * d_model..(*pos2_winner as usize + 1) * d_model]
                .copy_from_slice(&half_b);
            emb[*open_ts as usize * d_model..(*open_ts as usize + 1) * d_model]
                .copy_from_slice(&half_b_ts);

            let mut pos = vec![0.0f32; max_target * d_model];
            if pos0_winner.is_some() {
                pos[0..d_model].copy_from_slice(&half_a);
            }
            for p in 2..max_target {
                pos[p * d_model..(p + 1) * d_model].copy_from_slice(&half_b);
            }
            (emb, pos, vec![1.0f32; d_model], vec![0.0f32; d_model])
        }
    };
    put_tensor(
        &mut tensors,
        "model.decoder.embed_tokens.weight",
        vec![vocab_size, d_model],
        embed_tokens,
    );
    put_tensor(
        &mut tensors,
        "model.decoder.embed_positions.weight",
        vec![max_target, d_model],
        embed_positions,
    );
    for i in 0..opts.decoder_layers {
        let base = format!("model.decoder.layers.{i}");
        attn_block(
            &mut rng,
            &mut tensors,
            &format!("{base}.self_attn"),
            false,
            zero_block,
        );
        ln(&mut tensors, &format!("{base}.self_attn_layer_norm"));
        attn_block(
            &mut rng,
            &mut tensors,
            &format!("{base}.encoder_attn"),
            true,
            zero_block,
        );
        let (s, v) = maybe_rand(&mut rng, vec![ffn, d_model], zero_block);
        put_tensor(&mut tensors, &format!("{base}.fc1.weight"), s, v);
        put_tensor(
            &mut tensors,
            &format!("{base}.fc1.bias"),
            vec![ffn],
            if zero_block {
                vec![0.0f32; ffn]
            } else {
                rng.vec(ffn, 0.01)
            },
        );
        let (s, v) = maybe_rand(&mut rng, vec![d_model, ffn], zero_block);
        put_tensor(&mut tensors, &format!("{base}.fc2.weight"), s, v);
        put_tensor(
            &mut tensors,
            &format!("{base}.fc2.bias"),
            vec![d_model],
            if zero_block {
                vec![0.0f32; d_model]
            } else {
                rng.vec(d_model, 0.01)
            },
        );
        ln(&mut tensors, &format!("{base}.final_layer_norm"));
    }
    put_tensor(
        &mut tensors,
        "model.decoder.layer_norm.weight",
        vec![d_model],
        dec_ln_w,
    );
    put_tensor(
        &mut tensors,
        "model.decoder.layer_norm.bias",
        vec![d_model],
        dec_ln_b,
    );

    let dtype = if use_f16 {
        safetensors::Dtype::F16
    } else {
        safetensors::Dtype::F32
    };
    let views: Vec<(String, safetensors::tensor::TensorView<'_>)> = tensors
        .iter()
        .map(|(name, shape, bytes)| {
            (
                name.clone(),
                safetensors::tensor::TensorView::new(dtype, shape.clone(), bytes)
                    .expect("tensor view"),
            )
        })
        .collect();
    let encoded = safetensors::serialize(views, None).expect("serialize safetensors");
    std::fs::write(dir.join("model.safetensors"), encoded).expect("write weights");
}

fn write_synthetic_whisper(
    dir: &std::path::Path,
    num_mel_bins: usize,
    encoder_layers: usize,
    decoder_layers: usize,
) {
    write_synthetic_whisper_with_opts(
        dir,
        &SyntheticWhisperOpts::random(num_mel_bins, encoder_layers, decoder_layers),
    );
}

fn whisper_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cc-whisper-t2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

#[test]
fn m101_t2_whisper_mel_window_pads_silence_floor_and_crops_long_audio() {
    let (flat, dur_ms) = build_whisper_mel_window(&tone(1.0, 440.0), 80).expect("mel window");
    assert_eq!(dur_ms, 1000);
    assert_eq!(flat.len(), 80 * WHISPER_MEL_FRAMES);
    let global_min = flat.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(
        global_min < -0.25,
        "Whisper silence floor should be well below 0.0, got {global_min}"
    );
    for bin in 0..80 {
        let row = &flat[bin * WHISPER_MEL_FRAMES..(bin + 1) * WHISPER_MEL_FRAMES];
        for (frame, &val) in row.iter().enumerate().skip(150) {
            assert!(
                (val - global_min).abs() < 1e-5 && val < -0.25,
                "bin {bin} frame {frame} should sit at silence floor {global_min}, got {val}"
            );
        }
    }

    // Inputs longer than 30 s are cropped to 30_000 ms before FFT.
    let (flat_long, dur_long) =
        build_whisper_mel_window(&tone(35.0, 440.0), 80).expect("long mel window");
    assert_eq!(dur_long, 30_000);
    assert_eq!(flat_long.len(), 80 * WHISPER_MEL_FRAMES);
}

#[test]
fn m101_t2_whisper_loads_and_runs_synthetic_80_and_128_mel_models() {
    // Deterministic biased models verify non-vacuous word/time/confidence
    // output across both 80-mel F32 (`.en`) and 128-mel F16 (`large-v3-turbo`).
    let hello_bias = SyntheticBias::ConstantLogits(vec![(16, 5.0), (9, 10.0)]);
    for (id, opts, label, expect_hello) in [
        (
            ModelId::WhisperTinyEn,
            SyntheticWhisperOpts {
                use_f16: false,
                include_nospeech: false,
                bias: hello_bias.clone(),
                ..SyntheticWhisperOpts::random(80, 1, 1)
            },
            "tiny80",
            true,
        ),
        (
            ModelId::WhisperLargeV3Turbo,
            SyntheticWhisperOpts {
                use_f16: true,
                bias: hello_bias,
                ..SyntheticWhisperOpts::random(128, 2, 1)
            },
            "turbo128f16",
            true,
        ),
        (
            ModelId::WhisperBaseEn,
            SyntheticWhisperOpts::random(80, 1, 1),
            "base80",
            false,
        ),
        (
            ModelId::WhisperSmallEn,
            SyntheticWhisperOpts::random(80, 1, 1),
            "small80",
            false,
        ),
        (
            ModelId::WhisperMediumEn,
            SyntheticWhisperOpts::random(80, 1, 1),
            "medium80",
            false,
        ),
    ] {
        let dir = whisper_temp_dir(label);
        write_synthetic_whisper_with_opts(&dir, &opts);
        let transcriber = load_transcriber(id, &dir, false)
            .unwrap_or_else(|e| panic!("{label} should load: {e}"));
        assert_eq!(transcriber.model_id(), id);
        let words = transcriber
            .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{label} should run: {e}"));
        if expect_hello {
            assert!(
                !words.is_empty(),
                "{label} deterministic model should produce words"
            );
            assert_eq!(words[0].text, "Hello", "{label} words: {words:?}");
        }
        for w in &words {
            assert!(w.start_ms <= w.end_ms, "{label} word {:?}", w.text);
            assert!(w.end_ms <= 1000, "{label} word end {:?}", w.end_ms);
            if let Some(c) = w.confidence {
                assert!(
                    c.is_finite() && (0.0..=1.0).contains(&c),
                    "{label} conf {c}"
                );
            }
        }
        assert!(words.windows(2).all(|p| p[1].start_ms >= p[0].start_ms));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn m101_t2_whisper_no_speech_skip_en_nocaptions_and_multilingual_sot_position() {
    // (a) English-only `.en` tokenizer with `<|nocaptions|>` and no `<|nospeech|>`:
    // dominating `<|nocaptions|>` (id 5) at SOT skips the chunk cleanly.
    let dir_en = whisper_temp_dir("en-nocaptions");
    write_synthetic_whisper_with_opts(
        &dir_en,
        &SyntheticWhisperOpts {
            include_nospeech: false,
            bias: SyntheticBias::ConstantLogits(vec![(5, 12.0), (16, 5.0), (9, 8.0)]),
            ..SyntheticWhisperOpts::random(80, 1, 1)
        },
    );
    let en = load_transcriber(ModelId::WhisperTinyEn, &dir_en, false).expect("load .en");
    let words_en = en
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("run .en");
    assert!(
        words_en.is_empty(),
        "expected <|nocaptions|> skip on .en model, got {words_en:?}"
    );
    let _ = std::fs::remove_dir_all(&dir_en);

    // (b) Multilingual `large-v3-turbo`: `<|nospeech|>` (id 4) dominates at
    // prompt position 0 (after `<|startoftranscript|>`) while `"ĠHello"` (id 9)
    // dominates at prompt position 2 (after `<|transcribe|>`).
    let dir_multi_skip = whisper_temp_dir("multi-nospeech-pos0");
    write_synthetic_whisper_with_opts(
        &dir_multi_skip,
        &SyntheticWhisperOpts {
            bias: SyntheticBias::PositionalLogits {
                pos0_winner: Some(4),
                pos2_winner: 9,
                open_ts: 16,
            },
            ..SyntheticWhisperOpts::random(128, 1, 1)
        },
    );
    let multi_skip =
        load_transcriber(ModelId::WhisperLargeV3Turbo, &dir_multi_skip, false).expect("load");
    let skipped = multi_skip
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("run skip");
    assert!(
        skipped.is_empty(),
        "expected <|nospeech|> at position 0 to skip chunk, got {skipped:?}"
    );
    let _ = std::fs::remove_dir_all(&dir_multi_skip);

    // Control: turning off the position-0 `<|nospeech|>` winner leaves
    // position 2 intact and produces `"Hello"`.
    let dir_multi_keep = whisper_temp_dir("multi-speech-pos0");
    write_synthetic_whisper_with_opts(
        &dir_multi_keep,
        &SyntheticWhisperOpts {
            bias: SyntheticBias::PositionalLogits {
                pos0_winner: None,
                pos2_winner: 9,
                open_ts: 16,
            },
            ..SyntheticWhisperOpts::random(128, 1, 1)
        },
    );
    let multi_keep =
        load_transcriber(ModelId::WhisperLargeV3Turbo, &dir_multi_keep, false).expect("load");
    let kept = multi_keep
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("run keep");
    assert_eq!(
        kept.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        vec!["Hello"]
    );
    let _ = std::fs::remove_dir_all(&dir_multi_keep);
}

#[test]
fn m101_t2_whisper_grammar_monotonic_non_empty_and_suppresses_all_specials() {
    let specials = SpecialTokens {
        sot: 1,
        eot: 0,
        transcribe: 2,
        translate: Some(7),
        no_timestamps: Some(6),
        en: Some(3),
        nospeech: Some(4),
        nocaptions: Some(5),
    };
    let mut ts = HashMap::new();
    ts.insert(16u32, 0u64); // <|0.00|>
    ts.insert(17u32, 2500u64); // <|2.50|>
    ts.insert(18u32, 5000u64); // <|5.00|>
    ts.insert(19u32, 7500u64); // <|7.50|>

    // After opening <|0.00|> with no text yet, ALL timestamps are masked
    // (forbidding empty `<|t|><|t|>` segments), while word 9 and EOT stay open.
    let mut logits = vec![1.0f32; 24];
    apply_grammar(
        &mut logits,
        &GrammarState {
            has_timestamps: true,
            open_segment: Some(0),
            last_timestamp_ms: Some(0),
            segment_has_text: false,
        },
        &ts,
        &specials,
        &[11, 12],
    );
    assert!(logits[16].is_infinite() && logits[16].is_sign_negative());
    assert!(logits[18].is_infinite() && logits[18].is_sign_negative());
    assert!(logits[9].is_finite());
    assert!(logits[0].is_finite());
    assert!(logits[11].is_infinite() && logits[12].is_infinite());

    // After emitting text inside segment [5000, ...), timestamps < 5000 are
    // masked and timestamps >= 5000 are allowed.
    let mut logits = vec![1.0f32; 24];
    apply_grammar(
        &mut logits,
        &GrammarState {
            has_timestamps: true,
            open_segment: Some(5000),
            last_timestamp_ms: Some(5000),
            segment_has_text: true,
        },
        &ts,
        &specials,
        &[],
    );
    assert!(logits[16].is_infinite());
    assert!(logits[17].is_infinite());
    assert!(logits[18].is_finite());
    assert!(logits[19].is_finite());
    assert!(logits[9].is_finite());

    // After segment 1 closes at 5000, no segment is open: words and timestamps
    // < 5000 are masked, while EOT and timestamps >= 5000 remain allowed.
    let mut logits = vec![1.0f32; 24];
    apply_grammar(
        &mut logits,
        &GrammarState {
            has_timestamps: true,
            open_segment: None,
            last_timestamp_ms: Some(5000),
            segment_has_text: false,
        },
        &ts,
        &specials,
        &[],
    );
    assert!(logits[9].is_infinite());
    assert!(logits[16].is_infinite());
    assert!(logits[17].is_infinite());
    assert!(logits[18].is_finite());
    assert!(logits[19].is_finite());
    assert!(logits[0].is_finite());

    // Loaded model suppresses extra special added tokens (`<|startofprev|>` id 11,
    // `<|de|>` id 12) even when `config.json` has `suppress_tokens: []`.
    let dir = whisper_temp_dir("suppress-specials");
    write_synthetic_whisper_with_opts(
        &dir,
        &SyntheticWhisperOpts {
            extra_specials: true,
            bias: SyntheticBias::ConstantLogits(vec![
                (11, 20.0), // <|startofprev|>
                (12, 18.0), // <|de|>
                (16, 5.0),  // <|0.00|>
                (9, 10.0),  // ĠHello
            ]),
            ..SyntheticWhisperOpts::random(128, 1, 1)
        },
    );
    let transcriber =
        load_transcriber(ModelId::WhisperLargeV3Turbo, &dir, false).expect("load turbo");
    let words = transcriber
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("run turbo");
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        vec!["Hello"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_t2_whisper_timestamp_tokens_and_word_grouping() {
    let mut stamps: HashMap<u32, u64> = HashMap::new();
    stamps.insert(100, 0);
    stamps.insert(101, 1000);
    stamps.insert(102, 2000);
    stamps.insert(103, 5000);
    let tok = |id: u32, text: &str, prob: f32| DecodedToken {
        id,
        text: text.to_owned(),
        prob,
    };
    let tokens = vec![
        tok(100, "<|0.00|>", 0.9),
        tok(1, "ĠHello", 0.8),
        tok(2, "ing", 0.6),
        tok(3, "Ġworld", 1.0),
        tok(101, "<|1.00|>", 0.9),
        tok(101, "<|1.00|>", 0.9),
        tok(4, " again", 0.5),
        tok(102, "<|2.00|>", 0.9),
    ];
    let words = extract_words(&tokens, &stamps, 2000, None);
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["Helloing", "world", "again"], "{words:?}");
    assert_eq!((words[0].start_ms, words[0].end_ms), (0, 615));
    assert_eq!((words[1].start_ms, words[1].end_ms), (615, 1000));
    assert_eq!((words[2].start_ms, words[2].end_ms), (1000, 2000));
    assert!((words[0].confidence.expect("c0") - 0.7).abs() < 1e-6);
    assert_eq!(words[1].confidence, Some(1.0));
    assert_eq!(words[2].confidence, Some(0.5));
    for w in &words {
        assert!(w.start_ms <= w.end_ms);
        assert!(w.end_ms <= 2000);
        let c = w.confidence.expect("confidence");
        assert!(c.is_finite() && (0.0..=1.0).contains(&c));
    }
    // Degenerate attention mass falls back to the same proportional times.
    let zeros = vec![0.0f64; tokens.len()];
    let with_attention = extract_words(&tokens, &stamps, 2000, Some(&zeros));
    let times: Vec<(u64, u64)> = with_attention
        .iter()
        .map(|w| (w.start_ms, w.end_ms))
        .collect();
    assert_eq!(times, vec![(0, 615), (615, 1000), (1000, 2000)]);

    // Bare space / newline / tab separator tokens preserve word breaks.
    let sep_tokens = vec![
        tok(100, "<|0.00|>", 0.9),
        tok(1, "Ġfoo", 0.9),
        tok(2, "Ġ", 0.9),
        tok(3, "bar", 0.9),
        tok(4, "Ċ", 0.9),
        tok(5, "baz", 0.9),
        tok(6, "ĉ", 0.9),
        tok(7, "qux", 0.9),
        tok(101, "<|1.00|>", 0.9),
    ];
    let sep_words = extract_words(&sep_tokens, &stamps, 1000, None);
    let sep_texts: Vec<&str> = sep_words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(sep_texts, vec!["foo", "bar", "baz", "qux"]);

    // Pre-timestamp tokens before `<|1.00|>` flush into `[0, 1000]` instead of
    // merging into `[1000, 2000]`, and timestamps past `chunk_duration_ms`
    // clamp before interpolation.
    let pre_tokens = vec![
        tok(1, "Ġintro", 0.9),
        tok(101, "<|1.00|>", 0.9),
        tok(2, "Ġbody", 0.8),
        tok(103, "<|5.00|>", 0.9),
    ];
    let pre_words = extract_words(&pre_tokens, &stamps, 2000, None);
    assert_eq!(pre_words.len(), 2, "{pre_words:?}");
    assert_eq!(pre_words[0].text, "intro");
    assert_eq!((pre_words[0].start_ms, pre_words[0].end_ms), (0, 1000));
    assert_eq!(pre_words[1].text, "body");
    assert_eq!((pre_words[1].start_ms, pre_words[1].end_ms), (1000, 2000));

    // Real GPT-2 ByteLevel BPE multi-byte UTF-8 sequences decode without mojibake.
    let byte_level_json = serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": [],
        "normalizer": null,
        "pre_tokenizer": {"type": "ByteLevel", "add_prefix_space": false, "trim_offsets": true, "use_regex": true},
        "post_processor": null,
        "decoder": {"type": "ByteLevel", "add_prefix_space": true, "trim_offsets": true, "use_regex": true},
        "model": {
            "type": "BPE",
            "vocab": {
                "Ġcaf": 1,
                "Ã©": 2,
                "Ġdon": 3,
                "âĢĻ": 4,
                "t": 5,
                "ĠâĢĶ": 6
            },
            "merges": []
        }
    });
    let byte_tok = tokenizers::Tokenizer::from_bytes(byte_level_json.to_string().as_bytes())
        .expect("byte-level tokenizer");
    let decode_ids = |ids: &[u32]| byte_tok.decode(ids, true).ok();
    let utf8_tokens = vec![
        tok(100, "<|0.00|>", 0.9),
        tok(1, "Ġcaf", 0.9),
        tok(2, "Ã©", 0.8),
        tok(3, "Ġdon", 0.9),
        tok(4, "âĢĻ", 0.9),
        tok(5, "t", 0.9),
        tok(6, "ĠâĢĶ", 0.9),
        tok(101, "<|1.00|>", 0.9),
    ];
    let utf8_words =
        extract_words_with_decoder(&utf8_tokens, &stamps, 1000, None, Some(&decode_ids));
    let utf8_texts: Vec<&str> = utf8_words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(utf8_texts, vec!["café", "don\u{2019}t", "\u{2014}"]);
}

#[test]
fn m101_t2_whisper_repetition_guard_and_cancel() {
    assert_eq!(repetition_truncation(&[9, 9, 9, 9]), Some(1));
    assert_eq!(repetition_truncation(&[5, 1, 2, 1, 2, 1, 2, 1, 2]), Some(3));
    assert_eq!(repetition_truncation(&[1, 2, 3, 4, 5, 6]), None);
    assert_eq!(repetition_truncation(&[7, 7, 7]), None);

    let specials = SpecialTokens {
        sot: 1,
        eot: 0,
        transcribe: 2,
        translate: Some(7),
        no_timestamps: Some(6),
        en: Some(3),
        nospeech: Some(4),
        nocaptions: Some(5),
    };
    assert_eq!(prompt_tokens(&specials, false), vec![1]);
    assert_eq!(prompt_tokens(&specials, true), vec![1, 3, 2]);

    // Biased model emits `<|0.00|>` then `"ĠHello"` forever; repetition guard
    // stops the decode loop early and keeps a single `"Hello"` word.
    let dir = whisper_temp_dir("repeat-and-cancel");
    write_synthetic_whisper_with_opts(
        &dir,
        &SyntheticWhisperOpts {
            include_nospeech: false,
            bias: SyntheticBias::ConstantLogits(vec![(16, 5.0), (9, 10.0)]),
            ..SyntheticWhisperOpts::random(80, 1, 1)
        },
    );
    let transcriber = load_transcriber(ModelId::WhisperTinyEn, &dir, false).expect("load");
    let words = transcriber
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("repeating model should terminate cleanly");
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        vec!["Hello"],
        "repetition guard should truncate repeating output to one word"
    );

    // Entry cancellation at `transcribe_chunk`.
    let cancelled = transcriber.transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(true));
    assert!(
        matches!(cancelled, Err(TranscribeError::Cancelled)),
        "{cancelled:?}"
    );

    // Direct `decode_chunk` tests: repetition truncation inside the decode loop,
    // empty-prompt rejection, and cancellation inside the decode loop.
    let cfg = crate::whisper::WhisperConfig::parse(
        &std::fs::read_to_string(dir.join("config.json")).expect("cfg"),
    )
    .expect("parse cfg");
    let device = candle_core::Device::Cpu;
    let vb = crate::safetensors_safe::load_safetensors_files(
        &[dir.join("model.safetensors")],
        candle_core::DType::F32,
        &device,
    )
    .expect("vb");
    let mut model = crate::whisper::fast_model::FastWhisper::load(
        &vb,
        &cfg,
        crate::whisper::fast_model::WhisperPrecision::F32,
    )
    .expect("whisper");
    let encoder_out =
        candle_core::Tensor::zeros((1, 1500, cfg.d_model), candle_core::DType::F32, &device)
            .expect("enc");
    let mut ts = HashMap::new();
    ts.insert(16u32, 0u64);
    let resolve = |id: u32| {
        if id == 9 {
            "ĠHello".to_owned()
        } else {
            String::new()
        }
    };

    // Empty prompt returns Run error instead of panicking.
    let empty_err = decode_chunk(
        &mut model,
        &DecodeParams {
            encoder_out: &encoder_out,
            prompt: &[],
            timestamp_ms: &ts,
            specials: &specials,
            suppress: &[],
            device: &device,
            cancel: &AtomicBool::new(false),
            resolve_text: &resolve,
        },
    );
    assert!(matches!(empty_err, Err(TranscribeError::Run(_))));

    // Running `decode_chunk` directly hits the repetition guard at 2 kept tokens.
    model.reset_kv_cache();
    let decoded = decode_chunk(
        &mut model,
        &DecodeParams {
            encoder_out: &encoder_out,
            prompt: &[1],
            timestamp_ms: &ts,
            specials: &specials,
            suppress: &[],
            device: &device,
            cancel: &AtomicBool::new(false),
            resolve_text: &resolve,
        },
    )
    .expect("decode_chunk");
    let ids: Vec<u32> = decoded.iter().map(|t| t.id).collect();
    assert_eq!(ids, vec![16, 9]);

    // Cancellation checked directly inside `decode_chunk`'s loop.
    model.reset_kv_cache();
    let loop_cancelled = decode_chunk(
        &mut model,
        &DecodeParams {
            encoder_out: &encoder_out,
            prompt: &[1],
            timestamp_ms: &ts,
            specials: &specials,
            suppress: &[],
            device: &device,
            cancel: &AtomicBool::new(true),
            resolve_text: &resolve,
        },
    );
    assert!(matches!(loop_cancelled, Err(TranscribeError::Cancelled)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m107_s5_incremental_decode_matches_full_prefix() {
    use candle_core::{Device, Tensor};

    let dir = whisper_temp_dir("m107-s5-incremental");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let cfg = crate::whisper::WhisperConfig::parse(
        &std::fs::read_to_string(dir.join("config.json")).expect("cfg"),
    )
    .expect("parse cfg");
    let device = Device::Cpu;
    let vb = crate::safetensors_safe::load_safetensors_files(
        &[dir.join("model.safetensors")],
        candle_core::DType::F32,
        &device,
    )
    .expect("vb");
    let mut model = crate::whisper::fast_model::FastWhisper::load(
        &vb,
        &cfg,
        crate::whisper::fast_model::WhisperPrecision::F32,
    )
    .expect("whisper");
    let xa = Tensor::zeros((1, 5, cfg.d_model), candle_core::DType::F32, &device).expect("xa");
    let ids: &[u32] = &[1, 2, 3];
    let input = Tensor::new(ids, &device)
        .expect("input")
        .unsqueeze(0)
        .expect("unsqueeze");
    model.reset_kv_cache();
    let full = model
        .decoder
        .forward_step(&input, &xa, 0, true)
        .expect("full prefix");

    // One token per step against the self-attention cache must land on
    // the same hidden rows as feeding the whole prefix at once.
    model.reset_kv_cache();
    let mut rows = Vec::new();
    for (step, id) in ids.iter().enumerate() {
        let one = Tensor::new(&[*id], &device)
            .expect("one")
            .unsqueeze(0)
            .expect("unsqueeze");
        rows.push(
            model
                .decoder
                .forward_step(&one, &xa, step, step == 0)
                .expect("step"),
        );
    }
    let stepped = Tensor::cat(&rows, 1).expect("cat");
    let diff = (&full - &stepped)
        .expect("subtract")
        .abs()
        .expect("abs")
        .max_all()
        .expect("max")
        .to_scalar::<f32>()
        .expect("scalar");
    assert!(diff < 1e-4, "stepped decode differs by {diff}");

    // The vocabulary head on the last row agrees either way.
    let last_full = full.narrow(1, 2, 1).expect("narrow");
    let last_stepped = stepped.narrow(1, 2, 1).expect("narrow");
    let logits_full = model.decoder.project_single(&last_full).expect("project");
    let logits_stepped = model
        .decoder
        .project_single(&last_stepped)
        .expect("project");
    let logit_diff = logits_full
        .iter()
        .zip(&logits_stepped)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(logit_diff < 1e-4, "logits differ by {logit_diff}");

    // After a reset the cross-attention cache is rebuilt, so the same
    // prefix reproduces the same rows instead of reusing stale keys.
    model.reset_kv_cache();
    let again = model
        .decoder
        .forward_step(&input, &xa, 0, true)
        .expect("again");
    let diff = (&full - &again)
        .expect("subtract")
        .abs()
        .expect("abs")
        .max_all()
        .expect("max")
        .to_scalar::<f32>()
        .expect("scalar");
    assert!(diff < 1e-4, "reset decode differs by {diff}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m107_s5_precision_is_f32_on_cpu_and_f16_only_on_metal() {
    use crate::whisper::fast_model::WhisperPrecision;

    assert_eq!(
        WhisperPrecision::F32.compute_dtype(),
        candle_core::DType::F32
    );
    assert_eq!(
        WhisperPrecision::F16.compute_dtype(),
        candle_core::DType::F16
    );
    assert_eq!(
        WhisperPrecision::for_device(&candle_core::Device::Cpu),
        WhisperPrecision::F32
    );
}

#[test]
fn m101_t2_whisper_damaged_files_return_model_error() {
    // Empty directory: everything missing.
    let dir = whisper_temp_dir("empty");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "empty dir");
    let _ = std::fs::remove_dir_all(&dir);

    // Corrupt config.json.
    let dir = whisper_temp_dir("badconfig");
    write_synthetic_whisper(&dir, 80, 1, 1);
    std::fs::write(dir.join("config.json"), "this is not json").expect("corrupt");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "bad config");
    let _ = std::fs::remove_dir_all(&dir);

    // Invalid dimension: d_model = 0.
    let dir = whisper_temp_dir("zerodmodel");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let mut cfg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).expect("cfg"))
            .expect("cfg json");
    cfg["d_model"] = serde_json::json!(0);
    std::fs::write(dir.join("config.json"), cfg.to_string()).expect("cfg0");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "d_model 0");
    let _ = std::fs::remove_dir_all(&dir);

    // Hostile max_target_positions < 4.
    let dir = whisper_temp_dir("smalltarget");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let mut cfg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).expect("cfg"))
            .expect("cfg json");
    cfg["max_target_positions"] = serde_json::json!(2);
    std::fs::write(dir.join("config.json"), cfg.to_string()).expect("cfg target");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(
        matches!(&r, Err(TranscribeError::Model(_))),
        "max_target_positions = 2"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Hostile max_source_positions < 1500.
    let dir = whisper_temp_dir("smallsource");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let mut cfg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).expect("cfg"))
            .expect("cfg json");
    cfg["max_source_positions"] = serde_json::json!(100);
    std::fs::write(dir.join("config.json"), cfg.to_string()).expect("cfg source");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(
        matches!(&r, Err(TranscribeError::Model(_))),
        "max_source_positions = 100"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Truncated weights.
    let dir = whisper_temp_dir("truncated");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let weights = std::fs::read(dir.join("model.safetensors")).expect("weights");
    std::fs::write(dir.join("model.safetensors"), &weights[..weights.len() / 2]).expect("truncate");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "truncated");
    let _ = std::fs::remove_dir_all(&dir);

    // Missing tokenizer.json.
    let dir = whisper_temp_dir("notokenizer");
    write_synthetic_whisper(&dir, 80, 1, 1);
    std::fs::remove_file(dir.join("tokenizer.json")).expect("remove tokenizer");
    let r = load_transcriber(ModelId::WhisperTinyEn, &dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "no tokenizer");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs COURSECRAFT_WHISPER_DIR and COURSECRAFT_WHISPER_WAV (spliced sample A)"]
fn m101_t2_whisper_real_model_transcribes() {
    let dir = std::env::var("COURSECRAFT_WHISPER_DIR").expect("set COURSECRAFT_WHISPER_DIR");
    let wav = std::env::var("COURSECRAFT_WHISPER_WAV")
        .expect("set COURSECRAFT_WHISPER_WAV to spliced sample A");
    let dir = std::path::Path::new(&dir);
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("config.json")).expect("model config"))
            .expect("valid config");
    let id = match config["d_model"].as_u64() {
        Some(384) => ModelId::WhisperTinyEn,
        Some(512) => ModelId::WhisperBaseEn,
        Some(768) => ModelId::WhisperSmallEn,
        Some(1024) => ModelId::WhisperMediumEn,
        Some(1280) => ModelId::WhisperLargeV3Turbo,
        _ => panic!("unknown Whisper model width"),
    };
    let transcriber = load_transcriber(id, dir, false).expect("real model loads");
    let samples =
        crate::audio::decode_to_16k_mono(&std::fs::read(wav).expect("spoken WAV"), Some("wav"))
            .expect("spoken samples");
    let words = transcriber
        .transcribe_chunk(&samples, &AtomicBool::new(false))
        .expect("real model runs");
    let text = words
        .iter()
        .map(|w| w.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        words.len() >= 7
            && text.contains("welcome")
            && text.contains("slide")
            && text.contains("narration"),
        "{text}"
    );
    assert!(words.windows(2).all(|p| p[0].start_ms <= p[1].start_ms));
    for w in &words {
        assert!(
            w.start_ms <= w.end_ms && w.end_ms <= crate::duration_ms(&samples),
            "{w:?}"
        );
    }
    assert!(
        (7000..=9000).contains(&crate::duration_ms(&samples)),
        "use the spliced sample A fixture"
    );
    for (text, expected) in [("welcome", 0), ("slide", 4832), ("narration", 6876)] {
        let recognized = words
            .iter()
            .find(|word| word.text.to_lowercase().contains(text))
            .expect("recognized word");
        assert!(
            recognized.start_ms.abs_diff(expected) <= 1200,
            "word time outside raw Whisper tolerance: {recognized:?}"
        );
    }
}

#[test]
fn m101_final_overlap_is_bounded_and_cancellable() {
    let samples = tone(35.0, 440.0);
    let chunks = split_chunks(&samples, 3600, 3599);
    assert!(chunks.len() >= 2 && chunks.len() <= 4);
    for chunk in &chunks {
        assert!(chunk.samples.len() <= 32 * 16000);
        assert_eq!(
            chunk.samples.as_ptr(),
            samples[chunk.start_sample..].as_ptr()
        );
    }
    assert_eq!(chunks.last().unwrap().end_sample(), samples.len());
    let model = MockTranscriber::new(ModelId::ParakeetTdt06bV2, vec![word("word", 100, 200)]);
    let mut progress = Vec::new();
    let transcript = transcribe_samples(
        &samples,
        Some(&model),
        None,
        &TranscribeOptions {
            chunk_secs: 3600,
            overlap_secs: 3599,
            ..Default::default()
        },
        &AtomicBool::new(false),
        &mut |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert_eq!(model.calls.load(Ordering::Relaxed), chunks.len());
    assert_eq!(
        progress,
        (0..=chunks.len())
            .map(|done| (done, chunks.len()))
            .collect::<Vec<_>>()
    );
    assert!(!transcript.words.is_empty());
    let checks = std::cell::Cell::new(0);
    assert!(matches!(
        crate::chunk::split_chunks_cancellable(&samples, 3600, 3599, || {
            checks.set(checks.get() + 1);
            checks.get() > 1
        }),
        Err(TranscribeError::Cancelled)
    ));
}

#[test]
fn m101_final_sharpening_keeps_whisper_on_proportional_fallback() {
    struct Fallback;
    impl ForcedAligner for Fallback {
        fn align(
            &self,
            _: &[f32],
            words: &[String],
            _: &AtomicBool,
        ) -> Result<Vec<TranscriptWord>, TranscribeError> {
            Ok(words
                .iter()
                .map(|text| TranscriptWord {
                    text: text.clone(),
                    start_ms: 500,
                    end_ms: 900,
                    confidence: Some(0.0),
                })
                .collect())
        }
    }
    let raw = vec![word("Welcome", 12, 399)];
    let model = MockTranscriber::new(ModelId::WhisperTinyEn, raw.clone());
    let samples = tone(1.0, 440.0);
    let transcript = transcribe_samples(
        &samples,
        Some(&model),
        Some(&Fallback),
        &TranscribeOptions::default(),
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(transcript.words, raw);
    assert_eq!(transcript.aligner, None);
    let scripted = transcribe_samples(
        &samples,
        None,
        Some(&Fallback),
        &TranscribeOptions {
            script_hint: Some("Welcome".to_owned()),
            ..Default::default()
        },
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(scripted.words[0].confidence, Some(0.0));
}

#[test]
fn m101_final_public_model_loaders_refuse_oversized_files() {
    let whisper = whisper_temp_dir("final-oversized");
    write_synthetic_whisper(&whisper, 80, 1, 1);
    let sparse = std::fs::OpenOptions::new()
        .write(true)
        .open(whisper.join("model.safetensors"))
        .unwrap();
    sparse.set_len(7 * 1024 * 1024 * 1024).unwrap();
    drop(sparse);
    assert!(matches!(
        load_transcriber(ModelId::WhisperTinyEn, &whisper, false),
        Err(TranscribeError::Model(_))
    ));
    let tokenizer = std::fs::OpenOptions::new()
        .write(true)
        .open(whisper.join("tokenizer.json"))
        .unwrap();
    tokenizer.set_len(33 * 1024 * 1024).unwrap();
    drop(tokenizer);
    assert!(
        matches!(load_transcriber(ModelId::WhisperTinyEn, &whisper, false), Err(TranscribeError::Model(m)) if m.contains("tokenizer"))
    );
    let helper = whisper_temp_dir("final-helper-oversized");
    write_synthetic_wav2vec2(&helper, false);
    let sparse = std::fs::OpenOptions::new()
        .write(true)
        .open(helper.join("model.safetensors"))
        .unwrap();
    sparse.set_len(7 * 1024 * 1024 * 1024).unwrap();
    drop(sparse);
    assert!(matches!(
        load_aligner(&helper, false),
        Err(TranscribeError::Model(_))
    ));
    #[cfg(unix)]
    {
        write_synthetic_whisper(&whisper, 80, 1, 1);
        let weights = whisper.join("model.safetensors");
        std::fs::remove_file(&weights).unwrap();
        std::os::unix::fs::symlink(helper.join("model.safetensors"), &weights).unwrap();
        assert!(
            matches!(load_transcriber(ModelId::WhisperTinyEn, &whisper, false), Err(TranscribeError::Model(m)) if m.contains("Invalid model file"))
        );
    }
    let _ = std::fs::remove_dir_all(whisper);
    let _ = std::fs::remove_dir_all(helper);
}

#[test]
fn m101_final_cancel_completed_part_and_last_byte() {
    let body = vec![17; 5000];
    let (spec, files) = test_spec(&body);
    let root = temp_root("final-cancel");
    let paths = ModelPaths::for_spec(&root, &spec);
    let fetch = mem_fetch(body.clone(), false, 0, None);
    let progress = Progress::default();
    let result = download_files(
        spec.repo,
        spec.revision,
        files,
        &paths,
        &fetch,
        &progress,
        &|| {
            if progress.done.load(Ordering::Relaxed) >= body.len() as u64 {
                progress.cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert_eq!(result, Err(DownloadError::Cancelled));
    let part = paths.staging.join("weights/model.bin.part");
    assert_eq!(std::fs::metadata(&part).unwrap().len(), body.len() as u64);
    assert!(!paths.install.exists());
    assert_eq!(
        download_files(
            spec.repo,
            spec.revision,
            files,
            &paths,
            &fetch,
            &progress,
            &|| {}
        ),
        Err(DownloadError::Cancelled)
    );
    assert!(part.exists());
    progress.cancel.store(false, Ordering::Relaxed);
    download_files(
        spec.repo,
        spec.revision,
        files,
        &paths,
        &fetch,
        &progress,
        &|| {},
    )
    .unwrap();
    assert!(paths.install.join("installed.json").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore = "needs COURSECRAFT_ALIGNER_DIR and COURSECRAFT_WHISPER_WAV (spliced sample A)"]
fn m101_final_real_helper_sample_a() {
    let dir = std::env::var("COURSECRAFT_ALIGNER_DIR").expect("set COURSECRAFT_ALIGNER_DIR");
    let wav = std::env::var("COURSECRAFT_WHISPER_WAV")
        .expect("set COURSECRAFT_WHISPER_WAV to spliced sample A");
    let aligner = load_aligner(std::path::Path::new(&dir), false).expect("real helper loads");
    let samples =
        crate::audio::decode_to_16k_mono(&std::fs::read(wav).unwrap(), Some("wav")).unwrap();
    let script = "Welcome to CourseCraft. Let's sync this slide to your narration.";
    let transcript = transcribe_samples(
        &samples,
        None,
        Some(aligner.as_ref()),
        &TranscribeOptions {
            script_hint: Some(script.to_owned()),
            ..Default::default()
        },
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(
        transcript
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>(),
        script.split_whitespace().collect::<Vec<_>>()
    );
    assert!(
        transcript
            .words
            .iter()
            .all(|w| w.confidence.is_some_and(|c| c > 0.0)
                && w.start_ms <= w.end_ms
                && w.end_ms <= crate::duration_ms(&samples))
    );
    for (word, onset) in transcript
        .words
        .iter()
        .zip([0, 791, 1410, 2747, 3495, 4206, 4832, 5613, 6232, 6876])
    {
        assert!(word.start_ms.abs_diff(onset) <= 300, "{word:?}");
    }
}

// ---------------------------------------------------------------- wav2vec2 aligner (t3)

fn synthetic_ctc_tokens() -> Vec<String> {
    let mut tokens = vec![
        "<pad>".to_owned(),
        "<s>".to_owned(),
        "</s>".to_owned(),
        "<unk>".to_owned(),
        "|".to_owned(),
    ];
    for c in 'A'..='Z' {
        tokens.push(c.to_string());
    }
    tokens.push("'".to_owned());
    tokens
}

fn synthetic_ctc_vocab() -> CtcVocab {
    let mut map = serde_json::Map::new();
    for (id, tok) in synthetic_ctc_tokens().iter().enumerate() {
        map.insert(tok.clone(), serde_json::json!(id));
    }
    let text = serde_json::Value::Object(map).to_string();
    CtcVocab::parse(&text, Some(32)).expect("synthetic vocab parses")
}

fn emissions_for_tokens(frames: &[usize], vocab_size: usize) -> Vec<Vec<f32>> {
    frames
        .iter()
        .map(|&hot| {
            let mut row = vec![-9.0f32; vocab_size];
            if hot < vocab_size {
                row[hot] = -0.01;
            }
            row
        })
        .collect()
}

#[test]
fn m101_t3_ctc_viterbi_recovers_exact_word_spans_and_confidence() {
    let vocab = synthetic_ctc_vocab();
    assert_eq!(vocab.len(), 32);
    let id = |s: &str| vocab.token_to_id(s).expect("token id");
    // blank H E L blank L O blank | blank W O R L D blank blank
    let frames: Vec<usize> = [
        id("<pad>"),
        id("H"),
        id("E"),
        id("L"),
        id("<pad>"),
        id("L"),
        id("O"),
        id("<pad>"),
        id("|"),
        id("<pad>"),
        id("W"),
        id("O"),
        id("R"),
        id("L"),
        id("D"),
        id("<pad>"),
        id("<pad>"),
    ]
    .to_vec();
    let emissions = emissions_for_tokens(&frames, 32);
    let words = vec!["Hello,".to_owned(), "world!".to_owned()];
    let aligned = align_emissions(&emissions, &words, &vocab, 320, 340);
    assert_eq!(aligned.len(), 2, "{aligned:?}");
    assert_eq!(aligned[0].text, "Hello,");
    assert_eq!(aligned[1].text, "world!");
    assert_eq!((aligned[0].start_ms, aligned[0].end_ms), (20, 140));
    assert_eq!((aligned[1].start_ms, aligned[1].end_ms), (200, 300));
    for w in &aligned {
        let c = w.confidence.expect("confidence");
        assert!(c > 0.9, "high confidence expected, got {c}");
    }
}

#[test]
fn m101_t3_checkpointed_path_above_120_million_cells() {
    let vocab = synthetic_ctc_vocab();
    let words = vec!["AB".repeat(60); 65];
    let mut hot = vec![0; 17];
    for (i, word) in words.iter().enumerate() {
        if i != 0 {
            hot.push(vocab.delimiter_id().unwrap());
        }
        hot.extend(normalize_word_to_tokens(word, &vocab));
    }
    assert!(hot.len() * (2 * (hot.len() - 17) + 1) > 120_000_000);
    let aligned = align_emissions(&emissions_for_tokens(&hot, 32), &words, &vocab, 320, 0);
    assert_eq!(aligned.len(), words.len());
    for (i, word) in aligned.iter().enumerate() {
        let start = 340 + i as u64 * 2420;
        assert_eq!((word.start_ms, word.end_ms), (start, start + 2400));
        assert!(word.confidence.unwrap() > 0.9);
    }
}

#[test]
fn m101_t3_punctuation_only_words_do_not_add_delimiters() {
    let vocab = synthetic_ctc_vocab();
    let words = ["🙂", "A", "—", "🙂", "B", "—"].map(String::from);
    let hot = ["A", "|", "B"].map(|s| vocab.token_to_id(s).unwrap());
    let aligned = align_emissions(&emissions_for_tokens(&hot, 32), &words, &vocab, 320, 60);
    assert_eq!(
        aligned
            .iter()
            .map(|w| (w.start_ms, w.end_ms))
            .collect::<Vec<_>>(),
        [(0, 0), (0, 20), (20, 20), (20, 20), (40, 60), (60, 60)]
    );
    assert!(aligned[1].confidence.unwrap() > 0.9 && aligned[4].confidence.unwrap() > 0.9);
}

#[test]
fn m101_t3_proportional_extreme_weights_and_duration() {
    for counts in [[usize::MAX, 1], [1, 1], [usize::MAX; 2]] {
        let aligned =
            crate::aligner::ctc::proportional_align(&["A".into(), "B".into()], &counts, u64::MAX);
        assert_eq!(aligned[0].start_ms, 0);
        assert_eq!(aligned[0].end_ms, aligned[1].start_ms);
        assert!(aligned[1].start_ms < aligned[1].end_ms);
        assert_eq!(aligned[1].end_ms, u64::MAX);
        if counts[0] == counts[1] {
            assert_eq!(aligned[0].end_ms, u64::MAX / 2);
        }
    }
}

#[test]
fn m101_t3_ctc_handles_short_audio_and_unpronounceable_tokens() {
    let vocab = synthetic_ctc_vocab();
    let id = |s: &str| vocab.token_to_id(s).expect("token id");
    // Normalization: apostrophe kept, digits spelled out, punctuation and
    // emoji stripped, zero-token word yields no tokens.
    let dont: Vec<usize> = ["D", "O", "N", "'", "T"].iter().map(|s| id(s)).collect();
    assert_eq!(normalize_word_to_tokens("don't,", &vocab), dont);
    let twelve: Vec<usize> = "TWELVE".chars().map(|c| id(&c.to_string())).collect();
    assert_eq!(normalize_word_to_tokens("12", &vocab), twelve);
    assert!(normalize_word_to_tokens("\u{2014}", &vocab).is_empty());
    assert!(normalize_word_to_tokens("\u{1f642}", &vocab).is_empty());

    // T == 0 returns empty.
    let words: Vec<String> = [
        "Hello,".to_owned(),
        "\u{2014}".to_owned(),
        "12".to_owned(),
        "hi\u{1f642}".to_owned(),
    ]
    .to_vec();
    assert!(align_emissions(&[], &words, &vocab, 320, 1000).is_empty());

    // T shorter than the speakable token count: proportional fallback with
    // zero confidence, original texts and order preserved, the zero-token
    // em-dash word sits empty on its neighbour boundary.
    let short = emissions_for_tokens(&[id("<pad>"), id("<pad>")], 32);
    let aligned = align_emissions(&short, &words, &vocab, 320, 1000);
    let texts: Vec<&str> = aligned.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["Hello,", "\u{2014}", "12", "hi\u{1f642}"]);
    let spans: Vec<(u64, u64)> = aligned.iter().map(|w| (w.start_ms, w.end_ms)).collect();
    assert_eq!(spans, vec![(0, 384), (384, 384), (384, 846), (846, 1000)]);
    assert!(aligned.iter().all(|w| w.confidence == Some(0.0)));

    // All -inf scores: proportional fallback instead of failing.
    let neg_inf = vec![vec![f32::NEG_INFINITY; 32]; 20];
    let pair = vec!["Hello".to_owned(), "world".to_owned()];
    let fallback = align_emissions(&neg_inf, &pair, &vocab, 320, 1000);
    let spans: Vec<(u64, u64)> = fallback.iter().map(|w| (w.start_ms, w.end_ms)).collect();
    assert_eq!(spans, vec![(0, 500), (500, 1000)]);
    assert!(fallback.iter().all(|w| w.confidence == Some(0.0)));
}

fn wav2_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cc-wav2vec2-t3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

/// Tiny synthetic wav2vec2: 2 conv layers, 1 transformer layer, hidden 16,
/// vocab 32. `fused_pos` selects a pre-fused positional-conv `weight` over
/// the published `weight_g` / `weight_v` pair.
fn write_synthetic_wav2vec2(dir: &std::path::Path, fused_pos: bool) {
    std::fs::create_dir_all(dir).expect("dir");
    let config = serde_json::json!({
        "conv_dim": [16, 16],
        "conv_kernel": [5, 3],
        "conv_stride": [5, 4],
        "hidden_size": 16,
        "num_hidden_layers": 1,
        "num_attention_heads": 2,
        "intermediate_size": 32,
        "num_conv_pos_embeddings": 3,
        "num_conv_pos_embedding_groups": 2,
        "vocab_size": 32,
        "feat_extract_norm": "group",
        "do_stable_layer_norm": false,
        "layer_norm_eps": 1e-5,
    });
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string(&config).expect("config json"),
    )
    .expect("write config");
    let mut map = serde_json::Map::new();
    for (i, tok) in synthetic_ctc_tokens().iter().enumerate() {
        map.insert(tok.clone(), serde_json::json!(i));
    }
    std::fs::write(
        dir.join("vocab.json"),
        serde_json::Value::Object(map).to_string(),
    )
    .expect("write vocab");

    let mut rng = Lcg(0x9e37_79b9_7f4a_7c15);
    let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
    let put = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
               name: &str,
               shape: Vec<usize>,
               data: Vec<f32>| {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        tensors.push((name.to_owned(), shape, bytes));
    };
    let rand = |rng: &mut Lcg, shape: Vec<usize>| {
        let n: usize = shape.iter().product();
        (shape, rng.vec(n, 0.05))
    };
    let ln = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>, prefix: &str| {
        put(
            tensors,
            &format!("{prefix}.weight"),
            vec![16],
            vec![1.0f32; 16],
        );
        put(
            tensors,
            &format!("{prefix}.bias"),
            vec![16],
            vec![0.0f32; 16],
        );
    };

    let (s, v) = rand(&mut rng, vec![16, 1, 5]);
    put(
        &mut tensors,
        "wav2vec2.feature_extractor.conv_layers.0.conv.weight",
        s,
        v,
    );
    ln(
        &mut tensors,
        "wav2vec2.feature_extractor.conv_layers.0.layer_norm",
    );
    let (s, v) = rand(&mut rng, vec![16, 16, 3]);
    put(
        &mut tensors,
        "wav2vec2.feature_extractor.conv_layers.1.conv.weight",
        s,
        v,
    );
    ln(&mut tensors, "wav2vec2.feature_projection.layer_norm");
    let (s, v) = rand(&mut rng, vec![16, 16]);
    put(
        &mut tensors,
        "wav2vec2.feature_projection.projection.weight",
        s,
        v,
    );
    put(
        &mut tensors,
        "wav2vec2.feature_projection.projection.bias",
        vec![16],
        rng.vec(16, 0.01),
    );
    if fused_pos {
        let (s, v) = rand(&mut rng, vec![16, 8, 3]);
        put(
            &mut tensors,
            "wav2vec2.encoder.pos_conv_embed.conv.weight",
            s,
            v,
        );
    } else {
        put(
            &mut tensors,
            "wav2vec2.encoder.pos_conv_embed.conv.weight_g",
            vec![1, 1, 3],
            vec![0.5, 1.0, 0.8],
        );
        let (s, v) = rand(&mut rng, vec![16, 8, 3]);
        put(
            &mut tensors,
            "wav2vec2.encoder.pos_conv_embed.conv.weight_v",
            s,
            v,
        );
    }
    put(
        &mut tensors,
        "wav2vec2.encoder.pos_conv_embed.conv.bias",
        vec![16],
        rng.vec(16, 0.01),
    );
    ln(&mut tensors, "wav2vec2.encoder.layer_norm");
    for part in ["q_proj", "k_proj", "v_proj", "out_proj"] {
        let (s, v) = rand(&mut rng, vec![16, 16]);
        put(
            &mut tensors,
            &format!("wav2vec2.encoder.layers.0.attention.{part}.weight"),
            s,
            v,
        );
        put(
            &mut tensors,
            &format!("wav2vec2.encoder.layers.0.attention.{part}.bias"),
            vec![16],
            rng.vec(16, 0.01),
        );
    }
    ln(&mut tensors, "wav2vec2.encoder.layers.0.layer_norm");
    let (s, v) = rand(&mut rng, vec![32, 16]);
    put(
        &mut tensors,
        "wav2vec2.encoder.layers.0.feed_forward.intermediate_dense.weight",
        s,
        v,
    );
    put(
        &mut tensors,
        "wav2vec2.encoder.layers.0.feed_forward.intermediate_dense.bias",
        vec![32],
        rng.vec(32, 0.01),
    );
    let (s, v) = rand(&mut rng, vec![16, 32]);
    put(
        &mut tensors,
        "wav2vec2.encoder.layers.0.feed_forward.output_dense.weight",
        s,
        v,
    );
    put(
        &mut tensors,
        "wav2vec2.encoder.layers.0.feed_forward.output_dense.bias",
        vec![16],
        rng.vec(16, 0.01),
    );
    ln(&mut tensors, "wav2vec2.encoder.layers.0.final_layer_norm");
    let (s, v) = rand(&mut rng, vec![32, 16]);
    put(&mut tensors, "lm_head.weight", s, v);
    put(&mut tensors, "lm_head.bias", vec![32], rng.vec(32, 0.01));

    let views: Vec<(String, safetensors::tensor::TensorView<'_>)> = tensors
        .iter()
        .map(|(name, shape, bytes)| {
            (
                name.clone(),
                safetensors::tensor::TensorView::new(safetensors::Dtype::F32, shape.clone(), bytes)
                    .expect("tensor view"),
            )
        })
        .collect();
    let encoded = safetensors::serialize(views, None).expect("serialize safetensors");
    std::fs::write(dir.join("model.safetensors"), encoded).expect("write weights");
}

#[test]
fn m101_t3_wav2vec2_synthetic_model_loads_runs_and_cancels() {
    for (label, fused) in [("weightgnorm", false), ("fused", true)] {
        let dir = wav2_temp_dir(label);
        write_synthetic_wav2vec2(&dir, fused);
        let aligner = load_aligner(&dir, false)
            .unwrap_or_else(|e| panic!("{label} should load via load_aligner: {e}"));
        let words = vec!["Hello".to_owned(), "world".to_owned()];
        let aligned = aligner
            .align(&tone(1.0, 440.0), &words, &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{label} should run: {e}"));
        assert_eq!(aligned.len(), 2, "{label}: {aligned:?}");
        assert_eq!(aligned[0].text, "Hello");
        assert_eq!(aligned[1].text, "world");
        for w in &aligned {
            assert!(w.start_ms <= w.end_ms, "{label} {:?}", w.text);
            assert!(w.end_ms <= 1000, "{label} {:?}", w.text);
            let c = w.confidence.expect("confidence");
            assert!(c > 0.0 && c <= 1.0, "{label} conf {c}");
        }
        assert!(aligned[1].start_ms >= aligned[0].end_ms);
        use crate::aligner::model::{CANCEL_BEFORE_ENCODER, ENTERED_ENCODER};
        ENTERED_ENCODER.set(false);
        CANCEL_BEFORE_ENCODER.set(true);
        let flag = AtomicBool::new(false);
        let cancelled = aligner.align(&tone(1.0, 440.0), &words, &flag);
        assert!(flag.load(Ordering::Relaxed));
        assert!(!ENTERED_ENCODER.get());
        assert!(
            matches!(cancelled, Err(TranscribeError::Cancelled)),
            "{label} cancel: {cancelled:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn m101_t3_wav2vec2_damaged_files_return_model_error() {
    // Empty directory: everything missing.
    let dir = wav2_temp_dir("empty");
    let r = load_aligner(&dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "empty dir");
    let _ = std::fs::remove_dir_all(&dir);

    // Corrupt config.json.
    let dir = wav2_temp_dir("badconfig");
    write_synthetic_wav2vec2(&dir, false);
    std::fs::write(dir.join("config.json"), "this is not json").expect("corrupt");
    let r = load_aligner(&dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "bad config");
    let _ = std::fs::remove_dir_all(&dir);

    // Hostile config: empty conv specs and zero hidden size.
    let dir = wav2_temp_dir("hostileconfig");
    write_synthetic_wav2vec2(&dir, false);
    let mut cfg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).expect("cfg"))
            .expect("cfg json");
    cfg["conv_dim"] = serde_json::json!([]);
    cfg["hidden_size"] = serde_json::json!(0);
    std::fs::write(dir.join("config.json"), cfg.to_string()).expect("cfg hostile");
    let r = load_aligner(&dir, false);
    assert!(
        matches!(&r, Err(TranscribeError::Model(_))),
        "hostile config"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Missing vocab.json.
    let dir = wav2_temp_dir("novocab");
    write_synthetic_wav2vec2(&dir, false);
    std::fs::remove_file(dir.join("vocab.json")).expect("remove vocab");
    let r = load_aligner(&dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "no vocab");
    let _ = std::fs::remove_dir_all(&dir);

    let dir = wav2_temp_dir("dupvocab");
    write_synthetic_wav2vec2(&dir, false);
    let path = dir.join("vocab.json");
    let original: HashMap<String, usize> =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for missing in [None, Some("|"), Some("A"), Some("'")] {
        let mut vocab = original.clone();
        if let Some(key) = missing {
            let id = vocab.remove(key).unwrap();
            vocab.insert("junk".into(), id);
        } else {
            vocab.insert("A".into(), 0);
        }
        assert_eq!(vocab.len(), 32);
        std::fs::write(&path, serde_json::to_vec(&vocab).unwrap()).unwrap();
        assert!(matches!(
            load_aligner(&dir, false),
            Err(TranscribeError::Model(_))
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);

    let dir = wav2_temp_dir("unsafe-stride");
    write_synthetic_wav2vec2(&dir, false);
    let mut cfg = crate::aligner::Wav2Vec2Config::parse(
        &std::fs::read_to_string(dir.join("config.json")).unwrap(),
    )
    .unwrap();
    cfg.conv_stride = vec![1, 1];
    assert!(matches!(
        cfg.check_window(960_000),
        Err(TranscribeError::Model(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);

    // Corrupt weights.
    let dir = wav2_temp_dir("badweights");
    write_synthetic_wav2vec2(&dir, false);
    std::fs::write(dir.join("model.safetensors"), "not safetensors").expect("corrupt weights");
    let r = load_aligner(&dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "bad weights");
    let _ = std::fs::remove_dir_all(&dir);

    // Valid safetensors with no tensors at all.
    let dir = wav2_temp_dir("noweighttensors");
    write_synthetic_wav2vec2(&dir, false);
    let encoded = safetensors::serialize(
        Vec::<(String, safetensors::tensor::TensorView<'_>)>::new(),
        None,
    )
    .expect("empty safetensors");
    std::fs::write(dir.join("model.safetensors"), encoded).expect("empty weights");
    let r = load_aligner(&dir, false);
    assert!(matches!(&r, Err(TranscribeError::Model(_))), "no tensors");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_t3_pipeline_sharpens_whisper_and_aligns_script_hint() {
    let dir = wav2_temp_dir("pipeline");
    write_synthetic_wav2vec2(&dir, false);
    let aligner = load_aligner(&dir, false).expect("aligner loads");
    let noop = &mut |_: usize, _: usize| {};

    // Whisper rough times get sharpened: aligner confidences and slug appear,
    // punctuation in the recognized text is preserved.
    let whisper = MockTranscriber::new(
        ModelId::WhisperSmallEn,
        vec![word("Hello,", 0, 450), word("world!", 450, 900)],
    );
    let sharpened = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&whisper),
        Some(aligner.as_ref()),
        &TranscribeOptions::default(),
        &AtomicBool::new(false),
        noop,
    )
    .expect("sharpened pipeline");
    assert_eq!(sharpened.aligner.as_deref(), Some("wav2vec2-base-960h"));
    let texts: Vec<&str> = sharpened.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["Hello,", "world!"]);
    let direct = |text: &str| {
        let words: Vec<_> = text.split_whitespace().map(String::from).collect();
        let aligned = aligner
            .align(&tone(1.0, 440.0), &words, &AtomicBool::new(false))
            .unwrap();
        assert!(aligned.iter().all(|w| w.confidence.unwrap() > 0.0));
        aligned
    };
    assert_eq!(sharpened.words, direct("Hello, world!"));
    for (word, rough) in sharpened.words.iter().zip([(0, 450), (450, 900)]) {
        assert_ne!((word.start_ms, word.end_ms), rough);
    }

    // A script hint aligns the exact script text; the transcriber never runs.
    let whisper2 = MockTranscriber::new(ModelId::WhisperSmallEn, vec![word("Ignored", 0, 400)]);
    let scripted_options = TranscribeOptions {
        script_hint: Some("Hello, brave world!".to_owned()),
        ..TranscribeOptions::default()
    };
    let scripted = transcribe_samples(
        &tone(1.0, 440.0),
        Some(&whisper2),
        Some(aligner.as_ref()),
        &scripted_options,
        &AtomicBool::new(false),
        noop,
    )
    .expect("script pipeline");
    let texts: Vec<&str> = scripted.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["Hello,", "brave", "world!"]);
    assert_eq!(scripted.model, "wav2vec2-base-960h");
    assert_eq!(whisper2.calls.load(Ordering::Relaxed), 0);
    assert_eq!(scripted.words, direct("Hello, brave world!"));
    for script in [
        "X ".repeat(coursecraft_course::MAX_TRANSCRIPT_WORDS + 1),
        "X".repeat(coursecraft_course::MAX_WORD_CHARS + 1),
    ] {
        let options = TranscribeOptions {
            script_hint: Some(script),
            ..Default::default()
        };
        assert!(matches!(
            transcribe_samples(
                &tone(0.1, 440.0),
                None,
                Some(aligner.as_ref()),
                &options,
                &AtomicBool::new(false),
                noop
            ),
            Err(TranscribeError::Run(_))
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs downloaded wav2vec2-base-960h in COURSECRAFT_ALIGNER_DIR and spoken COURSECRAFT_ALIGNER_WAV"]
fn m101_t3_real_aligner_accuracy() {
    let dir = std::env::var("COURSECRAFT_ALIGNER_DIR")
        .expect("Set COURSECRAFT_ALIGNER_DIR to the downloaded model directory");
    let aligner = load_aligner(std::path::Path::new(&dir), false).expect("real aligner loads");
    let path = std::env::var("COURSECRAFT_ALIGNER_WAV")
        .expect("Provide a spoken WAV with hello at 0.5–1.0 s and world at 1.5–2.0 s");
    let samples =
        crate::audio::decode_to_16k_mono(&std::fs::read(path).unwrap(), Some("wav")).unwrap();
    let words = vec!["Hello".to_owned(), "world".to_owned()];
    let aligned = aligner
        .align(&samples, &words, &AtomicBool::new(false))
        .expect("real aligner runs");
    assert_eq!(aligned.len(), 2);
    for (word, onset) in aligned.iter().zip([500, 1500]) {
        assert!(word.confidence.unwrap() > 0.0);
        assert!(word.start_ms.abs_diff(onset) <= 200, "{word:?}");
        assert!(word.end_ms.abs_diff(onset + 500) <= 200, "{word:?}");
    }
}

// ---------------------------------------------------------------- Cohere Transcribe 2 (t5a)

struct SyntheticCohereOpts {
    n_mels: usize,
    enc_hidden: usize,
    enc_layers: usize,
    enc_heads: usize,
    enc_inter: usize,
    sub_ch: usize,
    dec_hidden: usize,
    dec_layers: usize,
    dec_heads: usize,
    dec_kv_heads: usize,
    dec_inter: usize,
    vocab: usize,
    sharded: bool,
}

fn cohere_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cc-cohere-t5a-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn cohere_config_value(opts: &SyntheticCohereOpts) -> serde_json::Value {
    serde_json::json!({
        "architectures": ["CohereAsrV2ForConditionalGeneration"],
        "model_type": "cohere_asr_v2",
        "encoder_config": {
            "hidden_size": opts.enc_hidden,
            "num_hidden_layers": opts.enc_layers,
            "num_attention_heads": opts.enc_heads,
            "intermediate_size": opts.enc_inter,
            "num_mel_bins": opts.n_mels,
            "n_fft": 512,
            "win_length": 400,
            "hop_length": 160,
            "sample_rate": 16000,
            "pre_emphasis": 0.97,
            "subsampling_factor": 8,
            "subsampling_conv_channels": opts.sub_ch,
            "subsampling_conv_kernel_size": 3,
            "subsampling_conv_stride": 2,
            "subsampling_act": "silu",
            "hidden_act": "silu",
            "attention_bias": false,
            "attention_output_bias": true,
            "mlp_bias": true,
            "convolution_bias": true,
            "qk_norm": true,
            "conv_kernel_size": 9,
            "rope_parameters": {"rope_type": "default", "rope_theta": 10000.0},
            "rms_norm_eps": 2.44140625e-10,
            "feed_forward_residual_scale": 0.5,
        },
        "decoder_config": {
            "hidden_size": opts.dec_hidden,
            "num_hidden_layers": opts.dec_layers,
            "num_attention_heads": opts.dec_heads,
            "num_key_value_heads": opts.dec_kv_heads,
            "head_dim": opts.dec_hidden / opts.dec_heads,
            "encoder_hidden_size": opts.enc_hidden,
            "hidden_act": "silu",
            "attention_bias": false,
            "mlp_bias": false,
            "rope_parameters": {"rope_type": "default", "rope_theta": 10000.0},
            "intermediate_size": opts.dec_inter,
            "vocab_size": opts.vocab,
            "max_position_embeddings": 4096,
        },
        "decoder_start_token_id": 5,
        "bos_token_id": 4,
        "eos_token_id": 3,
        "pad_token_id": 2,
        "alignment_head_config": {
            "word_timestamp_layer": (opts.enc_layers / 2).min(opts.enc_layers - 1),
            "word_boundary_layer": opts.enc_layers - 1,
            "vocab_size": 14965,
        },
    })
}

fn serialize_cohere_tensors(tensors: &[(String, Vec<usize>, Vec<u8>)]) -> Vec<u8> {
    let views: Vec<(String, safetensors::tensor::TensorView<'_>)> = tensors
        .iter()
        .map(|(name, shape, bytes)| {
            (
                name.clone(),
                safetensors::tensor::TensorView::new(
                    if name.ends_with("num_batches_tracked") {
                        safetensors::Dtype::I64
                    } else {
                        safetensors::Dtype::BF16
                    },
                    shape.clone(),
                    bytes,
                )
                .expect("tensor view"),
            )
        })
        .collect();
    safetensors::serialize(views, None).expect("serialize safetensors")
}

/// Writes a scaled-down Cohere model: Nano- or Full-shaped encoder stack
/// with a few random layers, either as one `model.safetensors` or as two
/// shards plus `model.safetensors.index.json`.
fn write_synthetic_cohere(dir: &std::path::Path, opts: &SyntheticCohereOpts) {
    std::fs::create_dir_all(dir).expect("dir");
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string(&cohere_config_value(opts)).expect("config json"),
    )
    .expect("write config");

    let enc = opts.enc_hidden;
    let inter = opts.enc_inter;
    let sub = opts.sub_ch;
    let mut freq = opts.n_mels;
    for _ in 0..3 {
        freq = freq.div_ceil(2);
    }
    let pre_in = sub * freq;
    let head_dim = enc / opts.enc_heads;
    let mut rng = Lcg(0xc0ff_ee12_3456_789a);
    let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
    let put = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
               name: &str,
               shape: Vec<usize>,
               data: Vec<f32>| {
        let bytes: Vec<u8> = data
            .iter()
            .flat_map(|v| ((v.to_bits() >> 16) as u16).to_le_bytes())
            .collect();
        tensors.push((name.to_owned(), shape, bytes));
    };
    let mut rand_put =
        |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>, name: &str, shape: Vec<usize>| {
            let n: usize = shape.iter().product();
            let data = rng.vec(n, 0.05);
            put(tensors, name, shape, data);
        };
    // Frontend filterbank/window ship inside the real weights; include them
    // so the synthetic folder mirrors the published layout.
    put(
        &mut tensors,
        "preprocessor.featurizer.fb",
        vec![1, opts.n_mels, 257],
        (0..opts.n_mels * 257)
            .map(|i| {
                let mel = i / 257;
                let bin = i % 257;
                if bin.abs_diff(mel * 7 + 1) <= 3 {
                    0.125
                } else {
                    0.0
                }
            })
            .collect(),
    );
    put(
        &mut tensors,
        "preprocessor.featurizer.window",
        vec![400],
        (0..400)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / 399.0).cos())
            .collect(),
    );

    // Subsampling frontend and pre-encode projection.
    for (idx, out_ch, in_ch, kernel) in [
        (0usize, sub, 1usize, 3usize),
        (2, sub, 1, 3),
        (3, sub, sub, 1),
        (5, sub, 1, 3),
        (6, sub, sub, 1),
    ] {
        rand_put(
            &mut tensors,
            &format!("encoder.pre_encode.conv.{idx}.weight"),
            vec![out_ch, in_ch, kernel, kernel],
        );
        rand_put(
            &mut tensors,
            &format!("encoder.pre_encode.conv.{idx}.bias"),
            vec![out_ch],
        );
    }
    rand_put(
        &mut tensors,
        "encoder.pre_encode.out.weight",
        vec![enc, pre_in],
    );
    rand_put(&mut tensors, "encoder.pre_encode.out.bias", vec![enc]);
    put(
        &mut tensors,
        "encoder.final_norm.weight",
        vec![enc],
        vec![1.0f32; enc],
    );

    for layer_idx in 0..opts.enc_layers {
        let base = format!("encoder.layers.{layer_idx}");
        for norm in [
            "norm_feed_forward1",
            "norm_self_att",
            "norm_conv",
            "norm_feed_forward2",
        ] {
            put(
                &mut tensors,
                &format!("{base}.{norm}.weight"),
                vec![enc],
                vec![1.0f32; enc],
            );
        }
        for part in ["linear_q", "linear_k", "linear_v"] {
            rand_put(
                &mut tensors,
                &format!("{base}.self_attn.{part}.weight"),
                vec![enc, enc],
            );
        }
        rand_put(
            &mut tensors,
            &format!("{base}.self_attn.linear_out.weight"),
            vec![enc, enc],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.self_attn.linear_out.bias"),
            vec![enc],
        );
        put(
            &mut tensors,
            &format!("{base}.self_attn.q_norm.weight"),
            vec![head_dim],
            vec![1.0f32; head_dim],
        );
        put(
            &mut tensors,
            &format!("{base}.self_attn.k_norm.weight"),
            vec![head_dim],
            vec![1.0f32; head_dim],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv1.weight"),
            vec![2 * enc, enc, 1],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv1.bias"),
            vec![2 * enc],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.conv.depthwise_conv.weight"),
            vec![enc, 1, 9],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.conv.depthwise_conv.bias"),
            vec![enc],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.weight"),
            vec![enc],
            vec![1.0f32; enc],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.bias"),
            vec![enc],
            vec![0.0f32; enc],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.running_mean"),
            vec![enc],
            vec![0.0f32; enc],
        );
        put(
            &mut tensors,
            &format!("{base}.conv.batch_norm.running_var"),
            vec![enc],
            vec![1.0f32; enc],
        );
        tensors.push((
            format!("{base}.conv.batch_norm.num_batches_tracked"),
            vec![],
            42i64.to_le_bytes().to_vec(),
        ));
        rand_put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv2.weight"),
            vec![enc, enc, 1],
        );
        rand_put(
            &mut tensors,
            &format!("{base}.conv.pointwise_conv2.bias"),
            vec![enc],
        );
        for ff in ["feed_forward1", "feed_forward2"] {
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.gate_proj.weight"),
                vec![inter, enc],
            );
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.gate_proj.bias"),
                vec![inter],
            );
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.up_proj.weight"),
                vec![inter, enc],
            );
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.up_proj.bias"),
                vec![inter],
            );
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.down_proj.weight"),
                vec![enc, inter],
            );
            rand_put(
                &mut tensors,
                &format!("{base}.{ff}.down_proj.bias"),
                vec![enc],
            );
        }
    }

    // Modality projector into decoder-hidden states (bias-free).
    rand_put(
        &mut tensors,
        "transf_decoder._decoder.encoder_bridge.weight",
        vec![opts.dec_hidden, enc],
    );

    // Decoder stack (t5b): tied embeddings, final norm, then per layer
    // self-attention (grouped-query), cross-attention (full KV heads),
    // the three residual norms and the bias-free SwiGLU feed-forward.
    let dec = opts.dec_hidden;
    let dec_head_dim = dec / opts.dec_heads;
    let dec_kv_dim = opts.dec_kv_heads * dec_head_dim;
    let dec_root = "transf_decoder._decoder";
    let mut embedding = vec![0.0; opts.vocab * dec];
    embedding[10 * dec] = 1.0;
    embedding[13 * dec] = 2.0;
    put(
        &mut tensors,
        &format!("{dec_root}.embedding.token_embedding.weight"),
        vec![opts.vocab, dec],
        embedding,
    );
    put(
        &mut tensors,
        &format!("{dec_root}.final_norm.weight"),
        vec![dec],
        vec![1.0f32; dec],
    );
    for layer_idx in 0..opts.dec_layers {
        let base = format!("{dec_root}.layers.{layer_idx}");
        for norm in ["self_norm", "cross_norm", "ffn_norm"] {
            put(
                &mut tensors,
                &format!("{base}.{norm}.weight"),
                vec![dec],
                vec![1.0f32; dec],
            );
        }
        for (attn, kv_dim) in [("self_attention", dec_kv_dim), ("cross_attention", dec)] {
            put(
                &mut tensors,
                &format!("{base}.{attn}.q_proj.weight"),
                vec![dec, dec],
                vec![0.0; dec * dec],
            );
            put(
                &mut tensors,
                &format!("{base}.{attn}.k_proj.weight"),
                vec![kv_dim, dec],
                vec![0.0; kv_dim * dec],
            );
            put(
                &mut tensors,
                &format!("{base}.{attn}.v_proj.weight"),
                vec![kv_dim, dec],
                vec![0.0; kv_dim * dec],
            );
            put(
                &mut tensors,
                &format!("{base}.{attn}.o_proj.weight"),
                vec![dec, dec],
                vec![0.0; dec * dec],
            );
            put(
                &mut tensors,
                &format!("{base}.{attn}.q_norm.weight"),
                vec![dec_head_dim],
                vec![1.0f32; dec_head_dim],
            );
            put(
                &mut tensors,
                &format!("{base}.{attn}.k_norm.weight"),
                vec![dec_head_dim],
                vec![1.0f32; dec_head_dim],
            );
        }
        put(
            &mut tensors,
            &format!("{base}.ffn.gate_proj.weight"),
            vec![opts.dec_inter, dec],
            vec![0.0; opts.dec_inter * dec],
        );
        put(
            &mut tensors,
            &format!("{base}.ffn.up_proj.weight"),
            vec![opts.dec_inter, dec],
            vec![0.0; opts.dec_inter * dec],
        );
        put(
            &mut tensors,
            &format!("{base}.ffn.down_proj.weight"),
            vec![dec, opts.dec_inter],
            vec![0.0; opts.dec_inter * dec],
        );
    }

    // Native alignment heads (t5b): CTC head at the configured timestamp
    // layer plus the dilated-conv boundary head (hidden 256, kernel 5).
    let ts_layer = (opts.enc_layers / 2).min(opts.enc_layers - 1);
    put(
        &mut tensors,
        &format!("aux_ctc.heads.{ts_layer}.net.1.weight"),
        vec![14965, enc, 1],
        vec![0.0; 14965 * enc],
    );
    let mut ctc_bias = vec![-100.0; 14965];
    ctc_bias[2] = -20.0;
    ctc_bias[14964] = 0.0;
    put(
        &mut tensors,
        &format!("aux_ctc.heads.{ts_layer}.net.1.bias"),
        vec![14965],
        ctc_bias,
    );
    let boundary = "aux_ctc.boundary_head";
    put(
        &mut tensors,
        &format!("{boundary}.enc_proj.weight"),
        vec![256, enc],
        vec![0.0; 256 * enc],
    );
    put(
        &mut tensors,
        &format!("{boundary}.enc_proj.bias"),
        vec![256],
        vec![0.0; 256],
    );
    put(
        &mut tensors,
        &format!("{boundary}.mel_proj.weight"),
        vec![256, opts.n_mels, 5],
        vec![0.0; 256 * opts.n_mels * 5],
    );
    put(
        &mut tensors,
        &format!("{boundary}.mel_proj.bias"),
        vec![256],
        vec![0.0; 256],
    );
    let mut phases = vec![0.0; 8 * 256];
    phases[2 * 256] = 40.0;
    phases[257] = 40.0;
    put(
        &mut tensors,
        &format!("{boundary}.sub"),
        vec![8, 256],
        phases,
    );
    for block_idx in 0..4 {
        let block = format!("{boundary}.blocks.{block_idx}");
        put(
            &mut tensors,
            &format!("{block}.conv.weight"),
            vec![256, 256, 5],
            vec![0.0; 256 * 256 * 5],
        );
        put(
            &mut tensors,
            &format!("{block}.conv.bias"),
            vec![256],
            vec![0.0; 256],
        );
        put(
            &mut tensors,
            &format!("{block}.norm.weight"),
            vec![256],
            vec![1.0f32; 256],
        );
        put(
            &mut tensors,
            &format!("{block}.norm.bias"),
            vec![256],
            vec![0.0f32; 256],
        );
        put(
            &mut tensors,
            &format!("{block}.pw.weight"),
            vec![256, 256, 1],
            vec![0.0; 256 * 256],
        );
        put(
            &mut tensors,
            &format!("{block}.pw.bias"),
            vec![256],
            vec![0.0; 256],
        );
    }
    let mut classifier = vec![0.0; 2 * 256];
    classifier[0] = 1.0;
    classifier[257] = 1.0;
    put(
        &mut tensors,
        &format!("{boundary}.out.weight"),
        vec![2, 256, 1],
        classifier,
    );
    put(
        &mut tensors,
        &format!("{boundary}.out.bias"),
        vec![2],
        vec![-20.0; 2],
    );

    if !opts.sharded {
        std::fs::write(
            dir.join("model.safetensors"),
            serialize_cohere_tensors(&tensors),
        )
        .expect("write weights");
        return;
    }
    let split = tensors.len().div_ceil(2);
    let shard_names = [
        "model-00001-of-00002.safetensors",
        "model-00002-of-00002.safetensors",
    ];
    let mut weight_map = serde_json::Map::new();
    for (shard_idx, part) in tensors.chunks(split.max(1)).enumerate() {
        let name = shard_names[shard_idx];
        std::fs::write(dir.join(name), serialize_cohere_tensors(part)).expect("write shard");
        for (tensor_name, _, _) in part {
            weight_map.insert(tensor_name.clone(), serde_json::json!(name));
        }
    }
    let index = serde_json::json!({
        "metadata": {"total_size": 0},
        "weight_map": weight_map,
    });
    std::fs::write(
        dir.join("model.safetensors.index.json"),
        serde_json::to_string(&index).expect("index json"),
    )
    .expect("write index");
}

fn synthetic_cohere_shapes() -> Vec<(&'static str, SyntheticCohereOpts)> {
    vec![
        (
            "nano",
            SyntheticCohereOpts {
                n_mels: 32,
                enc_hidden: 32,
                enc_layers: 2,
                enc_heads: 2,
                enc_inter: 48,
                sub_ch: 8,
                dec_hidden: 32,
                dec_layers: 2,
                dec_heads: 4,
                dec_kv_heads: 2,
                dec_inter: 64,
                vocab: 256,
                sharded: false,
            },
        ),
        (
            "full",
            SyntheticCohereOpts {
                n_mels: 32,
                enc_hidden: 64,
                enc_layers: 3,
                enc_heads: 4,
                enc_inter: 96,
                sub_ch: 16,
                dec_hidden: 48,
                dec_layers: 3,
                dec_heads: 4,
                dec_kv_heads: 2,
                dec_inter: 96,
                vocab: 256,
                sharded: true,
            },
        ),
    ]
}

#[test]
fn m101_t5a_sharded_safe_loader_reads_multi_shard_and_rejects_traversal() {
    use crate::safetensors_safe::load_sharded_or_single;

    let opts = SyntheticCohereOpts {
        n_mels: 32,
        enc_hidden: 64,
        enc_layers: 3,
        enc_heads: 4,
        enc_inter: 96,
        sub_ch: 16,
        dec_hidden: 48,
        dec_layers: 3,
        dec_heads: 4,
        dec_kv_heads: 2,
        dec_inter: 96,
        vocab: 256,
        sharded: true,
    };
    let dir = cohere_temp_dir("sharded");
    write_synthetic_cohere(&dir, &opts);
    let device = candle_core::Device::Cpu;

    // Both shards load without unsafe mmap, and tensors from either shard
    // are present with the config's shapes.
    let vb = load_sharded_or_single(&dir, candle_core::DType::F32, &device).expect("sharded load");
    let bridge = vb
        .get(
            (opts.dec_hidden, opts.enc_hidden),
            "transf_decoder._decoder.encoder_bridge.weight",
        )
        .expect("bridge tensor");
    assert_eq!(bridge.dims(), [opts.dec_hidden, opts.enc_hidden]);
    let final_norm = vb
        .get(opts.enc_hidden, "encoder.final_norm.weight")
        .expect("final norm tensor");
    assert_eq!(final_norm.dims(), [opts.enc_hidden]);
    assert_eq!(
        final_norm.to_vec1::<f32>().unwrap(),
        vec![1.0; opts.enc_hidden]
    );
    let late_norm = vb
        .get(opts.enc_hidden, "encoder.layers.2.norm_conv.weight")
        .unwrap();
    assert_eq!(
        late_norm.to_vec1::<f32>().unwrap(),
        vec![1.0; opts.enc_hidden]
    );
    assert!(!vb.contains_tensor("encoder.layers.0.conv.batch_norm.num_batches_tracked"));

    let index_path = dir.join("model.safetensors.index.json");
    let good_index = std::fs::read_to_string(&index_path).expect("index");
    let shard_one = dir.join("model-00001-of-00002.safetensors");
    let good_shard_one = std::fs::read(&shard_one).expect("shard one");

    let set_first_shard = |name: &str| {
        let mut index: serde_json::Value = serde_json::from_str(&good_index).expect("index json");
        if let Some(map) = index.get_mut("weight_map").and_then(|v| v.as_object_mut())
            && let Some(value) = map.values_mut().next()
        {
            *value = serde_json::json!(name);
        }
        std::fs::write(&index_path, serde_json::to_string(&index).expect("index"))
            .expect("write index");
    };

    // A traversal shard name is rejected even when a valid shard file
    // exists at the escaped location.
    let escape_path = dir
        .parent()
        .expect("temp parent")
        .join("escape.safetensors");
    std::fs::write(&escape_path, serialize_cohere_tensors(&[])).expect("escape shard");
    set_first_shard("../escape.safetensors");
    let traversal = load_sharded_or_single(&dir, candle_core::DType::F32, &device);
    assert!(
        matches!(traversal, Err(TranscribeError::Model(_))),
        "traversal shard should be rejected"
    );
    let _ = std::fs::remove_file(&escape_path);

    // A missing shard file is a model error.
    set_first_shard("model-99999-of-00002.safetensors");
    let missing = load_sharded_or_single(&dir, candle_core::DType::F32, &device);
    assert!(
        matches!(missing, Err(TranscribeError::Model(_))),
        "missing shard should be rejected"
    );

    // A corrupt shard file is a model error.
    std::fs::write(&index_path, &good_index).expect("restore index");
    std::fs::write(&shard_one, "this is not safetensors").expect("corrupt shard");
    let corrupt = load_sharded_or_single(&dir, candle_core::DType::F32, &device);
    assert!(
        matches!(corrupt, Err(TranscribeError::Model(_))),
        "corrupt shard should be rejected"
    );
    std::fs::write(&shard_one, &good_shard_one).expect("restore shard");

    // An oversized index JSON is rejected before parsing.
    let mut big = String::from("{");
    big.push_str(&" ".repeat((4 * 1024 * 1024 + 1) as usize));
    big.push('}');
    std::fs::write(&index_path, big).expect("write big index");
    let oversized = load_sharded_or_single(&dir, candle_core::DType::F32, &device);
    assert!(
        matches!(oversized, Err(TranscribeError::Model(_))),
        "oversized index should be rejected"
    );

    // No index and no single file: a model error, not a panic.
    let empty = cohere_temp_dir("sharded-empty");
    let nowhere = load_sharded_or_single(&empty, candle_core::DType::F32, &device);
    assert!(
        matches!(nowhere, Err(TranscribeError::Model(_))),
        "empty dir"
    );
    let _ = std::fs::remove_dir_all(&empty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_t5a_shard_map_rejects_wrong_assignments_and_escaped_files() {
    use crate::safetensors_safe::load_sharded_or_single;
    let (_, opts) = synthetic_cohere_shapes().pop().unwrap();
    let dir = cohere_temp_dir("shard-map");
    write_synthetic_cohere(&dir, &opts);
    let device = candle_core::Device::Cpu;
    let index_path = dir.join("model.safetensors.index.json");
    let good_index = std::fs::read_to_string(&index_path).unwrap();
    let shard_one = dir.join("model-00001-of-00002.safetensors");
    let good_shard_one = std::fs::read(&shard_one).unwrap();
    let mut wrong: serde_json::Value = serde_json::from_str(&good_index).unwrap();
    wrong["weight_map"]["nonexistent"] = serde_json::json!("model-00001-of-00002.safetensors");
    std::fs::write(&index_path, wrong.to_string()).unwrap();
    assert!(matches!(
        load_sharded_or_single(&dir, candle_core::DType::F32, &device),
        Err(TranscribeError::Model(_))
    ));
    let mut swapped: serde_json::Value = serde_json::from_str(&good_index).unwrap();
    for value in swapped["weight_map"].as_object_mut().unwrap().values_mut() {
        *value = if value.as_str().unwrap().contains("00001-of") {
            serde_json::json!("model-00002-of-00002.safetensors")
        } else {
            serde_json::json!("model-00001-of-00002.safetensors")
        };
    }
    std::fs::write(&index_path, swapped.to_string()).unwrap();
    assert!(matches!(
        load_sharded_or_single(&dir, candle_core::DType::F32, &device),
        Err(TranscribeError::Model(_))
    ));
    // Duplicate a real assignment with a conflicting entry first. A JSON
    // parser that silently keeps the last value would load the valid index.
    let valid: serde_json::Value = serde_json::from_str(&good_index).unwrap();
    let key = valid["weight_map"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap();
    let duplicate = good_index.replacen(
        r#""weight_map":{"#,
        &format!(r#""weight_map":{{"{}":"missing.safetensors","#, key),
        1,
    );
    assert_ne!(duplicate, good_index);
    std::fs::write(&index_path, duplicate).unwrap();
    assert!(matches!(
        load_sharded_or_single(&dir, candle_core::DType::F32, &device),
        Err(TranscribeError::Model(_))
    ));
    std::fs::write(&index_path, &good_index).unwrap();
    #[cfg(unix)]
    {
        let outside = cohere_temp_dir("outside");
        let outside_shard = outside.join("valid.safetensors");
        std::fs::write(&outside_shard, &good_shard_one).unwrap();
        std::fs::remove_file(&shard_one).unwrap();
        std::os::unix::fs::symlink(&outside_shard, &shard_one).unwrap();
        assert!(matches!(
            load_sharded_or_single(&dir, candle_core::DType::F32, &device),
            Err(TranscribeError::Model(_))
        ));
        std::fs::remove_file(&shard_one).unwrap();
        std::fs::write(&shard_one, &good_shard_one).unwrap();
        std::fs::remove_dir_all(outside).unwrap();
    }
    std::fs::remove_file(&shard_one).unwrap();
    std::fs::create_dir(&shard_one).unwrap();
    assert!(matches!(
        load_sharded_or_single(&dir, candle_core::DType::F32, &device),
        Err(TranscribeError::Model(_))
    ));

    // An existing index directory must not trigger the single-file fallback.
    std::fs::remove_file(&index_path).unwrap();
    std::fs::create_dir(&index_path).unwrap();
    std::fs::write(dir.join("model.safetensors"), &good_shard_one).unwrap();
    assert!(matches!(
        load_sharded_or_single(&dir, candle_core::DType::F32, &device),
        Err(TranscribeError::Model(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_t5a_cohere_encoder_runs_synthetic_nano_and_full_configs() {
    for (label, opts) in synthetic_cohere_shapes() {
        let dir = cohere_temp_dir(label);
        write_synthetic_cohere(&dir, &opts);
        let encoder = crate::CohereAudioEncoder::load(&dir, false)
            .unwrap_or_else(|e| panic!("{label} should load: {e}"));
        assert_eq!(
            encoder.config().encoder_hidden_size,
            opts.enc_hidden,
            "{label}"
        );
        assert_eq!(encoder.config().encoder_layers, opts.enc_layers, "{label}");
        assert_eq!(
            encoder.config().decoder_hidden_size,
            opts.dec_hidden,
            "{label}"
        );
        assert_eq!(encoder.config().n_mels, opts.n_mels, "{label}");

        let check_finite = |samples: &[f32], what: &str| -> Vec<usize> {
            let out = encoder
                .encode(samples, &AtomicBool::new(false))
                .unwrap_or_else(|e| panic!("{label} {what} should encode: {e}"));
            let dims = out.dims().to_vec();
            assert_eq!(dims.len(), 3, "{label} {what} dims {dims:?}");
            assert_eq!(dims[0], 1, "{label} {what} dims {dims:?}");
            assert_eq!(dims[2], opts.dec_hidden, "{label} {what} dims {dims:?}");
            assert!(dims[1] > 0, "{label} {what} dims {dims:?}");
            let flat = out
                .reshape((dims[1] * dims[2],))
                .expect("flatten")
                .to_vec1::<f32>()
                .expect("to vec");
            assert!(
                flat.iter().all(|v| v.is_finite()),
                "{label} {what} output must be finite"
            );
            assert!(
                flat.iter().any(|v| *v != 0.0),
                "{label} {what} output should not be all zeros"
            );
            dims
        };

        // One second of sine: 100 mel frames -> 50 -> 25 -> 13 encoder frames.
        let sine_dims = check_finite(&tone(1.0, 440.0), "sine");
        assert_eq!(
            sine_dims[1], 13,
            "{label} sine encoder frames {sine_dims:?}"
        );

        // Short, empty, silent and non-finite inputs stay finite.
        check_finite(&tone(0.05, 440.0), "short");
        check_finite(&[0.5f32; 10], "tiny");
        check_finite(&[], "empty");
        check_finite(&vec![0.0f32; 16_000], "silence");
        let mut noisy = tone(0.5, 330.0);
        if let Some(first) = noisy.first_mut() {
            *first = f32::NAN;
        }
        if let Some(second) = noisy.get_mut(1) {
            *second = f32::INFINITY;
        }
        if let Some(third) = noisy.get_mut(2) {
            *third = f32::NEG_INFINITY;
        }
        check_finite(&noisy, "non-finite samples");

        // `forward` is the same encode under its other name.
        let via_forward = encoder
            .forward(&tone(1.0, 440.0), &AtomicBool::new(false))
            .expect("forward");
        assert_eq!(via_forward.dims()[1], 13, "{label} forward frames");
        let other = encoder
            .encode(&tone(1.0, 330.0), &AtomicBool::new(false))
            .unwrap();
        assert_ne!(
            via_forward.to_vec3::<f32>().unwrap(),
            other.to_vec3::<f32>().unwrap()
        );
        assert_eq!(check_finite(&tone(1.0, 440.0)[..1281], "partial hop")[1], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn m101_t5a_encoder_requires_bias_and_rejects_long_audio() {
    let (_, opts) = synthetic_cohere_shapes().remove(0);
    let dir = cohere_temp_dir("required-bias");
    write_synthetic_cohere(&dir, &opts);
    let encoder = crate::CohereAudioEncoder::load(&dir, false).unwrap();
    assert!(matches!(
        encoder.encode(&vec![0.0; 560_001], &AtomicBool::new(false)),
        Err(TranscribeError::Run(_))
    ));
    let weight_bytes = std::fs::read(dir.join("model.safetensors")).unwrap();
    let tensors =
        candle_core::safetensors::load_buffer(&weight_bytes, &candle_core::Device::Cpu).unwrap();
    let original = candle_nn::VarBuilder::from_tensors(
        tensors.clone(),
        candle_core::DType::F32,
        &candle_core::Device::Cpu,
    );
    assert!(
        crate::CohereAudioEncoder::new(&original, encoder.config(), candle_core::Device::Cpu)
            .is_ok()
    );
    for name in [
        "encoder.layers.0.feed_forward1.gate_proj.bias",
        "encoder.layers.0.self_attn.linear_out.bias",
        "encoder.layers.0.conv.pointwise_conv1.bias",
        "encoder.pre_encode.conv.0.bias",
    ] {
        let mut incomplete = tensors.clone();
        assert!(incomplete.remove(name).is_some());
        let vb = candle_nn::VarBuilder::from_tensors(
            incomplete,
            candle_core::DType::F32,
            &candle_core::Device::Cpu,
        );
        assert!(
            matches!(
                crate::CohereAudioEncoder::new(&vb, encoder.config(), candle_core::Device::Cpu),
                Err(TranscribeError::Model(_))
            ),
            "{name}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn m101_t5a_encoder_consumes_checkpoint_feature_buffers() {
    use candle_core::{DType, Device, Tensor};
    let (_, opts) = synthetic_cohere_shapes().remove(0);
    let dir = cohere_temp_dir("feature-buffers");
    write_synthetic_cohere(&dir, &opts);
    let encoder = crate::CohereAudioEncoder::load(&dir, false).unwrap();
    let samples = tone(0.2, 440.0);
    let cancel = AtomicBool::new(false);
    let original = encoder
        .encode(&samples, &cancel)
        .unwrap()
        .to_vec3::<f32>()
        .unwrap();
    let bytes = std::fs::read(dir.join("model.safetensors")).unwrap();
    let tensors = candle_core::safetensors::load_buffer(&bytes, &Device::Cpu).unwrap();
    for name in [
        "preprocessor.featurizer.fb",
        "preprocessor.featurizer.window",
    ] {
        let mut changed = tensors.clone();
        let old = changed.get(name).unwrap();
        changed.insert(
            name.to_owned(),
            Tensor::zeros(old.shape(), DType::F32, &Device::Cpu).unwrap(),
        );
        let vb = candle_nn::VarBuilder::from_tensors(changed, DType::F32, &Device::Cpu);
        let changed = crate::CohereAudioEncoder::new(&vb, encoder.config(), Device::Cpu).unwrap();
        assert_ne!(
            original,
            changed
                .encode(&samples, &cancel)
                .unwrap()
                .to_vec3::<f32>()
                .unwrap()
        );
    }
    let config_file = dir.join("config.json");
    std::fs::remove_file(&config_file).unwrap();
    std::fs::create_dir(&config_file).unwrap();
    assert!(matches!(
        crate::CohereAudioEncoder::load(&dir, false),
        Err(TranscribeError::Model(_))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn m101_t5a_cohere_encoder_cancel_and_hostile_config() {
    let opts = SyntheticCohereOpts {
        n_mels: 32,
        enc_hidden: 32,
        enc_layers: 2,
        enc_heads: 2,
        enc_inter: 48,
        sub_ch: 8,
        dec_hidden: 32,
        dec_layers: 2,
        dec_heads: 4,
        dec_kv_heads: 2,
        dec_inter: 64,
        vocab: 256,
        sharded: false,
    };
    let dir = cohere_temp_dir("cancel");
    write_synthetic_cohere(&dir, &opts);
    let encoder = crate::CohereAudioEncoder::load(&dir, false).expect("synthetic encoder loads");

    // Cancellation stops the encode.
    let cancelled = encoder.encode(&tone(1.0, 440.0), &AtomicBool::new(true));
    assert!(
        matches!(cancelled, Err(TranscribeError::Cancelled)),
        "cancelled: {cancelled:?}"
    );

    // The verified Nano and Full configurations validate as published.
    let nano = crate::nano_config();
    assert_eq!((nano.encoder_hidden_size, nano.encoder_layers), (768, 24));
    assert_eq!((nano.decoder_layers, nano.word_boundary_layer), (4, 18));
    assert_eq!(nano.pre_encode_in_features(), 4096);
    assert_eq!(nano.encoder_frame_ms(), 80.0);
    assert!(nano.validate().is_ok(), "{nano:?}");
    let full = crate::full_config();
    assert_eq!((full.encoder_hidden_size, full.encoder_layers), (1280, 48));
    assert_eq!((full.decoder_layers, full.word_boundary_layer), (8, 24));
    assert_eq!(full.pre_encode_in_features(), 4096);
    assert!(full.validate().is_ok(), "{full:?}");

    // Zero, corrupt and hostile dimensions are model errors.
    let base = crate::CohereTranscribeConfig::parse(
        &serde_json::to_string(&cohere_config_value(&opts)).expect("config json"),
    )
    .expect("base config parses");
    type Mutator = Box<dyn Fn(&mut crate::CohereTranscribeConfig)>;
    let mut hostile: Vec<Mutator> = vec![
        Box::new(|c| c.encoder_hidden_size = 0),
        Box::new(|c| c.encoder_attention_heads = 0),
        Box::new(|c| c.encoder_attention_heads = 3),
        Box::new(|c| c.encoder_hidden_size = 999_999),
        Box::new(|c| c.encoder_layers = 0),
        Box::new(|c| c.encoder_layers = 10_000),
        Box::new(|c| c.encoder_intermediate_size = 0),
        Box::new(|c| c.n_mels = 0),
        Box::new(|c| c.n_mels = 999),
        Box::new(|c| c.n_fft = 256),
        Box::new(|c| c.win_length = 0),
        Box::new(|c| c.hop_length = 0),
        Box::new(|c| c.sample_rate = 44_100),
        Box::new(|c| c.pre_emphasis = f64::NAN),
        Box::new(|c| c.subsampling_factor = 4),
        Box::new(|c| c.subsampling_channels = 0),
        Box::new(|c| c.conv_kernel_size = 8),
        Box::new(|c| c.rope_theta = -1.0),
        Box::new(|c| c.rope_theta = f64::INFINITY),
        Box::new(|c| c.rms_norm_eps = -1.0),
        Box::new(|c| c.feed_forward_residual_scale = 0.0),
        Box::new(|c| c.decoder_hidden_size = 0),
        Box::new(|c| c.decoder_key_value_heads = 0),
        Box::new(|c| c.decoder_key_value_heads = 3),
        Box::new(|c| c.decoder_layers = 0),
        Box::new(|c| c.decoder_intermediate_size = 0),
        Box::new(|c| c.vocab_size = 0),
        Box::new(|c| c.bos_token_id = 999_999),
        Box::new(|c| c.word_timestamp_layer = c.encoder_layers),
        Box::new(|c| c.word_boundary_layer = c.encoder_layers),
        Box::new(|c| c.alignment_vocab_size = 0),
    ];
    for mutate in hostile.drain(..) {
        let mut cfg = base.clone();
        mutate(&mut cfg);
        assert!(
            matches!(cfg.validate(), Err(TranscribeError::Model(_))),
            "hostile config should fail: {cfg:?}"
        );
    }

    // Corrupt JSON, wrong shapes and wrong field types are model errors.
    assert!(matches!(
        crate::CohereTranscribeConfig::parse("{not json"),
        Err(TranscribeError::Model(_))
    ));
    assert!(matches!(
        crate::CohereTranscribeConfig::parse("[1, 2, 3]"),
        Err(TranscribeError::Model(_))
    ));
    let mut wrong_type = cohere_config_value(&opts);
    wrong_type["encoder_config"]["hidden_size"] = serde_json::json!("wide");
    assert!(matches!(
        crate::CohereTranscribeConfig::parse(&wrong_type.to_string()),
        Err(TranscribeError::Model(_))
    ));
    let mut negative = cohere_config_value(&opts);
    negative["encoder_config"]["num_mel_bins"] = serde_json::json!(-4);
    assert!(matches!(
        crate::CohereTranscribeConfig::parse(&negative.to_string()),
        Err(TranscribeError::Model(_))
    ));

    // A damaged config.json on disk is a model error at load.
    std::fs::write(dir.join("config.json"), "not a config").expect("corrupt config");
    let damaged = crate::CohereAudioEncoder::load(&dir, false);
    assert!(
        matches!(damaged, Err(TranscribeError::Model(_))),
        "damaged config: {damaged:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- cohere (t5b)

/// Minimal Cohere tokenizer covering every synthetic vocab id (256): the
/// prompt/special tokens at low ids and one word piece per remaining id.
fn write_synthetic_cohere_tokenizer(dir: &std::path::Path) {
    let mut vocab: HashMap<String, u32> = HashMap::new();
    vocab.insert("<unused0>".to_owned(), 0);
    vocab.insert("<|nospeech|>".to_owned(), 1);
    for (id, name) in [
        (2u32, "<pad>"),
        (3, "<|endoftext|>"),
        (4, "<|startoftranscript|>"),
        (5, "▁"),
        (6, "<|startofcontext|>"),
        (7, "<unused7>"),
        (8, "<|pnc|>"),
        (9, "<|verbatim|>"),
        (10, "<|en|>"),
        (11, "<|clean|>"),
        (12, "<unk>"),
    ] {
        vocab.insert(name.to_owned(), id);
    }
    for id in 13..256u32 {
        vocab.insert(format!("▁w{id}"), id);
    }
    let added: Vec<serde_json::Value> = vocab
        .iter()
        .filter(|(name, _)| name.starts_with("<|") || *name == "<pad>")
        .map(|(name, id)| {
            serde_json::json!({
                "id": id,
                "content": name,
                "single_word": false,
                "lstrip": false,
                "rstrip": false,
                "normalized": false,
                "special": true,
            })
        })
        .collect();
    let tokenizer = serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": added,
        "normalizer": null,
        "pre_tokenizer": {"type": "Whitespace"},
        "post_processor": null,
        "decoder": {"type":"Sequence","decoders":[
            {"type":"Replace","pattern":{"String":"▁"},"content":" "},
            {"type":"ByteFallback"},{"type":"Fuse"},{"type":"Strip","content":" ","start":1,"stop":0}
        ]},
        "model": {
            "type": "WordLevel",
            "unk_token": "<unk>",
            "vocab": vocab,
        },
    });
    std::fs::write(
        dir.join("tokenizer.json"),
        serde_json::to_string(&tokenizer).expect("tokenizer json"),
    )
    .expect("write tokenizer");
}

/// Minimal alignment tokenizer: `▁` is the last head column and every synthetic
/// word piece (`w13`..`w255`) is a single token.
fn write_synthetic_cohere_alignment_tokenizer(dir: &std::path::Path) {
    let mut vocab: HashMap<String, u32> = HashMap::new();
    vocab.insert("▁".to_owned(), 14964);
    vocab.insert("<unk>".to_owned(), 0);
    for id in 13..256u32 {
        vocab.insert(format!("w{id}"), id - 11);
    }
    let added = vec![serde_json::json!({
        "id": 0, "content": "<unk>", "single_word": false, "lstrip": false,
        "rstrip": false, "normalized": false, "special": true,
    })];
    let tokenizer = serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": added,
        "normalizer": null,
        "pre_tokenizer": {"type": "Whitespace"},
        "post_processor": null,
        "decoder": null,
        "model": {
            "type": "WordLevel",
            "unk_token": "<unk>",
            "vocab": vocab,
        },
    });
    let alignment_dir = dir.join("alignment_tokenizer");
    std::fs::create_dir_all(&alignment_dir).expect("alignment dir");
    std::fs::write(
        alignment_dir.join("tokenizer.json"),
        serde_json::to_string(&tokenizer).expect("alignment tokenizer json"),
    )
    .expect("write alignment tokenizer");
}

/// Caps the synthetic decoder's position budget so greedy
/// decoding terminates quickly in tests.
fn cap_cohere_decode_budget(dir: &std::path::Path) {
    let path = dir.join("config.json");
    let text = std::fs::read_to_string(&path).expect("read config");
    let mut value: serde_json::Value = serde_json::from_str(&text).expect("config json");
    value["decoder_config"]["max_position_embeddings"] = serde_json::json!(48);
    std::fs::write(&path, serde_json::to_string(&value).expect("config json"))
        .expect("write config");
}

#[test]
fn m101_t5b_cohere_full_synthetic_nano_and_full_load_and_decode() {
    for (label, opts) in synthetic_cohere_shapes() {
        let id = if label == "nano" {
            ModelId::CohereTranscribe2Nano
        } else {
            ModelId::CohereTranscribe2
        };
        let dir = cohere_temp_dir(&format!("t5b-{label}"));
        write_synthetic_cohere(&dir, &opts);
        write_synthetic_cohere_tokenizer(&dir);
        write_synthetic_cohere_alignment_tokenizer(&dir);
        cap_cohere_decode_budget(&dir);

        let transcriber = load_transcriber(id, &dir, false)
            .unwrap_or_else(|e| panic!("{label} should load through load_transcriber: {e}"));
        assert_eq!(transcriber.model_id(), id);

        // Cancellation is honoured before any decoding work.
        let cancelled = transcriber.transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(true));
        assert!(
            matches!(cancelled, Err(TranscribeError::Cancelled)),
            "{label} cancel: {cancelled:?}"
        );

        let words = transcriber
            .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{label} should decode: {e}"));
        assert_eq!(words.len(), 1, "{label}: {words:?}");
        assert_eq!(words[0].text, "w13");
        assert_eq!(
            (words[0].start_ms, words[0].end_ms),
            (20, 90),
            "{label}: {words:?}"
        );
        // The tied embedding emits the word with this probability; the
        // CTC label has log probability -20. Both contribute to confidence.
        let root = (opts.dec_hidden as f32).sqrt();
        let decoder_prob = 1.0 / (1.0 + (-root).exp() + 254.0 * (-2.0 * root).exp());
        let expected_confidence = (decoder_prob + (-20.0f32).exp()) / 2.0;
        assert!((words[0].confidence.unwrap() - expected_confidence).abs() < 1e-5);
        for w in &words {
            assert!(w.start_ms <= w.end_ms, "{label} word {w:?}");
            assert!(w.end_ms <= 1000, "{label} word {w:?}");
            assert!(!w.text.trim().is_empty(), "{label} word {w:?}");
            {
                let c = w.confidence.expect("native word confidence");
                assert!(
                    c.is_finite() && (0.0..=1.0).contains(&c),
                    "{label} confidence {c}"
                );
            }
        }
        assert!(
            words.windows(2).all(|p| p[1].start_ms >= p[0].start_ms),
            "{label} words must be monotonic: {words:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn m101_t5b_cohere_damaged_files_return_model_error() {
    let (_, opts) = synthetic_cohere_shapes().remove(0);
    let dir = cohere_temp_dir("t5b-damaged");
    write_synthetic_cohere(&dir, &opts);
    write_synthetic_cohere_tokenizer(&dir);
    write_synthetic_cohere_alignment_tokenizer(&dir);
    cap_cohere_decode_budget(&dir);
    assert!(
        load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false).is_ok(),
        "synthetic model should load before damage"
    );

    // Missing main tokenizer.
    std::fs::remove_file(dir.join("tokenizer.json")).expect("remove tokenizer");
    let missing_tokenizer = load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false);
    assert!(
        matches!(missing_tokenizer, Err(TranscribeError::Model(_))),
        "missing tokenizer should be a model error"
    );
    write_synthetic_cohere_tokenizer(&dir);

    let reject = || {
        assert!(matches!(
            load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false),
            Err(TranscribeError::Model(_))
        ));
    };
    let alignment_path = dir.join("alignment_tokenizer/tokenizer.json");
    std::fs::remove_file(&alignment_path).unwrap();
    reject();
    std::fs::write(&alignment_path, "broken tokenizer").unwrap();
    reject();
    write_synthetic_cohere_alignment_tokenizer(&dir);
    let tokenizer_path = dir.join("tokenizer.json");
    let main = std::fs::read_to_string(&tokenizer_path).unwrap();
    std::fs::write(&tokenizer_path, main.replace("<|en|>", "<|other|>")).unwrap();
    reject();
    std::fs::write(&tokenizer_path, &main).unwrap();
    let alignment = std::fs::read_to_string(&alignment_path).unwrap();
    std::fs::write(&alignment_path, alignment.replace("14964", "14965")).unwrap();
    reject();
    std::fs::write(&alignment_path, &alignment).unwrap();
    // Both tokenizer paths must be contained regular files of bounded size.
    for (path, contents) in [(&tokenizer_path, &main), (&alignment_path, &alignment)] {
        std::fs::remove_file(path).unwrap();
        std::fs::create_dir(path).unwrap();
        reject();
        std::fs::remove_dir(path).unwrap();
        std::fs::File::create(path)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        reject();
        std::fs::remove_file(path).unwrap();
        #[cfg(unix)]
        {
            let outside = cohere_temp_dir("outside-tokenizer");
            let file = outside.join("tokenizer.json");
            std::fs::write(&file, contents).unwrap();
            std::os::unix::fs::symlink(&file, path).unwrap();
            reject();
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir_all(outside).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }
    let weights_path = dir.join("model.safetensors");
    let original = std::fs::read(&weights_path).unwrap();
    let weights = safetensors::SafeTensors::deserialize(&original).unwrap();
    for (name, misshape) in [
        (
            "transf_decoder._decoder.layers.0.self_attention.q_norm.weight",
            false,
        ),
        (
            "transf_decoder._decoder.layers.0.cross_attention.k_norm.weight",
            true,
        ),
        ("aux_ctc.heads.1.net.1.weight", false),
        ("aux_ctc.boundary_head.blocks.0.norm.weight", true),
    ] {
        let mut tensors: Vec<_> = weights
            .tensors()
            .into_iter()
            .map(|(name, view)| (name, view.shape().to_vec(), view.data().to_vec()))
            .collect();
        let index = tensors.iter().position(|(key, _, _)| key == name).unwrap();
        if misshape {
            tensors[index].1 = vec![1];
            tensors[index].2.truncate(2);
        } else {
            tensors.remove(index);
        }
        std::fs::write(&weights_path, serialize_cohere_tensors(&tensors)).unwrap();
        reject();
    }
    std::fs::write(&weights_path, original).unwrap();
    assert!(load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false).is_ok());

    // Corrupt weights.
    std::fs::write(
        dir.join("model.safetensors"),
        "this is not safetensors at all",
    )
    .expect("corrupt weights");
    let corrupt = load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false);
    assert!(
        matches!(corrupt, Err(TranscribeError::Model(_))),
        "corrupt weights should be a model error"
    );

    // Wrong (nested, empty) model directory and a missing config.
    let empty = cohere_temp_dir("t5b-damaged-empty");
    let nowhere = load_transcriber(ModelId::CohereTranscribe2, &empty, false);
    assert!(
        matches!(nowhere, Err(TranscribeError::Model(_))),
        "empty dir should be a model error"
    );
    let _ = std::fs::remove_dir_all(&empty);
    write_synthetic_cohere(&dir, &opts);
    std::fs::remove_file(dir.join("config.json")).expect("remove config");
    let no_config = load_transcriber(ModelId::CohereTranscribe2Nano, &dir, false);
    assert!(
        matches!(no_config, Err(TranscribeError::Model(_))),
        "missing config should be a model error"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs downloaded Cohere model in COURSECRAFT_COHERE_DIR and spoken sample A in COURSECRAFT_COHERE_WAV"]
fn m101_t5b_cohere_real_model_transcribes() {
    let dir = std::env::var("COURSECRAFT_COHERE_DIR").expect("set COURSECRAFT_COHERE_DIR");
    let wav = std::env::var("COURSECRAFT_COHERE_WAV")
        .expect("set COURSECRAFT_COHERE_WAV to sample A spoken WAV");
    let config = crate::CohereTranscribeConfig::parse(
        &std::fs::read_to_string(std::path::Path::new(&dir).join("config.json")).expect("config"),
    )
    .expect("real config");
    let id = match config.encoder_layers {
        24 => ModelId::CohereTranscribe2Nano,
        48 => ModelId::CohereTranscribe2,
        depth => panic!("unexpected Cohere encoder depth {depth}"),
    };
    let transcriber = load_transcriber(id, std::path::Path::new(&dir), false)
        .expect("real Cohere model should load");
    let samples =
        crate::audio::decode_to_16k_mono(&std::fs::read(wav).expect("spoken WAV"), Some("wav"))
            .expect("spoken samples");
    let words = transcriber
        .transcribe_chunk(&samples, &AtomicBool::new(false))
        .expect("real Cohere model should decode");
    let text = words
        .iter()
        .map(|w| w.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        words.len() >= 7
            && text.contains("welcome")
            && text.contains("slide")
            && text.contains("narration"),
        "{text}"
    );
    for w in &words {
        assert!(w.start_ms <= w.end_ms, "{w:?}");
        assert!(w.end_ms <= crate::duration_ms(&samples));
        {
            let c = w.confidence.expect("word confidence");
            assert!(c.is_finite() && (0.0..=1.0).contains(&c), "{w:?}");
        }
    }
    assert!(words.windows(2).all(|p| p[1].start_ms >= p[0].end_ms));
}

#[test]
#[ignore = "needs downloaded Cohere model in COURSECRAFT_COHERE_DIR"]
fn m107_b1_cohere_near_empty_clip_returns_no_words() {
    let dir = std::env::var("COURSECRAFT_COHERE_DIR").expect("set COURSECRAFT_COHERE_DIR");
    let config = crate::CohereTranscribeConfig::parse(
        &std::fs::read_to_string(std::path::Path::new(&dir).join("config.json")).expect("config"),
    )
    .expect("real config");
    let id = match config.encoder_layers {
        24 => ModelId::CohereTranscribe2Nano,
        48 => ModelId::CohereTranscribe2,
        depth => panic!("unexpected Cohere encoder depth {depth}"),
    };
    let transcriber = load_transcriber(id, std::path::Path::new(&dir), false)
        .expect("real Cohere model should load");
    let mut click = vec![0.0f32; 16_000];
    click[8000] = 0.9;
    for samples in [vec![0.9f32], click] {
        let transcript = transcribe_samples(
            &samples,
            Some(transcriber.as_ref()),
            None,
            &TranscribeOptions::default(),
            &AtomicBool::new(false),
            &mut |_: usize, _: usize| {},
        )
        .expect("near-empty clip");
        assert!(transcript.words.is_empty(), "{transcript:?}");
    }
}

// ---------------------------------------------------------------- hunt 0.17.0 (area A)

#[cfg(unix)]
#[test]
fn hunt0170_a_download_staging_symlink_overwrites_outside_file() {
    // A symlink planted in the staging folder as a `.part` file must never be
    // followed: the downloader must stay inside the model folder.
    let body: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let (spec, files) = test_spec(&body);
    let root = temp_root("hunt-staging-symlink");
    let paths = ModelPaths::for_spec(&root, &spec);
    std::fs::create_dir_all(paths.staging.join("weights")).expect("staging dir");
    let sentinel = root.join("sentinel.txt");
    std::fs::write(&sentinel, b"safe").expect("sentinel");
    std::os::unix::fs::symlink(&sentinel, paths.staging.join("weights/model.bin.part"))
        .expect("symlink");
    let fetch = mem_fetch(body.clone(), false, 0, None);
    let result = download_files(
        spec.repo,
        spec.revision,
        files,
        &paths,
        &fetch,
        &Progress::default(),
        &|| {},
    );
    let sentinel_after = std::fs::read(&sentinel).expect("read sentinel");
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        sentinel_after, b"safe",
        "download wrote through a staging symlink into an outside file (result={result:?})"
    );
}

#[test]
fn hunt0170_a_parakeet_uses_registered_resident_weight_limit() {
    // The Parakeet loader must bound resident weights by the selected model's
    // registry size (about 4.94 GB), not by the generic 10 GB global ceiling.
    let dir = temp_root("hunt-parakeet-limit");
    let config = serde_json::json!({
        "sample_rate": 16000, "n_mels": 8, "n_fft": 512,
        "win_length": 400, "hop_length": 160, "preemph": 0.97,
        "d_model": 8, "n_layers": 1, "n_heads": 2,
        "ff_expansion_factor": 2, "conv_kernel_size": 3,
        "subsampling_factor": 8, "subsampling_conv_channels": 4,
        "xscaling": false, "pred_hidden": 8, "pred_layers": 1,
        "joint_hidden": 8, "vocab_size": 8, "durations": [0, 1, 2, 3, 4],
    });
    std::fs::write(dir.join("config.json"), config.to_string()).expect("config");
    std::fs::write(dir.join("vocab.txt"), "p0\np1\np2\np3\np4\np5\np6\np7\n").expect("vocab");
    // 20 U8 tensors of 64 MiB each become 20 F32 tensors of 256 MiB resident
    // (5.0 GiB > Parakeet's ~4.94 GB registered bound, below the 10 GB global
    // cap). A final malformed entry makes validation fail after the resident
    // accounting without reading any tensor bytes.
    let chunk: u64 = 64 * 1024 * 1024;
    let mut entries = serde_json::Map::new();
    for i in 0..20u64 {
        entries.insert(
            format!("t{i:02}"),
            serde_json::json!({
                "dtype": "U8",
                "shape": [chunk],
                "data_offsets": [i * chunk, (i + 1) * chunk],
            }),
        );
    }
    let total = 20 * chunk;
    entries.insert(
        "zz_bad".to_owned(),
        serde_json::json!({
            "dtype": "U8",
            "shape": [0],
            "data_offsets": [total, total],
        }),
    );
    let header = serde_json::Value::Object(entries).to_string();
    let prefix = {
        let mut p = Vec::new();
        p.extend_from_slice(&(header.len() as u64).to_le_bytes());
        p.extend_from_slice(header.as_bytes());
        p
    };
    let weights = dir.join("model.safetensors");
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&weights).expect("sparse weights");
        file.write_all(&prefix).expect("write header");
        file.set_len(prefix.len() as u64 + total)
            .expect("sparse length");
    }
    let result = load_transcriber(ModelId::ParakeetTdt06bV2, &dir, false);
    let _ = std::fs::remove_dir_all(&dir);
    let message = match result {
        Err(TranscribeError::Model(m)) => m,
        Err(other) => panic!("expected a model error, got {other:?}"),
        Ok(_) => panic!("expected a model error, got Ok"),
    };
    assert!(
        message.contains("too large"),
        "Parakeet accepted more resident weights than its registered bound: {message}"
    );
}

fn probe_wav(fmt: u16, channels: u16, rate: u32, bits: u16, declared: u32, data: &[u8]) -> Vec<u8> {
    let block_align = u32::from(channels.max(1)) * u32::from((bits / 8).max(1));
    let byte_rate = rate.saturating_mul(block_align);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(declared)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&fmt.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&(block_align as u16).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&declared.to_le_bytes());
    out.extend_from_slice(data);
    out
}

#[test]
fn hunt0190s_b_aligner_reads_leading_zero_numbers_digit_by_digit() {
    let mut tokens = vec!["<pad>".to_string(), "|".to_string(), "<unk>".to_string()];
    for c in 'A'..='Z' {
        tokens.push(c.to_string());
    }
    tokens.extend(["0".to_string(), "1".to_string(), "2".to_string()]);
    let vocab = CtcVocab::from_tokens(tokens).expect("vocab");
    let spelled: String = normalize_word_to_tokens("000123", &vocab)
        .iter()
        .filter_map(|id| vocab.id_to_token(*id))
        .collect();
    assert_eq!(
        spelled, "ZEROZEROZEROONETWOTHREE",
        "a six-digit code with leading zeros was not read digit by digit"
    );
}

#[test]
#[ignore = "needs COURSECRAFT_ALIGNER_DIR and COURSECRAFT_ALIGNER_WAV (spliced sample A) with its ground_truth.json beside it"]
fn m107_b2_long_audio_short_script_lands_where_spoken() {
    let dir = std::env::var("COURSECRAFT_ALIGNER_DIR")
        .expect("Set COURSECRAFT_ALIGNER_DIR to the downloaded model directory");
    let path = std::env::var("COURSECRAFT_ALIGNER_WAV")
        .expect("Set COURSECRAFT_ALIGNER_WAV to spliced sample A");
    let wav_path = PathBuf::from(&path);
    let ground_path = wav_path.with_file_name("ground_truth.json");
    let ground: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(ground_path).expect("ground truth"))
            .expect("ground truth JSON");
    let truth_words = ground
        .get("words")
        .and_then(serde_json::Value::as_array)
        .expect("ground truth words");
    let words: Vec<String> = truth_words
        .iter()
        .filter_map(|w| w.get("text").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .collect();
    let truth_starts: Vec<u64> = truth_words
        .iter()
        .filter_map(|w| w.get("start_ms").and_then(serde_json::Value::as_u64))
        .collect();
    let spoken =
        crate::audio::decode_to_16k_mono(&std::fs::read(&wav_path).expect("wav"), Some("wav"))
            .expect("decode sample A");
    // The same eight seconds of speech, then silence out to 901 s: the
    // short script must land in the first seconds, not the last window.
    let mut samples = spoken;
    samples.resize(901 * 16_000, 0.0);
    let aligner = load_aligner(std::path::Path::new(&dir), true).expect("real aligner loads");
    let aligned = aligner
        .align(&samples, &words, &AtomicBool::new(false))
        .expect("real aligner runs on long audio");
    assert_eq!(aligned.len(), words.len());
    let mut errors: Vec<u64> = aligned
        .iter()
        .zip(truth_starts.iter())
        .map(|(word, truth_start)| word.start_ms.abs_diff(*truth_start))
        .collect();
    errors.sort_unstable();
    let median = errors.get(errors.len() / 2).copied().unwrap_or(u64::MAX);
    assert!(
        median <= 150,
        "median onset error on long audio was {median} ms: {aligned:?}"
    );
}

#[test]
fn probe0170_a_hostile_audio_inputs_are_clean_errors_or_sanitized() {
    use crate::audio::decode_to_16k_mono;
    // Non-finite samples are sanitized and a NaN-only recording is silence.
    let nan_only = vec![f32::NAN; 1000];
    let transcript = transcribe_samples(
        &nan_only,
        None,
        None,
        &TranscribeOptions::default(),
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .expect("NaN audio short-circuits as silence");
    assert!(transcript.words.is_empty());
    let mixed = vec![f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, -1e30];
    let sanitized = crate::audio::sanitize_samples(&mixed);
    assert!(
        sanitized
            .iter()
            .all(|v| v.is_finite() && (-1.0..=1.0).contains(v))
    );

    for (i, bytes) in [
        Vec::new(),
        b"not audio at all".to_vec(),
        b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00".to_vec(),
        probe_wav(1, 1, 0, 16, 4, &[0, 0, 0, 0]),
        probe_wav(1, 1, 1_000_000_000, 16, 4, &[0, 0, 0, 0]),
        probe_wav(1, 32, 16_000, 16, 64, &[0; 64]),
        probe_wav(1, 0, 16_000, 16, 4, &[0; 4]),
    ]
    .into_iter()
    .enumerate()
    {
        let result = decode_to_16k_mono(&bytes, Some("wav"));
        assert!(
            result.is_err(),
            "hostile WAV case {i} should be refused: {result:?}"
        );
    }
    // A 10-hour declared header with only two bytes of data must never
    // allocate the declared length; decoding the tiny tail or refusing are
    // both safe.
    if let Ok(samples) = decode_to_16k_mono(
        &probe_wav(1, 1, 16_000, 16, 1_152_000_000, &[0, 0]),
        Some("wav"),
    ) {
        assert!(
            samples.len() <= 8,
            "declared 10 hours allocated {} samples",
            samples.len()
        );
        assert!(samples.iter().all(|v| v.is_finite()));
    }
    // A single sample is accepted and finite.
    for bytes in [
        probe_wav(1, 1, 16_000, 16, 2, &[0, 0]),
        probe_wav(1, 1, 16_000, 16, 2, &[0x00, 0x40]),
        probe_wav(3, 1, 16_000, 32, 4, &[0x00, 0x00, 0xC0, 0x7F]),
    ] {
        let samples = decode_to_16k_mono(&bytes, Some("wav")).expect("tiny WAV decodes");
        assert!(!samples.is_empty());
        assert!(
            samples
                .iter()
                .all(|v| v.is_finite() && (-1.0..=1.0).contains(v))
        );
    }
}

#[test]
fn probe0170_a_installed_dir_hostile_markers_and_sizes() {
    let body: Vec<u8> = (0..500u32).map(|i| (i % 251) as u8).collect();
    let (spec, files) = test_spec(&body);
    let root = temp_root("probe-installed");
    let paths = ModelPaths::for_spec(&root, &spec);
    std::fs::create_dir_all(paths.install.join("weights")).expect("install dir");
    let marker = paths.install.join("installed.json");
    std::fs::write(&marker, "not json").expect("bad json");
    assert!(installed_dir(&spec, &paths).is_none());
    std::fs::write(&marker, serde_json::json!({"revision":"wrong"}).to_string())
        .expect("wrong rev");
    assert!(installed_dir(&spec, &paths).is_none());
    std::fs::write(
        &marker,
        serde_json::json!({"revision": spec.revision}).to_string(),
    )
    .expect("right rev");
    assert!(installed_dir(&spec, &paths).is_none(), "missing file");
    std::fs::write(
        paths.install.join("weights/model.bin"),
        &body[..body.len() - 1],
    )
    .expect("short file");
    assert!(installed_dir(&spec, &paths).is_none(), "short file");
    std::fs::write(paths.install.join("weights/model.bin"), &body).expect("exact file");
    assert_eq!(installed_dir(&spec, &paths), Some(paths.install.clone()));
    let _ = files;
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn probe0170_a_safetensors_hostile_dtypes_do_not_panic() {
    use crate::safetensors_safe::load_sharded_or_single;
    use candle_core::{DType, Device};
    let root = temp_root("probe-dtypes");
    for (i, dtype) in [
        "BOOL", "U8", "I8", "F8_E4M3", "F8_E5M2", "I16", "U16", "F16", "BF16", "I32", "U32", "F32",
        "I64", "U64", "F64",
    ]
    .iter()
    .enumerate()
    {
        let dir = root.join(format!("d{i}"));
        std::fs::create_dir_all(&dir).expect("dir");
        // Give 8 bytes of data and declare only the dtype's size for one
        // element (or no valid combination); the loader must return.
        let header = serde_json::json!({
            "t": {"dtype": dtype, "shape": [1], "data_offsets": [0, 8]}
        })
        .to_string();
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&[0u8; 8]);
        std::fs::write(dir.join("model.safetensors"), &bytes).expect("weights");
        let _ = load_sharded_or_single(&dir, DType::F32, &Device::Cpu);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn download_rejects_linked_root_and_swapped_parent() {
    use std::fs;
    use std::os::unix::fs::symlink;

    struct Swap(PathBuf, PathBuf);
    impl Fetch for Swap {
        fn open(&self, url: &str, offset: u64) -> Result<Opened, String> {
            fs::remove_dir(&self.0).unwrap();
            symlink(&self.1, &self.0).unwrap();
            mem_fetch(b"payload".to_vec(), false, 0, None).open(url, offset)
        }
    }

    let root = temp_root("root-link");
    let outside = root.join("outside");
    let (spec, files) = test_spec(b"payload");
    let install = |paths: &ModelPaths, fetch: &dyn Fetch| {
        download_files(
            spec.repo,
            spec.revision,
            files,
            paths,
            fetch,
            &Progress::default(),
            &|| {},
        )
    };
    let fetch = mem_fetch(b"payload".to_vec(), false, 0, None);
    let real = ModelPaths::for_spec(&outside, &spec);
    install(&real, &fetch).unwrap();
    let sentinel = real.install.join("keep");
    fs::write(&sentinel, b"safe").unwrap();
    let link = root.join("linked");
    symlink(&outside, &link).unwrap();
    let linked = ModelPaths::for_spec(&link, &spec);
    assert!(installed_dir(&spec, &linked).is_none());
    assert!(install(&linked, &fetch).is_err());
    assert!(remove(&linked).is_err());
    assert_eq!(fs::read(sentinel).unwrap(), b"safe");

    let paths = ModelPaths::for_spec(&root, &spec);
    let part = outside.join("model.bin.part");
    fs::write(&part, b"safe").unwrap();
    let swap = Swap(paths.staging.join("weights"), outside);
    assert!(install(&paths, &swap).is_err());
    assert_eq!(partial_bytes(&spec, &paths), 0);
    assert_eq!(fs::read(part).unwrap(), b"safe");
    fs::remove_dir_all(root).unwrap();
}
