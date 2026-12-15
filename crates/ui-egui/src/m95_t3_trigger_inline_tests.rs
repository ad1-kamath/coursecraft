//! M95 T3: Inline value editing in the Triggers panel list.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::describe_with_course;
use crate::triggers_inline::extract_inline_spans;
use coursecraft_course::{Action, Course, SlideTarget, Value, ValueSource};
use egui::{Key, Modifiers, Pos2};

fn base_course_json() -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "id": "m95-t3",
        "title": "M95 T3",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "score", "value": 0 },
            { "name": "done", "value": false },
            { "name": "greeting", "value": "hi" }
        ],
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
                            "frame": { "x": 300.0, "y": 100.0, "w": 160.0, "h": 80.0 },
                            "states": [{ "name": "visited" }]
                        },
                        {
                            "id": "aud1",
                            "name": "Clip 1",
                            "kind": { "type": "audio", "src": "clip1.mp3" },
                            "frame": { "x": 100.0, "y": 250.0, "w": 60.0, "h": 60.0 }
                        }
                    ],
                    "layers": [
                        { "id": "lay1", "name": "Feedback A", "objects": [] },
                        { "id": "lay2", "name": "Feedback B", "objects": [] }
                    ],
                    "triggers": []
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    })
}

fn harness_with_triggers(triggers: serde_json::Value) -> TestHarness {
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["triggers"] = triggers;
    let course: Course = serde_json::from_value(json).expect("course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    h
}

fn token_center(h: &TestHarness, trigger_idx: usize, slot_idx: usize) -> Pos2 {
    h.editor
        .ui
        .triggers
        .inline_token_rects
        .get(&(trigger_idx, slot_idx))
        .expect("inline token rect")
        .center()
}

#[test]
fn m95_t3_inline_edit_object_and_state_in_one_undo() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "hidden" }
        }
    ]));

    // Click action object token (slot 0) on row 0.
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.trigger_form.is_none());
    assert!(h.editor.ui.triggers.inline_picker.is_some());

    let pick_b2 = h.find_text_last("Button 2").expect("Button 2 in picker");
    h.click_at(pick_b2);
    assert!(h.editor.ui.triggers.inline_picker.is_none());
    assert!(h.editor.ui.trigger_form.is_none());
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ChangeState {
            object: "btn2".into(),
            state: "hidden".into()
        }
    );

    // Click action state token (slot 1) on row 0 and pick "visited".
    h.click_at(token_center(&h, 0, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    let pick_visited = h.find_text_last("visited").expect("visited in picker");
    h.click_at(pick_visited);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ChangeState {
            object: "btn2".into(),
            state: "visited".into()
        }
    );

    // Undo reverts state change in one step, then object change in one step.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ChangeState {
            object: "btn2".into(),
            state: "hidden".into()
        }
    );

    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ChangeState {
            object: "btn1".into(),
            state: "hidden".into()
        }
    );
}

#[test]
fn m95_t3_inline_edit_layer_and_slide() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "lay1" }
        },
        {
            "when": { "event": "click", "object": "btn2" },
            "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
        }
    ]));

    // Change layer on row 0.
    h.click_at(token_center(&h, 0, 0));
    let pick_lay2 = h
        .find_text_last("Feedback B")
        .expect("Feedback B in picker");
    h.click_at(pick_lay2);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ShowLayer {
            layer: "lay2".into()
        }
    );

    // Change slide on row 1.
    h.click_at(token_center(&h, 1, 0));
    let pick_s2 = h.find_text_last("Slide 2 (s2)").expect("Slide 2 in picker");
    h.click_at(pick_s2);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::JumpToSlide {
            target: SlideTarget::Id("s2".into())
        }
    );

    // Undo reverts slide change, then layer change.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::JumpToSlide {
            target: SlideTarget::Id("s1".into())
        }
    );

    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ShowLayer {
            layer: "lay1".into()
        }
    );
}

