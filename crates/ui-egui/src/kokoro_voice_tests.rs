//! Headless tests for the Kokoro narration source: its three states, the
//! requests it sends, and that the web editor does not offer it.

use coursecraft_ai::AiReply;
use coursecraft_course::Course;
use egui::{Event, Modifiers, PointerButton};

use crate::kokoro_voice::SPEED_RANGE;
use crate::system_voice::{VoicePlatform, commercial_use_line, offered_sources};
use crate::test_harness::TestHarness;
use crate::{AiPurpose, EditorRequest, KokoroInstall, KokoroVoiceChoice, SpeechSource};

fn course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "kokoro-test",
            "title": "Kokoro Test",
            "scenes": [{
                "id": "sc-one",
                "title": "Scene",
                "slides": [{"id": "s-one", "title": "One", "objects": []}],
            }],
        })
        .to_string(),
    )
    .expect("course")
}

fn wav() -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&24_000_u32.to_le_bytes());
    out.extend_from_slice(&48_000_u32.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&4_u32.to_le_bytes());
    out.extend_from_slice(&[1; 4]);
    out
}

fn voices() -> Vec<KokoroVoiceChoice> {
    vec![
        KokoroVoiceChoice {
            id: "af_heart".into(),
            label: "Heart (US, female)".into(),
            grade: "A".into(),
        },
        KokoroVoiceChoice {
            id: "bm_george".into(),
            label: "George (UK, male)".into(),
            grade: "C".into(),
        },
    ]
}

fn click(h: &mut TestHarness, pos: egui::Pos2) -> Vec<EditorRequest> {
    h.frame(vec![Event::PointerMoved(pos)]);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)])
}

fn open_kokoro() -> TestHarness {
    let mut h = TestHarness::new(course());
    h.editor.set_speech_source(SpeechSource::Kokoro);
    h.editor.open_speech_dialog();
    h
}

#[test]
fn the_web_editor_does_not_offer_kokoro() {
    assert!(!offered_sources(true).contains(&SpeechSource::Kokoro));
    assert!(offered_sources(false).contains(&SpeechSource::Kokoro));
    assert_eq!(offered_sources(false).len(), 4);
}

#[test]
fn licence_line_says_commercial_use_yes() {
    assert_eq!(
        commercial_use_line(SpeechSource::Kokoro, VoicePlatform::Mac),
        "Commercial use: Yes"
    );
}

#[test]
fn opening_the_window_asks_the_app_once_and_nothing_is_downloaded_by_itself() {
    let mut h = open_kokoro();
    let first = h.frame(vec![]);
    assert!(
        first
            .iter()
            .any(|r| matches!(r, EditorRequest::KokoroCheck))
    );
    let second = h.frame(vec![]);
    assert!(
        !second.iter().any(|r| matches!(
            r,
            EditorRequest::KokoroCheck | EditorRequest::KokoroDownload
        )),
        "asked only once"
    );
    assert!(
        !first
            .iter()
            .any(|r| matches!(r, EditorRequest::KokoroDownload))
    );
}

#[test]
fn not_downloaded_shows_the_card_and_the_button_sends_one_download_request() {
    let mut h = open_kokoro();
    h.editor
        .set_kokoro_status(KokoroInstall::Missing { partial: 0 }, Vec::new());
    h.idle_frame();
    assert!(
        h.find_text("Download Kokoro voice (about 330 MB)")
            .is_some()
    );
    assert!(
        h.find_text("Kokoro-82M · Apache 2.0 · Commercial use: Yes")
            .is_some()
    );
    assert!(h.find_text_containing("Koniwa tnc").is_some());
    assert!(h.find_text_containing("SIWIS").is_some());
    assert!(h.find_text("Kokoro-82M model page").is_some());
    // No text box or Generate until the voice is there.
    assert!(h.find_text("Generate").is_none());
    let button = h
        .find_text("Download Kokoro voice (about 330 MB)")
        .expect("button");
    let requests = click(&mut h, button);
    assert_eq!(
        requests
            .iter()
            .filter(|r| matches!(r, EditorRequest::KokoroDownload))
            .count(),
        1
    );
    assert!(h.editor.kokoro_downloading());
}

#[test]
fn downloading_shows_progress_and_cancel() {
    let mut h = open_kokoro();
    h.editor
        .set_kokoro_status(KokoroInstall::Missing { partial: 0 }, Vec::new());
    h.editor
        .set_kokoro_download_progress(165_000_000, 330_000_000);
    h.idle_frame();
    assert!(h.find_text("165 of 330 MB").is_some());
    assert!(
        h.find_text("Download Kokoro voice (about 330 MB)")
            .is_none()
    );
    let cancel = h.find_text("Cancel download").expect("cancel");
    let requests = click(&mut h, cancel);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::KokoroCancelDownload))
    );
}

