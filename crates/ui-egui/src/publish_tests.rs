//! Headless tests for Publish dialog memory and Open in browser button.

use crate::EditorRequest;
use crate::publish::PublishStandard;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Event, PointerButton, Pos2};

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn click_for_requests(harness: &mut TestHarness, pos: Pos2) -> Vec<EditorRequest> {
    harness.frame(vec![Event::PointerMoved(pos)]);
    harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]);
    harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }])
}

#[test]
fn publish_dialog_remembers_last_standard_across_save_and_reopen() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.idle_frame();

    harness.editor.open_publish_dialog();
    harness.idle_frame();
    assert_eq!(harness.editor.ui.publish.standard, PublishStandard::Scorm12);

    let web_radio = harness.find_text_last("Web").expect("Web output item");
    harness.click_at(web_radio);
    harness.idle_frame();
    assert_eq!(harness.editor.ui.publish.standard, PublishStandard::Web);

    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let requests = click_for_requests(&mut harness, publish_btn);
    assert!(
        requests.iter().any(|r| matches!(
            r,
            EditorRequest::Publish {
                standard: PublishStandard::Web,
                ..
            }
        )),
        "clicking Publish emits Publish request for Web"
    );

    let saved_json = harness
        .editor
        .session
        .course
        .to_json()
        .expect("serialize course");
    let reloaded = Course::from_json(&saved_json).expect("reload course");
    assert_eq!(
        reloaded
            .editor
            .last_publish
            .as_ref()
            .map(|lp| lp.standard.as_str()),
        Some("web")
    );

    let mut reopened = TestHarness::new(reloaded);
    reopened.editor.set_publish_available(true);
    reopened.idle_frame();
    reopened.editor.open_publish_dialog();
    reopened.idle_frame();
    assert_eq!(reopened.editor.ui.publish.standard, PublishStandard::Web);
}

#[test]
fn publish_success_shows_open_in_browser_button_with_lms_preview_label() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.editor.ui.publish.standard = PublishStandard::Scorm12;
    harness
        .editor
        .set_publish_success("course-scorm12.zip", 1024);
    harness.idle_frame();

    let preview_btn = harness
        .find_text("Open in browser (preview, no LMS)")
        .expect("preview button for SCORM");
    let requests = click_for_requests(&mut harness, preview_btn);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::OpenPublishedInBrowser)),
        "clicking preview button emits OpenPublishedInBrowser"
    );

    harness.editor.ui.publish.standard = PublishStandard::Web;
    harness.idle_frame();
    assert!(
        harness.find_text("Open in browser").is_some(),
        "Web publish shows plain Open in browser label"
    );
}

#[test]
fn publish_progress_bar_shows_phase_and_fraction() {
    let mut harness = TestHarness::new(hello());
    harness.editor.set_publish_available(true);
    harness.idle_frame();
    harness.editor.open_publish_dialog();
    harness.editor.set_publish_busy();
    harness.idle_frame();
    assert!(harness.find_text("Publishing…").is_some());

    harness
        .editor
        .set_publish_progress_info(crate::PublishProgressInfo {
            fraction: 0.375,
            step: crate::PublishStep::Encoding,
            done_files: 1,
            total_files: 4,
            current: Some("media/intro-video.mp4".to_string()),
        });
    harness.idle_frame();
    assert!(harness.find_text("Re-encoding media…").is_some());
    assert!(harness.find_text("38%").is_some(), "percentage on the bar");
    assert!(harness.find_text("File 2 of 4").is_some());
    assert!(harness.find_text("media/intro-video.mp4").is_some());
    assert!(harness.find_text("Cancel").is_some());
    assert_eq!(harness.editor.ui.publish.progress, Some(0.375));

    harness
        .editor
        .set_publish_progress_info(crate::PublishProgressInfo {
            fraction: 7.0,
            step: crate::PublishStep::Writing,
            done_files: 9,
            total_files: 3,
            current: None,
        });
    harness.idle_frame();
    assert!(harness.find_text("Writing package…").is_some());
    assert!(harness.find_text("100%").is_some(), "fraction is clamped");
    assert!(
        harness.find_text("File 3 of 3").is_some(),
        "count is clamped"
    );
}

