//! M101 t6a: Preferences › Transcription model manager, the download and
//! Transcribe dialogs, the Transcript inspector row, the timeline clip menu
//! entry, and stale transcript cleanup when a clip file is replaced.

use std::sync::Arc;

use coursecraft_course::{Course, Transcript, TranscriptWord};
use egui::epaint::{ClippedShape, Shape};
use egui::{Event, LayerId, Order, OutputCommand, PointerButton, Pos2, Rect};

use crate::EditorRequest;
use crate::test_harness::{TestHarness, capture_layers, window_rects};
use crate::transcription::{
    ActiveTranscribeJob, TranscribeModelInfo, TranscribeModelInstall, format_model_size,
    installed_transcribers, megabytes,
};

fn audio_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t6a",
            "title": "Transcription UI Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "notes": "Welcome to the lesson.",
                    "objects": [
                        {
                            "id": "txt1",
                            "name": "Title text",
                            "kind": { "type": "text", "text": "Welcome to the lesson" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        },
                        {
                            "id": "aud1",
                            "name": "Narration clip",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0, "end_ms": 4000 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("audio course")
}

fn two_audio_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t6a-two",
            "title": "Two Audio Clips Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        {
                            "id": "aud1",
                            "name": "Clip A",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0, "end_ms": 4000 }
                        },
                        {
                            "id": "aud2",
                            "name": "Clip B",
                            "kind": { "type": "audio", "src": "second.wav", "autoplay": false },
                            "frame": { "x": 160.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0, "end_ms": 4000 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("two audio course")
}

fn video_course_with_cues() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t6a-video",
            "title": "Video Inspector Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        {
                            "id": "vid1",
                            "name": "Demo video",
                            "kind": {
                                "type": "video",
                                "src": "lesson.mp4",
                                "autoplay": false,
                                "cues": [
                                    { "id": "c1", "name": "Cue One", "at_ms": 500, "pause": false },
                                    { "id": "c2", "name": "Cue Two", "at_ms": 1200, "pause": true },
                                    { "id": "c3", "name": "Cue Three", "at_ms": 2100, "pause": false },
                                    { "id": "c4", "name": "Cue Four", "at_ms": 3000, "pause": false },
                                    { "id": "c5", "name": "Cue Five", "at_ms": 3900, "pause": true }
                                ]
                            },
                            "frame": { "x": 80.0, "y": 80.0, "w": 480.0, "h": 270.0 },
                            "timing": { "start_ms": 0, "end_ms": 5000 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("video course")
}

#[allow(clippy::too_many_arguments)]
fn info(
    id: &str,
    name: &str,
    family: &str,
    is_aligner: bool,
    requires_aligner: bool,
    size_bytes: u64,
    licence: &str,
    credit: &str,
    url: &str,
    note: &str,
    install: TranscribeModelInstall,
) -> TranscribeModelInfo {
    TranscribeModelInfo {
        id: id.to_owned(),
        display_name: name.to_owned(),
        family_label: family.to_owned(),
        is_aligner,
        requires_aligner,
        several_languages: false,
        size_bytes,
        licence: licence.to_owned(),
        credit: credit.to_owned(),
        model_page_url: url.to_owned(),
        speed_accuracy_note: note.to_owned(),
        install,
    }
}

fn whisper_tiny(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "whisper-tiny-en",
        "Whisper Tiny (English)",
        "Whisper",
        false,
        true,
        153_467_752,
        "MIT",
        "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).",
        "https://huggingface.co/openai/whisper-tiny.en",
        "Fastest; rougher word times, sharpened by the helper.",
        install,
    )
}

fn whisper_base(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "whisper-base-en",
        "Whisper Base (English)",
        "Whisper",
        false,
        true,
        292_809_504,
        "MIT",
        "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).",
        "https://huggingface.co/openai/whisper-base.en",
        "Fast and light for quick narration drafts.",
        install,
    )
}

fn whisper_small(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "whisper-small-en",
        "Whisper Small (English)",
        "Whisper",
        false,
        true,
        969_399_630,
        "MIT",
        "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).",
        "https://huggingface.co/openai/whisper-small.en",
        "A good balance of speed and accuracy.",
        install,
    )
}

fn whisper_medium(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "whisper-medium-en",
        "Whisper Medium (English)",
        "Whisper",
        false,
        true,
        3_057_947_832,
        "MIT",
        "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).",
        "https://huggingface.co/openai/whisper-medium.en",
        "Higher accuracy on dense speech; slower on CPU.",
        install,
    )
}

fn whisper_large_turbo(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "whisper-large-v3-turbo",
        "Whisper Large v3 Turbo",
        "Whisper",
        false,
        true,
        1_620_000_000,
        "MIT",
        "Whisper by OpenAI — MIT License (Copyright (c) 2022 OpenAI).",
        "https://huggingface.co/openai/whisper-large-v3-turbo",
        "Best Whisper accuracy with turbo decoder speed.",
        install,
    )
}

fn parakeet(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "parakeet-tdt-0.6b-v2",
        "Parakeet TDT 0.6B v2",
        "Parakeet",
        false,
        false,
        2_471_862_935,
        "CC-BY-4.0",
        "Parakeet TDT 0.6B v2 by NVIDIA — Creative Commons Attribution 4.0 International (CC-BY-4.0, https://creativecommons.org/licenses/by/4.0/).",
        "https://huggingface.co/mlx-community/parakeet-tdt-0.6b-v2",
        "Very fast with solid native word times.",
        install,
    )
}

fn cohere_nano(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "cohere-transcribe-2-nano",
        "Cohere Transcribe 2 Nano",
        "Cohere",
        false,
        false,
        915_617_602,
        "Apache-2.0",
        "Cohere Transcribe 2 by Cohere Labs — Apache License 2.0.",
        "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano",
        "Compact and accurate native word times.",
        install,
    )
}

fn cohere_full(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "cohere-transcribe-2",
        "Cohere Transcribe 2",
        "Cohere",
        false,
        false,
        4_120_000_000,
        "Apache-2.0",
        "Cohere Transcribe 2 by Cohere Labs — Apache License 2.0.",
        "https://huggingface.co/CohereLabs/cohere-transcribe-2.0",
        "Highest accuracy native word times; needs more memory.",
        install,
    )
}

fn helper(install: TranscribeModelInstall) -> TranscribeModelInfo {
    info(
        "wav2vec2-base-960h",
        "Word-timing helper (wav2vec2)",
        "Word-timing helper",
        true,
        false,
        377_609_788,
        "Apache-2.0",
        "wav2vec2-base-960h by Meta — Apache License 2.0.",
        "https://huggingface.co/facebook/wav2vec2-base-960h",
        "Sharpens word times; aligns a supplied script exactly.",
        install,
    )
}

fn full_nine_models() -> Vec<TranscribeModelInfo> {
    vec![
        whisper_tiny(TranscribeModelInstall::Missing { partial: 0 }),
        whisper_base(TranscribeModelInstall::Missing { partial: 0 }),
        whisper_small(TranscribeModelInstall::Ready),
        whisper_medium(TranscribeModelInstall::Missing { partial: 0 }),
        whisper_large_turbo(TranscribeModelInstall::Missing { partial: 0 }),
        parakeet(TranscribeModelInstall::Missing { partial: 0 }),
        cohere_nano(TranscribeModelInstall::Missing { partial: 0 }),
        cohere_full(TranscribeModelInstall::Missing { partial: 0 }),
        helper(TranscribeModelInstall::Missing { partial: 0 }),
    ]
}

/// A harness with the desktop transcription host switched on and test models.
fn harness_with(models: Vec<TranscribeModelInfo>, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(audio_course(), size);
    h.editor.set_transcription_available(true);
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![7_u8; 2048].into());
    h.editor.set_transcribe_models(models);
    h
}

fn click_last_text(h: &mut TestHarness, label: &str) -> Vec<EditorRequest> {
    let pos = h.find_text_last(label).expect("label on screen");
    h.click_at_requests(pos)
}

/// Click at `pos` and return any URL opened via `OutputCommand::OpenUrl`.
fn click_open_url(h: &mut TestHarness, pos: Pos2) -> Option<String> {
    let mut opened = None;
    let steps = [
        vec![Event::PointerMoved(pos)],
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ];
    for events in steps {
        let raw = h.next_raw_input(events);
        let output = h.ctx.run_ui(raw, |ui| {
            let _ = h.editor.show(ui);
        });
        for cmd in &output.platform_output.commands {
            if let OutputCommand::OpenUrl(open) = cmd {
                opened = Some(open.url.clone());
            }
        }
        output.drop_without_applying_deltas();
    }
    opened
}

