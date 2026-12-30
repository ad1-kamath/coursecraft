//! M95 T3: Inline value editing in the Triggers panel list.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::describe_with_course;
use crate::triggers_inline::{InlineSlotKind, extract_inline_spans};
use coursecraft_course::{
    Action, Course, Event, SlideTarget, TimelineTarget, Trigger, Value, ValueSource, VarOp,
};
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
    // A row takes two lines or more: the list needs more than the default height.
    h.editor.ui.timeline.panel_height = 420.0;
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
    let pick_visited = h.find_text_last("Visited").expect("visited in picker");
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
            layer: "lay2".into(),
            others: None
        }
    );

    // Change slide on row 1.
    h.click_at(token_center(&h, 1, 0));
    let pick_s2 = h.find_text_last("1.2 Slide 2").expect("Slide 2 in picker");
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
            layer: "lay1".into(),
            others: None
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
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["objects"][1]["states"] =
        serde_json::json!([{ "name": "visited" }, { "name": "celebrating" }]);
    json["scenes"][0]["slides"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "play_media", "object": "aud1" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "normal" }
        }
    ]);
    let course: Course = serde_json::from_value(json).expect("course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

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

    // Open state picker on ChangeState (row 1, slot 1): built-in states are offered,
    // while "celebrating" (defined only on btn2, not on btn1) must NOT be offered.
    h.click_at(token_center(&h, 1, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("Hidden").is_some());
    assert!(h.find_text_last("celebrating").is_none());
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
            layer: "lay1".into(),
            others: None
        }
    );
}

#[test]
fn m95_t3_picker_blocks_delete_and_closes_on_escape() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "hidden" }
        },
        {
            "when": { "event": "click", "object": "btn2" },
            "action": { "action": "show_layer", "layer": "lay1" }
        }
    ]));
    // Also select a canvas object to ensure Delete does not leak to canvas either.
    h.editor.selection.object = Some("btn1".into());
    h.idle_frame();

    // Open inline object picker on row 0.
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());

    // Pressing Delete or ArrowDown while picker is open must not delete the trigger,
    // delete the canvas object, or move list selection underneath the popup.
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("btn1")
            .is_some()
    );
    assert!(h.editor.ui.triggers.selected_rows.contains(&0));
    assert!(!h.editor.ui.triggers.selected_rows.contains(&1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());

    // Pressing Escape closes the picker cleanly.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.triggers.inline_picker.is_none());
}

#[test]
fn m95_t3_picker_closes_on_revision_change_and_tab_switch() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "show_layer", "layer": "lay1" }
        }
    ]));

    // Perform an undoable edit so Cmd+Z bumps revision without dropping trigger 0.
    h.click_at(token_center(&h, 0, 0));
    let pick_lay2 = h
        .find_text_last("Feedback B")
        .expect("Feedback B in picker");
    h.click_at(pick_lay2);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ShowLayer {
            layer: "lay2".into(),
            others: None
        }
    );

    // Re-open the inline picker on row 0, then Undo (Cmd+Z).
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert!(
        h.editor.ui.triggers.inline_picker.is_none(),
        "inline picker must close when course revision changes"
    );
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ShowLayer {
            layer: "lay1".into(),
            others: None
        }
    );

    // Re-open picker, switch away from Triggers tab, and switch back -> picker must be closed.
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.idle_frame();
    assert!(
        h.editor.ui.triggers.inline_picker.is_none(),
        "inline picker must close when leaving the Triggers tab"
    );
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    assert!(h.editor.ui.triggers.inline_picker.is_none());
}

