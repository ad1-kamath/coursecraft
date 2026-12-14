//! Tests for Logic Guard warnings and fix suggestions (M51 Step s3).

use crate::{Course, Issue, LogicFix, Severity, suggest_logic_fix};

fn parse_course(val: serde_json::Value) -> Course {
    serde_json::from_value(val).expect("valid test course JSON")
}

fn warnings(course: &Course) -> Vec<Issue> {
    course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .collect()
}

fn two_slide_base(s1_triggers: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "id": "c-lg",
        "title": "Logic Guard Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [
                        {
                            "id": "btn1",
                            "kind": { "type": "button", "label": "Go" },
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                        }
                    ],
                    "triggers": s1_triggers
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "objects": [],
                    "triggers": [
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "complete_course", "status": "completed" }
                        }
                    ]
                }
            ]
        }]
    })
}

#[test]
fn m51_s3_after_jump_positive() {
    let course = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ])));
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/triggers/1");
    assert!(
        warns[0]
            .message
            .contains("earlier trigger on the same event leaves the slide"),
        "unexpected message: {}",
        warns[0].message
    );
    assert_eq!(
        suggest_logic_fix(&course, &warns[0].path, &warns[0].message),
        Some(LogicFix::MoveTriggerBefore {
            slide: "s1".to_owned(),
            layer: None,
            from: 1,
            to: 0,
        })
    );
}

#[test]
fn m51_s3_after_jump_negative() {
    // Conditional jump before another trigger, or Next on the last slide, does not warn.
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "object_state": { "object": "btn1", "state": "selected", "is": true } },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ]));
    val["scenes"][0]["slides"][1]["triggers"] = serde_json::json!([
        {
            "when": { "event": "timeline_starts" },
            "action": { "action": "complete_course", "status": "completed" }
        },
        {
            "when": { "event": "timeline_ends" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "timeline_ends" },
            "action": { "action": "pause_timeline" }
        }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_unshown_layer_positive() {
    let mut val = two_slide_base(serde_json::json!([]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        { "id": "ly1", "name": "Secret Layer", "objects": [] }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/layers/0");
    assert!(warns[0].message.contains("Secret Layer"));
    assert!(warns[0].message.contains("never shown"));
}

#[test]
fn m51_s3_unshown_layer_negative() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly1" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        { "id": "ly1", "name": "Shown Layer", "objects": [] }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_modal_layer_trap_positive() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly1" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        {
            "id": "ly1",
            "name": "Modal Trap",
            "prevent_base_clicks": true,
            "objects": []
        }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/layers/0");
    assert!(warns[0].message.contains("blocks clicks on the slide"));
    assert_eq!(
        suggest_logic_fix(&course, &warns[0].path, &warns[0].message),
        Some(LogicFix::AllowBaseClicks {
            slide: "s1".to_owned(),
            layer: "ly1".to_owned(),
        })
    );
}

#[test]
fn m51_s3_modal_layer_trap_negative() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly1" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        {
            "id": "ly1",
            "name": "Modal Escapable",
            "prevent_base_clicks": true,
            "objects": [
                {
                    "id": "close-btn",
                    "kind": { "type": "button", "label": "Close" },
                    "frame": { "x": 10, "y": 10, "w": 80, "h": 30 }
                }
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "close-btn" },
                    "action": { "action": "hide_layer" }
                }
            ]
        }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_unchanged_variable_positive() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Unlocked", "op": "eq", "value": true } },
            "action": { "action": "jump_to_slide", "target": "next" }
        }
    ]));
    val["variables"] = serde_json::json!([
        { "name": "Unlocked", "value": false }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/triggers/0");
    assert!(
        warns[0]
            .message
            .contains("nothing in the course changes it")
    );
}

#[test]
fn m51_s3_unchanged_variable_negative() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "timeline_starts" },
            "action": { "action": "set_variable", "variable": "Unlocked", "op": "assign", "value": true }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Unlocked", "op": "eq", "value": true } },
            "action": { "action": "jump_to_slide", "target": "next" }
        }
    ]));
    val["variables"] = serde_json::json!([
        { "name": "Unlocked", "value": false }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_unchanged_variable_softened_with_js() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "timeline_starts" },
            "action": { "action": "run_javascript", "code": "setVar('Unlocked', true);" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Unlocked", "op": "eq", "value": true } },
            "action": { "action": "jump_to_slide", "target": "next" }
        }
    ]));
    val["variables"] = serde_json::json!([
        { "name": "Unlocked", "value": false }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    let lg_warns: Vec<_> = warns
        .iter()
        .filter(|i| i.path == "/scenes/0/slides/0/triggers/1")
        .collect();
    assert_eq!(lg_warns.len(), 1, "expected 1 warning: {warns:?}");
    assert!(lg_warns[0].message.contains("JavaScript may change it"));
}

#[test]
fn m51_s3_missing_jump_and_lightbox_reused_without_duplicate() {
    // Missing slide jump, missing scene jump, empty scene jump, and missing lightbox
    // are caught by validate.rs without duplicate warnings from Logic Guard.
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": { "id": "missing-slide" } }
        },
        {
            "when": { "event": "timeline_ends" },
            "action": { "action": "jump_to_slide", "target": { "scene": "missing-scene" } }
        },
        {
            "when": { "event": "hover_start", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": { "scene": "empty-scene" } }
        },
        {
            "when": { "event": "timeline_starts" },
            "action": { "action": "lightbox_slide", "slide": "missing-lb" }
        }
    ]));
    val["scenes"]
        .as_array_mut()
        .expect("scenes")
        .push(serde_json::json!({
            "id": "empty-scene",
            "title": "Empty",
            "slides": []
        }));
    let bad = parse_course(val);
    let issues = bad.validate();
    let missing_errors: Vec<_> = issues
        .iter()
        .filter(|i| i.message.contains("does not exist"))
        .collect();
    assert_eq!(
        missing_errors.len(),
        3,
        "expected 3 errors (missing slide, missing scene, missing lightbox): {missing_errors:?}"
    );
    assert!(missing_errors.iter().all(|i| i.severity == Severity::Error));

    let empty_scene_warns: Vec<_> = issues
        .iter()
        .filter(|i| i.message.contains("has no slides"))
        .collect();
    assert_eq!(
        empty_scene_warns.len(),
        1,
        "expected 1 warning for empty scene jump: {empty_scene_warns:?}"
    );
    assert_eq!(empty_scene_warns[0].severity, Severity::Warning);

    // Valid jump, scene jump, and lightbox produce zero issues.
    let good = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "lightbox_slide", "slide": "s2" }
        },
        {
            "when": { "event": "hover_start", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": { "scene": "sc1" } }
        }
    ])));
    assert!(good.validate().is_empty());
}