fn capture_frame_layers(h: &mut TestHarness) -> Vec<(LayerId, Vec<ClippedShape>)> {
    let raw = h.next_raw_input(Vec::new());
    let mut layers = Vec::new();
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
        layers = capture_layers(ui.ctx());
    });
    output.drop_without_applying_deltas();
    layers
}

fn collect_layer_texts(shapes: &[ClippedShape]) -> Vec<(String, Rect, Rect)> {
    fn walk(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect, Rect)>) {
        match shape {
            Shape::Text(t) => {
                let r = t.visual_bounding_rect();
                let rect = if r.is_positive() {
                    r
                } else {
                    t.galley.rect.translate(t.pos.to_vec2())
                };
                out.push((t.galley.text().to_owned(), rect, clip));
            }
            Shape::Vec(v) => {
                for s in v {
                    walk(s, clip, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, cs.clip_rect, &mut out);
    }
    out
}

fn texts_in_window_dialog(h: &mut TestHarness, dialog_key: &str) -> Vec<(String, Rect, Rect)> {
    let target_id = egui::Id::unique(("coursecraft_dialog", dialog_key));
    let layers = capture_frame_layers(h);
    let shapes = layers
        .iter()
        .find(|(layer, _)| layer.id == target_id)
        .map(|(_, shapes)| shapes.as_slice())
        .unwrap_or(&[]);
    collect_layer_texts(shapes)
}

const PARAKEET_NAME: &str = "Parakeet TDT 0.6B v2";
const WHISPER_SMALL_NAME: &str = "Whisper Small (English)";

/// The texts of the Preferences window, part by part: the window has one height for every
/// category, so a long list of models scrolls. `visit` sees each part; the list starts at its
/// top.
fn scan_preferences<R>(
    h: &mut TestHarness,
    mut visit: impl FnMut(&mut TestHarness, &[(String, Rect, Rect)]) -> Option<R>,
) -> Option<R> {
    let over = h.screen_rect.center() + egui::vec2(100.0, 0.0);
    h.scroll_over(over, 10_000.0);
    for _ in 0..16 {
        // Only what is wholly inside the visible part can be read and clicked.
        let texts: Vec<_> = texts_in_window_dialog(h, "Preferences")
            .into_iter()
            .filter(|(_, rect, clip)| clip.expand(1.0).contains_rect(*rect))
            .collect();
        if let Some(found) = visit(h, &texts) {
            return Some(found);
        }
        h.scroll_over(over, -90.0);
    }
    None
}

/// The place of the button or radio `label` in the entry of the model called `name`.
fn model_control(h: &mut TestHarness, name: &str, label: &str) -> Option<Pos2> {
    scan_preferences(h, |_, texts| {
        let top = texts.iter().find(|(t, _, _)| t == name)?.1.min.y;
        texts
            .iter()
            .filter(|(t, r, _)| t == label && r.max.y >= top)
            .map(|(_, r, _)| r.center())
            .min_by(|a, b| a.y.total_cmp(&b.y))
    })
}

fn texts_in_foreground_popups(h: &mut TestHarness) -> Vec<(String, Rect, Rect)> {
    let layers = capture_frame_layers(h);
    let mut out = Vec::new();
    for (layer, shapes) in &layers {
        if layer.order == Order::Foreground {
            out.extend(collect_layer_texts(shapes));
        }
    }
    out
}

fn small_transcript() -> Transcript {
    transcript_with_words("whisper-small-en", &["Welcome", "to"])
}

fn transcript_with_words(model: &str, words: &[&str]) -> Transcript {
    Transcript {
        schema_version: 1,
        model: model.to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: (words.len() as u64) * 200,
        words: words
            .iter()
            .enumerate()
            .map(|(i, text)| TranscriptWord {
                text: (*text).to_owned(),
                start_ms: (i as u64) * 200,
                end_ms: ((i + 1) as u64) * 200,
                confidence: Some(0.95),
            })
            .collect(),
    }
}

fn seed_active_job(h: &mut TestHarness, slide: &str, object: &str, media_src: &str, model: &str) {
    let epoch = h.editor.course_epoch();
    h.editor.transcription.active_job = Some(ActiveTranscribeJob {
        slide_id: slide.to_owned(),
        object_id: object.to_owned(),
        media_src: media_src.to_owned(),
        model_id: model.to_owned(),
        course_epoch: epoch,
        done_chunks: 0,
        total_chunks: 0,
    });
}

#[test]
fn m101_t6a_size_formatting_no_overflow() {
    assert_eq!(megabytes(499_999), 0);
    assert_eq!(megabytes(500_000), 1);
    assert_eq!(megabytes(u64::MAX), 18_446_744_073_710);
    assert_eq!(format_model_size(u64::MAX), "18446744073710 MB");

    let mut huge_whisper = whisper_tiny(TranscribeModelInstall::Missing { partial: 0 });
    huge_whisper.size_bytes = u64::MAX;
    let mut h = harness_with(
        vec![
            huge_whisper,
            helper(TranscribeModelInstall::Missing { partial: 0 }),
        ],
        (1280.0, 1100.0),
    );
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text_containing("18446744073710 MB").is_some(),
        "Preferences formats u64::MAX model size safely"
    );

    // Combined download dialog saturates model + helper to u64::MAX and formats cleanly.
    let download_btn = h.find_texts("Download")[0];
    h.click_at(download_btn);
    h.idle_frame();
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeDownload");
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t.contains("Combined download: 18446744073710 MB")),
        "combined u64::MAX download size renders without overflow: {dialog_texts:?}"
    );

    // Close dialog and check progress bar formatting at u64::MAX.
    let cancel_btn = dialog_texts
        .iter()
        .find(|(t, _, _)| t == "Cancel")
        .map(|(_, r, _)| r.center())
        .expect("dialog Cancel button");
    h.click_at(cancel_btn);
    h.idle_frame();

    h.editor
        .set_transcribe_download_progress("whisper-tiny-en", u64::MAX, u64::MAX);
    h.idle_frame();
    assert!(
        h.find_text_containing("18446744073710 of 18446744073710 MB")
            .is_some(),
        "download progress formats u64::MAX without overflow"
    );
}

