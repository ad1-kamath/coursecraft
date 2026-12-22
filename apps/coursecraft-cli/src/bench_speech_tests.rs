//! M107 s1: `bench-speech` argument parsing, WER/onset helpers, WAV reading
//! and the JSON report shape. Everything here runs without real models.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use clap::Parser as _;

use crate::bench_speech::{
    BenchDevice, BenchReport, BenchSpeechArgs, MAX_BENCH_REPEATS, ModelBenchResult,
    SampleBenchResult, bench_model_ids, format_result, kokoro_reference_samples, load_samples,
    median_f64, normalize_word, onset_errors, parse_footprint_bytes, parse_tasklist_kb,
    parse_vm_rss_kb, parse_wav, percentile95, resolve_device, resolve_model_dir, rms,
    run_bench_speech, signal_diff, validate_bench_outputs, word_edit_distance, word_error_rate,
};
use crate::{Cli, Cmd};

fn words(texts: &[&str], starts_ms: &[u64]) -> Vec<(String, u64)> {
    texts
        .iter()
        .zip(starts_ms.iter())
        .map(|(text, start)| ((*text).to_owned(), *start))
        .collect()
}

#[test]
fn m107_s1_bench_speech_arguments_parse() {
    let cli = Cli::try_parse_from([
        "coursecraft-cli",
        "bench-speech",
        "--model",
        "kokoro",
        "--models-dir",
        "/tmp/models",
        "--samples",
        "/tmp/samples",
        "--device",
        "cpu",
        "--repeats",
        "2",
        "--json",
        "/tmp/out.json",
        "--reference",
        "/tmp/ref.wav",
        "--wav-out",
        "/tmp/kokoro.wav",
    ])
    .expect("parse");
    let Cmd::BenchSpeech {
        model,
        models_dir,
        samples,
        device,
        repeats,
        overlap_secs,
        json,
        reference,
        wav_out,
    } = cli.cmd
    else {
        panic!("expected the bench-speech command");
    };
    assert_eq!(model, "kokoro");
    assert_eq!(models_dir, Some(PathBuf::from("/tmp/models")));
    assert_eq!(samples, Some(PathBuf::from("/tmp/samples")));
    assert_eq!(device, BenchDevice::Cpu);
    assert_eq!(repeats, 2);
    assert_eq!(overlap_secs, 0);
    assert_eq!(json, Some(PathBuf::from("/tmp/out.json")));
    assert_eq!(reference, Some(PathBuf::from("/tmp/ref.wav")));
    assert_eq!(wav_out, Some(PathBuf::from("/tmp/kokoro.wav")));
}

#[test]
fn m107_s1_bench_speech_defaults_are_all_models_auto_device_three_repeats() {
    let cli = Cli::try_parse_from(["coursecraft-cli", "bench-speech"]).expect("parse");
    let Cmd::BenchSpeech {
        model,
        device,
        repeats,
        ..
    } = cli.cmd
    else {
        panic!("expected the bench-speech command");
    };
    assert_eq!(model, "all");
    assert_eq!(device, BenchDevice::Auto);
    assert_eq!(repeats, 3);
}

#[test]
fn m107_s1_bench_model_ids_expand_all_and_accept_aliases() {
    assert_eq!(bench_model_ids("all").expect("all").len(), 8);
    assert_eq!(bench_model_ids("parakeet").expect("parakeet"), ["parakeet"]);
    assert_eq!(
        bench_model_ids("parakeet-tdt-0.6b-v2").expect("slug"),
        ["parakeet"]
    );
    assert_eq!(
        bench_model_ids("cohere-transcribe-2-nano").expect("slug"),
        ["cohere-nano"]
    );
    assert_eq!(
        bench_model_ids("wav2vec2-base-960h").expect("slug"),
        ["aligner"]
    );
    assert!(bench_model_ids("whisper-huge").is_err());
}

#[test]
fn m107_s1_explicit_cpu_device_never_uses_metal() {
    assert_eq!(resolve_device(BenchDevice::Cpu), Ok((false, "cpu")));
    if let Ok((use_metal, _label)) = resolve_device(BenchDevice::Auto) {
        #[cfg(not(target_os = "macos"))]
        assert!(!use_metal);
        #[cfg(target_os = "macos")]
        let _ = use_metal;
    }
}

