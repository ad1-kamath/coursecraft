//! M95 T4: Group triggers by event in the Triggers panel.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn course_with_shared_events() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t4",
        "title": "M95 T4",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Button 1",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Button 1" }
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        },
                        {
                            "id": "btn2",
                            "name": "Button 2",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Button 2" }
                            },
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "btn1" },
                            "action": { "action": "pause_timeline" }
                        },
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "change_state", "object": "btn2", "state": "Normal" }
                        },
                        {
                            "when": { "event": "click", "object": "btn1" },
                            "action": { "action": "resume_timeline" }
                        },
                        {
                            "when": { "event": "click", "object": "btn2" },
                            "action": { "action": "change_state", "object": "btn1", "state": "Hidden" }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    }))
    .expect("course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course_with_shared_events(), (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn m95_t4_group_by_event_puts_shared_events_under_one_header() {
    let mut h = harness();
    let cb = h
        .find_text("Group by event")
        .expect("Group by event checkbox");
    h.click_at(cb);
    h.idle_frame();
    h.idle_frame();

    assert!(h.editor.ui.triggers.group_by_event);
    assert_eq!(
        h.editor.ui.triggers.last_event_headers,
        vec![
            "When the user clicks Button 1",
            "When the timeline starts",
            "When the user clicks Button 2",
        ]
    );
    // Both btn1 click triggers (indices 0 and 2) are grouped under the first header,
    // preserving their relative order, followed by index 1 and index 3.
    assert_eq!(h.editor.ui.triggers.last_display_order, vec![0, 2, 1, 3]);
    assert!(h.find_text("When the user clicks Button 1").is_some());
}

#[test]
fn m95_t4_group_by_event_is_mutually_exclusive_with_group_by_object() {
    let mut h = harness();

    let by_event = h
        .find_text("Group by event")
        .expect("Group by event checkbox");
    h.click_at(by_event);
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_event);
    assert!(!h.editor.ui.triggers.group_by_object);

    let by_object = h
        .find_text("Group by object")
        .expect("Group by object checkbox");
    h.click_at(by_object);
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_object);
    assert!(!h.editor.ui.triggers.group_by_event);
    assert!(h.editor.ui.triggers.last_event_headers.is_empty());

    let by_event = h
        .find_text("Group by event")
        .expect("Group by event checkbox");
    h.click_at(by_event);
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_event);
    assert!(!h.editor.ui.triggers.group_by_object);
}

#[test]
fn m95_t4_group_by_event_keeps_run_order_and_course_unchanged() {
    let mut h = harness();
    let rev_before = h.editor.session.revision;
    let triggers_before = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .triggers
        .clone();
    let json_before = h
        .editor
        .session
        .course
        .to_json()
        .expect("course to_json before");

    let cb = h
        .find_text("Group by event")
        .expect("Group by event checkbox");
    h.click_at(cb);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        h.editor.session.course.slide("s1").expect("s1").triggers,
        triggers_before
    );
    let json_after = h
        .editor
        .session
        .course
        .to_json()
        .expect("course to_json after");
    assert_eq!(json_after, json_before);
}

#[test]
fn m95_t4_group_by_event_remembered_across_slide_switches() {
    let mut h = harness();
    let cb = h
        .find_text("Group by event")
        .expect("Group by event checkbox");
    h.click_at(cb);
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_event);

    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_event);
    assert!(h.editor.ui.triggers.last_event_headers.is_empty());

    h.editor.selection.slide = "s1".into();
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.triggers.group_by_event);
    assert_eq!(h.editor.ui.triggers.last_event_headers.len(), 3);
}