#[test]
fn m101_t6a_preferences_transcription_lists_models_and_combined_whisper_size() {
    let models = vec![
        whisper_tiny(TranscribeModelInstall::Missing { partial: 0 }),
        whisper_small(TranscribeModelInstall::Ready),
        parakeet(TranscribeModelInstall::Missing { partial: 0 }),
        cohere_nano(TranscribeModelInstall::Missing { partial: 0 }),
        helper(TranscribeModelInstall::Missing { partial: 0 }),
    ];
    let mut h = harness_with(models.clone(), (1280.0, 1400.0));
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();

    // Assert every single model's metadata (name, licence, credit, speed note) in Preferences.
    let mut prefs_texts: Vec<(String, Rect, Rect)> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    scan_preferences(&mut h, |h, texts| -> Option<()> {
        prefs_texts.extend(texts.iter().cloned());
        for (_, rect, _) in texts.iter().filter(|(t, _, _)| t == "Model page") {
            let url = click_open_url(h, rect.center()).expect("Model page opens a URL");
            if !links.contains(&url) {
                links.push(url);
            }
        }
        None
    });
    for model in &models {
        assert!(
            prefs_texts.iter().any(|(t, _, _)| t == &model.display_name),
            "missing display name for {}",
            model.id
        );
        assert!(
            prefs_texts
                .iter()
                .any(|(t, _, _)| t.contains(&model.licence)),
            "missing licence for {}",
            model.id
        );
        assert!(
            prefs_texts
                .iter()
                .any(|(t, _, _)| t.contains(&model.credit)),
            "missing credit for {}",
            model.id
        );
        assert!(
            prefs_texts
                .iter()
                .any(|(t, _, _)| t.contains(&model.speed_accuracy_note)),
            "missing speed/accuracy note for {}",
            model.id
        );
    }

    // Exactly 5 "Model page" links (one per entry), and each opens its exact URL.
    let expected: Vec<String> = models.iter().map(|m| m.model_page_url.clone()).collect();
    assert_eq!(
        links, expected,
        "every model entry must render its own Model page link"
    );

    // Whisper download: the helper is included and the combined size is shown in the dialog layer.
    let whisper = model_control(&mut h, &models[0].display_name, "Download").expect("Download");
    h.click_at(whisper);
    h.idle_frame();
    h.idle_frame();
    let whisper_dialog = texts_in_window_dialog(&mut h, "TranscribeDownload");
    assert!(
        whisper_dialog
            .iter()
            .any(|(t, _, _)| t.contains("Combined download: 531 MB")),
        "Whisper + helper dialog shows combined size: {whisper_dialog:?}"
    );
    let confirm_pos = whisper_dialog
        .iter()
        .find(|(t, _, _)| t == "Download")
        .map(|(_, r, _)| r.center())
        .expect("Whisper dialog Download button");
    let reqs = h.click_at_requests(confirm_pos);
    h.idle_frame();
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeDownloadModel { model_id, include_aligner }
                if model_id == "whisper-tiny-en" && *include_aligner
        )),
        "Whisper download includes the aligner, got {reqs:?}"
    );

    // Parakeet download: isolate the TranscribeDownload dialog layer itself
    // (NOT Preferences behind it) and verify NVIDIA CC-BY-4.0 credit, model
    // page URL, and toggling the optional helper checkbox through confirmation.
    let download = model_control(&mut h, &models[2].display_name, "Download").expect("Download");
    h.click_at(download);
    h.idle_frame();
    h.idle_frame();

    let parakeet_dialog = texts_in_window_dialog(&mut h, "TranscribeDownload");
    assert!(
        parakeet_dialog
            .iter()
            .any(|(t, _, _)| t.contains("CC-BY-4.0")),
        "Parakeet download dialog itself must display CC-BY-4.0: {parakeet_dialog:?}"
    );
    assert!(
        parakeet_dialog.iter().any(|(t, _, _)| t.contains("NVIDIA")),
        "Parakeet download dialog itself must display NVIDIA credit: {parakeet_dialog:?}"
    );
    let parakeet_link = parakeet_dialog
        .iter()
        .find(|(t, _, _)| t == "Model page")
        .map(|(_, r, _)| r.center())
        .expect("Parakeet dialog Model page link");
    assert_eq!(
        click_open_url(&mut h, parakeet_link).as_deref(),
        Some("https://huggingface.co/mlx-community/parakeet-tdt-0.6b-v2"),
        "Parakeet dialog link opens Parakeet model page"
    );

    let helper_checkbox = parakeet_dialog
        .iter()
        .find(|(t, _, _)| t.contains("Also download word-timing helper"))
        .map(|(_, r, _)| r.center())
        .expect("Parakeet optional helper checkbox");
    h.click_at(helper_checkbox);
    h.idle_frame();
    let parakeet_dialog = texts_in_window_dialog(&mut h, "TranscribeDownload");
    let confirm_pos = parakeet_dialog
        .iter()
        .find(|(t, _, _)| t == "Download")
        .map(|(_, r, _)| r.center())
        .expect("Parakeet dialog Download button");
    let reqs = h.click_at_requests(confirm_pos);
    h.idle_frame();
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeDownloadModel { model_id, include_aligner }
                if model_id == "parakeet-tdt-0.6b-v2" && *include_aligner
        )),
        "toggling the optional helper checkbox emits include_aligner: true, got {reqs:?}"
    );

    // Re-open Parakeet download and confirm WITHOUT checking the helper -> include_aligner: false.
    let prefs_texts = texts_in_window_dialog(&mut h, "Preferences");
    let downloads: Vec<Pos2> = prefs_texts
        .iter()
        .filter(|(t, _, _)| t == "Download")
        .map(|(_, r, _)| r.center())
        .collect();
    h.click_at(downloads[1]);
    h.idle_frame();
    h.idle_frame();
    let parakeet_dialog = texts_in_window_dialog(&mut h, "TranscribeDownload");
    let confirm_pos = parakeet_dialog
        .iter()
        .find(|(t, _, _)| t == "Download")
        .map(|(_, r, _)| r.center())
        .expect("Parakeet dialog Download button");
    let reqs = h.click_at_requests(confirm_pos);
    h.idle_frame();
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeDownloadModel { model_id, include_aligner }
                if model_id == "parakeet-tdt-0.6b-v2" && !*include_aligner
        )),
        "unchecked helper emits include_aligner: false, got {reqs:?}"
    );
}

#[test]
fn m101_t6a_download_progress_cancel_remove_and_default_model() {
    let mut h = harness_with(
        vec![
            whisper_tiny(TranscribeModelInstall::Missing { partial: 0 }),
            parakeet(TranscribeModelInstall::Ready),
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1100.0),
    );
    h.editor.set_default_transcribe_model("whisper-small-en");
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();

    // Default model radio: pick Parakeet (the first ready transcriber listed).
    assert!(
        model_control(&mut h, WHISPER_SMALL_NAME, "Default").is_some(),
        "one Default radio per runnable installed transcriber"
    );
    let default = model_control(&mut h, PARAKEET_NAME, "Default").expect("Parakeet Default radio");
    let reqs = h.click_at_requests(default);
    h.idle_frame();
    assert_eq!(h.editor.transcription.default_model, "parakeet-tdt-0.6b-v2");
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::SetDefaultTranscribeModel(id) if id == "parakeet-tdt-0.6b-v2"
        )),
        "default choice is sent to the host, got {reqs:?}"
    );

    // Download progress and Cancel.
    h.editor
        .set_transcribe_download_progress("whisper-tiny-en", 50_000_000, 153_467_752);
    h.idle_frame();
    h.scroll_over(h.screen_rect.center() + egui::vec2(100.0, 0.0), 10_000.0);
    assert!(
        h.find_text_containing("50 of 153 MB").is_some(),
        "download progress bar shows bytes done of total"
    );
    let cancel = h
        .find_text("Cancel download")
        .expect("cancel download button");
    let reqs = h.click_at_requests(cancel);
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeCancelDownload { model_id } if model_id == "whisper-tiny-en"
        )),
        "cancel sends TranscribeCancelDownload, got {reqs:?}"
    );

    // Remove asks first, then sends TranscribeRemoveModel.
    let remove = model_control(&mut h, PARAKEET_NAME, "Remove").expect("remove button");
    h.click_at(remove);
    h.idle_frame();
    assert!(
        h.find_text_containing("Delete the downloaded model files?")
            .is_some(),
        "remove confirms before deleting"
    );
    let delete = h.find_text("Delete").expect("confirm delete button");
    let reqs = h.click_at_requests(delete);
    h.idle_frame();
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeRemoveModel { model_id } if model_id == "parakeet-tdt-0.6b-v2"
        )),
        "confirmed remove sends TranscribeRemoveModel, got {reqs:?}"
    );
}

#[test]
fn m101_t6a_transcribe_from_clip_menu_and_inspector_with_progress_cancel() {
    // 1. Successful run from the Media inspector's Transcript row (without Cancel).
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1400.0),
    );
    h.editor.set_default_transcribe_model("whisper-small-en");
    h.editor.selection.object = Some("aud1".to_owned());
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Transcript").is_some(),
        "inspector has a Transcript row"
    );
    assert!(
        h.find_text("None").is_some(),
        "no transcript yet reads None"
    );
    let open = h
        .find_text("Transcribe…")
        .expect("inspector Transcribe button");
    h.click_at(open);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.transcription.transcribe_dialog.is_some(),
        "Transcribe… opens the dialog"
    );
    assert!(
        h.find_text("Audio only").is_some(),
        "script choices offered"
    );
    let align_text = h
        .find_text("Align to slide text")
        .expect("align to slide text radio");
    h.click_at(align_text);
    h.idle_frame();

    let go = h.find_text("Transcribe").expect("dialog Transcribe button");
    let reqs = h.click_at_requests(go);
    h.idle_frame();
    let clip = reqs.iter().find_map(|r| match r {
        EditorRequest::TranscribeClip {
            slide,
            object,
            media_src,
            model_id,
            script_hint,
            bytes,
        } => Some((
            slide.clone(),
            object.clone(),
            media_src.clone(),
            model_id.clone(),
            script_hint.clone(),
            bytes.len(),
        )),
        _ => None,
    });
    assert_eq!(
        clip,
        Some((
            "s1".to_owned(),
            "aud1".to_owned(),
            "narration.wav".to_owned(),
            "whisper-small-en".to_owned(),
            Some("Welcome to the lesson".to_owned()),
            2048,
        )),
        "Transcribe sends the clip, model and slide-text hint, got {reqs:?}"
    );

    h.editor.set_transcribe_progress(1, 4);
    h.idle_frame();
    assert!(
        h.find_text_containing("Part 1 of 4").is_some(),
        "dialog shows chunk progress"
    );

    let epoch = h.editor.course_epoch();
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(small_transcript()));
    assert!(
        h.editor.media.contains("narration.wav.transcript.json"),
        "finish stores <src>.transcript.json in the media store"
    );
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2)
    );

    // 2. Separate cancellation run: clicking Cancel emits CancelTranscribeClip and
    // drops any late success instead of overwriting the sidecar.
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let go = h.find_text("Transcribe").expect("dialog Transcribe button");
    let _ = h.click_at_requests(go);
    h.editor.set_transcribe_progress(2, 4);
    h.idle_frame();
    let reqs = click_last_text(&mut h, "Cancel");
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::CancelTranscribeClip)),
        "Cancel sends CancelTranscribeClip, got {reqs:?}"
    );
    let cancelled_late = transcript_with_words("whisper-small-en", &["Stale", "cancelled", "data"]);
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(cancelled_late));
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2),
        "late result after Cancel must not overwrite the existing transcript"
    );

    // 3. From the timeline clip's right-click menu: select a non-audio object
    // (`txt1`) so the inspector has NO Transcribe… button, and isolate the
    // Foreground popup layer to verify the menu entry itself.
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1000.0),
    );
    h.editor.selection.object = Some("txt1".to_owned());
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Transcribe…").is_none(),
        "inspector must not show Transcribe… when txt1 is selected"
    );
    let row = h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("aud1")
        .copied()
        .expect("audio timeline row");
    h.right_click_at(row.center());
    h.idle_frame();
    let popup_texts = texts_in_foreground_popups(&mut h);
    let entry = popup_texts
        .iter()
        .find(|(t, _, _)| t == "Transcribe…")
        .map(|(_, r, _)| r.center())
        .expect("clip context popup itself must list Transcribe…");
    h.click_at(entry);
    h.idle_frame();
    h.idle_frame();
    let dialog = h
        .editor
        .transcription
        .transcribe_dialog
        .clone()
        .expect("menu Transcribe… opens the dialog");
    assert_eq!(dialog.object_id, "aud1");
    assert_eq!(dialog.media_src, "narration.wav");
}

