//! M101 t6a: Preferences › Transcription model manager, the download and
//! Transcribe dialogs, the Transcript inspector row, the timeline clip menu
//! entry, and stale transcript cleanup when a clip file is replaced.

use coursecraft_course::{Course, Transcript, TranscriptWord};
use egui::Pos2;

use crate::EditorRequest;
use crate::test_harness::TestHarness;
use crate::transcription::{TranscribeModelInfo, TranscribeModelInstall};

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
        "The most accurate native word times.",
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

/// A harness with the desktop transcription host switched on and tests models.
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

fn small_transcript() -> Transcript {
    Transcript {
        schema_version: 1,
        model: "whisper-small-en".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 400,
        words: vec![
            TranscriptWord {
                text: "Welcome".to_owned(),
                start_ms: 0,
                end_ms: 200,
                confidence: Some(0.99),
            },
            TranscriptWord {
                text: "to".to_owned(),
                start_ms: 200,
                end_ms: 400,
                confidence: None,
            },
        ],
    }
}

#[test]
fn m101_t6a_preferences_transcription_lists_models_and_combined_whisper_size() {
    let mut h = harness_with(
        vec![
            whisper_tiny(TranscribeModelInstall::Missing { partial: 0 }),
            parakeet(TranscribeModelInstall::Missing { partial: 0 }),
            whisper_small(TranscribeModelInstall::Ready),
            cohere_nano(TranscribeModelInstall::Missing { partial: 0 }),
            helper(TranscribeModelInstall::Missing { partial: 0 }),
        ],
        (1280.0, 1100.0),
    );
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Offline transcription models").is_some(),
        "Transcription settings list the models"
    );
    assert!(
        h.find_text_containing("MIT").is_some(),
        "Whisper licence shown"
    );
    assert!(
        h.find_text_containing("CC-BY-4.0").is_some(),
        "Parakeet CC-BY-4.0 credit shown"
    );
    assert!(
        h.find_text_containing("NVIDIA").is_some(),
        "Parakeet credit names NVIDIA"
    );
    assert!(
        h.find_texts("Model page").len() >= 4,
        "every model links to its model page"
    );
    assert!(
        h.find_text_containing("Fastest").is_some(),
        "speed and accuracy note shown"
    );

    // Whisper download: the helper is included and the combined size is shown.
    let downloads = h.find_texts("Download");
    assert!(
        downloads.len() >= 2,
        "download buttons listed: {downloads:?}"
    );
    let whispered: Pos2 = downloads[0];
    h.click_at(whispered);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text_containing("Combined download: 531 MB")
            .is_some(),
        "Whisper + helper shows the combined size"
    );
    let reqs = click_last_text(&mut h, "Download");
    h.idle_frame();
    assert!(
        reqs.iter().any(|r| matches!(
            r,
            EditorRequest::TranscribeDownloadModel { model_id, include_aligner }
                if model_id == "whisper-tiny-en" && *include_aligner
        )),
        "Whisper download includes the aligner, got {reqs:?}"
    );

    // Parakeet download: the helper is only an optional offer.
    let downloads = h.find_texts("Download");
    assert!(downloads.len() >= 2, "parakeet download button listed");
    let parakeet_pos: Pos2 = downloads[1];
    h.click_at(parakeet_pos);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text_containing("Also download word-timing helper")
            .is_some(),
        "Parakeet offers the optional helper checkbox"
    );
    assert!(
        h.find_text_containing("CC-BY-4.0").is_some(),
        "the download dialog repeats the CC-BY-4.0 credit"
    );
}

#[test]
fn m101_t6a_download_progress_cancel_remove_and_default_model() {
    let mut h = harness_with(
        vec![
            whisper_tiny(TranscribeModelInstall::Missing { partial: 0 }),
            parakeet(TranscribeModelInstall::Ready),
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Missing { partial: 0 }),
        ],
        (1280.0, 1100.0),
    );
    h.editor.set_default_transcribe_model("whisper-small-en");
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();

    // Default model radio: pick Parakeet (the first ready transcriber listed).
    let defaults = h.find_texts("Default");
    assert_eq!(
        defaults.len(),
        2,
        "one Default radio per installed transcriber"
    );
    let reqs = h.click_at_requests(defaults[0]);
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
    let remove = h.find_text("Remove").expect("remove button");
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
    // From the Media inspector's Transcript row.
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

    // Progress with Cancel while the host works.
    h.editor.set_transcribe_progress(1, 4);
    h.idle_frame();
    assert!(
        h.find_text_containing("Part 1 of 4").is_some(),
        "dialog shows chunk progress"
    );
    let reqs = click_last_text(&mut h, "Cancel");
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::CancelTranscribeClip)),
        "Cancel sends CancelTranscribeClip, got {reqs:?}"
    );

    // The host's answer lands beside the clip.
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

    // From the timeline clip's right-click menu.
    let mut h = harness_with(
        vec![
            whisper_small(TranscribeModelInstall::Ready),
            helper(TranscribeModelInstall::Ready),
        ],
        (1280.0, 1000.0),
    );
    h.editor.selection.object = Some("aud1".to_owned());
    h.idle_frame();
    h.idle_frame();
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
    let entry = h
        .find_text("Transcribe…")
        .expect("clip menu lists Transcribe…");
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
        vec![whisper_small(TranscribeModelInstall::Ready)],
        (1280.0, 900.0),
    );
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
fn m101_t6a_preferences_and_transcribe_dialogs_fit_at_1280x720() {
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = harness_with(
            vec![
                whisper_small(TranscribeModelInstall::Ready),
                helper(TranscribeModelInstall::Missing { partial: 0 }),
            ],
            size,
        );
        h.editor.open_transcription_preferences();
        h.idle_frame();
        h.idle_frame();
        let report = h.layout_report(1);
        assert!(
            report.painted("Offline transcription models"),
            "model manager painted at {size:?}"
        );
        for (name, rect) in &report.windows {
            assert!(
                rect.min.x >= -1.0
                    && rect.min.y >= -1.0
                    && rect.max.x <= size.0 + 1.0
                    && rect.max.y <= size.1 + 1.0,
                "window {name} off screen at {size:?}: {rect:?}"
            );
        }
        assert!(
            !report
                .findings
                .iter()
                .any(|f| f.contains("window-off-screen") || f.contains("window-over-menu-bar")),
            "no window off screen or over the menu bar at {size:?}: {:?}",
            report.findings
        );

        h.editor
            .open_transcribe_dialog("s1", "aud1", "narration.wav");
        h.idle_frame();
        h.idle_frame();
        let report = h.layout_report(1);
        assert!(
            report.painted("Transcribe"),
            "transcribe dialog painted at {size:?}"
        );
        assert!(
            !report
                .findings
                .iter()
                .any(|f| f.contains("window-off-screen") || f.contains("window-over-menu-bar")),
            "transcribe dialog fits at {size:?}: {:?}",
            report.findings
        );
    }
}
