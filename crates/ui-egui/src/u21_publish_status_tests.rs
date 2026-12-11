use crate::publish::PublishStandard;
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, LmsStatus};

fn hello() -> Course {
    let json = include_str!("../../../examples/hello-course/course.json");
    Course::from_json(json).expect("hello course")
}

#[test]
fn report_status_combo_appears_only_for_scorm12_and_has_tooltip() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    assert_eq!(harness.editor.ui.publish.standard, PublishStandard::Scorm12);
    assert!(
        harness.find_text("Report status as").is_some(),
        "Report status as label must appear when SCORM 1.2 is selected"
    );
    assert!(
        harness.find_text("Automatic (quiz result wins)").is_some(),
        "Automatic combo text must appear when SCORM 1.2 is selected"
    );
    assert!(
        harness
            .find_text("A failed quiz shows as failed, even after the course was completed.")
            .is_some(),
        "the default automatic choice explains itself"
    );

    let scorm2004_radio = harness
        .find_text("SCORM 2004 (4th edition)")
        .expect("SCORM 2004 radio");
    harness.click_at(scorm2004_radio);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.standard,
        PublishStandard::Scorm2004
    );
    assert!(
        harness.find_text("Report status as").is_none(),
        "Report status as must be hidden when SCORM 2004 is selected"
    );

    let web_radio = harness.find_text_last("Web").expect("Web output item");
    harness.click_at(web_radio);
    harness.idle_frame();
    assert!(
        harness.find_text("Report status as").is_none(),
        "Report status as must be hidden when Web is selected"
    );

    let lms_item = harness.find_text_last("LMS").expect("LMS output item");
    harness.click_at(lms_item);
    harness.idle_frame();
    let scorm12_radio = harness.find_text("SCORM 1.2").expect("SCORM 1.2 radio");
    harness.click_at(scorm12_radio);
    harness.idle_frame();
    assert!(
        harness.find_text("Report status as").is_some(),
        "Report status as must reappear when SCORM 1.2 is reselected"
    );
}

#[test]
fn clicking_publish_preserves_chosen_lms_status() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.editor.run(
        "course.set_publish_settings",
        serde_json::json!({ "lms_status": "passed_failed" }),
    );
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    harness.click_at(publish_btn);
    harness.idle_frame();

    assert_eq!(
        harness
            .editor
            .session
            .course
            .editor
            .last_publish
            .as_ref()
            .map(|p| p.lms_status),
        Some(LmsStatus::PassedFailed)
    );
}

#[test]
fn automatic_completion_stays_choice_shows_its_hint_and_survives_publish() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.editor.run(
        "course.set_publish_settings",
        serde_json::json!({ "lms_status": "auto_keep_completed" }),
    );
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    assert!(harness.find_text("Automatic (completion stays)").is_some());
    assert!(
        harness
            .find_text(
                "Once completed, the course stays completed; a failed quiz still records its score."
            )
            .is_some()
    );

    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    harness.click_at(publish_btn);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .editor
            .last_publish
            .as_ref()
            .map(|p| p.lms_status),
        Some(LmsStatus::AutoKeepCompleted)
    );
}

#[test]
fn m31_21_publish_busy_renders_optional_percentage() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.editor.set_publish_busy();
    harness.idle_frame();
    assert!(
        harness.find_text("Publishing…").is_some(),
        "plain busy label must render when progress is None"
    );

    harness.editor.set_publish_progress(Some(0.45));
    harness.idle_frame();
    assert!(
        harness.find_text("45%").is_some(),
        "percentage label must render when progress is Some"
    );

    harness.editor.set_publish_progress(None);
    harness.idle_frame();
    assert!(
        harness.find_text("45%").is_none(),
        "percentage must disappear when progress is cleared"
    );
    assert!(harness.find_text("Publishing…").is_some());

    harness.editor.set_publish_success("course.zip", 1024);
    assert_eq!(harness.editor.ui.publish.progress, None);
}