#[test]
fn m51_s3_unreachable_slide_positive() {
    let mut val = two_slide_base(serde_json::json!([]));
    val["scenes"][0]["slides"][0]["player"] = serde_json::json!({ "show_nav": false });
    let course = parse_course(val);
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/1");
    assert!(warns[0].message.contains("cannot be reached"));
}

#[test]
fn m51_s3_unreachable_slide_negative() {
    let course = parse_course(two_slide_base(serde_json::json!([])));
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_double_show_layer_positive() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly1" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly2" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        { "id": "ly1", "name": "Layer One", "objects": [] },
        { "id": "ly2", "name": "Layer Two", "hide_other_layers": true, "objects": [] }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/triggers/1");
    assert!(warns[0].message.contains("hides layer \"Layer One\""));
    assert_eq!(
        suggest_logic_fix(&course, &warns[0].path, &warns[0].message),
        Some(LogicFix::KeepOtherLayersVisible {
            slide: "s1".to_owned(),
            layer: "ly2".to_owned(),
        })
    );
}

#[test]
fn m51_s3_double_show_layer_negative_mutually_exclusive_conditions() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Quiz.ScorePercent", "op": "ge", "value": 80 } },
            "action": { "action": "show_layer", "layer": "ly_pass" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Quiz.ScorePercent", "op": "lt", "value": 80 } },
            "action": { "action": "show_layer", "layer": "ly_fail" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        { "id": "ly_pass", "name": "Passed", "hide_other_layers": true, "objects": [] },
        { "id": "ly_fail", "name": "Failed", "hide_other_layers": true, "objects": [] }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_key_taken_by_control_positive() {
    let course = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "key_pressed", "key": "space", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ])));
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/triggers/0");
    assert!(
        warns[0]
            .message
            .contains("handled by focused control \"btn1\"")
    );
}