#[test]
fn a_stopped_download_offers_to_resume() {
    let mut h = open_kokoro();
    h.editor.set_kokoro_status(
        KokoroInstall::Missing {
            partial: 100_000_000,
        },
        Vec::new(),
    );
    h.idle_frame();
    assert!(
        h.find_text("Resume download of the Kokoro voice (about 330 MB)")
            .is_some()
    );
}

#[test]
fn ready_shows_voices_speed_generate_and_remove() {
    let mut h = open_kokoro();
    h.editor.set_kokoro_settings("bm_george", 1.0);
    h.editor.set_kokoro_status(KokoroInstall::Ready, voices());
    assert_eq!(h.editor.ui.kokoro.voice, "bm_george", "saved voice kept");
    h.editor.ui.speech.text = "Welcome.".to_string();
    h.idle_frame();
    assert!(h.find_text("Generate").is_some());
    assert!(h.find_text("Speed").is_some());
    assert!(h.find_text("Remove voice files").is_some());
    assert!(
        h.find_text("Download Kokoro voice (about 330 MB)")
            .is_none()
    );
}

#[test]
fn an_unknown_saved_voice_falls_back_to_the_first() {
    let mut h = open_kokoro();
    h.editor.set_kokoro_settings("gone", 99.0);
    assert!(*SPEED_RANGE.end() >= h.editor.ui.kokoro.speed);
    h.editor.set_kokoro_status(KokoroInstall::Ready, voices());
    assert_eq!(h.editor.ui.kokoro.voice, "af_heart");
    h.editor.set_kokoro_settings("x", f32::NAN);
    assert_eq!(h.editor.ui.kokoro.speed, 1.0);
}

#[test]
fn generate_round_trip_sends_voice_and_speed_and_the_wav_is_added() {
    let mut h = open_kokoro();
    h.editor.set_kokoro_settings("af_heart", 1.2);
    h.editor.set_kokoro_status(KokoroInstall::Ready, voices());
    h.editor.ui.speech.text = "Welcome to the course.".to_string();
    h.idle_frame();
    let generate = h.find_text("Generate").expect("Generate");
    let requests = click(&mut h, generate);
    let purpose = requests
        .iter()
        .find_map(|r| match r {
            EditorRequest::SpeakWithKokoro {
                purpose,
                text,
                voice,
                speed,
            } => {
                assert_eq!(text, "Welcome to the course.");
                assert_eq!(voice, "af_heart");
                assert!((speed - 1.2).abs() < 1e-6);
                Some(purpose.clone())
            }
            _ => None,
        })
        .expect("kokoro request");
    assert!(matches!(purpose, AiPurpose::Speech { .. }));
    assert!(!requests.iter().any(|r| matches!(
        r,
        EditorRequest::AiSpeech { .. } | EditorRequest::SpeakWithSystemVoice { .. }
    )));
    // While it runs: progress and Cancel.
    h.editor.set_kokoro_progress(Some((1, 3)));
    h.idle_frame();
    assert!(h.find_text("Making audio… part 2 of 3").is_some());
    assert!(h.find_text("Cancel").is_some());
    h.editor.set_kokoro_progress(None);
    h.editor
        .set_audio_result(purpose, Ok(AiReply::Speech(wav())));
    h.idle_frame();
    let add = h.find_text("Add to slide").expect("Add to slide");
    h.click_at(add);
    h.idle_frame();
    assert!(
        h.editor
            .media
            .iter()
            .any(|(name, _)| name == "narration-1.wav")
    );
}

#[test]
fn generate_is_blocked_until_the_voice_is_downloaded() {
    let mut h = open_kokoro();
    h.editor.ui.speech.text = "Hello".to_string();
    h.editor
        .set_kokoro_status(KokoroInstall::Missing { partial: 0 }, Vec::new());
    let requests = {
        let mut out = Vec::new();
        crate::kokoro_voice::start_speech(&mut h.editor, &mut out);
        out
    };
    assert!(requests.is_empty());
    assert_eq!(
        h.editor.ui.speech.error.as_deref(),
        Some("Download the Kokoro voice first.")
    );
}

#[test]
fn remove_asks_first_then_sends_one_request() {
    let mut h = open_kokoro();
    h.editor.set_kokoro_status(KokoroInstall::Ready, voices());
    h.idle_frame();
    let remove = h.find_text("Remove voice files").expect("remove");
    let requests = click(&mut h, remove);
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, EditorRequest::KokoroRemove))
    );
    h.idle_frame();
    let delete = h.find_text("Delete").expect("confirm");
    let requests = click(&mut h, delete);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::KokoroRemove))
    );
}

#[test]
fn download_errors_are_shown_in_plain_words() {
    let mut h = open_kokoro();
    h.editor
        .set_kokoro_status(KokoroInstall::Missing { partial: 0 }, Vec::new());
    h.editor
        .set_kokoro_error(Some("Couldn't reach the download server.".to_string()));
    h.idle_frame();
    assert!(h.find_text("Couldn't reach the download server.").is_some());
}
