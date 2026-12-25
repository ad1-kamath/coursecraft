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

    harness.pick_combo("SCORM 1.2", "SCORM 2004 (4th edition)");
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
        let combo = harness.find_text("LMS standard").expect("LMS standard row");
        harness.click_at(combo + egui::vec2(130.0, 0.0));
        harness.idle_frame();
        let choice = harness.find_text_last(label).expect("standard in the list");
        harness.click_at(choice);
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

    // The Player link puts the Player window in this one's place until it closes.
    let player_link = harness
        .find_text_last("Classic · Dark")
        .expect("Player summary link");
    harness.click_at(player_link);
    harness.idle_frame();
    assert!(!harness.editor.ui.publish.open);
    assert!(harness.editor.player_window.is_some());
    harness.idle_frame();
    let ok = harness
        .find_text_last("OK")
        .expect("OK in the Player window");
    harness.click_at(ok);
    harness.idle_frame();
    assert!(harness.editor.player_window.is_none());
    assert!(
        harness.editor.ui.publish.open,
        "closing the Player window returns to Publish"
    );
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

#[test]
fn m90_t5_publish_dialog_resizes_vertically_without_clipping_footer() {
    use crate::publish::PublishDestination;
    use crate::test_harness::{capture_layers, check_nested_scrolls};
    use egui::{Id, Modifiers, Vec2};

    let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
    h.editor.set_publish_available(true);
    h.editor.open_publish_dialog();
    h.idle_frame();
    h.idle_frame();

    let dialog_id = Id::unique(("coursecraft_dialog", "Publish course"));
    let dialog_layer = egui::LayerId::new(egui::Order::Middle, dialog_id);
    let rect_before = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog rect under stable id");

    // Scroll audit sees the right-pane scroll area on the dialog layer and finds zero nested scrolls.
    let layers = capture_layers(&h.ctx);
    let scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    assert!(
        scrolls.iter().any(|s| s.layer == dialog_layer),
        "Publish dialog must record its right-pane scroll area for scroll_audit"
    );
    let nested = check_nested_scrolls(&layers, &scrolls);
    assert!(
        nested.is_empty(),
        "Publish dialog must have zero nested scroll areas: {nested:?}"
    );

    // Drag the bottom-right resize corner upward by 200 px.
    h.drag_by(
        rect_before.right_bottom() - Vec2::new(3.0, 3.0),
        Vec2::new(0.0, -200.0),
        4,
        Modifiers::NONE,
    );
    h.idle_frame();
    h.idle_frame();

    let rect_after = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog rect after vertical resize");
    assert!(
        rect_after.height() <= rect_before.height() - 50.0,
        "Publish dialog must shrink vertically when dragged upward: before={rect_before:?}, after={rect_after:?}"
    );

    // Extra idle frames must not ratchet the dialog height back up.
    for _ in 0..5 {
        h.idle_frame();
    }
    let rect_settled = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog rect after settling");
    assert!(
        (rect_settled.height() - rect_after.height()).abs() <= 1.0,
        "Resized Publish dialog height must stay stable without ratcheting: after={rect_after:?}, settled={rect_settled:?}"
    );

    let cancel_pos = h.find_text("Cancel").expect("Footer Cancel button");
    assert!(
        rect_settled.contains(cancel_pos),
        "Footer Cancel button {cancel_pos:?} must remain inside resized Publish dialog {rect_settled:?}"
    );

    // Switching language must preserve the same persisted window ID and size.
    h.editor.set_language("pseudo");
    h.idle_frame();
    let rect_pseudo = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog keeps stable id across locale switch");
    assert!(
        (rect_pseudo.height() - rect_after.height()).abs() <= 4.0,
        "Locale switch must keep resized dialog height: after={rect_after:?}, pseudo={rect_pseudo:?}"
    );
    h.editor.set_language("en");
    h.idle_frame();

    // Busy phase two-row footer must still stay inside the resized dialog.
    h.editor.set_publish_busy();
    h.idle_frame();
    h.idle_frame();
    let rect_busy = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog rect while busy");
    let busy_cancel = h.find_text("Cancel").expect("Busy footer Cancel button");
    assert!(
        rect_busy.contains(busy_cancel),
        "Busy footer Cancel button {busy_cancel:?} must stay inside Publish dialog {rect_busy:?}"
    );

    // Success phase records its scroll area with zero nested scrolls.
    h.editor.set_publish_success("course.zip", 2048);
    h.idle_frame();
    let success_layers = capture_layers(&h.ctx);
    let success_scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    assert!(
        success_scrolls.iter().any(|s| s.layer == dialog_layer),
        "Publish success view must record its scroll area for scroll_audit"
    );
    assert!(
        check_nested_scrolls(&success_layers, &success_scrolls).is_empty(),
        "Publish success view must have zero nested scroll areas"
    );

    // Return to idle and switch to Video (MP4): compact layout and zero nested scrolls.
    h.editor.open_publish_dialog();
    h.idle_frame();
    let video_pos = h
        .find_text_last("Video (MP4)")
        .expect("Video (MP4) output item");
    h.click_at(video_pos);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.destination, PublishDestination::Video);
    let rect_video = h
        .ctx
        .memory(|m| m.area_rect(dialog_id))
        .expect("Publish dialog rect on Video tab");
    let video_layers = capture_layers(&h.ctx);
    let video_scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
    let _dialog_scroll = video_scrolls
        .iter()
        .find(|s| s.layer == dialog_layer)
        .expect("Video tab must record its dialog scroll area");
    assert!(
        check_nested_scrolls(&video_layers, &video_scrolls).is_empty(),
        "Video tab must have zero nested scroll areas"
    );
    let video_cancel = h.find_text("Cancel").expect("Video tab footer Cancel");
    assert!(
        rect_video.contains(video_cancel),
        "Video tab footer Cancel {video_cancel:?} must stay inside dialog {rect_video:?}"
    );
    let used_height = video_cancel.y - rect_video.min.y;
    assert!(
        rect_video.height() < 440.0 && used_height < 420.0,
        "Video tab dialog and footer should stay compact: rect={rect_video:?}, used_height={used_height}"
    );
}