#[test]
fn m51_s3_key_taken_by_control_negative() {
    let course = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "key_pressed", "key": "a", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ])));
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_disabled_triggers_ignored() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "disabled": true,
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        },
        {
            "disabled": true,
            "when": { "event": "key_pressed", "key": "enter", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ]));
    val["variables"] = serde_json::json!([
        { "name": "Unused", "value": false }
    ]);
    val["scenes"][0]["slides"][0]["triggers"]
        .as_array_mut()
        .expect("arr")
        .push(serde_json::json!({
            "disabled": true,
            "when": { "event": "click", "object": "btn1" },
            "condition": { "compare": { "variable": "Unused", "op": "eq", "value": true } },
            "action": { "action": "complete_course", "status": "completed" }
        }));
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_first_error_skips_logic_guard_warnings() {
    let course = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ])));
    assert!(!warnings(&course).is_empty());
    assert!(course.first_error().is_none());
    assert!(course.is_playable());
}

#[test]
fn m51_s3_after_jump_case_insensitive_key_event() {
    let course = parse_course(two_slide_base(serde_json::json!([
        {
            "when": { "event": "key_pressed", "key": "Enter" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "key_pressed", "key": "enter" },
            "action": { "action": "complete_course", "status": "completed" }
        }
    ])));
    let warns = warnings(&course);
    assert_eq!(warns.len(), 1, "expected 1 warning: {warns:?}");
    assert_eq!(warns[0].path, "/scenes/0/slides/0/triggers/1");
    assert_eq!(
        suggest_logic_fix(&course, &warns[0].path, &warns[0].message),
        Some(LogicFix::MoveTriggerBefore {
            slide: "s1".to_owned(),
            layer: None,
            from: 1,
            to: 0,
        })
    );
}

#[test]
fn m51_s3_modal_layer_escapable_via_base_trigger_on_layer_button() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "ly1" }
        },
        {
            "when": { "event": "click", "object": "close-btn" },
            "action": { "action": "hide_layer", "layer": "ly1" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        {
            "id": "ly1",
            "name": "Modal With Base Trigger",
            "prevent_base_clicks": true,
            "objects": [
                {
                    "id": "close-btn",
                    "kind": { "type": "button", "label": "Close" },
                    "frame": { "x": 10, "y": 10, "w": 80, "h": 30 }
                }
            ]
        }
    ]);
    let course = parse_course(val);
    let warns = warnings(&course);
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
}

#[test]
fn m51_s3_examples_have_no_false_positives() {
    let clean_examples = [
        (
            "hello-course",
            include_str!("../../../examples/hello-course/course.json"),
        ),
        (
            "healthy-habits",
            include_str!("../../../examples/healthy-habits/course.json"),
        ),
        (
            "showcase",
            include_str!("../../../examples/showcase/course.json"),
        ),
        (
            "safety-basics",
            include_str!("../../../examples/safety-basics/course.json"),
        ),
        (
            "feature-tour",
            include_str!("../../../examples/feature-tour/course.json"),
        ),
        (
            "rich-states",
            include_str!("../../../examples/rich-states/course.json"),
        ),
    ];
    for (name, raw) in clean_examples {
        let course = Course::from_json(raw).expect(name);
        let warns = warnings(&course);
        assert!(warns.is_empty(), "{name} had warnings: {warns:?}");
    }

    let reference = Course::from_json(include_str!(
        "../../../examples/reference-course/course.json"
    ))
    .expect("reference-course");
    let ref_warns = warnings(&reference);
    assert!(
        ref_warns
            .iter()
            .any(|i| i.message.contains("handled by focused control \"btn-key\"")),
        "reference-course should flag btn-key enter trigger: {ref_warns:?}"
    );
    assert!(
        ref_warns
            .iter()
            .any(|i| i.message.contains("Variable \"v_score_bonus\"")
                && i.message.contains("JavaScript may change it")),
        "reference-course should flag unchanged v_score_bonus (softened for JS): {ref_warns:?}"
    );
    assert!(
        !ref_warns
            .iter()
            .any(|i| i.message.contains("cannot be reached")),
        "reference-course should have no unreachable-slide warnings: {ref_warns:?}"
    );
}