#[test]
fn cancel_sets_flag_and_reports_cancelled_not_error() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    harness.editor.set_publish_available(true);
    harness.idle_frame();
    harness.editor.open_publish_dialog();
    harness.editor.set_publish_busy();
    harness
        .editor
        .set_publish_progress_info(crate::PublishProgressInfo {
            fraction: 0.2,
            step: crate::PublishStep::Encoding,
            done_files: 0,
            total_files: 2,
            current: Some("media/a.mp4".to_string()),
        });
    harness.idle_frame();
    assert!(!harness.editor.publish_cancel_requested());

    let cancel = harness.find_text("Cancel").expect("Cancel button");
    harness.click_at(cancel);
    harness.idle_frame();
    assert!(
        harness.editor.publish_cancel_requested(),
        "Cancel raises the flag"
    );
    assert!(harness.find_text("Cancelling…").is_some());
    assert!(matches!(
        harness.editor.ui.publish.phase,
        crate::PublishPhase::Busy
    ));

    // The app sees the flag, stops the job and reports it.
    harness.editor.set_publish_cancelled();
    harness.idle_frame();
    assert!(matches!(
        harness.editor.ui.publish.phase,
        crate::PublishPhase::Cancelled
    ));
    assert!(!harness.editor.publish_cancel_requested());
    assert!(
        harness
            .find_text("Publish cancelled. Nothing was written.")
            .is_some()
    );
    assert!(harness.editor.ui.publish.progress.is_none());
    // Not an error: the author can publish again right away.
    let publish = harness.find_text_last("Publish").expect("Publish button");
    let requests = click_for_requests(&mut harness, publish);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::Publish { .. }))
    );

    // A cancel request outside a running publish is ignored.
    harness.editor.request_publish_cancel();
    assert!(!harness.editor.publish_cancel_requested());
}

#[test]
fn m43_s4_publish_dialog_hides_external_lrs_for_cmi5_and_xapi() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    // Shown for SCORM 1.2 (default), SCORM 2004, and Web.
    assert!(
        harness
            .find_text("Also send xAPI statements to an LRS")
            .is_some(),
        "SCORM 1.2 must show External LRS option"
    );

    let scorm2004 = harness
        .find_text("SCORM 2004 (4th edition)")
        .expect("SCORM 2004 radio");
    harness.click_at(scorm2004);
    harness.idle_frame();
    assert!(
        harness
            .find_text("Also send xAPI statements to an LRS")
            .is_some(),
        "SCORM 2004 must show External LRS option"
    );

    let web = harness.find_text("Web").expect("Web output item");
    harness.click_at(web);
    harness.idle_frame();
    assert!(
        harness
            .find_text("Also send xAPI statements to an LRS")
            .is_some(),
        "Web must show External LRS option"
    );

    // Hidden for cmi5, xAPI, and LTI.
    let lms = harness.find_text("LMS").expect("LMS output item");
    harness.click_at(lms);
    harness.idle_frame();
    for label in [
        "cmi5",
        "xAPI (Tin Can)",
        "LTI 1.3 (for the CourseCraft LTI server)",
    ] {
        let radio = harness.find_text(label).expect("standard radio");
        harness.click_at(radio);
        harness.idle_frame();
        assert!(
            harness
                .find_text("Also send xAPI statements to an LRS")
                .is_none(),
            "{label} must hide External LRS option"
        );
    }
}

#[test]
fn m89_t3_the_lrs_warning_recommends_a_scoped_write_only_key() {
    let mut harness = TestHarness::new_with_size(hello(), (1600.0, 1600.0));
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    let checkbox = harness
        .find_text("Also send xAPI statements to an LRS")
        .expect("External LRS checkbox");
    harness.click_at(checkbox);
    harness.idle_frame();
    harness.idle_frame();
    assert!(
        harness
            .find_text(
                "The LRS key and secret are stored inside the published package and can be read by anyone with access to it. Use a scoped, write-only key that can only send statements for this course, never your account or admin key."
            )
            .is_some(),
        "the warning names a scoped, write-only key (endpoint row: {:?})",
        harness.find_text("Endpoint URL")
    );
}

#[test]
fn m43_s4_publish_dialog_lrs_edits_survive_unrelated_command_and_commit() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    // Enable external LRS via the checkbox.
    let checkbox = harness
        .find_text("Also send xAPI statements to an LRS")
        .expect("External LRS checkbox");
    harness.click_at(checkbox);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .session
            .course
            .editor
            .last_publish
            .as_ref()
            .and_then(|lp| lp.external_lrs.as_ref())
            .is_some_and(|lrs| lrs.enabled),
        "checking External LRS commits enabled=true"
    );

    // Edit buffered LRS fields (as if typing before blurring).
    harness.editor.ui.publish.lrs_endpoint = "https://lrs.example.com/xapi/".to_owned();
    harness.editor.ui.publish.lrs_key = "write-key".to_owned();

    // Run an unrelated publish-settings command (bumping session.revision).
    let rev_before = harness.editor.session.revision;
    assert!(
        harness
            .editor
            .run(
                "course.set_publish_settings",
                serde_json::json!({ "lms_status": "passed_incomplete" }),
            )
            .is_some()
    );
    assert_ne!(harness.editor.session.revision, rev_before);

    // Next frame must NOT wipe the unsaved LRS text buffers.
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.lrs_endpoint,
        "https://lrs.example.com/xapi/"
    );
    assert_eq!(harness.editor.ui.publish.lrs_key, "write-key");

    // Clicking Publish commits the buffered LRS settings to the course.
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let _ = click_for_requests(&mut harness, publish_btn);
    let stored = harness
        .editor
        .session
        .course
        .editor
        .last_publish
        .as_ref()
        .and_then(|lp| lp.external_lrs.as_ref())
        .expect("external_lrs committed on Publish");
    assert_eq!(stored.endpoint, "https://lrs.example.com/xapi/");
    assert_eq!(stored.key, "write-key");

    // Undoing the LRS commit re-syncs the buffers back to the prior stored values.
    assert!(
        harness
            .editor
            .run("edit.undo", serde_json::json!({}))
            .is_some()
    );
    harness.idle_frame();
    assert_eq!(harness.editor.ui.publish.lrs_endpoint, "");
    assert_eq!(harness.editor.ui.publish.lrs_key, "");
}