#[test]
fn m90_t5_publish_dialog_footer_syncs_destination_on_same_frame() {
    use crate::publish::PublishDestination;
    use egui::accesskit::Role;

    let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
    // Web/LMS Publish is blocked when the player bundle is unavailable, while Video export
    // stays enabled on desktop.
    h.editor.set_publish_available(false);
    h.editor.open_publish_dialog();
    h.idle_frame();
    h.idle_frame();

    // Switch to Video (MP4), where Publish is enabled on desktop.
    let video_pos = h
        .find_text_last("Video (MP4)")
        .expect("Video (MP4) output item");
    h.click_at(video_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.destination, PublishDestination::Video);
    let video_publish_btn = h
        .last_widgets
        .iter()
        .rev()
        .find(|w| w.role == Role::Button && w.label.as_deref() == Some("Publish"))
        .expect("Footer Publish button on Video");
    assert!(
        !video_publish_btn.disabled,
        "Video Publish button should be enabled on desktop"
    );

    // Click Web on the left list and inspect the VERY SAME frame (no extra idle_frame).
    let web_pos = h.find_text_last("Web").expect("Web output item");
    let _ = click_for_requests(&mut h, web_pos);
    assert_eq!(h.editor.ui.publish.destination, PublishDestination::Web);
    let web_publish_btn = h
        .last_widgets
        .iter()
        .rev()
        .find(|w| w.role == Role::Button && w.label.as_deref() == Some("Publish"))
        .expect("Footer Publish button on Web");
    assert!(
        web_publish_btn.disabled,
        "Footer Publish button must reflect Web (disabled when player unavailable) on the exact click frame"
    );
}

#[test]
fn publish_for_review_dispatches_review_package() {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    h.editor.set_publish_available(true);
    h.editor.open_publish_dialog();
    h.idle_frame();
    let item = h
        .find_text_last(crate::publish::PublishDestination::Review.label())
        .expect("For review");
    h.click_at(item);
    h.idle_frame();
    let button = h.find_text_last("Publish").expect("button");
    assert!(
        click_for_requests(&mut h, button)
            .iter()
            .any(|request| matches!(
                request,
                EditorRequest::Publish {
                    standard: PublishStandard::Review,
                    ..
                }
            ))
    );
}

#[test]
fn m105_b1_publish_window_shows_the_refusal_to_overwrite_the_course() {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    h.editor.set_publish_available(true);
    h.editor.open_publish_dialog();
    h.idle_frame();
    h.editor
        .set_publish_failure("That destination is the course file itself. Choose another file.");
    h.idle_frame();
    assert!(
        h.find_text("That destination is the course file itself. Choose another file.")
            .is_some(),
        "the Publish window must show why publishing refused the destination"
    );
}

#[test]
fn hunt0190_b_review_then_web_destination_selects_web_package() {
    use crate::publish::PublishDestination;
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 1200.0));
    h.editor.set_publish_available(true);
    h.editor.open_publish_dialog();
    h.idle_frame();
    let review = h
        .find_text_last(PublishDestination::Review.label())
        .expect("For review item");
    h.click_at(review);
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.standard, PublishStandard::Review);
    let web = h
        .find_text_last(PublishDestination::Web.label())
        .expect("Web item");
    h.click_at(web);
    h.idle_frame();
    let button = h.find_text_last("Publish").expect("Publish button");
    let requests = click_for_requests(&mut h, button);
    assert!(
        requests.iter().any(|request| matches!(
            request,
            EditorRequest::Publish {
                standard: PublishStandard::Web,
                ..
            }
        )),
        "after choosing For review then Web, Publish must build a Web package; destination={:?} standard={:?} requests={requests:?}",
        h.editor.ui.publish.destination,
        h.editor.ui.publish.standard
    );
}