#[test]
fn m101_t6a_replacing_audio_clears_stale_transcript_sidecar() {
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 900.0),
    );
    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");
    let epoch = h.editor.course_epoch();
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(small_transcript()));
    assert!(h.editor.media.contains("narration.wav.transcript.json"));
    assert!(h.editor.transcript_for("narration.wav").is_some(), "cached");

    assert!(h.editor.replace_media_bytes("narration.wav", &[9_u8; 1024]));
    assert!(
        !h.editor.media.contains("narration.wav.transcript.json"),
        "replacing the clip file drops its stale transcript sidecar"
    );
    assert!(
        h.editor.transcript_for("narration.wav").is_none(),
        "the transcript cache no longer serves the old words"
    );
}

#[test]
fn m101_t6a_course_and_media_changes_reset_cache_and_clip_state() {
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            parakeet(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 900.0),
    );
    h.editor
        .set_default_transcribe_model("parakeet-tdt-0.6b-v2");

    // Cache a miss for narration.wav, then supply a sidecar via add_raw_media (absent -> present).
    assert!(h.editor.transcript_for("narration.wav").is_none());
    let gen_after_miss = h.editor.transcript_cache_gen;
    let t1 = transcript_with_words("parakeet-tdt-0.6b-v2", &["First", "course"]);
    let t1_bytes = coursecraft_course::to_transcript_json(&t1).expect("t1 json");
    h.editor
        .add_raw_media("narration.wav.transcript.json".to_owned(), t1_bytes.into());
    assert_ne!(
        h.editor.transcript_cache_gen, gen_after_miss,
        "add_raw_media for a sidecar invalidates the cached miss"
    );
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2)
    );

    // Open the clip dialog and start a job in course 1, then switch to course 2.
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    seed_active_job(
        &mut h,
        "s1",
        "aud1",
        "narration.wav",
        "parakeet-tdt-0.6b-v2",
    );
    assert!(h.editor.transcription.transcribe_dialog.is_some());
    assert!(h.editor.transcription.active_job.is_some());

    h.editor.replace_course(audio_course());
    assert!(
        h.editor.transcription.transcribe_dialog.is_none(),
        "course switch closes the previous course's Transcribe dialog"
    );
    assert!(
        h.editor.transcription.active_job.is_none(),
        "course switch clears the previous course's active job"
    );
    assert_eq!(
        h.editor.transcription.default_model, "parakeet-tdt-0.6b-v2",
        "course switch retains model preferences"
    );
    assert!(h.editor.transcription.checked);
    assert_eq!(h.editor.transcription.models.len(), 3);

    // Present -> absent after replace_course.
    assert!(
        h.editor.transcript_for("narration.wav").is_none(),
        "course 1 transcript must not leak into course 2"
    );

    // Absent -> present via set_media with different transcript on narration.wav.
    let t2 = transcript_with_words("parakeet-tdt-0.6b-v2", &["Second", "course", "narration"]);
    let t2_bytes = coursecraft_course::to_transcript_json(&t2).expect("t2 json");
    h.editor.set_media(vec![
        ("narration.wav".to_owned(), vec![3_u8; 512].into()),
        ("narration.wav.transcript.json".to_owned(), t2_bytes.into()),
    ]);
    let loaded = h
        .editor
        .transcript_for("narration.wav")
        .expect("course 2 transcript loaded after set_media");
    assert_eq!(loaded.words.len(), 3);
    assert_eq!(loaded.words[0].text, "Second");

    // Present -> absent via set_media without sidecar.
    h.editor
        .set_media(vec![("narration.wav".to_owned(), vec![4_u8; 512].into())]);
    assert!(
        h.editor.transcript_for("narration.wav").is_none(),
        "set_media without sidecar clears cached words"
    );
}

#[test]
fn m101_t6a_late_result_replacement_old_epoch_and_overlapping_start() {
    // Part A: Replacing media during inference invalidates the running job, blocks
    // same-key retry until the old worker drains, drops late success, and then allows retry.
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 900.0),
    );
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let go = h.find_text("Transcribe").expect("Transcribe button");
    let reqs = h.click_at_requests(go);
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. }))
    );
    let epoch0 = h.editor.course_epoch();

    assert!(h.editor.replace_media_bytes("narration.wav", &[8_u8; 1024]));
    let frame_reqs = h.idle_frame();
    assert!(
        frame_reqs
            .iter()
            .any(|r| matches!(r, EditorRequest::CancelTranscribeClip)),
        "replacing media during inference cancels the host worker, got {frame_reqs:?}"
    );
    assert!(h.editor.transcription.active_job.is_none());

    // Attempting a same-key retry before the old worker drains must be blocked.
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t.contains("Stopping the previous transcription")),
        "dialog explains why retry is waiting: {dialog_texts:?}"
    );
    let go = dialog_texts
        .iter()
        .find(|(t, _, _)| t == "Transcribe")
        .map(|(_, r, _)| r.center())
        .expect("disabled Transcribe button");
    let retry_reqs = h.click_at_requests(go);
    assert!(
        !retry_reqs
            .iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. })),
        "same-key retry must stay blocked until the old worker drains"
    );
    assert!(h.editor.transcription.active_job.is_none());

    // Late success from the replaced worker is dropped and drains the slot.
    let stale = transcript_with_words("whisper-small-en", &["Old", "bytes"]);
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch0, Ok(stale));
    assert!(
        !h.editor.media.contains("narration.wav.transcript.json"),
        "late result after media replacement must not recreate stale words"
    );
    assert!(
        !h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Transcript saved")),
        "dropped late result must not show a success toast"
    );

    // After draining, the same-key retry succeeds cleanly.
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
    let go = dialog_texts
        .iter()
        .find(|(t, _, _)| t == "Transcribe")
        .map(|(_, r, _)| r.center())
        .expect("re-enabled Transcribe button");
    let retry_reqs = h.click_at_requests(go);
    assert!(
        retry_reqs
            .iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. })),
        "retry works once the old worker has drained"
    );
    let fresh = transcript_with_words("whisper-small-en", &["Fresh", "audio", "words"]);
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch0, Ok(fresh));
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(3)
    );

    // Part B: An old-epoch completion for an identical clip must NOT clear the new course's job.
    let old_epoch = h.editor.course_epoch();
    h.editor.replace_course(audio_course());
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![5_u8; 1024].into());
    let new_epoch = h.editor.course_epoch();
    assert_ne!(old_epoch, new_epoch);
    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");

    let old_result = transcript_with_words("whisper-small-en", &["Wrong", "course"]);
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", old_epoch, Ok(old_result));
    assert_eq!(
        h.editor
            .transcription
            .active_job
            .as_ref()
            .map(|j| j.course_epoch),
        Some(new_epoch),
        "old-epoch completion must not clear the newer course's active job"
    );
    assert!(
        !h.editor.media.contains("narration.wav.transcript.json"),
        "old-epoch completion must not write into the newer course"
    );
    h.editor.finish_transcribe_clip(
        "s1",
        "aud1",
        "narration.wav",
        new_epoch,
        Ok(small_transcript()),
    );
    assert!(h.editor.transcription.active_job.is_none());
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2)
    );

    // Part C: Opening clip B while clip A runs cannot overwrite A's active job or emit a second start.
    let mut h = TestHarness::new_with_size(two_audio_course(), (1280.0, 900.0));
    h.editor.set_transcription_available(true);
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![1_u8; 1024].into());
    h.editor
        .media
        .push("second.wav".to_owned(), vec![2_u8; 1024].into());
    h.editor.set_transcribe_models(vec![
        whisper_small(TranscribeModelInstall::Ready),
        helper(TranscribeModelInstall::Ready),
    ]);

    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let go = h.find_text("Transcribe").expect("Transcribe A");
    let reqs = h.click_at_requests(go);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::TranscribeClip { object, .. } if object == "aud1"
    )));
    // Close A's dialog (leaving A running), then open B's dialog.
    h.editor.transcription.transcribe_dialog = None;
    h.editor.open_transcribe_dialog("s1", "aud2", "second.wav");
    h.idle_frame();
    h.idle_frame();
    let dialog_b = texts_in_window_dialog(&mut h, "TranscribeClip");
    assert!(
        dialog_b
            .iter()
            .any(|(t, _, _)| t.contains("Another clip") && t.contains("narration.wav")),
        "dialog B warns that clip A is running: {dialog_b:?}"
    );
    let go_b = dialog_b
        .iter()
        .find(|(t, _, _)| t == "Transcribe")
        .map(|(_, r, _)| r.center())
        .expect("disabled Transcribe button on dialog B");
    let reqs_b = h.click_at_requests(go_b);
    assert!(
        !reqs_b
            .iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. })),
        "dialog B must not start while A is active, got {reqs_b:?}"
    );
    assert_eq!(
        h.editor
            .transcription
            .active_job
            .as_ref()
            .map(|j| j.object_id.as_str()),
        Some("aud1"),
        "active job must remain clip A"
    );

    // An unmatched completion for B must also be ignored and leave A running.
    let epoch = h.editor.course_epoch();
    h.editor
        .finish_transcribe_clip("s1", "aud2", "second.wav", epoch, Ok(small_transcript()));
    assert_eq!(
        h.editor
            .transcription
            .active_job
            .as_ref()
            .map(|j| j.object_id.as_str()),
        Some("aud1")
    );
    assert!(!h.editor.media.contains("second.wav.transcript.json"));
}