#[test]
fn m95_t3_extract_spans_handles_when_if_and_prose_overlapping_names() {
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["objects"][0]["name"] = serde_json::json!("Set");
    json["scenes"][0]["slides"][0]["objects"][0]["states"] = serde_json::json!([{ "name": "s" }]);
    json["scenes"][0]["slides"][0]["objects"][1]["name"] = serde_json::json!("user");
    json["scenes"][0]["slides"][0]["layers"][0]["name"] = serde_json::json!("lay");
    if let Some(objs) = json["scenes"][0]["slides"][0]["objects"].as_array_mut() {
        objs.push(serde_json::json!({
            "id": "obj_if",
            "name": "Check if done",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
        }));
        objs.push(serde_json::json!({
            "id": "obj_a",
            "name": "a",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
        }));
        objs.push(serde_json::json!({
            "id": "vid1",
            "name": "Clip",
            "kind": {
                "type": "video",
                "src": "v.mp4",
                "cues": [{ "id": "c1", "name": "Clip intro", "at_ms": 500.0 }]
            },
            "frame": { "x": 100.0, "y": 100.0, "w": 320.0, "h": 180.0 }
        }));
    }
    let course: Course = serde_json::from_value(json).expect("course");
    let slide = course.slide("s1").unwrap();

    // 1. Text literal containing " when " and object name containing " if ".
    let t_when_if = Trigger {
        when: Event::Click {
            object: "obj_if".into(),
        },
        action: Action::SetVariable {
            variable: "greeting".into(),
            op: VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Text(
                "Click when ready".into(),
            ))),
        },
        condition: None,
        disabled: false,
    };
    let desc = describe_with_course(&t_when_if, slide, &course);
    let spans = extract_inline_spans(&t_when_if, slide, &course, &desc);
    assert_eq!(spans.len(), 3);
    assert_eq!(&desc[spans[0].byte_range.clone()], "greeting");
    assert_eq!(&desc[spans[1].byte_range.clone()], "\"Click when ready\"");
    assert_eq!(&desc[spans[2].byte_range.clone()], "Check if done");

    // 2. ChangeState with object "Set", state "s", and Click on object "user".
    let t_prose = Trigger {
        when: Event::Click {
            object: "btn2".into(),
        },
        action: Action::ChangeState {
            object: "btn1".into(),
            state: "s".into(),
        },
        condition: None,
        disabled: false,
    };
    let desc = describe_with_course(&t_prose, slide, &course);
    assert_eq!(desc, "Set Set state to s when the user clicks user");
    let spans = extract_inline_spans(&t_prose, slide, &course, &desc);
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].byte_range, 4..7);
    assert_eq!(spans[1].byte_range, 17..18);
    assert_eq!(spans[2].byte_range, 40..44);

    // 3. ShowLayer with layer named "lay" must not match inside "layer".
    let t_layer = Trigger {
        when: Event::KeyPressed {
            key: "a".into(),
            object: Some("obj_a".into()),
        },
        action: Action::ShowLayer {
            layer: "lay1".into(),
            others: None,
        },
        condition: None,
        disabled: false,
    };
    let desc = describe_with_course(&t_layer, slide, &course);
    assert_eq!(desc, "Show layer lay when the user presses key 'a' on a");
    let spans = extract_inline_spans(&t_layer, slide, &course, &desc);
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].kind, InlineSlotKind::ActionLayer);
    assert_eq!(spans[0].byte_range, 11..14);
    assert_eq!(spans[1].kind, InlineSlotKind::EventObject);
    assert_eq!(spans[1].byte_range, desc.len() - 1..desc.len());

    // 4. CueReached where cue name contains video name must match video after " is reached on ".
    let t_cue = Trigger {
        when: Event::CueReached {
            object: "vid1".into(),
            cue: "c1".into(),
        },
        action: Action::ShowLayer {
            layer: "lay1".into(),
            others: None,
        },
        condition: None,
        disabled: false,
    };
    let desc = describe_with_course(&t_cue, slide, &course);
    let spans = extract_inline_spans(&t_cue, slide, &course, &desc);
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[1].kind, InlineSlotKind::EventObject);
    assert_eq!(spans[1].byte_range, desc.len() - "Clip".len()..desc.len());
}