#[test]
fn m53_b41_bank_draw_jump_reaches_results_slide() {
    let course = parse_course(serde_json::json!({
        "schema_version": 1,
        "id": "c-lg-bank",
        "title": "Logic Guard Bank",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
        "banks": [{
            "id": "bank1",
            "title": "Bank",
            "slides": [{
                "id": "q1",
                "title": "Q1",
                "objects": [
                    { "id": "btn_next", "kind": { "type": "button", "label": "Next" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "btn_next" },
                    "action": { "action": "jump_to_slide", "target": "next" }
                }]
            }]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                { "id": "draw1", "title": "Draw", "draw": { "bank": "bank1", "count": 1 } },
                { "id": "results", "title": "Results" }
            ]
        }]
    }));
    let warns = warnings(&course);
    assert!(
        !warns
            .iter()
            .any(|i| i.message.contains("cannot be reached")),
        "results slide reached from bank draw must not warn unreachable: {warns:?}"
    );
}

#[test]
fn m53_b41_marker_path_and_state_slide_links_counted_in_map_and_guard() {
    let course = Course::from_json(
        r##"{
        "schema_version": 1,
        "id": "c-lg-modal-links",
        "title": "Logic Guard Modal Links",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "layers": [
                        {
                            "id": "modal_marker",
                            "name": "Modal Marker",
                            "prevent_base_clicks": true,
                            "objects": [{
                                "id": "m1",
                                "frame": { "x": 10, "y": 10, "w": 40, "h": 40 },
                                "kind": {
                                    "type": "marker",
                                    "body": "Go",
                                    "runs": [{ "text": "Go", "link": { "type": "slide", "slide": "s2" } }]
                                }
                            }]
                        },
                        {
                            "id": "modal_path",
                            "name": "Modal Path",
                            "prevent_base_clicks": true,
                            "objects": [{
                                "id": "p1",
                                "frame": { "x": 10, "y": 10, "w": 100, "h": 60 },
                                "kind": {
                                    "type": "path",
                                    "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }, { "x": 100, "y": 60 }],
                                    "closed": true,
                                    "outline": { "color": "#000000", "width": 1 },
                                    "text": {
                                        "text": "Path",
                                        "runs": [{ "text": "Path", "link": { "type": "slide", "slide": "s2" } }]
                                    }
                                }
                            }]
                        },
                        {
                            "id": "modal_state",
                            "name": "Modal State",
                            "prevent_base_clicks": true,
                            "objects": [{
                                "id": "st1",
                                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
                                "kind": { "type": "text", "text": "Base" },
                                "states": [{
                                    "name": "hover",
                                    "extras": [{
                                        "id": "ex1",
                                        "frame": { "x": 0, "y": 0, "w": 50, "h": 20 },
                                        "kind": {
                                            "type": "text",
                                            "text": "Extra",
                                            "runs": [{ "text": "Extra", "link": { "type": "slide", "slide": "s2" } }]
                                        }
                                    }]
                                }]
                            }]
                        }
                    ]
                },
                { "id": "s2", "title": "Slide 2" }
            ]
        }]
    }"##,
    )
    .expect("valid test course JSON");
    let warns = warnings(&course);
    assert!(
        !warns.iter().any(|i| i.message.contains("blocks clicks")),
        "modal layers with Marker/Path/State slide links must be escapable: {warns:?}"
    );
}

#[test]
fn m54_i10_modal_layer_with_zero_duration_is_flagged_as_trap() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "modal" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        {
            "id": "modal",
            "name": "Modal",
            "prevent_base_clicks": true,
            "hide_when_timeline_ends": true,
            "duration_ms": 0
        }
    ]);
    let trapped = parse_course(val.clone());
    let warns = warnings(&trapped);
    assert!(
        warns
            .iter()
            .any(|i| i.path == "/scenes/0/slides/0/layers/0" && i.message.contains("blocks clicks")),
        "0 ms modal layer with hide_when_timeline_ends must warn as trap: {warns:?}"
    );

    val["scenes"][0]["slides"][0]["layers"][0]["duration_ms"] = serde_json::json!(3000);
    let escapable = parse_course(val);
    let warns = warnings(&escapable);
    assert!(
        !warns.iter().any(|i| i.message.contains("blocks clicks")),
        "non-zero duration modal layer with hide_when_timeline_ends should not warn: {warns:?}"
    );
}

