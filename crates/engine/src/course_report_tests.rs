use coursecraft_course::Course;
use serde_json::json;

use crate::autopilot::{AutopilotOptions, prove_course};
use crate::course_report::{Bucket, ReportView, Source, TestCourseRun, course_report};
use crate::pretend_lms::LmsTestStandard;

fn hello_course() -> Course {
    let raw = include_str!("../../../examples/hello-course/course.json");
    serde_json::from_str(raw).expect("parse hello-course")
}

/// A dead-end first slide (Next disabled, no player nav) and an image without
/// alt text.
fn stuck_course() -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "stuck-course",
        "title": "Stuck *Course*",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_nav": false },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                {
                    "id": "s1",
                    "title": "Dead End Slide",
                    "objects": [{
                        "id": "btn-blocked",
                        "kind": { "type": "button", "label": "Next" },
                        "frame": { "x": 80, "y": 80, "w": 160, "h": 48 },
                        "states": [{ "name": "disabled", "fill": "#B0B0B0" }],
                        "initial_state": "disabled"
                    }],
                    "triggers": [{
                        "action": { "action": "jump_to_slide", "target": "next" },
                        "when": { "event": "click", "object": "btn-blocked" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Results",
                    "objects": [{
                        "id": "pic",
                        "name": "Team photo",
                        "kind": { "type": "image", "src": "media/team.png" },
                        "frame": { "x": 0, "y": 0, "w": 200, "h": 200 }
                    }]
                }
            ]
        }]
    }))
    .expect("parse stuck course")
}

#[test]
fn report_without_test_course_lists_static_checks_only() {
    let course = hello_course();
    let report = course_report(&course, LmsTestStandard::Scorm12, None);
    assert_eq!(report.test_course, TestCourseRun::NotRun);
    assert!(report.checks.iter().all(|c| c.source != Source::TestCourse));
    let sources: Vec<Source> = report.checks.iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        [
            Source::Validation,
            Source::LogicGuard,
            Source::Accessibility
        ]
    );
    assert_eq!(
        report.counts.nothing_to_do,
        report.checks.iter().filter(|c| c.findings == 0).count()
    );
}

#[test]
fn clean_course_with_test_course_is_ready_to_publish() {
    let course = hello_course();
    let test = prove_course(&course, AutopilotOptions::default()).expect("prove");
    let report = course_report(&course, LmsTestStandard::Scorm12, Some(&test));
    assert!(
        report.ready_to_publish(),
        "{}",
        report.to_markdown(ReportView::ByIssue)
    );
    assert!(matches!(
        report.test_course,
        TestCourseRun::Ran { passed: true, .. }
    ));
    assert!(
        report
            .checks
            .iter()
            .filter(|c| c.source == Source::TestCourse)
            .all(|c| c.bucket == Bucket::NothingToDo)
    );
}

#[test]
fn stuck_slide_and_missing_alt_text_land_in_fix_before_publishing() {
    let course = stuck_course();
    let test = prove_course(&course, AutopilotOptions::default()).expect("prove");
    let report = course_report(&course, LmsTestStandard::Scorm12, Some(&test));
    assert!(!report.ready_to_publish());

    let stuck = report
        .findings
        .iter()
        .find(|f| f.check == "stuck")
        .expect("stuck finding");
    assert_eq!(stuck.bucket, Bucket::FixBeforePublishing);
    assert_eq!(stuck.source, Source::TestCourse);
    let slide = stuck.slide.as_ref().expect("stuck slide");
    assert_eq!((slide.id.as_str(), slide.number), ("s1", 1));
    assert_eq!(stuck.location, "Slide 1 (Dead End Slide)");

    let alt = report
        .findings
        .iter()
        .find(|f| f.check == "alt-text")
        .expect("alt-text finding");
    assert_eq!(alt.source, Source::Accessibility);
    assert_eq!(alt.location, "Slide 2 (Results) › Team photo");
    assert_eq!(alt.object.as_deref(), Some("pic"));

    // Sorted: bucket first, then slide order.
    let order: Vec<(Bucket, usize)> = report
        .findings
        .iter()
        .map(|f| (f.bucket, f.slide.as_ref().map_or(0, |s| s.number)))
        .collect();
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(order, sorted);
    assert_eq!(
        report.counts.fix_before_publishing,
        report
            .findings
            .iter()
            .filter(|f| f.bucket == Bucket::FixBeforePublishing)
            .count()
    );
}

#[test]
fn markdown_has_buckets_and_both_views_escape_course_text() {
    let course = stuck_course();
    let test = prove_course(&course, AutopilotOptions::default()).expect("prove");
    let report = course_report(&course, LmsTestStandard::Scorm2004, Some(&test));

    let by_issue = report.to_markdown(ReportView::ByIssue);
    assert!(by_issue.starts_with("# Course report: Stuck \\*Course\\*\n"));
    assert!(by_issue.contains("Checked for: SCORM 2004"));
    assert!(by_issue.contains("## Fix before publishing ("));
    assert!(by_issue.contains("## Check in Preview ("));
    assert!(by_issue.contains("## Nothing to do ("));
    assert!(by_issue.contains("**Slide 1 (Dead End Slide)**"));

    let by_slide = report.to_markdown(ReportView::BySlide);
    let s1 = by_slide
        .find("## Slide 1 (Dead End Slide)")
        .expect("slide 1 group");
    let s2 = by_slide
        .find("## Slide 2 (Results)")
        .expect("slide 2 group");
    assert!(s1 < s2);
    assert!(by_slide.contains("- Fix before publishing: **Slide 2 (Results) › Team photo**"));
}

#[test]
fn json_uses_snake_case_buckets_and_sources() {
    let course = stuck_course();
    let report = course_report(&course, LmsTestStandard::Xapi, None);
    let value = serde_json::to_value(&report).expect("json");
    assert_eq!(value["target"], "xapi");
    assert_eq!(value["test_course"]["status"], "not_run");
    let first = &value["findings"][0];
    assert_eq!(first["bucket"], "fix_before_publishing");
    assert!(value["counts"]["nothing_to_do"].is_u64());
}

#[test]
fn logic_guard_warnings_are_separated_from_validation() {
    let mut course = hello_course();
    // A trigger after a jump on the same event never runs: Logic Guard flags it.
    let slide = course
        .scenes
        .first_mut()
        .and_then(|s| s.slides.first_mut())
        .expect("first slide");
    let jump: coursecraft_course::Trigger = serde_json::from_value(json!({
        "action": { "action": "jump_to_slide", "target": "next" },
        "when": { "event": "timeline_ends" }
    }))
    .expect("trigger");
    let after: coursecraft_course::Trigger = serde_json::from_value(json!({
        "action": { "action": "jump_to_slide", "target": "previous" },
        "when": { "event": "timeline_ends" }
    }))
    .expect("trigger");
    slide.triggers.push(jump);
    slide.triggers.push(after);

    let report = course_report(&course, LmsTestStandard::Scorm12, None);
    let guard: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.source == Source::LogicGuard)
        .collect();
    assert!(!guard.is_empty(), "{:?}", report.findings);
    assert!(guard.iter().all(|f| f.bucket == Bucket::CheckInPreview));
    assert!(guard.iter().any(|f| f.fix.is_some()));
    assert!(
        report
            .findings
            .iter()
            .filter(|f| f.source == Source::Validation)
            .all(|f| !guard
                .iter()
                .any(|g| g.message == f.message && g.path == f.path))
    );
}
