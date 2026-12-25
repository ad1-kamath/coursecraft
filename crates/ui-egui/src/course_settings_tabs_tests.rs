//! File › Course Info: its categories, the cover image and output quality (presets,
//! codec knobs, estimate).

use crate::course_settings::CourseSettingsTab;
use crate::test_harness::TestHarness;
use crate::{EditorRequest, PlayerImage};
use coursecraft_codecs::{OutputQuality, Preset};
use coursecraft_course::{Course, PublishSettings};

fn hello() -> Course {
    Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course")
}

fn open() -> TestHarness {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
    h.editor.ui.show_course_settings_window = true;
    h.idle_frame();
    h.idle_frame();
    h
}

fn open_at(tab: CourseSettingsTab) -> TestHarness {
    let mut h = open();
    h.editor.open_course_info(tab);
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn the_dialog_opens_on_general_and_lists_every_tab() {
    let mut h = open();
    for label in [
        "Course Info",
        "General",
        "Cover and sound",
        "Output quality",
        "Quiz",
    ] {
        assert!(h.find_text(label).is_some(), "tab {label:?} is missing");
    }
    assert!(h.find_text("Course title").is_some());
    assert!(h.find_text("1280 × 720 px (16:9)").is_some());
    assert!(h.find_text("Output quality").is_some());

    let tab = h.find_text("Quiz").expect("tab");
    h.click_at(tab);
    h.idle_frame();
    assert_eq!(h.editor.ui.course_settings.tab, CourseSettingsTab::Quiz);
    assert!(h.find_text("Open Publish…").is_some());
    assert!(
        h.find_text("Enable quiz grading and passing percentage")
            .is_some()
    );
    assert!(h.find_text("Course title").is_none());
}

#[test]
fn the_add_button_asks_the_shell_for_a_cover_image() {
    let mut h = open_at(CourseSettingsTab::Media);
    let add = h.find_text("Add…").expect("course image Add button");
    let requests = h.click_at_requests(add);
    assert!(
        requests.contains(&EditorRequest::PickPlayerImage {
            target: PlayerImage::Cover
        }),
        "{requests:?}"
    );
}

fn output(h: &TestHarness) -> Option<OutputQuality> {
    h.editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .and_then(|p| p.output)
}

fn open_with(publish: PublishSettings) -> TestHarness {
    let mut course = hello();
    course.editor.last_publish = Some(publish);
    // Tall enough that every knob row is on screen without scrolling.
    let mut h = TestHarness::new_with_size(course, (1280.0, 1200.0));
    h.editor.open_output_quality();
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn output_quality_preset_dispatches_command() {
    let mut h = open_at(CourseSettingsTab::Output);
    // The topmost "Original" is the preset combo.
    let preset = *h.find_texts("Original").first().expect("preset combo");
    h.click_at(preset);
    h.idle_frame();
    let standard = h.find_text_last("Standard").expect("Standard preset");
    h.click_at(standard);
    h.idle_frame();
    assert_eq!(output(&h), Some(OutputQuality::preset(Preset::Standard)));
    assert_eq!(h.editor.ui.course_settings.output.preset, Preset::Standard);
    h.editor.session.undo().expect("undo is one step");
    h.idle_frame();
    assert_eq!(output(&h), None);
}

#[test]
fn editing_a_knob_switches_to_custom() {
    let mut h = open_with(PublishSettings::new_course());
    assert!(h.find_text("High").is_some());
    h.pick_combo("1080p", "720p");
    let q = output(&h).expect("output set");
    assert_eq!(q.preset, Preset::Custom);
    assert_eq!(q.video.max_height, Some(720));
    assert!(
        h.find_text("Custom").is_some(),
        "the preset combo shows Custom"
    );

    // Back to the High values: the preset follows.
    h.pick_combo("720p", "1080p");
    assert_eq!(output(&h).map(|q| q.preset), Some(Preset::High));
}

#[test]
fn original_codec_hides_knobs() {
    let mut h = open_at(CourseSettingsTab::Output);
    assert_eq!(h.find_texts("Original files").len(), 3);
    for knob in [
        "Quality",
        "Longest side",
        "Max resolution",
        "Bitrate",
        "Sample rate",
    ] {
        assert!(h.find_text(knob).is_none(), "{knob} shows for Original");
    }
    let mut h = open_with(PublishSettings::new_course());
    assert!(h.find_text("Original files").is_none());
    for knob in [
        "Longest side",
        "Max resolution",
        "Bitrate",
        "Channels",
        "Sample rate",
    ] {
        assert!(h.find_text(knob).is_some(), "{knob} is missing");
    }
    assert_eq!(
        h.find_texts("Quality").len(),
        2,
        "picture and video quality"
    );
}

#[test]
fn estimate_is_cached_not_recomputed_every_frame() {
    let mut h = open_at(CourseSettingsTab::Output);
    let first = h.editor.ui.course_settings.estimate.computed;
    assert!(first >= 1);
    for _ in 0..5 {
        h.idle_frame();
    }
    assert_eq!(h.editor.ui.course_settings.estimate.computed, first);
    assert!(h.find_text_containing("Package size:").is_some());

    let preset = *h.find_texts("Original").first().expect("preset combo");
    h.click_at(preset);
    h.idle_frame();
    let light = h.find_text_last("Light").expect("Light preset");
    h.click_at(light);
    h.idle_frame();
    h.idle_frame();
    let after = h.editor.ui.course_settings.estimate.computed;
    assert!(after > first, "new settings get a new estimate");
    h.idle_frame();
    assert_eq!(h.editor.ui.course_settings.estimate.computed, after);
}

#[test]
fn legacy_image_quality_course_shows_custom_jpeg() {
    let mut h = open_with(PublishSettings {
        standard: "scorm12".into(),
        image_quality: Some(60),
        ..PublishSettings::default()
    });
    assert!(h.find_text("Custom").is_some());
    assert!(h.find_text("JPEG").is_some());
    assert_eq!(h.editor.ui.course_settings.output.pictures.quality, 60);
    assert_eq!(h.find_texts("Original files").len(), 2, "video and audio");
}

#[test]
fn format_bytes_uses_kb_mb_gb() {
    use crate::course_settings::output::format_bytes;
    assert_eq!(format_bytes(512), "0.5 KB");
    assert_eq!(format_bytes(3 * 1024 * 1024 / 2), "1.5 MB");
    assert_eq!(format_bytes(1_932_735_283), "1.8 GB");
}

/// Each setting has one home: completion is set in Publish, grading in Course Info, and
/// each window only leads to the other.
#[test]
fn completion_and_grading_each_have_one_home() {
    let mut h = open_at(CourseSettingsTab::Quiz);
    assert!(h.find_text("Slides viewed").is_none());
    let to_publish = h.find_text("Open Publish…").expect("the way to Publish");
    h.click_at(to_publish);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.publish.open);
    assert!(!h.editor.ui.show_course_settings_window);
    assert!(h.find_text("Tracking and reporting").is_some());
    assert!(
        h.find_text("Enable quiz grading and passing percentage")
            .is_none()
    );
    let label = h.find_text("Passing score").expect("the passing score row");
    let form_x = h.find_text("Entire course").expect("the scope row").x;
    let score = egui::pos2(form_x - 30.0, label.y);
    h.click_at(score);
    h.idle_frame();
    assert!(h.editor.ui.show_course_settings_window);
    assert_eq!(h.editor.ui.course_settings.tab, CourseSettingsTab::Quiz);
}

/// A title typed and not entered is kept when another category is picked.
#[test]
fn changing_category_keeps_what_was_typed() {
    let mut h = open();
    let field = h.find_text("Course title").expect("title") + egui::vec2(160.0, 0.0);
    h.click_at(field);
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Renamed");
    let quiz = h.find_text("Quiz").expect("Quiz category");
    h.click_at(quiz);
    h.idle_frame();
    assert_eq!(h.editor.session.course.title, "Renamed");
}