#[test]
fn m90_t5_publish_dialog_left_list_switches_web_video_word_pdf_and_lms() {
    use crate::ReviewFormat;
    use crate::publish::PublishDestination;

    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    // Web
    let web = harness.find_text_last("Web").expect("Web output item");
    harness.click_at(web);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.destination,
        PublishDestination::Web
    );
    assert_eq!(harness.editor.ui.publish.standard, PublishStandard::Web);
    assert!(
        harness
            .find_text("Web packages do not report completion to an LMS.")
            .is_some()
    );
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::Publish {
            standard: PublishStandard::Web,
            ..
        }
    )));

    // Video (MP4)
    let video = harness
        .find_text_last("Video (MP4)")
        .expect("Video (MP4) output item");
    harness.click_at(video);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.destination,
        PublishDestination::Video
    );
    assert!(harness.find_text("Frame rate").is_some());
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::ExportMp4 { .. }))
    );

    // Reopen for Word (.docx)
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    let word = harness
        .find_text_last("Word (.docx)")
        .expect("Word (.docx) output item");
    harness.click_at(word);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.destination,
        PublishDestination::Word
    );
    assert!(harness.find_text("Word document for reviewers").is_some());
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::ExportReview {
            format: ReviewFormat::Word,
            ..
        }
    )));

    // Reopen for PDF
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    let pdf = harness.find_text_last("PDF").expect("PDF output item");
    harness.click_at(pdf);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.destination,
        PublishDestination::Pdf
    );
    assert!(harness.find_text("PDF document for reviewers").is_some());
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::ExportReview {
            format: ReviewFormat::Pdf,
            ..
        }
    )));

    // Reopen and switch to LMS
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    let lms = harness.find_text_last("LMS").expect("LMS output item");
    harness.click_at(lms);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.destination,
        PublishDestination::Lms
    );
    assert_eq!(harness.editor.ui.publish.standard, PublishStandard::Scorm12);
    assert!(harness.find_text("SCORM 1.2").is_some());
    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::Publish {
            standard: PublishStandard::Scorm12,
            ..
        }
    )));
}

#[test]
fn m90_t5_publish_dialog_property_links_open_player_quality_and_set_scope() {
    use crate::course_settings::CourseSettingsTab;
    use coursecraft_course::PublishScope;

    let course = hello();
    let first_scene = course.scenes[0].clone();
    let first_slide = first_scene.slides[0].clone();
    let expected_scene_label = format!("Scene: {}", first_scene.title);
    let expected_slide_label = format!("Slide: {}", first_slide.title);

    let mut harness = TestHarness::new_with_size(course, (1280.0, 1200.0));
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();

    // Player link opens Player Properties dialog
    let player_link = harness
        .find_text_last("Classic · Dark")
        .expect("Player summary link");
    harness.click_at(player_link);
    harness.idle_frame();
    assert!(harness.editor.ui.player_properties.open);
    harness.editor.ui.player_properties.open = false;
    harness.idle_frame();

    // Quality link opens Course Settings > General
    let quality_link = harness
        .find_text_last("Original")
        .expect("Quality summary link");
    harness.click_at(quality_link);
    harness.idle_frame();
    assert!(harness.editor.ui.show_course_settings_window);
    assert_eq!(
        harness.editor.ui.course_settings.tab,
        CourseSettingsTab::General
    );
    harness.editor.ui.show_course_settings_window = false;
    harness.idle_frame();

    // Switch Publish scope to single scene
    let scope_combo = harness
        .find_text_last("Entire course")
        .expect("Publish scope combo");
    harness.click_at(scope_combo);
    harness.idle_frame();
    let scene_opt = harness
        .find_text_last(&expected_scene_label)
        .expect("Scene option");
    harness.click_at(scene_opt);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.scope,
        PublishScope::Scene(first_scene.id.clone())
    );

    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::Publish {
            scope: PublishScope::Scene(id),
            ..
        } if id == &first_scene.id
    )));

    // Switch Publish scope to single slide
    let scope_combo = harness
        .find_text_last(&expected_scene_label)
        .expect("Publish scope combo showing scene");
    harness.click_at(scope_combo);
    harness.idle_frame();
    let slide_opt = harness
        .find_text_last(&expected_slide_label)
        .expect("Slide option");
    harness.click_at(slide_opt);
    harness.idle_frame();
    assert_eq!(
        harness.editor.ui.publish.scope,
        PublishScope::Slide(first_slide.id.clone())
    );

    let publish_btn = harness.find_text_last("Publish").expect("Publish button");
    let reqs = click_for_requests(&mut harness, publish_btn);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::Publish {
            scope: PublishScope::Slide(id),
            ..
        } if id == &first_slide.id
    )));
}
