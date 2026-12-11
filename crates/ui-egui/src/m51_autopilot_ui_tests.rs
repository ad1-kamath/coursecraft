//! Headless UI tests for the Publish dialog "Test course" (Course Autopilot) flow.

use std::time::{Duration, Instant};

use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn hello_course() -> Course {
    let json = include_str!("../../../examples/hello-course/course.json");
    Course::from_json(json).expect("valid hello-course")
}

fn stuck_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m51-s8-stuck",
        "title": "Stuck Course",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_nav": false },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-stuck",
                        "title": "Dead End Slide",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "txt-1",
                                "name": "Note",
                                "kind": { "type": "text", "text": "No triggers here" },
                                "frame": { "x": 100, "y": 100, "w": 400, "h": 60 }
                            }
                        ],
                        "triggers": []
                    },
                    {
                        "id": "s-res",
                        "title": "Results",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": [
                            {
                                "when": { "event": "timeline_starts" },
                                "action": { "action": "submit_results" }
                            }
                        ]
                    }
                ]
            }
        ],
        "quiz": { "passing_percent": 80 }
    }"##;
    Course::from_json(json).expect("valid stuck course")
}

fn manual_test_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m51-s8-manual",
        "title": "Manual Test Course",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-1",
                        "title": "Slide 1",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "btn-next",
                                "name": "Next",
                                "kind": { "type": "button", "label": "Next" },
                                "frame": { "x": 100, "y": 100, "w": 200, "h": 60 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn-next" },
                                "action": { "action": "run_javascript", "code": "console.log('hi')" }
                            },
                            {
                                "when": { "event": "click", "object": "btn-next" },
                                "action": { "action": "jump_to_slide", "target": { "id": "s-2" } }
                            }
                        ]
                    },
                    {
                        "id": "s-2",
                        "title": "End",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": []
                    }
                ]
            }
        ]
    }"##;
    Course::from_json(json).expect("valid manual test course")
}

fn invalid_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m51-s8-invalid",
        "title": "Invalid Course",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-1",
                        "title": "Broken",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": [
                            {
                                "when": { "event": "timeline_starts" },
                                "action": { "action": "jump_to_slide", "target": { "id": "missing-slide" } }
                            }
                        ]
                    }
                ]
            }
        ]
    }"##;
    Course::from_json(json).expect("parses with validation error")
}

fn wait_for_autopilot(h: &mut TestHarness) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.editor.ui.publish.autopilot_running && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
        h.idle_frame();
    }
    assert!(
        !h.editor.ui.publish.autopilot_running,
        "Course Autopilot did not finish within 5 seconds"
    );
    h.idle_frame();
}

#[test]
fn m51_s8_test_course_button_runs_and_shows_pass_fail_resume() {
    let mut h = TestHarness::new_with_size(hello_course(), (1280.0, 1400.0));
    h.editor.open_publish_dialog();
    h.idle_frame();

    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);

    assert!(
        h.find_text_containing("Pass works").is_some(),
        "expected 'Pass works' in Publish dialog"
    );
    assert!(
        h.find_text_containing("Fail works").is_some(),
        "expected 'Fail works' in Publish dialog"
    );
    assert!(
        h.find_text_containing("Resume").is_some(),
        "expected 'Resume' in Publish dialog"
    );
}

#[test]
fn m51_s8_stuck_course_shows_stuck_slide_link_and_navigates() {
    let mut h = TestHarness::new_with_size(stuck_course(), (1280.0, 1400.0));
    h.editor.selection.slide = "s-res".to_owned();
    h.editor.open_publish_dialog();
    h.idle_frame();

    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);

    let stuck_btn = h
        .find_text_containing("Go to slide \"Dead End Slide\"")
        .expect("stuck slide navigation button should be painted");
    h.click_at(stuck_btn);
    h.idle_frame();

    assert_eq!(
        h.editor.selection.slide, "s-stuck",
        "clicking stuck slide link should navigate editor selection to s-stuck"
    );
}