#[test]
fn m95_t3_lightbox_and_emphasize_exclude_invalid_targets() {
    let mut json = base_course_json();
    if let Some(objs) = json["scenes"][0]["slides"][0]["objects"].as_array_mut() {
        objs.push(serde_json::json!({
            "id": "spot1",
            "name": "Hero Spotlight",
            "kind": { "type": "spotlight" },
            "frame": { "x": 50.0, "y": 50.0, "w": 200.0, "h": 150.0 }
        }));
    }
    json["scenes"][0]["slides"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "lightbox_slide", "slide": "s2" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": {
                "action": "emphasize",
                "object": "btn1",
                "emphasis": { "effect": { "type": "pulse" }, "duration_ms": 500 }
            }
        }
    ]);
    let course: Course = serde_json::from_value(json).expect("course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    // Row 0: LightboxSlide on s1 must NOT offer "1.1 Slide 1", MUST offer "1.2 Slide 2".
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("1.2 Slide 2").is_some());
    assert!(h.find_text_last("1.1 Slide 1").is_none());
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Row 1: Emphasize must NOT offer Spotlight ("Hero Spotlight"), MUST offer "Button 2".
    h.click_at(token_center(&h, 1, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("Button 2").is_some());
    assert!(h.find_text_last("Hero Spotlight").is_none());
}

#[test]
fn m95_t3_cue_reached_move_on_path_and_timeline_reaches_stay_valid() {
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["cue_points"] =
        serde_json::json!([{ "id": "sc1", "name": "Intro Cue", "at_ms": 1000 }]);
    json["scenes"][0]["slides"][0]["objects"][0]["motion_paths"] = serde_json::json!([{
        "id": "path_a",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }]
    }]);
    json["scenes"][0]["slides"][0]["objects"][1]["motion_paths"] = serde_json::json!([{
        "id": "path_b",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 0.0, "y": 100.0 }]
    }]);
    if let Some(objs) = json["scenes"][0]["slides"][0]["objects"].as_array_mut() {
        objs.push(serde_json::json!({
            "id": "plain1",
            "name": "No Path Shape",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
            "frame": { "x": 500.0, "y": 100.0, "w": 120.0, "h": 60.0 }
        }));
        objs.push(serde_json::json!({
            "id": "vid1",
            "name": "Video Alpha",
            "kind": {
                "type": "video",
                "src": "vid1.mp4",
                "cues": [{ "id": "cue_a", "name": "Cue A", "at_ms": 1000.0 }]
            },
            "frame": { "x": 100.0, "y": 350.0, "w": 320.0, "h": 180.0 }
        }));
        objs.push(serde_json::json!({
            "id": "vid2",
            "name": "Video Beta",
            "kind": {
                "type": "video",
                "src": "vid2.mp4",
                "cues": [{ "id": "cue_b", "name": "Cue B", "at_ms": 2000.0 }]
            },
            "frame": { "x": 450.0, "y": 350.0, "w": 320.0, "h": 180.0 }
        }));
        objs.push(serde_json::json!({
            "id": "vid_nocue",
            "name": "Cue-less Video",
            "kind": { "type": "video", "src": "vid3.mp4" },
            "frame": { "x": 800.0, "y": 350.0, "w": 320.0, "h": 180.0 }
        }));
    }
    json["scenes"][0]["slides"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "cue_reached", "object": "vid1", "cue": "cue_a" },
            "action": { "action": "show_layer", "layer": "lay1" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "move_on_path", "object": "btn1", "path": "path_a" }
        },
        {
            "when": { "event": "timeline_reaches", "ms": 1000, "cue": "sc1" },
            "action": { "action": "show_layer", "layer": "lay1" }
        }
    ]);
    let course: Course = serde_json::from_value(json).expect("course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.editor.ui.timeline.panel_height = 420.0;
    h.idle_frame();
    h.idle_frame();

    // 1. CueReached (row 0, slot 1): audio & cue-less video NOT offered; picking Video Beta updates cue to cue_b.
    h.click_at(token_center(&h, 0, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("Clip 1").is_none());
    assert!(h.find_text_last("Cue-less Video").is_none());
    let pick_v2 = h
        .find_text_last("Video Beta")
        .expect("Video Beta in picker");
    h.click_at(pick_v2);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].when,
        Event::CueReached {
            object: "vid2".into(),
            cue: "cue_b".into(),
        }
    );

    // 2. MoveOnPath (row 1, slot 0): object without paths NOT offered; picking Button 2 updates path to path_b.
    h.click_at(token_center(&h, 1, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("No Path Shape").is_none());
    let pick_b2 = h.find_text_last("Button 2").expect("Button 2 in picker");
    h.click_at(pick_b2);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::MoveOnPath {
            object: "btn2".into(),
            path: "path_b".into(),
        }
    );

    // 3. TimelineReaches with slide cue switched to layer Feedback A clears cue to None.
    h.click_at(token_center(&h, 2, 1));
    let pick_lay1 = h
        .find_text_last("Feedback A")
        .expect("Feedback A in picker");
    h.click_at(pick_lay1);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[2].when,
        Event::TimelineReaches {
            ms: 1000,
            layer: Some("lay1".into()),
            cue: None,
        }
    );
}