#[test]
fn m101_t6a_oversized_transcript_preserves_existing_sidecar() {
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 900.0),
    );
    let epoch = h.editor.course_epoch();

    // Seed a valid existing transcript.
    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(small_transcript()));
    let previous_bytes = h
        .editor
        .media
        .get("narration.wav.transcript.json")
        .expect("existing sidecar")
        .clone();
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2)
    );

    // Build a transcript under MAX_TRANSCRIPT_WORDS (40,000 < 100,000) whose pretty JSON > 4 MiB.
    let long_word = "w".repeat(48);
    let oversized = Transcript {
        schema_version: 1,
        model: "whisper-small-en".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 40_000 * 100,
        words: (0..40_000u64)
            .map(|i| TranscriptWord {
                text: long_word.clone(),
                start_ms: i * 100,
                end_ms: i * 100 + 80,
                confidence: Some(0.9),
            })
            .collect(),
    };
    assert!(oversized.words.len() < coursecraft_course::MAX_TRANSCRIPT_WORDS);
    let serialized_len = serde_json::to_vec_pretty(&oversized)
        .expect("serializes")
        .len();
    assert_eq!(
        coursecraft_course::to_transcript_json(&oversized),
        Err(coursecraft_course::TranscriptError::TooLarge)
    );
    assert!(
        serialized_len > coursecraft_course::MAX_TRANSCRIPT_BYTES,
        "fixture must exceed 4 MiB, got {serialized_len}"
    );

    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(oversized));

    assert!(
        h.editor.transcription.error.is_some(),
        "oversized transcript reports an error"
    );
    assert!(
        !h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Transcript saved")),
        "oversized transcript must not show a success toast: {:?}",
        h.editor.ui.status_message
    );
    assert_eq!(
        h.editor.media.get("narration.wav.transcript.json"),
        Some(&previous_bytes),
        "previous readable sidecar must be preserved"
    );
    assert_eq!(
        h.editor
            .transcript_for("narration.wav")
            .map(|t| t.words.len()),
        Some(2)
    );

    // Also reject unsupported schema versions and word counts over MAX_TRANSCRIPT_WORDS.
    let mut bad_version = small_transcript();
    bad_version.schema_version = 99;
    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(bad_version));
    assert_eq!(
        h.editor.media.get("narration.wav.transcript.json"),
        Some(&previous_bytes),
        "unreadable schema version must preserve previous sidecar"
    );
    assert!(
        !h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Transcript saved"))
    );
}

#[test]
fn m101_t6a_whisper_requires_helper_and_revalidates_on_remove_reinstall() {
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            parakeet(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1100.0),
    );
    h.editor.set_default_transcribe_model("whisper-small-en");
    assert_eq!(installed_transcribers(&h.editor.transcription).len(), 2);

    // Remove the helper while Whisper and Parakeet remain installed.
    h.editor.set_transcribe_models(vec![
        whisper_small(TranscribeModelInstall::Ready),
        parakeet(TranscribeModelInstall::Ready),
        helper(TranscribeModelInstall::Missing { partial: 0 }),
    ]);
    let runnable = installed_transcribers(&h.editor.transcription);
    assert_eq!(
        runnable.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        vec!["parakeet-tdt-0.6b-v2"],
        "Whisper must be excluded once its required helper is removed"
    );
    assert_eq!(
        h.editor.transcription.default_model, "parakeet-tdt-0.6b-v2",
        "default model revalidates to a runnable model"
    );

    // Preferences › Transcription explains how to restore the helper and offers Default only for Parakeet.
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();
    let mut defaults = 0;
    let mut helper_note = false;
    scan_preferences(&mut h, |_, texts| -> Option<()> {
        defaults = defaults.max(texts.iter().filter(|(t, _, _)| t == "Default").count());
        helper_note |= texts
            .iter()
            .any(|(t, _, _)| t.contains("Download the word-timing helper"));
        None
    });
    assert_eq!(
        defaults, 1,
        "only Parakeet gets a Default radio while Whisper's helper is missing"
    );
    assert!(
        model_control(&mut h, PARAKEET_NAME, "Default").is_some(),
        "Parakeet has the Default radio"
    );
    assert!(
        helper_note,
        "Preferences explains how to restore the helper"
    );
    h.editor.ui.prefs.open = false;

    // Transcribe dialog lets Parakeet run, excludes Whisper, and explains how to restore Whisper.
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t == "Parakeet TDT 0.6B v2"),
        "Parakeet remains selectable"
    );
    assert!(
        !dialog_texts
            .iter()
            .any(|(t, _, _)| t == "Whisper Small (English)"),
        "Whisper must not be selectable without its helper"
    );
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t.contains("word-timing helper (wav2vec2)")),
        "Transcribe dialog explains how to restore Whisper: {dialog_texts:?}"
    );
    let go = dialog_texts
        .iter()
        .find(|(t, _, _)| t == "Transcribe")
        .map(|(_, r, _)| r.center())
        .expect("Transcribe button for Parakeet");
    let reqs = h.click_at_requests(go);
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeClip { model_id, .. } if model_id == "parakeet-tdt-0.6b-v2"
        )),
        "Parakeet runs cleanly without the helper, got {reqs:?}"
    );
    let epoch = h.editor.course_epoch();
    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(small_transcript()));

    // With ONLY Whisper installed and no helper, Transcribe cannot start and directs to Preferences.
    h.editor.set_transcribe_models(vec![
        whisper_small(TranscribeModelInstall::Ready),
        helper(TranscribeModelInstall::Missing { partial: 0 }),
    ]);
    assert!(h.editor.transcription.default_model.is_empty());
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t.contains("Open Preferences › Transcription")),
        "Whisper-only without helper directs author to Preferences"
    );
    assert!(
        !dialog_texts.iter().any(|(t, _, _)| t == "Transcribe"),
        "Transcribe start button must not appear when only helper-blocked Whisper is installed"
    );

    // Reinstalling the helper makes Whisper usable again right away (including in the open dialog).
    h.editor.set_transcribe_models(vec![
        whisper_small(TranscribeModelInstall::Ready),
        helper(TranscribeModelInstall::Ready),
    ]);
    assert_eq!(h.editor.transcription.default_model, "whisper-small-en");
    h.idle_frame();
    let dialog_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
    assert!(
        dialog_texts
            .iter()
            .any(|(t, _, _)| t == "Whisper Small (English)"),
        "Whisper is selectable again after helper reinstall"
    );
    let go = dialog_texts
        .iter()
        .find(|(t, _, _)| t == "Transcribe")
        .map(|(_, r, _)| r.center())
        .expect("Transcribe button restored");
    let reqs = h.click_at_requests(go);
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeClip { model_id, .. } if model_id == "whisper-small-en"
        )),
        "Whisper starts cleanly after helper reinstall, got {reqs:?}"
    );
}