#[test]
fn m51_s8_manual_test_items_shown_without_failing() {
    let mut h = TestHarness::new_with_size(manual_test_course(), (1280.0, 1400.0));
    h.editor.open_publish_dialog();
    h.idle_frame();

    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);

    assert!(
        h.find_text_containing("needs a manual test").is_some(),
        "expected 'needs a manual test' note in Publish dialog"
    );
    let report = h
        .editor
        .ui
        .publish
        .autopilot_report
        .as_ref()
        .expect("autopilot report present");
    assert!(
        report.passed,
        "manual test notes should not fail the report"
    );
}

#[test]
fn m51_s8_test_course_disabled_when_validation_errors_exist() {
    let mut h = TestHarness::new_with_size(invalid_course(), (1280.0, 1400.0));
    h.editor.open_publish_dialog();
    h.idle_frame();

    assert!(
        h.editor.ui.validation_errors > 0,
        "invalid course must have validation errors"
    );
    let btn = h
        .find_text_last("Test course")
        .expect("Test course button should be painted even when disabled");
    let tip = h
        .probe_tooltip(btn)
        .expect("disabled Test course button should have hover reason");
    assert!(
        tip.contains("Fix validation problems before testing"),
        "unexpected disabled tooltip: {tip}"
    );
    h.click_at(btn);
    h.idle_frame();

    assert!(
        !h.editor.ui.publish.autopilot_running && h.editor.ui.publish.autopilot_report.is_none(),
        "clicking disabled Test course button must not start Autopilot"
    );
}

#[test]
fn m51_s8_stuck_slide_buttons_deduplicated_and_exit_story_view() {
    let mut h = TestHarness::new_with_size(stuck_course(), (1280.0, 1400.0));
    h.editor.selection.slide = "s-res".to_owned();
    h.editor.ui.story_view = true;
    h.editor.open_publish_dialog();
    h.idle_frame();

    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);

    let report = h
        .editor
        .ui
        .publish
        .autopilot_report
        .as_ref()
        .expect("autopilot report present");
    assert!(
        report.stuck_slides.len() >= 2,
        "expected multiple learners stuck on the dead-end slide"
    );
    let stuck_label = format!(
        "Go to slide \"{}\" — {}",
        report.stuck_slides[0].slide_title, report.stuck_slides[0].reason
    );
    let matches = h.find_texts(&stuck_label);
    assert_eq!(
        matches.len(),
        1,
        "duplicate stuck-slide buttons should be collapsed to one"
    );

    h.click_at(matches[0]);
    h.idle_frame();
    assert_eq!(h.editor.selection.slide, "s-stuck");
    assert!(
        !h.editor.ui.story_view,
        "clicking stuck slide link should leave Course Map view"
    );
}

#[test]
fn m51_s8_switching_standard_or_editing_clears_stale_report() {
    let mut h = TestHarness::new_with_size(hello_course(), (1280.0, 1400.0));
    h.editor.open_publish_dialog();
    h.idle_frame();

    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);
    assert!(h.editor.ui.publish.autopilot_report.is_some());

    // Switching from SCORM 1.2 to Web must clear the stale report immediately,
    // even though both map to Scorm12 in LmsTestStandard::from_publish_stem.
    let web_radio = h
        .find_text_last("Web")
        .expect("Web output item should be visible");
    h.click_at(web_radio);
    assert!(
        h.editor.ui.publish.autopilot_report.is_none(),
        "switching Publish standard to Web must clear stale Autopilot report"
    );

    // Run again and verify editing the course clears the stale report.
    let btn = h
        .find_text("Test course")
        .expect("Test course button should be visible");
    h.click_at(btn);
    wait_for_autopilot(&mut h);
    assert!(h.editor.ui.publish.autopilot_report.is_some());

    let rev_before = h.editor.session.revision;
    h.editor.run(
        "course.set_title",
        serde_json::json!({ "title": "Updated title" }),
    );
    assert_ne!(
        h.editor.session.revision, rev_before,
        "course.set_title must bump session revision"
    );
    h.idle_frame();
    assert!(
        h.editor.ui.publish.autopilot_report.is_none(),
        "editing the course must clear stale Autopilot report"
    );
}