#[test]
fn m54_i10_modal_layer_pausing_base_timeline_ignores_base_timeline_escape() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "modal" }
        },
        {
            "when": { "event": "timeline_ends" },
            "action": { "action": "hide_layer", "layer": "modal" }
        }
    ]));
    val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
        {
            "id": "modal",
            "name": "Modal",
            "prevent_base_clicks": true,
            "pause_base_timeline": true
        }
    ]);
    let trapped = parse_course(val.clone());
    let warns = warnings(&trapped);
    assert!(
        warns
            .iter()
            .any(|i| i.path == "/scenes/0/slides/0/layers/0" && i.message.contains("blocks clicks")),
        "modal layer pausing base timeline must not treat base TimelineEnds as escape: {warns:?}"
    );

    val["scenes"][0]["slides"][0]["layers"][0]["pause_base_timeline"] = serde_json::json!(false);
    let escapable = parse_course(val);
    let warns = warnings(&escapable);
    assert!(
        !warns.iter().any(|i| i.message.contains("blocks clicks")),
        "modal layer not pausing base timeline should allow base TimelineEnds escape: {warns:?}"
    );
}

#[test]
fn m54_i10_question_correct_when_reads_are_checked() {
    let mut val = two_slide_base(serde_json::json!([]));
    val["variables"] = serde_json::json!([
        { "name": "Picked", "value": false }
    ]);
    val["scenes"][0]["slides"][0]["question"] = serde_json::json!({
        "kind": "freeform",
        "prompt": "Pick the right state",
        "choices": [],
        "correct_when": {
            "compare": { "variable": "Picked", "op": "eq", "value": true }
        }
    });
    let unread = parse_course(val.clone());
    let warns = warnings(&unread);
    assert!(
        warns
            .iter()
            .any(|i| i.path == "/scenes/0/slides/0/question/correct_when"
                && i.message.contains("Picked")),
        "expected unchanged-variable warning on question/correct_when: {warns:?}"
    );

    val["scenes"][0]["slides"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "Picked", "value": true }
        }
    ]);
    let written = parse_course(val);
    let warns = warnings(&written);
    assert!(
        !warns
            .iter()
            .any(|i| i.path.contains("question/correct_when")),
        "writer should clear unchanged-variable warning on question/correct_when: {warns:?}"
    );
}

#[test]
fn m54_i10_symmetric_objects_intersect_triggers_detected_as_duplicate() {
    let mut val = two_slide_base(serde_json::json!([
        {
            "when": { "event": "objects_intersect", "a": "box1", "b": "box2" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "objects_intersect", "a": "box2", "b": "box1" },
            "action": { "action": "jump_to_slide", "target": "next" }
        }
    ]));
    val["scenes"][0]["slides"][0]["objects"] = serde_json::json!([
        {
            "id": "box1",
            "kind": { "type": "text", "text": "Box 1" },
            "frame": { "x": 10, "y": 10, "w": 50, "h": 50 }
        },
        {
            "id": "box2",
            "kind": { "type": "text", "text": "Box 2" },
            "frame": { "x": 100, "y": 10, "w": 50, "h": 50 }
        }
    ]);
    let intersect_course = parse_course(val.clone());
    let warns = warnings(&intersect_course);
    assert!(
        warns
            .iter()
            .any(|i| i.path == "/scenes/0/slides/0/triggers/1"
                && i.message.contains("earlier trigger on the same event")),
        "symmetric ObjectsIntersect triggers must match EventKey: {warns:?}"
    );

    val["scenes"][0]["slides"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "objects_stop_intersecting", "a": "box1", "b": "box2" },
            "action": { "action": "jump_to_slide", "target": "next" }
        },
        {
            "when": { "event": "objects_stop_intersecting", "a": "box2", "b": "box1" },
            "action": { "action": "jump_to_slide", "target": "next" }
        }
    ]);
    let stop_course = parse_course(val);
    let warns = warnings(&stop_course);
    assert!(
        warns
            .iter()
            .any(|i| i.path == "/scenes/0/slides/0/triggers/1"
                && i.message.contains("earlier trigger on the same event")),
        "symmetric ObjectsStopIntersecting triggers must match EventKey: {warns:?}"
    );
}

