//! Headless UI tests for Logic Guard warnings and one-click fixes in Check Course and Publish.

use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Course};
use serde_json::json;

fn course_with_trigger_after_jump() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m51-lg-jump",
        "title": "Jump Order Course",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "Done", "value": false }
        ],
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
                                "id": "btn-1",
                                "name": "Next",
                                "kind": { "type": "button", "label": "Next" },
                                "frame": { "x": 100, "y": 100, "w": 160, "h": 48 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn-1" },
                                "action": { "action": "jump_to_slide", "target": { "id": "s-2" } }
                            },
                            {
                                "when": { "event": "click", "object": "btn-1" },
                                "action": { "action": "set_variable", "variable": "Done", "value": true }
                            }
                        ]
                    },
                    {
                        "id": "s-2",
                        "title": "Slide 2",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": [
                            {
                                "when": { "event": "timeline_starts" },
                                "action": { "action": "complete_course", "status": "completed" }
                            }
                        ]
                    }
                ]
            }
        ]
    }"##;
    serde_json::from_str(json).expect("valid test course")
}

fn course_with_hiding_layer() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m51-lg-layer",
        "title": "Layer Hide Course",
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
                                "id": "btn-1",
                                "name": "Show Both",
                                "kind": { "type": "button", "label": "Show Both" },
                                "frame": { "x": 100, "y": 100, "w": 160, "h": 48 }
                            }
                        ],
                        "layers": [
                            {
                                "id": "lay-1",
                                "name": "First Layer",
                                "hide_other_layers": false,
                                "objects": [],
                                "triggers": []
                            },
                            {
                                "id": "lay-2",
                                "name": "Second Layer",
                                "hide_other_layers": true,
                                "objects": [],
                                "triggers": []
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn-1" },
                                "action": { "action": "show_layer", "layer": "lay-1" }
                            },
                            {
                                "when": { "event": "click", "object": "btn-1" },
                                "action": { "action": "show_layer", "layer": "lay-2" }
                            },
                            {
                                "when": { "event": "timeline_starts" },
                                "action": { "action": "complete_course", "status": "completed" }
                            }
                        ]
                    }
                ]
            }
        ]
    }"##;
    serde_json::from_str(json).expect("valid test course")
}

#[test]
fn m51_s4_check_course_move_before_jump_fix_is_single_undo() {
    let mut h = TestHarness::new(course_with_trigger_after_jump());
    h.editor.refresh_validate_only();
    h.editor.ui.show_validation_window = true;
    h.idle_frame();

    assert!(
        h.find_text_containing("earlier trigger on the same event leaves the slide")
            .is_some(),
        "expected Logic Guard jump-order warning in Check course"
    );
    let fix_pos = h
        .find_text("Move before the jump")
        .expect("expected 'Move before the jump' button");
    h.click_at(fix_pos);
    h.idle_frame();

    let slide = &h.editor.session.course.scenes[0].slides[0];
    assert!(
        matches!(slide.triggers[0].action, Action::SetVariable { .. }),
        "expected SetVariable to move before JumpToSlide, got: {:?}",
        slide.triggers
    );
    assert!(
        matches!(slide.triggers[1].action, Action::JumpToSlide { .. }),
        "expected JumpToSlide to be second, got: {:?}",
        slide.triggers
    );
    assert_eq!(
        h.editor.ui.validation_warnings, 0,
        "expected Logic Guard warning to clear after fix, remaining: {:?}",
        h.editor.ui.validation_issues
    );

    assert!(
        h.editor.run("edit.undo", json!({})).is_some(),
        "expected single undo to succeed"
    );
    let slide = &h.editor.session.course.scenes[0].slides[0];
    assert!(
        matches!(slide.triggers[0].action, Action::JumpToSlide { .. }),
        "expected JumpToSlide restored first after single undo"
    );
    assert!(
        matches!(slide.triggers[1].action, Action::SetVariable { .. }),
        "expected SetVariable restored second after single undo"
    );
}

#[test]
fn m51_s4_check_course_keep_other_layers_fix_is_single_undo() {
    let mut h = TestHarness::new(course_with_hiding_layer());
    h.editor.refresh_validate_only();
    h.editor.ui.show_validation_window = true;
    h.idle_frame();

    assert!(
        h.find_text_containing("hides layer").is_some(),
        "expected Logic Guard layer-hiding warning in Check course"
    );
    let fix_pos = h
        .find_text("Keep other layers visible")
        .expect("expected 'Keep other layers visible' button");
    h.click_at(fix_pos);
    h.idle_frame();

    assert!(
        !h.editor.session.course.scenes[0].slides[0].layers[1].hide_other_layers,
        "expected hide_other_layers to become false"
    );
    assert_eq!(
        h.editor.ui.validation_warnings, 0,
        "expected Logic Guard warning to clear after fix, remaining: {:?}",
        h.editor.ui.validation_issues
    );

    assert!(
        h.editor.run("edit.undo", json!({})).is_some(),
        "expected single undo to succeed"
    );
    assert!(
        h.editor.session.course.scenes[0].slides[0].layers[1].hide_other_layers,
        "expected single undo to restore hide_other_layers = true"
    );
}

#[test]
fn m51_s4_publish_preflight_shows_logic_guard_warnings_and_opens_check_course() {
    let mut h = TestHarness::new(course_with_trigger_after_jump());
    h.editor.refresh_validate_only();
    h.editor.ui.publish.open = true;
    h.idle_frame();

    assert!(
        h.find_text_containing("warning. You can still publish.")
            .is_some()
            || h.find_text_containing("warnings. You can still publish.")
                .is_some(),
        "expected warning summary in Publish pre-flight"
    );
    let show_btn = h
        .find_text("Show warnings")
        .expect("expected 'Show warnings' button in Publish pre-flight");
    // The messages are listed under the choices, so scroll down to them.
    let over = h.find_text("LMS standard").expect("the options pane");
    for _ in 0..12 {
        h.scroll_over(over, -200.0);
    }
    assert!(
        h.find_text_containing("earlier trigger on the same event leaves the slide")
            .is_some(),
        "expected Logic Guard warning message in Publish pre-flight"
    );
    for _ in 0..12 {
        h.scroll_over(over, 200.0);
    }
    h.click_at(show_btn);
    h.idle_frame();

    assert!(
        h.editor.ui.show_validation_window,
        "expected clicking 'Show warnings' to open Check course"
    );
}