#[test]
fn m101_t6a_inspector_inline_cancel_and_video_row_order() {
    // 1. Audio inspector at normal 1280x720 width with Transcribe dialog CLOSED.
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 720.0),
    );
    h.editor.selection.object = Some("aud1".to_owned());
    seed_active_job(&mut h, "s1", "aud1", "narration.wav", "whisper-small-en");
    h.editor.set_transcribe_progress(2, 5);
    h.editor.transcription.transcribe_dialog = None;
    h.idle_frame();
    h.idle_frame();

    let panel = h.right_panel_rect();
    // At 1280x720 the Properties panel scrolls; scroll down until the full Cancel button is in view.
    for _ in 0..8 {
        let fully_scrolled_in = capture_frame_layers(&mut h)
            .into_iter()
            .flat_map(|(_, shapes)| collect_layer_texts(&shapes))
            .any(|(t, r, clip)| {
                t == "Cancel"
                    && panel.contains(r.center())
                    && r.min.y >= clip.min.y + 4.0
                    && r.max.y <= clip.max.y - 4.0
            });
        if fully_scrolled_in {
            break;
        }
        h.scroll_over(panel.center(), -180.0);
    }
    let cancel_entries: Vec<(Rect, Rect)> = capture_frame_layers(&mut h)
        .into_iter()
        .flat_map(|(_, shapes)| collect_layer_texts(&shapes))
        .filter(|(t, r, clip)| {
            t == "Cancel" && panel.contains(r.center()) && clip.contains(r.center())
        })
        .map(|(_, r, clip)| (r, clip))
        .collect();
    assert_eq!(
        cancel_entries.len(),
        1,
        "inline Cancel must appear inside the Audio inspector"
    );
    let (cancel_rect, cancel_clip) = cancel_entries[0];
    assert!(
        cancel_clip.min.x - 1.0 <= cancel_rect.min.x
            && cancel_rect.max.x <= cancel_clip.max.x + 1.0
            && cancel_clip.min.y - 1.0 <= cancel_rect.min.y
            && cancel_rect.max.y <= cancel_clip.max.y + 1.0,
        "Audio inline Cancel rect {cancel_rect:?} must fit inside its clip {cancel_clip:?}"
    );
    assert!(
        panel.min.x <= cancel_rect.min.x && cancel_rect.max.x <= panel.max.x,
        "Audio inline Cancel rect {cancel_rect:?} must fit horizontally inside panel {panel:?}"
    );
    let reqs = h.click_at_requests(cancel_rect.center());
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::CancelTranscribeClip)),
        "clicking Audio inspector Cancel emits CancelTranscribeClip, got {reqs:?}"
    );

    // 2. Video inspector with 5 cues at normal 320px inspector width with dialog closed.
    let mut h = TestHarness::new_with_size(video_course_with_cues(), (1280.0, 1200.0));
    h.editor.set_transcription_available(true);
    h.editor
        .media
        .push("lesson.mp4".to_owned(), vec![6_u8; 2048].into());
    h.editor.set_transcribe_models(vec![
        whisper_small(TranscribeModelInstall::Ready),
        helper(TranscribeModelInstall::Ready),
    ]);
    h.editor.selection.object = Some("vid1".to_owned());
    h.idle_frame();
    h.idle_frame();

    let panel = h.right_panel_rect();
    for _ in 0..4 {
        let visible = capture_frame_layers(&mut h)
            .into_iter()
            .flat_map(|(_, shapes)| collect_layer_texts(&shapes))
            .any(|(t, r, clip)| {
                t == "Cue One" && panel.contains(r.center()) && clip.contains(r.center())
            });
        if visible {
            break;
        }
        h.scroll_over(panel.center(), -180.0);
    }
    let panel_texts: Vec<(String, Rect, Rect)> = capture_frame_layers(&mut h)
        .into_iter()
        .flat_map(|(_, shapes)| collect_layer_texts(&shapes))
        .filter(|(_, r, clip)| panel.contains(r.center()) && clip.contains(r.center()))
        .collect();
    let captions_y = panel_texts
        .iter()
        .find(|(t, _, _)| t == "Captions")
        .map(|(_, r, _)| r.center().y)
        .expect("Video Captions row");
    let transcript_y = panel_texts
        .iter()
        .find(|(t, _, _)| t == "Transcript")
        .map(|(_, r, _)| r.center().y)
        .expect("Video Transcript row");
    let cues_y = panel_texts
        .iter()
        .find(|(t, _, _)| t == "Cues")
        .map(|(_, r, _)| r.center().y)
        .expect("Video Cues heading");
    let first_cue_y = panel_texts
        .iter()
        .find(|(t, _, _)| t == "Cue One")
        .map(|(_, r, _)| r.center().y)
        .expect("first cue row");
    assert!(
        captions_y < transcript_y && transcript_y < cues_y && cues_y < first_cue_y,
        "Video Transcript row ({transcript_y}) must sit directly below Captions ({captions_y}) and before Cues ({cues_y}) / Cue One ({first_cue_y})"
    );

    // Inline Cancel in Video inspector with dialog closed at normal 320px inspector width.
    seed_active_job(&mut h, "s1", "vid1", "lesson.mp4", "whisper-small-en");
    h.editor.set_transcribe_progress(1, 3);
    h.editor.transcription.transcribe_dialog = None;
    h.idle_frame();
    h.idle_frame();
    let cancel_entries: Vec<(Rect, Rect)> = capture_frame_layers(&mut h)
        .into_iter()
        .flat_map(|(_, shapes)| collect_layer_texts(&shapes))
        .filter(|(t, r, clip)| {
            t == "Cancel" && panel.contains(r.center()) && clip.contains(r.center())
        })
        .map(|(_, r, clip)| (r, clip))
        .collect();
    assert_eq!(
        cancel_entries.len(),
        1,
        "inline Cancel must appear inside the Video inspector"
    );
    let (cancel_rect, cancel_clip) = cancel_entries[0];
    assert!(
        cancel_clip.min.x - 1.0 <= cancel_rect.min.x
            && cancel_rect.max.x <= cancel_clip.max.x + 1.0
            && cancel_clip.min.y - 1.0 <= cancel_rect.min.y
            && cancel_rect.max.y <= cancel_clip.max.y + 1.0,
        "Video inline Cancel rect {cancel_rect:?} must fit inside its clip {cancel_clip:?}"
    );
    assert!(
        panel.min.x <= cancel_rect.min.x && cancel_rect.max.x <= panel.max.x,
        "Video inline Cancel rect {cancel_rect:?} must fit horizontally inside panel {panel:?}"
    );
    let reqs = h.click_at_requests(cancel_rect.center());
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::CancelTranscribeClip)),
        "clicking Video inspector Cancel emits CancelTranscribeClip, got {reqs:?}"
    );
}

#[test]
fn m101_t6a_properties_reuses_cached_transcript() {
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 900.0),
    );
    let large = Transcript {
        schema_version: 1,
        model: "whisper-small-en".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 8_000 * 100,
        words: (0..8_000u64)
            .map(|i| TranscriptWord {
                text: format!("word{i}"),
                start_ms: i * 100,
                end_ms: i * 100 + 80,
                confidence: Some(0.95),
            })
            .collect(),
    };
    let bytes = coursecraft_course::to_transcript_json(&large).expect("large json");
    h.editor
        .add_raw_media("narration.wav.transcript.json".to_owned(), bytes.into());
    assert!(
        !h.editor.transcript_cache.contains_key("narration.wav"),
        "cache starts empty before Properties renders"
    );

    h.editor.selection.object = Some("aud1".to_owned());
    h.idle_frame();
    assert!(
        h.scroll_right_panel_to("8000 words").is_some(),
        "Properties displays the transcript word count"
    );
    let gen_after_first = h.editor.transcript_cache_gen;
    let first_arc_ptr = Arc::as_ptr(
        h.editor
            .transcript_cache
            .get("narration.wav")
            .and_then(Option::as_ref)
            .expect("Properties populated transcript_cache"),
    );

    // Repeated Properties frames must reuse the exact same cached Arc without refilling.
    for _ in 0..6 {
        h.idle_frame();
        assert_eq!(
            h.editor.transcript_cache_gen, gen_after_first,
            "repeated Properties frames must not reparse or churn transcript_cache"
        );
        let current_ptr = Arc::as_ptr(
            h.editor
                .transcript_cache
                .get("narration.wav")
                .and_then(Option::as_ref)
                .expect("still cached"),
        );
        assert_eq!(
            current_ptr, first_arc_ptr,
            "same cached Arc<Transcript> reused across frames"
        );
    }

    // Invalidating the media replaces the cache entry cleanly on the next frame.
    assert!(h.editor.replace_media_bytes("narration.wav", &[4_u8; 1024]));
    h.idle_frame();
    assert_ne!(h.editor.transcript_cache_gen, gen_after_first);
    assert!(
        h.find_text("None").is_some(),
        "Properties reflects invalidated transcript"
    );
}