#[test]
fn m95_t3_inline_edit_variable_and_value() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "score", "op": "assign", "value": 5 }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "done", "op": "assign", "value": false }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "greeting", "op": "assign", "value": "hi" }
        }
    ]));

    // 1. Number value edit (row 0, slot 1).
    h.click_at(token_center(&h, 0, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    let apply_btn = h.find_text_last("Apply").expect("Apply button");
    // `set_field` types into the input above Apply and presses Enter, submitting the value.
    let input_pos = Pos2::new(apply_btn.x, apply_btn.y - 26.0);
    h.set_field(input_pos, "42");
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::SetVariable {
            variable: "score".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Number(42.0)))
        }
    );

    // 2. Bool value edit (row 1, slot 1).
    h.click_at(token_center(&h, 1, 1));
    let pick_true = h.find_text_last("True").expect("True in bool picker");
    h.click_at(pick_true);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::SetVariable {
            variable: "done".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Bool(true)))
        }
    );

    // 3. Text value edit (row 2, slot 1).
    h.click_at(token_center(&h, 2, 1));
    let apply_btn = h.find_text_last("Apply").expect("Apply button");
    let input_pos = Pos2::new(apply_btn.x, apply_btn.y - 26.0);
    h.set_field(input_pos, "hello");
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[2].action,
        Action::SetVariable {
            variable: "greeting".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Text("hello".into())))
        }
    );

    // 4. Switch variable on row 0 (slot 0) from score (number) to done (bool).
    h.click_at(token_center(&h, 0, 0));
    let pick_done = h.find_text_last("done").expect("done in variable picker");
    h.click_at(pick_done);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::SetVariable {
            variable: "done".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Bool(false)))
        }
    );

    // Undo reverts variable switch in one step.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::SetVariable {
            variable: "score".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Number(42.0)))
        }
    );
}

#[test]
fn m95_t3_invalid_choices_not_offered() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "play_media", "object": "aud1" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "normal" }
        }
    ]));

    // Open media object picker on PlayMedia (row 0, slot 0).
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("Clip 1").is_some());
    // Non-media shapes must NOT be offered in the popup (whether it opened above or below anchor).
    let anchor = h.editor.ui.triggers.inline_picker.as_ref().unwrap().anchor;
    let popup_above = egui::Rect::from_min_max(
        Pos2::new(anchor.min.x - 10.0, (anchor.min.y - 340.0).max(0.0)),
        Pos2::new(anchor.min.x + 360.0, anchor.min.y - 1.0),
    );
    let popup_below = egui::Rect::from_min_max(
        Pos2::new(anchor.min.x - 10.0, anchor.max.y + 1.0),
        Pos2::new(anchor.min.x + 360.0, anchor.max.y + 340.0),
    );
    assert!(h.find_text_in("Button 1", popup_above).is_none());
    assert!(h.find_text_in("Button 1", popup_below).is_none());
    assert!(h.find_text_in("Button 2", popup_above).is_none());
    assert!(h.find_text_in("Button 2", popup_below).is_none());
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Open state picker on ChangeState (row 1, slot 1): built-in states are offered, bogus states are not.
    h.click_at(token_center(&h, 1, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("hidden").is_some());
    assert!(h.find_text_last("nonexistent_state").is_none());
}

#[test]
fn m95_t3_missing_target_shown_as_missing_and_never_crashes() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "deleted_obj" },
            "action": { "action": "show_layer", "layer": "deleted_lay" }
        },
        {
            "when": { "event": "variable_changes", "variable": "deleted_var" },
            "action": { "action": "jump_to_slide", "target": { "id": "deleted_slide" } }
        }
    ]));

    let course = h.editor.session.course.clone();
    let slide = course.slide("s1").unwrap();
    let desc0 = describe_with_course(&slide.triggers[0], slide, &course);
    let spans0 = extract_inline_spans(&slide.triggers[0], slide, &course, &desc0);
    assert_eq!(spans0.len(), 2);
    assert!(
        spans0[0].missing,
        "deleted layer span must be marked missing"
    );
    assert!(
        spans0[1].missing,
        "deleted object span must be marked missing"
    );

    let desc1 = describe_with_course(&slide.triggers[1], slide, &course);
    let spans1 = extract_inline_spans(&slide.triggers[1], slide, &course, &desc1);
    assert_eq!(spans1.len(), 2);
    assert!(
        spans1[0].missing,
        "deleted slide span must be marked missing"
    );
    assert!(
        spans1[1].missing,
        "deleted variable span must be marked missing"
    );

    // Open picker for missing layer (row 0, slot 0), see "(missing)" notice, pick valid layer.
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_containing("(missing)").is_some());
    let pick_lay1 = h
        .find_text_last("Feedback A")
        .expect("Feedback A in picker");
    h.click_at(pick_lay1);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ShowLayer {
            layer: "lay1".into()
        }
    );
}
