//! Tests for media: the Media Library window, the audio windows, notes and narration, and the
//! rows of the Player window.

use crate::media_library::MediaKindFilter;
use crate::media_thumbs::{MediaThumbs, THUMB_PX, Thumb};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Event, Key, Modifiers};
use serde_json::json;
use std::sync::Arc;

fn png(width: u32, height: u32) -> Arc<[u8]> {
    let pixels = vec![120u8; (width * height * 4) as usize];
    coursecraft_media::encode_png_rgba(width, height, &pixels)
        .expect("png")
        .into()
}

fn course() -> Course {
    serde_json::from_value(json!({
        "schema_version": 1, "id": "test", "title": "Test",
        "slide_size": {"w": 1280, "h": 720},
        "scenes": [{"id": "scene", "title": "Scene", "slides": [{
            "id": "slide", "title": "Slide", "duration_ms": 5000, "objects": [{
                "id": "photo", "name": "Photo",
                "kind": {"type": "image", "src": "photo_000.png", "alt": ""},
                "frame": {"x": 0, "y": 0, "w": 200, "h": 100}
            }]
        }]}]
    }))
    .expect("course")
}

/// The Media Library, open on `count` pictures and one sound.
fn library(count: usize) -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    let picture = png(4, 4);
    let mut media: Vec<(String, Arc<[u8]>)> = (0..count)
        .map(|n| (format!("photo_{n:03}.png"), Arc::clone(&picture)))
        .collect();
    media.push(("sound.wav".to_owned(), Arc::from([0u8; 4])));
    h.editor.media.set_all(media);
    h.editor.ui.show_media_library = true;
    for _ in 0..30 {
        h.idle_frame();
    }
    h
}

fn tiles(h: &TestHarness) -> usize {
    h.last_widgets
        .iter()
        .filter(|node| {
            node.label
                .as_deref()
                .is_some_and(|label| label.starts_with("Select media "))
        })
        .count()
}

#[test]
fn a_large_library_draws_and_decodes_only_what_is_on_screen() {
    let h = library(600);
    let shown = tiles(&h);
    assert!(shown > 4 && shown < 80, "{shown} tiles of 601");
    let kept = h.editor.media_library.thumbs.kept();
    assert!(kept <= shown, "{kept} pictures for {shown} tiles");
}

#[test]
fn choosing_a_file_leaves_the_list_as_tall() {
    let mut h = library(40);
    let before = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    h.editor.ui.media_library.selected = Some("photo_000.png".to_owned());
    h.idle_frame();
    let after = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    assert_eq!(
        before.first().map(|scroll| scroll.rect),
        after.first().map(|scroll| scroll.rect)
    );
    assert!(h.find_text("Places using this file").is_some());
}

#[test]
fn the_library_is_used_from_the_keyboard() {
    let mut h = library(40);
    let selected = |h: &TestHarness| h.editor.ui.media_library.selected.clone();
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(selected(&h).as_deref(), Some("photo_000.png"));
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(selected(&h).as_deref(), Some("photo_001.png"));
    h.press(Key::End, Modifiers::NONE);
    assert_eq!(selected(&h).as_deref(), Some("sound.wav"));
    h.press(Key::Home, Modifiers::NONE);
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.media_library.confirm.is_some());
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    let objects = |h: &TestHarness| h.editor.session.course.scenes[0].slides[0].objects.len();
    let before = objects(&h);
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(objects(&h), before + 1);

    h.frame(vec![Event::Text("sou".to_owned())]);
    h.idle_frame();
    assert_eq!(h.editor.ui.media_library.filter, "sou");
}

#[test]
fn other_holds_every_kind_without_a_filter_of_its_own() {
    let mut h = library(3);
    h.editor
        .media
        .push("captions.vtt".to_owned(), Arc::from([0u8; 4]));
    h.editor.ui.media_library.kind = MediaKindFilter::Other;
    h.idle_frame();
    h.idle_frame();
    assert_eq!(tiles(&h), 1);
    assert!(h.find_text("captions.vtt").is_some());
}

