//! Headless tests for the "This computer" narration source.

use coursecraft_ai::AiReply;
use coursecraft_course::Course;
use egui::{Event, Modifiers, PointerButton};

use crate::system_voice::{VoicePlatform, commercial_use_line, offered_sources};
use crate::test_harness::TestHarness;
use crate::{AiPurpose, EditorRequest, SpeechSource, SystemVoice};

fn wav_bytes() -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&1_u16.to_le_bytes());
    fmt.extend_from_slice(&1_u16.to_le_bytes());
    fmt.extend_from_slice(&22_050_u32.to_le_bytes());
    fmt.extend_from_slice(&44_100_u32.to_le_bytes());
    fmt.extend_from_slice(&2_u16.to_le_bytes());
    fmt.extend_from_slice(&16_u16.to_le_bytes());
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&200_u32.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&fmt);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&8_u32.to_le_bytes());
    out.extend_from_slice(&[1; 8]);
    out
}

fn course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "voice-test",
            "title": "Voice Test",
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

fn voices() -> Vec<SystemVoice> {
    vec![
        SystemVoice {
            id: "Anna".into(),
            label: "Anna".into(),
            locale: "de_DE".into(),
        },
        SystemVoice {
            id: "Samantha".into(),
            label: "Samantha".into(),
            locale: "en_US".into(),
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

fn open_this_computer() -> TestHarness {
    let mut h = TestHarness::new(course());
    h.editor.set_speech_source(SpeechSource::ThisComputer);
    h.editor.open_speech_dialog();
    h.idle_frame();
    h
}

#[test]
fn the_web_editor_does_not_offer_this_computer() {
    assert_eq!(
        offered_sources(true),
        vec![SpeechSource::AiProvider, SpeechSource::ElevenLabs]
    );
    assert_eq!(offered_sources(false).len(), 3);
}

#[test]
fn licence_lines_per_source_and_platform() {
    let line = |s, p| commercial_use_line(s, p);
    assert_eq!(
        line(SpeechSource::AiProvider, VoicePlatform::Mac),
        "Commercial use: Depends on your provider's terms"
    );
    assert_eq!(
        line(SpeechSource::ElevenLabs, VoicePlatform::Linux),
        "Commercial use: Depends on your ElevenLabs plan"
    );
    assert_eq!(
        line(SpeechSource::ThisComputer, VoicePlatform::Mac),
        "Commercial use: No — Apple allows system voices for personal, non-commercial use only"
    );
    assert_eq!(
        line(SpeechSource::ThisComputer, VoicePlatform::Windows),
        "Commercial use: Check Microsoft's terms before publishing"
    );
    assert_eq!(
        line(SpeechSource::ThisComputer, VoicePlatform::Linux),
        "Commercial use: Yes"
    );
}

#[test]
fn the_window_shows_three_sources_and_a_licence_line_for_each() {
    let mut h = TestHarness::new(course());
    h.editor.open_speech_dialog();
    h.idle_frame();
    assert!(h.find_text("This computer").is_some());
    assert!(h.find_text("ElevenLabs").is_some());
    assert!(h.find_text("AI provider").is_some());
    assert!(
        h.find_text("Commercial use: Depends on your provider's terms")
            .is_some()
    );
    let pos = h.find_text("ElevenLabs").expect("source");
    click(&mut h, pos);
    assert!(
        h.find_text("Commercial use: Depends on your ElevenLabs plan")
            .is_some()
    );
    let pos = h.find_text("This computer").expect("source");
    click(&mut h, pos);
    let expected = commercial_use_line(SpeechSource::ThisComputer, VoicePlatform::current());
    assert!(h.find_text(&expected).is_some(), "{expected}");
    assert!(
        h.find_text("Best for drafts. For published courses use a voice you have rights to.")
            .is_some()
    );
}

#[test]
fn choosing_this_computer_lists_voices_and_saves_the_choice() {
    let mut h = TestHarness::new(course());
    h.editor.open_speech_dialog();
    h.idle_frame();
    let pos = h.find_text("This computer").expect("source");
    let requests = click(&mut h, pos);
    assert_eq!(h.editor.ui.speech_source, SpeechSource::ThisComputer);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::SaveElevenLabs(_)))
    );
    h.idle_frame();
    assert!(h.editor.ui.system_voices.running);
    // The AI gate and consent lines do not apply: nothing leaves this computer.
    assert!(h.find_text("Text-to-speech model isn't set.").is_none());
    assert!(h.find_text_containing("This sends").is_none());
}

#[test]
fn generate_sends_the_chosen_voice_and_the_wav_is_added_as_a_wav_file() {
    let mut h = open_this_computer();
    h.editor.set_system_voices_result(Ok(voices()));
    assert_eq!(
        h.editor.ui.system_voices.selected, "Samantha",
        "English first"
    );
    h.editor.ui.speech.text = "Welcome to the course.".to_string();
    h.idle_frame();
    let generate = h.find_text("Generate").expect("Generate");
    let requests = click(&mut h, generate);
    let purpose = requests
        .iter()
        .find_map(|r| match r {
            EditorRequest::SpeakWithSystemVoice {
                purpose,
                text,
                voice,
            } => {
                assert_eq!(text, "Welcome to the course.");
                assert_eq!(voice, "Samantha");
                Some(purpose.clone())
            }
            _ => None,
        })
        .expect("system speech request");
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, EditorRequest::AiSpeech { .. }))
    );
    assert!(matches!(purpose, AiPurpose::Speech { .. }));
    h.editor
        .set_audio_result(purpose, Ok(AiReply::Speech(wav_bytes())));
    h.idle_frame();
    let add = h.find_text("Add to slide").expect("Add to slide");
    h.click_at(add);
    h.idle_frame();
    assert!(
        h.editor
            .media
            .iter()
            .any(|(name, _)| name == "narration-1.wav"),
        "media: {:?}",
        h.editor
            .media
            .iter()
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_missing_program_disables_generate_with_its_reason() {
    let mut h = open_this_computer();
    h.editor
        .set_system_voices_result(Err("Install espeak-ng to use this computer's voice".into()));
    h.editor.ui.speech.text = "Hello".to_string();
    h.idle_frame();
    assert!(
        h.find_text("Install espeak-ng to use this computer's voice")
            .is_some()
    );
    let generate = h.find_text("Generate").expect("Generate");
    let requests = click(&mut h, generate);
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, EditorRequest::SpeakWithSystemVoice { .. }))
    );
}

#[test]
fn voice_choice_is_saved_and_a_saved_voice_survives_the_list() {
    let mut h = open_this_computer();
    h.editor.set_system_voice("Anna");
    h.editor.set_system_voices_result(Ok(voices()));
    assert_eq!(h.editor.ui.system_voices.selected, "Anna");
    h.editor.set_system_voice("Gone");
    h.editor.set_system_voices_result(Ok(voices()));
    assert_eq!(h.editor.ui.system_voices.selected, "Samantha");
}