fn loop_course(triggers: serde_json::Value) -> Course {
    parse_course(serde_json::json!({
        "schema_version": 1,
        "id": "c-loop",
        "title": "Loop Test",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "a", "value": 0 },
            { "name": "b", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [],
                "triggers": triggers
            }]
        }]
    }))
}

fn on_change(
    var: &str,
    set: &str,
    op: &str,
    condition: Option<serde_json::Value>,
) -> serde_json::Value {
    let mut trigger = serde_json::json!({
        "when": { "event": "variable_changes", "variable": var },
        "action": { "action": "set_variable", "variable": set, "op": op, "value": 1 }
    });
    if let Some(condition) = condition {
        trigger["condition"] = condition;
    }
    trigger
}

fn loop_warnings(course: &Course) -> Vec<Issue> {
    warnings(course)
        .into_iter()
        .filter(|i| i.message.contains("keep running each other"))
        .collect()
}

#[test]
fn m89_t3_a_variable_cycle_without_a_guard_is_warned() {
    let course = loop_course(serde_json::json!([
        on_change("a", "b", "add", None),
        on_change("b", "a", "add", None),
    ]));
    let found = loop_warnings(&course);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].path.starts_with("/scenes/0/slides/0/triggers/"));
    // A trigger that sets the variable it listens to is the shortest cycle.
    let own = loop_course(serde_json::json!([on_change("a", "a", "add", None)]));
    assert_eq!(loop_warnings(&own).len(), 1);
}

#[test]
fn m89_t3_guarded_or_converging_variable_chains_are_not_warned() {
    // A condition is a guard.
    let guard = serde_json::json!({
        "compare": { "variable": "a", "op": "lt", "value": 5 }
    });
    let guarded = loop_course(serde_json::json!([on_change("a", "a", "add", Some(guard))]));
    assert!(loop_warnings(&guarded).is_empty());
    // Assigning a constant settles after one pass.
    let assign = loop_course(serde_json::json!([
        on_change("a", "b", "assign", None),
        on_change("b", "a", "assign", None),
    ]));
    assert!(loop_warnings(&assign).is_empty());
    // A chain with no way back.
    let chain = loop_course(serde_json::json!([on_change("a", "b", "add", None)]));
    assert!(loop_warnings(&chain).is_empty());
}

#[test]
fn m92b_t2_logic_guard_treats_move_to_start_like_move_on_path() {
    let make_modal = |action: serde_json::Value| {
        let mut val = two_slide_base(serde_json::json!([
            {
                "when": { "event": "click", "object": "btn1" },
                "action": { "action": "show_layer", "layer": "ly1" }
            }
        ]));
        val["scenes"][0]["slides"][0]["layers"] = serde_json::json!([
            {
                "id": "ly1",
                "name": "Modal Layer",
                "prevent_base_clicks": true,
                "objects": [
                    {
                        "id": "box1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 20, "y": 20, "w": 80, "h": 40 },
                        "motion_paths": [
                            {
                                "id": "mp1",
                                "points": [{ "x": 0.0, "y": 0.0 }, { "x": 50.0, "y": 0.0 }],
                                "duration_ms": 500
                            }
                        ]
                    },
                    {
                        "id": "layer-btn",
                        "kind": { "type": "button", "label": "Animate" },
                        "frame": { "x": 120, "y": 20, "w": 80, "h": 40 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "layer-btn" },
                        "action": action
                    }
                ]
            }
        ]);
        parse_course(val)
    };

    let move_on_path_warns = warnings(&make_modal(serde_json::json!({
        "action": "move_on_path",
        "object": "box1",
        "path": "mp1"
    })));
    let move_to_start_warns = warnings(&make_modal(serde_json::json!({
        "action": "move_to_start",
        "object": "box1",
        "duration_ms": 500,
        "easing": "ease_out"
    })));

    assert_eq!(move_to_start_warns.len(), move_on_path_warns.len());
    assert!(
        move_to_start_warns
            .iter()
            .any(|w| w.message.contains("Modal Layer") || w.path.contains("/layers/0")),
        "expected modal trap warning, got: {move_to_start_warns:?}"
    );
}