#[test]
fn pictures_are_decoded_by_workers_that_wake_the_window_and_end() {
    let ctx = egui::Context::default();
    let mut thumbs = MediaThumbs::default();
    thumbs.set_blocking(false);
    let large = png(600, 300);
    let broken: Arc<[u8]> = Arc::from([1u8, 2, 3]);
    thumbs.begin(&ctx);
    assert_eq!(thumbs.get("a.png", &large, THUMB_PX), Thumb::Waiting);
    assert_eq!(thumbs.get("b.png", &broken, THUMB_PX), Thumb::Waiting);
    thumbs.finish(&ctx);
    thumbs.wait();
    thumbs.begin(&ctx);
    assert!(matches!(
        thumbs.get("a.png", &large, THUMB_PX),
        Thumb::Ready(_, [600, 300])
    ));
    assert_eq!(thumbs.get("b.png", &broken, THUMB_PX), Thumb::Broken);
    // Another file under the same name is decoded again.
    let replaced = png(20, 20);
    assert_eq!(thumbs.get("a.png", &replaced, THUMB_PX), Thumb::Waiting);
}

#[test]
fn files_that_arrive_after_the_course_are_not_reported_missing() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    let missing = |h: &TestHarness| {
        h.editor
            .ui
            .validation_issues
            .iter()
            .any(|issue| issue.message.contains("photo_000.png"))
    };
    h.editor
        .set_media(vec![("other.png".to_owned(), png(4, 4))]);
    assert!(missing(&h));
    h.editor
        .set_media(vec![("photo_000.png".to_owned(), png(4, 4))]);
    assert!(!missing(&h));
}

#[test]
fn a_file_imported_into_the_library_is_saved_until_it_is_deleted_there() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    let saved = |h: &TestHarness, src: &str| h.editor.used_media().iter().any(|(s, _)| s == src);
    let src = h
        .editor
        .import_to_library("spare.png", &png(4, 4))
        .expect("imported");
    assert!(saved(&h, &src));
    // The file of an object that was never in the library is not kept.
    let dropped = h
        .editor
        .add_media_bytes("dropped.png", &png(5, 5))
        .expect("added");
    assert!(!saved(&h, &dropped));
    // Opened again, the unused file still belongs to the course.
    let media = h.editor.used_media();
    h.editor.set_project_media(media);
    assert!(saved(&h, &src));
}

#[test]
fn a_second_audio_window_waits_for_the_first() {
    use crate::ribbon::{spec::UiAction, ui_available};
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    assert!(ui_available(&h.editor, UiAction::RecordNarration).is_ok());
    h.editor.open_speech_dialog();
    for action in [
        UiAction::RecordNarration,
        UiAction::NarrationFromText,
        UiAction::NarrationAgain,
    ] {
        assert_eq!(
            ui_available(&h.editor, action),
            Err(crate::audio_ai::AUDIO_WINDOW_OPEN)
        );
    }
    h.editor.ui.speech.open = false;
    assert!(ui_available(&h.editor, UiAction::RecordNarration).is_ok());
}

#[test]
fn narration_takes_the_notes_still_being_typed() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    h.idle_frame();
    h.editor.ui.properties.slide_notes = "Words just typed".to_owned();
    h.editor.open_narration_from_notes("slide");
    assert_eq!(h.editor.ui.speech.text, "Words just typed");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_notes_can_be_read_while_recording() {
    let mut course = course();
    course.scenes[0].slides[0].notes = "Read me aloud".to_owned();
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.open_record_narration();
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Read me aloud").is_some());
}

#[test]
fn the_package_size_counts_the_player() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    h.editor.player_size = Some(|| 5 * 1024 * 1024);
    h.editor
        .open_course_info(crate::course_settings::CourseSettingsTab::Output);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text_containing("5.0 MB").is_some());
}