fn dialog_layout_findings(h: &mut TestHarness, dialog_key: &str) -> Vec<String> {
    let report = h.layout_report(1);
    let target_id = egui::Id::unique(("coursecraft_dialog", dialog_key));
    let layers = capture_frame_layers(h);
    let wins = window_rects(&h.ctx, &layers);
    let (target_layer, _) = wins
        .iter()
        .find(|(l, _)| l.id == target_id)
        .copied()
        .unwrap_or_else(|| panic!("dialog {dialog_key} must be open and measured"));
    let target_name = target_layer.short_debug_format();
    // Check ALL findings from check_layout (clipped, clipped-widget, overlap,
    // off-window, window-off-screen, window-over-menu-bar) on the dialog layer
    // — never filter out clipped or clipped-widget!
    report
        .findings
        .into_iter()
        .filter(|f| {
            f.contains(&target_name)
                || f.contains("window-off-screen")
                || f.contains("window-over-menu-bar")
        })
        .collect()
}

fn assert_visible_dialog_controls_unclipped(h: &mut TestHarness, dialog_key: &str, context: &str) {
    let target_id = egui::Id::unique(("coursecraft_dialog", dialog_key));
    let layers = capture_frame_layers(h);
    let shapes = layers
        .iter()
        .find(|(layer, _)| layer.id == target_id)
        .map(|(_, shapes)| shapes.as_slice())
        .unwrap_or(&[]);
    let texts = collect_layer_texts(shapes);
    for (text, rect, clip) in &texts {
        let visible = rect.intersect(*clip);
        if !visible.is_positive() {
            continue;
        }
        assert!(
            rect.min.x >= clip.min.x - 1.5 && rect.max.x <= clip.max.x + 1.5,
            "{context}: text \"{text}\" rect {rect:?} is horizontally clipped by {clip:?}"
        );
    }
    fn walk_boxes(shape: &Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
        match shape {
            Shape::Rect(r) => {
                let drawn = r.fill.a() > 0 || (r.stroke.width > 0.0 && r.stroke.color.a() > 0);
                if drawn
                    && r.rect.is_positive()
                    && r.rect.height() < 120.0
                    && r.rect.width() < 600.0
                {
                    out.push((r.rect, clip));
                }
            }
            Shape::Vec(v) => {
                for s in v {
                    walk_boxes(s, clip, out);
                }
            }
            _ => {}
        }
    }
    let mut boxes = Vec::new();
    for cs in shapes {
        walk_boxes(&cs.shape, cs.clip_rect, &mut boxes);
    }
    assert!(
        !boxes.is_empty(),
        "{context}: dialog must have framed controls to check"
    );
    for (rect, clip) in boxes {
        let visible = rect.intersect(clip);
        if !visible.is_positive() || visible.width() <= 4.0 {
            continue;
        }
        assert!(
            rect.max.x <= clip.max.x + 1.5 && rect.min.x >= clip.min.x - 1.5,
            "{context}: control box {rect:?} is horizontally clipped by {clip:?}"
        );
    }
}

#[test]
fn m101_t6a_preferences_and_transcribe_dialogs_fit_at_1280x720() {
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = harness_with(full_nine_models(), size);
        h.editor.open_transcription_preferences();
        h.idle_frame();
        h.idle_frame();

        let findings = dialog_layout_findings(&mut h, "Preferences");
        assert!(
            findings.is_empty(),
            "Preferences › Transcription (9 models) has layout/clipping findings at {size:?}: {findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "Preferences",
            &format!("Preferences top at {size:?}"),
        );

        // Scroll Preferences › Transcription down to the last model (wav2vec2 helper)
        // and verify its Download action is visible, unclipped, and clickable.
        let prefs_id = egui::Id::unique(("coursecraft_dialog", "Preferences"));
        let layers = capture_frame_layers(&mut h);
        let prefs_rect = window_rects(&h.ctx, &layers)
            .into_iter()
            .find(|(l, _)| l.id == prefs_id)
            .map(|(_, r)| r)
            .expect("Preferences window rect");
        for _ in 0..8 {
            h.scroll_over(prefs_rect.center(), -260.0);
        }
        let findings = dialog_layout_findings(&mut h, "Preferences");
        assert!(
            findings.is_empty(),
            "Preferences › Transcription scrolled to bottom has findings at {size:?}: {findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "Preferences",
            &format!("Preferences scrolled at {size:?}"),
        );
        let scrolled_texts = texts_in_window_dialog(&mut h, "Preferences");
        let helper_row = scrolled_texts
            .iter()
            .find(|(t, r, clip)| t == "Word-timing helper (wav2vec2)" && clip.contains(r.center()))
            .expect("scrolling reveals the last model (wav2vec2 helper)");
        let last_download = scrolled_texts
            .iter()
            .filter(|(t, r, clip)| {
                t == "Download" && r.min.y > helper_row.1.min.y && clip.contains(r.center())
            })
            .map(|(_, r, clip)| (*r, *clip))
            .next()
            .expect("last model's Download button is visible after scrolling");
        assert!(
            last_download.0.min.x >= last_download.1.min.x - 1.5
                && last_download.0.max.x <= last_download.1.max.x + 1.5
                && last_download.0.min.y >= last_download.1.min.y - 1.5
                && last_download.0.max.y <= last_download.1.max.y + 1.5,
            "last model Download button {:?} clipped by {:?} at {size:?}",
            last_download.0,
            last_download.1
        );

        // Clicking the last Download button opens the Download confirmation dialog; verify it fits cleanly.
        h.click_at(last_download.0.center());
        h.idle_frame();
        h.idle_frame();
        let dl_findings = dialog_layout_findings(&mut h, "TranscribeDownload");
        assert!(
            dl_findings.is_empty(),
            "TranscribeDownload (helper) has layout/clipping findings at {size:?}: {dl_findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "TranscribeDownload",
            &format!("TranscribeDownload (helper) at {size:?}"),
        );

        // Also check the Parakeet download dialog (longest CC-BY-4.0 credit + optional helper checkbox).
        h.editor.transcription.download_dialog = Some(crate::transcription::DownloadPromptState {
            model_id: "parakeet-tdt-0.6b-v2".to_owned(),
            include_aligner: false,
        });
        h.idle_frame();
        h.idle_frame();
        let dl_findings = dialog_layout_findings(&mut h, "TranscribeDownload");
        assert!(
            dl_findings.is_empty(),
            "TranscribeDownload (Parakeet) has layout/clipping findings at {size:?}: {dl_findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "TranscribeDownload",
            &format!("TranscribeDownload (Parakeet) at {size:?}"),
        );

        // Also check the Whisper combined-size download dialog.
        h.editor.transcription.download_dialog = Some(crate::transcription::DownloadPromptState {
            model_id: "whisper-tiny-en".to_owned(),
            include_aligner: false,
        });
        h.idle_frame();
        h.idle_frame();
        let dl_findings = dialog_layout_findings(&mut h, "TranscribeDownload");
        assert!(
            dl_findings.is_empty(),
            "TranscribeDownload (Whisper) has layout/clipping findings at {size:?}: {dl_findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "TranscribeDownload",
            &format!("TranscribeDownload (Whisper) at {size:?}"),
        );
        h.editor.transcription.download_dialog = None;
        h.editor.ui.prefs.open = false;

        // Open Transcribe dialog (with helper installed so all controls are active) and verify fit.
        h.editor.set_transcribe_models(vec![
            whisper_small(TranscribeModelInstall::Ready),
            parakeet(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ]);
        h.editor
            .open_transcribe_dialog("s1", "aud1", "narration.wav");
        h.idle_frame();
        h.idle_frame();
        let tx_findings = dialog_layout_findings(&mut h, "TranscribeClip");
        assert!(
            tx_findings.is_empty(),
            "TranscribeClip dialog has layout/clipping findings at {size:?}: {tx_findings:?}"
        );
        assert_visible_dialog_controls_unclipped(
            &mut h,
            "TranscribeClip",
            &format!("TranscribeClip at {size:?}"),
        );
        let tx_texts = texts_in_window_dialog(&mut h, "TranscribeClip");
        for required in [
            "Model",
            "Script alignment",
            "Audio only",
            "Transcribe",
            "Cancel",
        ] {
            assert!(
                tx_texts
                    .iter()
                    .any(|(t, r, clip)| t == required && clip.contains(r.center())),
                "TranscribeClip control \"{required}\" must be visible inside its clip at {size:?}"
            );
        }
    }
}