#[test]
fn m107_s1_word_normalisation_strips_case_and_edge_punctuation() {
    assert_eq!(normalize_word("Welcome,"), "welcome");
    assert_eq!(normalize_word("“CourseCraft.”"), "coursecraft");
    assert_eq!(normalize_word("Let's"), "let's");
    assert_eq!(normalize_word("U.K."), "uk");
    assert_eq!(normalize_word("..."), "");
}

#[test]
fn m107_s1_wer_counts_substitutions_insertions_and_deletions() {
    let reference: Vec<String> = ["the", "quick", "brown", "fox"]
        .iter()
        .map(|w| (*w).to_owned())
        .collect();
    let perfect: Vec<String> = ["The", "quick", "brown", "fox."]
        .iter()
        .map(|w| (*w).to_owned())
        .collect();
    assert_eq!(word_error_rate(&reference, &perfect), 0.0);
    // One substitution in four words.
    let substituted: Vec<String> = ["the", "quick", "red", "fox"]
        .iter()
        .map(|w| (*w).to_owned())
        .collect();
    assert_eq!(word_error_rate(&reference, &substituted), 0.25);
    // One deletion plus one insertion.
    let shifted: Vec<String> = ["the", "brown", "fox", "runs"]
        .iter()
        .map(|w| (*w).to_owned())
        .collect();
    assert_eq!(word_error_rate(&reference, &shifted), 0.5);
    assert_eq!(word_edit_distance(&reference, &shifted), 2);
    assert_eq!(word_error_rate(&[], &[]), 0.0);
    assert_eq!(word_error_rate(&[], &["extra".to_owned()]), 1.0);
}

#[test]
fn m107_s1_onset_errors_pair_aligned_words() {
    let reference = words(&["one", "two", "three"], &[100, 500, 900]);
    let hypothesis = words(&["one", "two", "three"], &[110, 450, 1000]);
    let errors = onset_errors(&reference, &hypothesis).unwrap();
    assert_eq!(errors, [10.0, 50.0, 100.0]);
    assert_eq!(median_f64(&errors), Some(50.0));
    assert_eq!(percentile95(&errors), Some(100.0));
}

#[test]
fn m107_s1_onset_errors_skip_inserted_and_deleted_words() {
    // "extra" is inserted; "three" is said 20 ms late.
    let reference = words(&["one", "two", "three"], &[0, 400, 800]);
    let hypothesis = words(&["one", "extra", "two", "three"], &[0, 200, 410, 820]);
    assert_eq!(
        onset_errors(&reference, &hypothesis).unwrap(),
        [0.0, 10.0, 20.0]
    );
    // A substituted word still pairs with its reference word.
    let hypothesis = words(&["one", "too", "three"], &[5, 420, 800]);
    assert_eq!(
        onset_errors(&reference, &hypothesis).unwrap(),
        [5.0, 20.0, 0.0]
    );
    assert!(onset_errors(&reference, &[]).unwrap().is_empty());
    assert!(onset_errors(&[], &hypothesis).unwrap().is_empty());
}

#[test]
fn m107_s1_median_and_percentile95_on_small_inputs() {
    assert_eq!(median_f64(&[]), None);
    assert_eq!(median_f64(&[7.0]), Some(7.0));
    assert_eq!(median_f64(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median_f64(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
    assert_eq!(percentile95(&[]), None);
    let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
    assert_eq!(percentile95(&hundred), Some(95.0));
    assert_eq!(percentile95(&[5.0]), Some(5.0));
}

#[test]
fn m107_s1_signal_diff_and_rms_on_hand_made_samples() {
    assert_eq!(rms(&[]), 0.0);
    assert!((rms(&[1.0, -1.0]) - 1.0).abs() < 1e-9);
    assert_eq!(signal_diff(&[0.0, 1.0], &[0.5]), Some((0.5, 0.5)));
    assert_eq!(signal_diff(&[], &[1.0]), None);
}

#[test]
fn m107_s1_parse_wav_reads_pcm16_and_rejects_junk() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&36_u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&24_000_u32.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes()); // byte rate
    bytes.extend_from_slice(&2_u16.to_le_bytes()); // block align
    bytes.extend_from_slice(&16_u16.to_le_bytes()); // bits
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&8_u32.to_le_bytes());
    for value in [16_384_i16, -16_384, 0, 32_767] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let (samples, rate) = parse_wav(&bytes).expect("parse wav");
    assert_eq!(rate, 24_000);
    assert_eq!(samples.len(), 4);
    assert!((samples[0] - 0.5).abs() < 1e-6);
    assert!((samples[1] + 0.5).abs() < 1e-6);
    assert_eq!(samples[2], 0.0);
    assert!(parse_wav(b"not a wav").is_err());
}

