//! m101_t1b tests for coursecraft-transcribe.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use coursecraft_course::TranscriptWord;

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
use crate::whisper::decode::{SpecialTokens, prompt_tokens, repetition_truncation};
use crate::whisper::timestamps::{DecodedToken, extract_words};
use crate::{
    ForcedAligner, TranscribeError, TranscribeOptions, Transcriber, load_transcriber,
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
fn synthetic_vocab() -> Vec<(String, u32)> {
    let mut vocab: Vec<(String, u32)> = [
        "<|endoftext|>",
        "<|startoftranscript|>",
        "<|transcribe|>",
        "<|en|>",
        "<|nospeech|>",
        "<|nocaptions|>",
        "<|notimestamps|>",
        "<|translate|>",
        "<unk>",
        "ĠHello",
        "Ġworld",
        "Ġbrave",
        "Ġnew",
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

fn write_synthetic_tokenizer(dir: &std::path::Path) {
    let vocab: HashMap<String, u32> = synthetic_vocab().into_iter().collect();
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

fn write_synthetic_whisper(
    dir: &std::path::Path,
    num_mel_bins: usize,
    encoder_layers: usize,
    decoder_layers: usize,
) {
    std::fs::create_dir_all(dir).expect("dir");
    let d_model = 16usize;
    let heads = 2usize;
    let ffn = d_model * 4;
    let vocab_size = 64usize;
    let max_target = 64usize;
    let config = serde_json::json!({
        "num_mel_bins": num_mel_bins,
        "d_model": d_model,
        "encoder_layers": encoder_layers,
        "encoder_attention_heads": heads,
        "encoder_ffn_dim": ffn,
        "decoder_layers": decoder_layers,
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
    write_synthetic_tokenizer(dir);

    let mut rng = Lcg(0x1234_5678_9abc_def0);
    let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
    fn put_tensor(
        tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
        name: &str,
        shape: Vec<usize>,
        data: Vec<f32>,
    ) {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        tensors.push((name.to_owned(), shape, bytes));
    }
    let rand = |rng: &mut Lcg, shape: Vec<usize>| {
        let n: usize = shape.iter().product();
        let values = rng.vec(n, 0.05);
        (shape, values)
    };
    let ln = |rng: &mut Lcg, tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>, prefix: &str| {
        let _ = rng;
        for (suffix, values) in [
            ("weight", vec![1.0f32; d_model]),
            ("bias", vec![0.0; d_model]),
        ] {
            let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            tensors.push((format!("{prefix}.{suffix}"), vec![d_model], bytes));
        }
    };
    let attn_block = |rng: &mut Lcg,
                      tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
                      prefix: &str,
                      cross: bool| {
        for part in ["q_proj", "v_proj", "out_proj"] {
            let (shape, values) = rand(rng, vec![d_model, d_model]);
            put_tensor(tensors, &format!("{prefix}.{part}.weight"), shape, values);
            put_tensor(
                tensors,
                &format!("{prefix}.{part}.bias"),
                vec![d_model],
                rng.vec(d_model, 0.01),
            );
        }
        let (shape, values) = rand(rng, vec![d_model, d_model]);
        put_tensor(tensors, &format!("{prefix}.k_proj.weight"), shape, values);
        if cross {
            ln(rng, tensors, &format!("{prefix}_layer_norm"));
        }
    };

    // Encoder.
    let (s, v) = rand(&mut rng, vec![d_model, num_mel_bins, 3]);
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
    for i in 0..encoder_layers {
        let base = format!("model.encoder.layers.{i}");
        attn_block(&mut rng, &mut tensors, &format!("{base}.self_attn"), false);
        ln(
            &mut rng,
            &mut tensors,
            &format!("{base}.self_attn_layer_norm"),
        );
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
        ln(&mut rng, &mut tensors, &format!("{base}.final_layer_norm"));
    }
    ln(&mut rng, &mut tensors, "model.encoder.layer_norm");

    // Decoder.
    let (s, v) = rand(&mut rng, vec![vocab_size, d_model]);
    put_tensor(&mut tensors, "model.decoder.embed_tokens.weight", s, v);
    let (s, v) = rand(&mut rng, vec![max_target, d_model]);
    put_tensor(&mut tensors, "model.decoder.embed_positions.weight", s, v);
    for i in 0..decoder_layers {
        let base = format!("model.decoder.layers.{i}");
        attn_block(&mut rng, &mut tensors, &format!("{base}.self_attn"), false);
        ln(
            &mut rng,
            &mut tensors,
            &format!("{base}.self_attn_layer_norm"),
        );
        attn_block(
            &mut rng,
            &mut tensors,
            &format!("{base}.encoder_attn"),
            true,
        );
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
        ln(&mut rng, &mut tensors, &format!("{base}.final_layer_norm"));
    }
    ln(&mut rng, &mut tensors, "model.decoder.layer_norm");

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

fn whisper_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cc-whisper-t2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

#[test]
fn m101_t2_whisper_loads_and_runs_synthetic_80_and_128_mel_models() {
    for (id, mels, enc, dec, label) in [
        (ModelId::WhisperTinyEn, 80usize, 1usize, 1usize, "tiny80"),
        (
            ModelId::WhisperLargeV3Turbo,
            128usize,
            2usize,
            1usize,
            "turbo128",
        ),
        (ModelId::WhisperBaseEn, 80usize, 1usize, 1usize, "base80"),
        (ModelId::WhisperSmallEn, 80usize, 1usize, 1usize, "small80"),
        (
            ModelId::WhisperMediumEn,
            80usize,
            1usize,
            1usize,
            "medium80",
        ),
    ] {
        let dir = whisper_temp_dir(label);
        write_synthetic_whisper(&dir, mels, enc, dec);
        let transcriber = load_transcriber(id, &dir, false)
            .unwrap_or_else(|e| panic!("{label} should load: {e}"));
        assert_eq!(transcriber.model_id(), id);
        let words = transcriber
            .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{label} should run: {e}"));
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
fn m101_t2_whisper_timestamp_tokens_and_word_grouping() {
    let mut stamps: HashMap<u32, u64> = HashMap::new();
    stamps.insert(100, 0);
    stamps.insert(101, 1000);
    stamps.insert(102, 2000);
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
    assert_eq!(prompt_tokens(&specials, false), vec![1, 2]);
    assert_eq!(prompt_tokens(&specials, true), vec![1, 3, 2]);

    let dir = whisper_temp_dir("cancel");
    write_synthetic_whisper(&dir, 80, 1, 1);
    let transcriber = load_transcriber(ModelId::WhisperTinyEn, &dir, false).expect("load");
    let cancelled = transcriber.transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(true));
    assert!(
        matches!(cancelled, Err(TranscribeError::Cancelled)),
        "{cancelled:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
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
#[ignore = "needs downloaded Whisper model in COURSECRAFT_WHISPER_DIR"]
fn m101_t2_whisper_real_model_transcribes() {
    let Ok(dir) = std::env::var("COURSECRAFT_WHISPER_DIR") else {
        return;
    };
    let transcriber = load_transcriber(ModelId::WhisperTinyEn, std::path::Path::new(&dir), false)
        .expect("real model loads");
    let words = transcriber
        .transcribe_chunk(&tone(1.0, 440.0), &AtomicBool::new(false))
        .expect("real model runs");
    for w in &words {
        assert!(w.start_ms <= w.end_ms);
    }
}