#[test]
fn m95_t3_set_variable_divide_zero_and_deleted_var_coercion() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "score", "op": "divide", "value": 2 }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "set_variable", "variable": "deleted_text", "op": "assign", "value": "abc" }
        }
    ]));

    // 1. Entering 0 for Divide must show inline error, keep picker open, and not mutate trigger.
    h.click_at(token_center(&h, 0, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    let apply_btn = h.find_text_last("Apply").expect("Apply button");
    let input_pos = Pos2::new(apply_btn.x, apply_btn.y - 26.0);
    h.set_field(input_pos, "0");
    let picker = h
        .editor
        .ui
        .triggers
        .inline_picker
        .as_ref()
        .expect("picker must remain open on divide by zero");
    assert_eq!(
        picker.error.as_deref(),
        Some("Cannot divide by zero"),
        "picker state: {picker:?}"
    );
    assert!(h.find_text_containing("divide by zero").is_some());
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::SetVariable {
            variable: "score".into(),
            op: VarOp::Divide,
            value: Some(ValueSource::Constant(Value::Number(2.0))),
        }
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // 2. Switching deleted Text variable to Number variable `score` coerces value to 0.0 and succeeds.
    h.click_at(token_center(&h, 1, 0));
    let pick_score = h.find_text_last("score").expect("score in picker");
    h.click_at(pick_score);
    assert!(h.editor.ui.triggers.inline_picker.is_none());
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::SetVariable {
            variable: "score".into(),
            op: VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Number(0.0))),
        }
    );
}

#[test]
fn m95_t3_pause_timeline_on_layer_offers_this_layer_and_base_slide() {
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["layers"][0]["triggers"] = serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "pause_timeline" }
        }
    ]);
    let course: Course = serde_json::from_value(json).expect("course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = Some("lay1".into());
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    // Open layer/timeline picker on PauseTimeline { timeline: None } owned by lay1.
    h.click_at(token_center(&h, 0, 0));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(h.find_text_last("This layer").is_some());
    let pick_base = h
        .find_text_last("Base slide")
        .expect("Base slide in picker");
    h.click_at(pick_base);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .layer("lay1")
            .unwrap()
            .triggers[0]
            .action,
        Action::PauseTimeline {
            timeline: Some(TimelineTarget::Slide),
        }
    );

    // Re-open picker and switch back to "This layer" (timeline: None).
    h.click_at(token_center(&h, 0, 0));
    let pick_this = h
        .find_text_last("This layer")
        .expect("This layer in picker");
    h.click_at(pick_this);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .layer("lay1")
            .unwrap()
            .triggers[0]
            .action,
        Action::PauseTimeline { timeline: None }
    );
}