#[test]
fn m107_s1_memory_parsers_read_real_outputs() {
    assert_eq!(
        parse_vm_rss_kb("Name:\tx\nVmRSS:\t   2048 kB\nVmSize:\t 9 kB\n"),
        Some(2048)
    );
    assert_eq!(parse_vm_rss_kb("VmSize:\t 9 kB\n"), None);
    assert_eq!(
        parse_footprint_bytes("app [1]: 64-bit    Footprint: 1536 KB (16384 bytes per page)\n"),
        Some(1536 * 1024)
    );
    assert_eq!(
        parse_footprint_bytes("Footprint: 1.5 GB\n"),
        Some((1.5 * 1024.0 * 1024.0 * 1024.0) as u64)
    );
    assert_eq!(parse_footprint_bytes("nothing here\n"), None);
    assert_eq!(
        parse_tasklist_kb("\"a.exe\",\"1\",\"Console\",\"1\",\"1,234 K\"\n"),
        Some(1234)
    );
}

#[test]
fn m107_s1_model_dir_resolution_finds_stt_layout_and_reports_missing() {
    let root = std::env::temp_dir().join(format!(
        "coursecraft-bench-speech-models-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let whisper = root.join("stt").join("whisper-tiny-en");
    std::fs::create_dir_all(&whisper).expect("mkdir");
    std::fs::write(whisper.join("model.safetensors"), b"x").expect("write");
    let parakeet = root.join("stt").join("parakeet-tdt-0.6b-v2-mlx");
    std::fs::create_dir_all(&parakeet).expect("mkdir");
    std::fs::write(parakeet.join("model.safetensors"), b"x").expect("write");
    assert_eq!(resolve_model_dir(&root, "whisper-tiny-en"), Some(whisper));
    assert_eq!(resolve_model_dir(&root, "parakeet"), Some(parakeet));
    assert_eq!(resolve_model_dir(&root, "cohere-full"), None);
    assert_eq!(resolve_model_dir(&root, "kokoro"), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m107_s1_bench_report_serialises_the_expected_json_shape() {
    let mut kokoro = ModelBenchResult {
        model: "kokoro".to_owned(),
        kind: "kokoro".to_owned(),
        device: Some("cpu".to_owned()),
        status: "ok".to_owned(),
        error: None,
        load_ms: Some(120.0),
        peak_rss_bytes: Some(300_000_000),
        peak_footprint_bytes: None,
        samples: Vec::new(),
        median_run_ms: Some(900.0),
        real_time_factor: Some(0.1),
        audio_samples: Some(216_000),
        audio_secs: Some(9.0),
        rms: Some(0.05),
        time_to_first_audio_ms: Some(300.0),
        reference_max_abs_diff: Some(0.0),
        reference_mean_abs_diff: Some(0.0),
        reference_samples: Some(216_000),
        reference_length_matches: Some(true),
        wav_out: None,
    };
    kokoro.samples.push(SampleBenchResult {
        sample: "A".to_owned(),
        audio_secs: 8.0,
        median_run_ms: 1000.0,
        real_time_factor: 0.125,
        runs_ms: vec![1000.0],
        word_error_rate: None,
        median_onset_error_ms: None,
        p95_onset_error_ms: None,
        reference_words: None,
        hypothesis_words: None,
        normalized_tokens: None,
    });
    let report = BenchReport {
        schema_version: 1,
        device_requested: "cpu".to_owned(),
        repeats: 3,
        models_dir: "/tmp/models".to_owned(),
        samples_dir: "/tmp/models/samples".to_owned(),
        results: vec![kokoro],
    };
    let value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string_pretty(&report).expect("serialise"))
            .expect("parse back");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["device_requested"], "cpu");
    assert_eq!(value["repeats"], 3);
    let first = &value["results"][0];
    assert_eq!(first["model"], "kokoro");
    assert_eq!(first["status"], "ok");
    assert_eq!(first["device"], "cpu");
    assert_eq!(first["audio_samples"], 216_000);
    assert_eq!(first["reference_max_abs_diff"], 0.0);
    assert_eq!(first["samples"][0]["sample"], "A");
    let text = format_result(&report.results[0]);
    assert!(text.contains("kokoro (kokoro, cpu): load 120 ms"), "{text}");
    assert!(text.contains("footprint not measured"), "{text}");

    let failed = ModelBenchResult {
        model: "parakeet".to_owned(),
        kind: "transcriber".to_owned(),
        device: None,
        status: "failed".to_owned(),
        error: Some("model files not found".to_owned()),
        load_ms: None,
        peak_rss_bytes: None,
        peak_footprint_bytes: None,
        samples: Vec::new(),
        median_run_ms: None,
        real_time_factor: None,
        audio_samples: None,
        audio_secs: None,
        rms: None,
        time_to_first_audio_ms: None,
        reference_max_abs_diff: None,
        reference_mean_abs_diff: None,
        reference_samples: None,
        reference_length_matches: None,
        wav_out: None,
    };
    assert_eq!(
        format_result(&failed),
        "parakeet: failed: model files not found"
    );
}

#[test]
fn rel0190_f7_tasklist_reads_dot_space_and_nbsp_thousands_groups() {
    let tasklist = |memory: &str| format!("\"a.exe\",\"1\",\"Console\",\"1\",\"{memory}\"\n");
    assert_eq!(parse_tasklist_kb(&tasklist("123.456 K")), Some(123_456));
    assert_eq!(parse_tasklist_kb(&tasklist("1.234.567 K")), Some(1_234_567));
    assert_eq!(parse_tasklist_kb(&tasklist("524.288 K")), Some(524_288));
    assert_eq!(
        parse_tasklist_kb(&tasklist("123\u{00a0}456 Ko")),
        Some(123_456)
    );
    assert_eq!(parse_tasklist_kb(&tasklist("1,234 K")), Some(1234));
}

#[test]
fn rel0190_f7_bench_outputs_refuse_a_hard_link_to_the_reference() {
    let root =
        std::env::temp_dir().join(format!("coursecraft-bench-hardlink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let reference = root.join("reference.wav");
    std::fs::write(&reference, b"RIFF").expect("reference");
    let hard = root.join("reference-hard.wav");
    std::fs::hard_link(&reference, &hard).expect("hard link");
    let args = BenchSpeechArgs {
        model: "kokoro".to_owned(),
        models_dir: None,
        samples: None,
        device: BenchDevice::Cpu,
        repeats: 1,
        overlap_secs: 0,
        json: None,
        reference: Some(reference.clone()),
        wav_out: Some(hard),
    };
    let error = validate_bench_outputs(&args, &root.join("models"), &root.join("samples"))
        .expect_err("a hard link to the reference must be refused");
    assert!(error.contains("same file as the input"), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hunt0190s_c_tasklist_negative_memory_is_rejected() {
    assert_eq!(
        parse_tasklist_kb("\"a.exe\",\"1\",\"Console\",\"1\",\"-1 K\"\n"),
        None,
        "a negative tasklist memory value must not be read as positive"
    );
}

#[test]
fn hunt0190s_c_load_samples_reports_incomplete_sample_folders() {
    let root = std::env::temp_dir().join(format!(
        "coursecraft-hunt-samples-incomplete-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (id, with_truth) in [("A", true), ("B", false)] {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("spliced.wav"), b"RIFF").expect("wav");
        if with_truth {
            std::fs::write(
                dir.join("ground_truth.json"),
                r#"{"text":"hello","words":[]}"#,
            )
            .expect("truth");
        }
    }
    assert!(
        load_samples(&root).is_err(),
        "sample folder B has spliced.wav but no ground_truth.json and was silently skipped"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m107_b4_memory_parsers_reject_zero_and_malformed_and_read_decimals() {
    // tasklist: grouped thousands and a decimal part read correctly, while
    // zero, signed and malformed figures are not readings at all.
    let tasklist = |memory: &str| format!("\"a.exe\",\"1\",\"Console\",\"1\",\"{memory}\"\n");
    assert_eq!(parse_tasklist_kb(&tasklist("1,234 K")), Some(1234));
    assert_eq!(parse_tasklist_kb(&tasklist("12.5 K")), Some(12));
    for bad in ["0 K", "0.5 K", "-1 K", "+5 K", "abc K", "1.2.3 K", "K"] {
        assert_eq!(parse_tasklist_kb(&tasklist(bad)), None, "{bad:?}");
    }
    // Linux /proc/self/status: zero is not a reading.
    assert_eq!(parse_vm_rss_kb("VmRSS:\t   0 kB\n"), None);
    assert_eq!(parse_vm_rss_kb("VmRSS:\t  -5 kB\n"), None);
    assert_eq!(parse_vm_rss_kb("VmRSS:\t   7 kB\n"), Some(7));
    // macOS footprint: zero and negative are not readings; grouped decimals read.
    assert_eq!(parse_footprint_bytes("Footprint: 0 KB\n"), None);
    assert_eq!(parse_footprint_bytes("Footprint: -1.5 GB\n"), None);
    assert_eq!(
        parse_footprint_bytes("Footprint: 1,536 KB\n"),
        Some(1536 * 1024)
    );
}

#[test]
fn m107_b4_load_samples_names_the_missing_file() {
    let make = |name: &str, wav: bool, truth: bool| {
        let root = std::env::temp_dir().join(format!(
            "coursecraft-b4-samples-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("mkdir");
        if wav {
            std::fs::write(root.join("spliced.wav"), b"RIFF").expect("wav");
        }
        if truth {
            std::fs::write(
                root.join("ground_truth.json"),
                r#"{"text":"hi","words":[]}"#,
            )
            .expect("truth");
        }
        root
    };
    // The folder itself holding only one file.
    let wav_only = make("wav-only", true, false);
    let error = load_samples(&wav_only).expect_err("wav-only folder must fail");
    assert!(error.contains("ground_truth.json"), "{error}");
    let _ = std::fs::remove_dir_all(&wav_only);
    let truth_only = make("truth-only", false, true);
    let error = load_samples(&truth_only).expect_err("truth-only folder must fail");
    assert!(error.contains("spliced.wav"), "{error}");
    let _ = std::fs::remove_dir_all(&truth_only);

    // One complete sample beside one incomplete subfolder: still an error.
    let root = std::env::temp_dir().join(format!(
        "coursecraft-b4-samples-mixed-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (id, wav) in [("A", true), ("B", false)] {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).expect("mkdir");
        if wav {
            std::fs::write(dir.join("spliced.wav"), b"RIFF").expect("wav");
        }
        std::fs::write(
            dir.join("ground_truth.json"),
            r#"{"text":"hello","words":[]}"#,
        )
        .expect("truth");
    }
    let error = load_samples(&root).expect_err("mixed folder must fail");
    assert!(
        error.contains('B') && error.contains("spliced.wav"),
        "{error}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

fn wav_bytes(rate: u32, channels: u16, frames: usize) -> Vec<u8> {
    let data_len = (frames * usize::from(channels) * 2) as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes()); // bits
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for _ in 0..frames * usize::from(channels) {
        bytes.extend_from_slice(&1000_i16.to_le_bytes());
    }
    bytes
}

#[test]
fn m107_b4_reference_wav_must_be_mono_24khz_and_nonempty() {
    let ok = kokoro_reference_samples(&wav_bytes(24_000, 1, 4)).expect("24 kHz mono reads");
    assert_eq!(ok.len(), 4);
    let wrong_rate =
        kokoro_reference_samples(&wav_bytes(48_000, 1, 4)).expect_err("48 kHz must be refused");
    assert!(wrong_rate.contains("24000"), "{wrong_rate}");
    let stereo =
        kokoro_reference_samples(&wav_bytes(24_000, 2, 4)).expect_err("stereo must be refused");
    assert!(stereo.contains("mono"), "{stereo}");
    let empty = kokoro_reference_samples(&wav_bytes(24_000, 1, 0))
        .expect_err("empty reference must be refused");
    assert!(empty.contains("no audio"), "{empty}");
    assert!(kokoro_reference_samples(b"not a wav").is_err());
}

#[test]
fn m107_b4_bench_outputs_checked_before_any_work() {
    let root = std::env::temp_dir().join(format!("coursecraft-b4-outputs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let models_dir = root.join("models");
    let model_file = models_dir
        .join("stt")
        .join("whisper-tiny-en")
        .join("model.safetensors");
    std::fs::create_dir_all(model_file.parent().expect("parent")).expect("mkdir");
    std::fs::write(&model_file, b"x").expect("model file");
    let samples_dir = root.join("samples");
    let sample_a = samples_dir.join("A");
    std::fs::create_dir_all(&sample_a).expect("mkdir");
    std::fs::write(sample_a.join("spliced.wav"), b"RIFF").expect("wav");
    let truth_path = sample_a.join("ground_truth.json");
    std::fs::write(&truth_path, r#"{"text":"hi","words":[]}"#).expect("truth");
    let reference = root.join("reference.wav");
    std::fs::write(&reference, wav_bytes(24_000, 1, 4)).expect("reference");
    let folder = root.join("out-folder");
    std::fs::create_dir_all(&folder).expect("mkdir");
    let not_a_folder = root.join("a-file");
    std::fs::write(&not_a_folder, b"x").expect("file");

    let make_args =
        |json: Option<PathBuf>, reference: Option<PathBuf>, wav_out: Option<PathBuf>| {
            BenchSpeechArgs {
                model: "kokoro".to_owned(),
                models_dir: Some(models_dir.clone()),
                samples: Some(samples_dir.clone()),
                device: BenchDevice::Cpu,
                repeats: 1,
                overlap_secs: 0,
                json,
                reference,
                wav_out,
            }
        };
    let refused = |args: &BenchSpeechArgs| {
        validate_bench_outputs(args, &models_dir, &samples_dir)
            .expect_err("this output must be refused")
    };
    // The reference itself, a sample file, and a model file are inputs.
    let error = refused(&make_args(
        None,
        Some(reference.clone()),
        Some(reference.clone()),
    ));
    assert!(error.contains("same file as the input"), "{error}");
    let error = refused(&make_args(Some(truth_path.clone()), None, None));
    assert!(error.contains("same file as the input"), "{error}");
    let error = refused(&make_args(Some(model_file.clone()), None, None));
    assert!(error.contains("same file as the input"), "{error}");
    // The same output twice, a folder, and a file as a parent folder.
    let both = root.join("both.out");
    let error = refused(&make_args(Some(both.clone()), None, Some(both)));
    assert!(error.contains("same file"), "{error}");
    let error = refused(&make_args(None, None, Some(folder.clone())));
    assert!(error.contains("folder"), "{error}");
    let error = refused(&make_args(None, None, Some(not_a_folder.join("out.wav"))));
    assert!(error.contains("not a folder"), "{error}");
    // A non-directory ancestor higher up the path is also caught up front.
    let error = refused(&make_args(
        Some(not_a_folder.join("nested").join("out.json")),
        None,
        None,
    ));
    assert!(error.contains("not a folder"), "{error}");
    // A linked spelling of the reference, a symlinked model file, or a file
    // inside a symlinked sample directory is still an input.
    #[cfg(unix)]
    {
        let link = root.join("reference-link.wav");
        std::os::unix::fs::symlink(&reference, &link).expect("symlink");
        let error = refused(&make_args(None, Some(reference.clone()), Some(link)));
        assert!(error.contains("same file as the input"), "{error}");
        // And a hard link under another name is the same file too.
        let hard = root.join("reference-hard.wav");
        std::fs::hard_link(&reference, &hard).expect("hard link");
        let error = refused(&make_args(None, Some(reference.clone()), Some(hard)));
        assert!(error.contains("same file as the input"), "{error}");

        // Symlinked model weight inside models_dir (HuggingFace cache style).
        let hf_blob = root.join("hf-blob.safetensors");
        std::fs::write(&hf_blob, b"weights").expect("hf blob");
        let linked_weight = models_dir
            .join("stt")
            .join("whisper-tiny-en")
            .join("linked.safetensors");
        std::os::unix::fs::symlink(&hf_blob, &linked_weight).expect("model symlink");
        let error = refused(&make_args(Some(linked_weight), None, None));
        assert!(error.contains("same file as the input"), "{error}");
        let error = refused(&make_args(None, None, Some(hf_blob)));
        assert!(error.contains("same file as the input"), "{error}");

        // Symlinked sample directory inside samples_dir.
        let external_sample = root.join("external-sample-B");
        std::fs::create_dir_all(&external_sample).expect("mkdir");
        let external_wav = external_sample.join("spliced.wav");
        let external_truth = external_sample.join("ground_truth.json");
        std::fs::write(&external_wav, b"RIFF").expect("wav");
        std::fs::write(&external_truth, r#"{"text":"hi","words":[]}"#).expect("truth");
        let linked_sample = samples_dir.join("B");
        std::os::unix::fs::symlink(&external_sample, &linked_sample).expect("sample symlink");
        let error = refused(&make_args(
            Some(linked_sample.join("ground_truth.json")),
            None,
            None,
        ));
        assert!(error.contains("same file as the input"), "{error}");
        let error = refused(&make_args(None, None, Some(external_wav)));
        assert!(error.contains("same file as the input"), "{error}");
    }
    // Fresh paths outside the inputs are fine.
    assert!(
        validate_bench_outputs(
            &make_args(
                Some(root.join("out").join("report.json")),
                Some(reference.clone()),
                Some(root.join("out").join("clip.wav")),
            ),
            &models_dir,
            &samples_dir,
        )
        .is_ok()
    );
    // The repeats cap is a plain argument error before anything runs.
    let too_many = BenchSpeechArgs {
        repeats: MAX_BENCH_REPEATS + 1,
        ..make_args(None, None, None)
    };
    let error = run_bench_speech(&too_many).expect_err("repeats over the cap must fail");
    assert!(error.contains("at most 100"), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m107_b4_transcribe_device_flag_and_saved_cpu_preference() {
    let cli = Cli::try_parse_from(["coursecraft-cli", "transcribe", "--device", "cpu", "a.wav"])
        .expect("parse");
    let Cmd::Transcribe { device, .. } = cli.cmd else {
        panic!("expected the transcribe command");
    };
    assert_eq!(device, BenchDevice::Cpu);
    let cli = Cli::try_parse_from(["coursecraft-cli", "transcribe", "a.wav"]).expect("parse");
    let Cmd::Transcribe { device, .. } = cli.cmd else {
        panic!("expected the transcribe command");
    };
    assert_eq!(device, BenchDevice::Auto);

    // cpu never uses Metal; metal asks even when the preference forces the
    // CPU; auto follows the preference.
    assert!(!crate::transcribe_use_metal(BenchDevice::Cpu, false));
    assert!(!crate::transcribe_use_metal(BenchDevice::Cpu, true));
    assert!(crate::transcribe_use_metal(BenchDevice::Metal, true));
    assert!(!crate::transcribe_use_metal(BenchDevice::Auto, true));
    assert!(crate::transcribe_use_metal(BenchDevice::Auto, false));

    // The saved preference is read from prefs.json, and only as a boolean.
    let dir = std::env::temp_dir().join(format!("coursecraft-b4-prefs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    assert!(!crate::saved_speech_force_cpu_in(&dir));
    std::fs::write(dir.join("prefs.json"), r#"{"speech_force_cpu":true}"#).expect("prefs");
    assert!(crate::saved_speech_force_cpu_in(&dir));
    std::fs::write(dir.join("prefs.json"), r#"{"speech_force_cpu":"yes"}"#).expect("prefs");
    assert!(!crate::saved_speech_force_cpu_in(&dir));
    std::fs::write(dir.join("prefs.json"), "not json").expect("prefs");
    assert!(!crate::saved_speech_force_cpu_in(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}