#[test]
fn m101_final_helper_only_routes_script_and_rejects_empty_notes() {
    use crate::transcription::ScriptHintSource;
    let mut h = harness_with(
        vec![helper(TranscribeModelInstall::Ready)],
        (1280.0, 1000.0),
    );
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    let go = h.find_text("Transcribe").unwrap();
    assert!(
        !h.click_at_requests(go)
            .iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. }))
    );
    assert!(h.editor.transcription.active_job.is_none());
    let mut course = serde_json::to_value(&h.editor.session.course).unwrap();
    course["scenes"][0]["slides"][0]["notes"] = serde_json::json!("");
    course["scenes"][0]["slides"][0]["objects"][0]["kind"]["runs"] =
        serde_json::json!([{"text":"Rich authored text"}]);
    h.editor.session.course = serde_json::from_value(course).unwrap();
    h.editor
        .transcription
        .transcribe_dialog
        .as_mut()
        .unwrap()
        .script_hint = ScriptHintSource::SlideNotes;
    h.idle_frame();
    let go = h.find_text("Transcribe").unwrap();
    assert!(
        !h.click_at_requests(go)
            .iter()
            .any(|r| matches!(r, EditorRequest::TranscribeClip { .. }))
    );
    assert!(
        h.editor
            .transcription
            .error
            .as_ref()
            .is_some_and(|e| e.contains("empty"))
    );
    h.editor
        .transcription
        .transcribe_dialog
        .as_mut()
        .unwrap()
        .script_hint = ScriptHintSource::SlideText;
    h.idle_frame();
    let go = h.find_text("Transcribe").unwrap();
    let requests = h.click_at_requests(go);
    assert!(requests.iter().any(|r| matches!(r, EditorRequest::TranscribeClip { script_hint: Some(text), .. } if text == "Rich authored text")));
}

#[test]
fn m101_final_model_manager_localizes_helper_description_and_error() {
    let mut h = harness_with(
        vec![
            helper(TranscribeModelInstall::Ready),
            parakeet(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1100.0),
    );
    h.editor.set_language("pseudo");
    crate::i18n::set_current(crate::i18n::Lang::PSEUDO);
    h.editor
        .set_transcribe_error(Some("Download cancelled.".to_owned()));
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("⟦Word-timing helper⟧").is_some());
    assert!(
        h.find_text("⟦Sharpens word times; aligns a supplied script exactly.⟧")
            .is_some()
    );
    assert!(h.find_text("⟦Download cancelled.⟧").is_some());
    assert!(h.find_text("Parakeet TDT 0.6B v2").is_some());
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

#[test]
fn m101_final_media_library_keeps_transcripts_and_drops_cached_orphans() {
    let mut h = harness_with(Vec::new(), (1280.0, 1000.0));
    h.editor.run("object.add", serde_json::json!({"slide":"s1","id":"video","kind":{"type":"video","src":"video.mp4"},"frame":{"x":100,"y":100,"w":100,"h":100}})).unwrap();
    for src in ["video.mp4", "orphan.wav"] {
        h.editor.media.push(src.to_owned(), Arc::from([1u8, 2, 3]));
    }
    let bytes = coursecraft_course::to_transcript_json(&small_transcript()).unwrap();
    for src in ["narration.wav", "video.mp4", "orphan.wav"] {
        h.editor
            .media
            .push(format!("{src}.transcript.json"), Arc::from(bytes.clone()));
        assert!(h.editor.transcript_for(src).is_some());
    }
    let unused = crate::media_library::unused_srcs(&h.editor);
    assert_eq!(unused, vec!["orphan.wav", "orphan.wav.transcript.json"]);
    h.editor.ui.show_media_library = true;
    h.editor.ui.media_library.selected = Some("narration.wav.transcript.json".to_owned());
    h.idle_frame();
    let delete = h.find_text("Delete").unwrap();
    h.click_at(delete);
    h.idle_frame();
    assert!(h.editor.ui.media_library.confirm.is_none());
    let delete_unused = h.find_text("Delete unused").unwrap();
    h.click_at(delete_unused);
    h.idle_frame();
    let confirm = h.find_text_last("Delete files").unwrap();
    h.click_at(confirm);
    h.idle_frame();
    assert!(h.editor.transcript_for("orphan.wav").is_none());
    assert!(!h.editor.media.contains("orphan.wav"));
    assert!(!h.editor.media.contains("orphan.wav.transcript.json"));
    let used = h.editor.used_media();
    let project = coursecraft_format::open_project(
        &coursecraft_format::save_project(&h.editor.session.course, &used).unwrap(),
    )
    .unwrap();
    for src in ["narration.wav", "video.mp4"] {
        assert!(h.editor.transcript_for(src).is_some());
        assert!(
            project
                .media
                .iter()
                .any(|(key, _)| key == &format!("{src}.transcript.json"))
        );
    }
}

#[test]
fn m101_final_template_and_clipboard_keep_recording_pairs() {
    let mut source = harness_with(Vec::new(), (1280.0, 900.0));
    let mut incoming = small_transcript();
    incoming.words[0].text = "Imported".to_owned();
    let incoming = coursecraft_course::to_transcript_json(&incoming).unwrap();
    source.editor.media.push(
        "narration.wav.transcript.json".to_owned(),
        Arc::from(incoming.clone()),
    );
    let slide = source.editor.session.course.slide("s1").unwrap().clone();
    let media = source.editor.slide_media(&slide);
    source.editor.selection.object = Some("aud1".to_owned());
    let (clipboard, _) = crate::clipboard::copy_objects(&source.editor).unwrap();
    assert!(
        clipboard
            .media
            .iter()
            .any(|m| m.src == "narration.wav.transcript.json")
    );
    let slide_clipboard = crate::clipboard::copy_slide(&source.editor).unwrap();
    assert!(
        slide_clipboard
            .media
            .iter()
            .any(|m| m.src == "narration.wav.transcript.json")
    );
    for (payload, has_original) in [
        (None, false),
        (None, true),
        (Some(&clipboard), false),
        (Some(&clipboard), true),
        (Some(&slide_clipboard), false),
        (Some(&slide_clipboard), true),
    ] {
        let mut dest = harness_with(Vec::new(), (1280.0, 900.0));
        dest.editor
            .media
            .replace("narration.wav", Arc::from([9u8; 10]));
        let original = coursecraft_course::to_transcript_json(&small_transcript()).unwrap();
        if has_original {
            dest.editor.media.push(
                "narration.wav.transcript.json".to_owned(),
                Arc::from(original.clone()),
            );
        }
        assert_eq!(
            dest.editor.transcript_for("narration.wav").is_some(),
            has_original
        );
        let before = dest.editor.session.course.clone();
        if let Some(payload) = payload {
            crate::clipboard::paste(&mut dest.editor, payload.clone());
        } else {
            dest.editor.insert_library_template(
                slide.clone(),
                media.clone(),
                None,
                Some("s1".to_owned()),
            );
        }
        let mut imported = None;
        for scene in &dest.editor.session.course.scenes {
            for slide in &scene.slides {
                for obj in &slide.objects {
                    if let coursecraft_course::ObjectKind::Audio { src, .. } = &obj.kind
                        && src != "narration.wav"
                    {
                        imported = Some(src.clone());
                    }
                }
            }
        }
        let imported = imported.expect("pasted recording has a fresh media key");
        assert_eq!(
            dest.editor
                .media
                .get("narration.wav.transcript.json")
                .map(|bytes| bytes.as_ref()),
            has_original.then_some(original.as_slice())
        );
        assert_eq!(
            dest.editor.transcript_for("narration.wav").is_some(),
            has_original
        );
        assert_eq!(
            dest.editor
                .media
                .get(&format!("{imported}.transcript.json"))
                .unwrap()
                .as_ref(),
            incoming
        );
        assert_eq!(
            dest.editor.transcript_for(&imported).unwrap().words[0].text,
            "Imported"
        );
        assert!(
            dest.editor
                .run("edit.undo", serde_json::json!({}))
                .is_some()
        );
        assert_eq!(dest.editor.session.course, before);
    }
}
