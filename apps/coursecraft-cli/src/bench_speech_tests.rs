//! M107 s1: `bench-speech` argument parsing, WER/onset helpers, WAV reading
//! and the JSON report shape. Everything here runs without real models.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use clap::Parser as _;

use crate::bench_speech::{
    BenchDevice, BenchReport, ModelBenchResult, SampleBenchResult, bench_model_ids, format_result,
    load_samples, median_f64, normalize_word, onset_errors, parse_footprint_bytes,
    parse_tasklist_kb, parse_vm_rss_kb, parse_wav, percentile95, resolve_device, resolve_model_dir,
    rms, signal_diff, word_edit_distance, word_error_rate,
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
#[ignore = "M107 Part B b4: break-it hunt finding"]
fn hunt0190s_c_tasklist_negative_memory_is_rejected() {
    assert_eq!(
        parse_tasklist_kb("\"a.exe\",\"1\",\"Console\",\"1\",\"-1 K\"\n"),
        None,
        "a negative tasklist memory value must not be read as positive"
    );
}

#[test]
#[ignore = "M107 Part B b4: break-it hunt finding"]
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
