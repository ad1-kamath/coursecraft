//! M98 Triggers panel regression tests (M1, M2, M3, M4, M5, L1).

use crate::test_harness::TestHarness;
use crate::{BottomTab, clipboard};
use coursecraft_course::{Action, Course, Event as CourseEvent};
use egui::{Modifiers, Pos2};

fn base_course_json() -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "id": "m98-triggers",
        "title": "M98 Triggers",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master 1",
            "duration_ms": 5000,
            "objects": [{
                "id": "ma",
                "name": "Master A",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
            }],
            "triggers": [{
                "when": { "event": "click", "object": "ma" },
                "action": { "action": "pause_timeline" }
            }]
        }],
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "btn1",
                        "name": "Button 1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "btn2",
                        "name": "Button 2",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                        "frame": { "x": 260.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "states": [{ "name": "visited" }]
                    }
                ]
            }]
        }]
    })
}

fn harness_with_triggers(triggers: serde_json::Value) -> TestHarness {
    let mut json = base_course_json();
    json["scenes"][0]["slides"][0]["triggers"] = triggers;
    let course: Course = serde_json::from_value(json).expect("course");
    let mut h = TestHarness::new_with_size(course, (1280.0, 720.0));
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

fn row_drag_pos(h: &TestHarness, idx: usize) -> Pos2 {
    let r = h.editor.ui.triggers.row_rects[&idx];
    Pos2::new(r.left() + 14.0, r.center().y)
}

#[test]
fn m98_m1_inline_state_picker_omits_undefined_builtin_states() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "normal" }
        }
    ]));

    // Click the action state token (slot 1) on row 0.
    h.click_at(token_center(&h, 0, 1));
    assert!(h.editor.ui.triggers.inline_picker.is_some());
    assert!(
        h.find_text("Visited").is_none(),
        "plain shape without visited state should not offer visited"
    );
    assert!(h.find_text("Hidden").is_some());
}

#[test]
fn m98_m1_inline_object_switch_resets_undefined_state_to_normal() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn2", "state": "visited" }
        }
    ]));

    // Click the action object token (slot 0) on row 0 and switch to btn1 (no visited state).
    h.click_at(token_center(&h, 0, 0));
    let pick_b1 = h.find_text_last("Button 1").expect("Button 1 in picker");
    h.click_at(pick_b1);
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ChangeState {
            object: "btn1".into(),
            state: "normal".into(),
        }
    );
    assert!(h.editor.session.course.is_playable());
}

#[test]
fn m98_m2_inline_event_object_token_for_double_click_and_click_outside() {
    let mut h = harness_with_triggers(serde_json::json!([
        {
            "when": { "event": "double_click", "object": "btn1" },
            "action": { "action": "pause_timeline" }
        },
        {
            "when": { "event": "click_outside", "object": "btn1" },
            "action": { "action": "resume_timeline" }
        }
    ]));

    // Slot 0 on each row is ActionLayer ("this slide"); slot 1 is the event object token.
    h.click_at(token_center(&h, 0, 1));
    let pick_b2 = h.find_text_last("Button 2").expect("Button 2 in picker");
    h.click_at(pick_b2);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].when,
        CourseEvent::DoubleClick {
            object: "btn2".into()
        }
    );

    h.click_at(token_center(&h, 1, 1));
    let pick_b2 = h.find_text_last("Button 2").expect("Button 2 in picker");
    h.click_at(pick_b2);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].when,
        CourseEvent::ClickOutside {
            object: "btn2".into()
        }
    );
}

#[test]
fn m98_m3_multiselect_move_up_and_down_in_group_by_event_and_filtered_views() {
    let triggers = serde_json::json!([
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "pause_timeline" }
        },
        {
            "when": { "event": "hover_start", "object": "btn1" },
            "action": { "action": "resume_timeline" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "hidden" }
        },
        {
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "change_state", "object": "btn1", "state": "normal" }
        }
    ]);

    let tag_of = |a: &Action| -> &'static str {
        match a {
            Action::PauseTimeline { .. } => "pause",
            Action::ResumeTimeline { .. } => "resume",
            Action::ChangeState { state, .. } if state == "hidden" => "hidden",
            Action::ChangeState { state, .. } if state == "normal" => "normal",
            _ => "other",
        }
    };

    // 1. Group-by-event view: select [2, 3] (hidden, normal) and Move Up -> [hidden, normal, pause] in click group.
    {
        let mut h = harness_with_triggers(triggers.clone());
        h.editor.ui.triggers.grouping = crate::triggers::TriggerGrouping::Event;
        h.idle_frame();
        h.idle_frame();

        h.click_at(row_drag_pos(&h, 2));
        h.click_at_with(row_drag_pos(&h, 3), Modifiers::COMMAND);
        h.idle_frame();

        let up_pos = h
            .find_icon(coursecraft_render::Icon::ArrowUp)
            .expect("Move Up");
        h.click_at(up_pos);
        h.idle_frame();

        let s1 = h.editor.session.course.slide("s1").unwrap();
        let click_order: Vec<&'static str> = s1
            .triggers
            .iter()
            .filter(|t| matches!(t.when, CourseEvent::Click { .. }))
            .map(|t| tag_of(&t.action))
            .collect();
        assert_eq!(click_order, vec!["hidden", "normal", "pause"]);

        // Now select the top two click triggers (0, 1 -> hidden, normal) and Move Down.
        let sel: Vec<usize> = h
            .editor
            .ui
            .triggers
            .last_display_groups
            .first()
            .expect("click group")
            .iter()
            .take(2)
            .copied()
            .collect();
        h.click_at(row_drag_pos(&h, sel[0]));
        h.click_at_with(row_drag_pos(&h, sel[1]), Modifiers::COMMAND);
        h.idle_frame();

        let down_pos = h
            .find_icon(coursecraft_render::Icon::ArrowDown)
            .expect("Move Down");
        h.click_at(down_pos);
        h.idle_frame();

        let s1 = h.editor.session.course.slide("s1").unwrap();
        let click_order: Vec<&'static str> = s1
            .triggers
            .iter()
            .filter(|t| matches!(t.when, CourseEvent::Click { .. }))
            .map(|t| tag_of(&t.action))
            .collect();
        assert_eq!(click_order, vec!["pause", "hidden", "normal"]);
    }

    // 2. Filtered view ("user clicks"): select [2, 3] and Move Up -> [hidden, normal, pause].
    {
        let mut h = harness_with_triggers(triggers);
        h.editor.ui.triggers.filter = "user clicks".into();
        h.idle_frame();
        h.idle_frame();

        h.click_at(row_drag_pos(&h, 2));
        h.click_at_with(row_drag_pos(&h, 3), Modifiers::COMMAND);
        h.idle_frame();

        let up_pos = h
            .find_icon(coursecraft_render::Icon::ArrowUp)
            .expect("Move Up");
        h.click_at(up_pos);
        h.idle_frame();

        let s1 = h.editor.session.course.slide("s1").unwrap();
        let click_order: Vec<&'static str> = s1
            .triggers
            .iter()
            .filter(|t| matches!(t.when, CourseEvent::Click { .. }))
            .map(|t| tag_of(&t.action))
            .collect();
        assert_eq!(click_order, vec!["hidden", "normal", "pause"]);
    }
}

#[test]
fn m98_m4_paste_onto_selected_skips_unfit_targets_and_counts() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-m4-paste",
        "title": "M98 M4 Paste",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "a",
                        "name": "A",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 50.0, "y": 50.0, "w": 80.0, "h": 80.0 },
                        "drag": { "targets": ["b"] }
                    },
                    {
                        "id": "b",
                        "name": "B",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                        "frame": { "x": 150.0, "y": 50.0, "w": 80.0, "h": 80.0 }
                    },
                    {
                        "id": "c",
                        "name": "C",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#9333EA" },
                        "frame": { "x": 250.0, "y": 50.0, "w": 80.0, "h": 80.0 }
                    },
                    {
                        "id": "d",
                        "name": "D",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#F59E0B" },
                        "frame": { "x": 350.0, "y": 50.0, "w": 80.0, "h": 80.0 },
                        "drag": { "targets": ["b"] }
                    },
                    {
                        "id": "aud",
                        "name": "Aud",
                        "kind": { "type": "audio", "src": "a.mp3" },
                        "frame": { "x": 450.0, "y": 50.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "lot",
                        "name": "Lot",
                        "kind": { "type": "lottie", "src": "anim.json" },
                        "frame": { "x": 520.0, "y": 50.0, "w": 80.0, "h": 80.0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "dropped_on", "object": "a", "target": "b" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "media_ends", "object": "aud" },
                        "action": { "action": "pause_timeline" }
                    }
                ]
            }]
        }]
    }))
    .expect("course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".into();
    let copied = vec![h.editor.session.course.slide("s1").unwrap().triggers[0].clone()];
    let copied_media = vec![h.editor.session.course.slide("s1").unwrap().triggers[1].clone()];

    // Pasting onto plain shapes b and c pastes 0 triggers and reports skipped.
    h.editor.selection.object = Some("b".into());
    h.editor.selection.also = vec!["c".into()];
    crate::triggers::paste_triggers_from(&mut h.editor, "s1", None, &copied);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("skipped 2")),
        "expected skipped 2 status, got {:?}",
        h.editor.ui.status_message
    );

    // Pasting onto plain shape c + draggable d pastes 1 onto d and skips 1.
    h.editor.selection.object = Some("c".into());
    h.editor.selection.also = vec!["d".into()];
    crate::triggers::paste_triggers_from(&mut h.editor, "s1", None, &copied);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        3
    );
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[2].when,
        CourseEvent::DroppedOn {
            object: "d".into(),
            target: "b".into()
        }
    );
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("skipped 1")),
        "expected skipped 1 status, got {:?}",
        h.editor.ui.status_message
    );

    // Pasting media_ends onto a selected Lottie object + plain shape pastes onto Lottie and skips the shape.
    h.editor.selection.object = Some("lot".into());
    h.editor.selection.also = vec!["c".into()];
    crate::triggers::paste_triggers_from(&mut h.editor, "s1", None, &copied_media);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[3].when,
        CourseEvent::MediaEnds {
            object: "lot".into()
        }
    );
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("skipped 1")),
        "expected skipped 1 status, got {:?}",
        h.editor.ui.status_message
    );
}

#[test]
fn m98_m5_paste_skips_question_choice_object_click() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-m5-choice-paste",
        "title": "M98 M5 Choice Paste",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Question 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "opt1",
                        "name": "Option 1",
                        "kind": { "type": "button", "label": "A" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 48.0 }
                    },
                    {
                        "id": "other_btn",
                        "name": "Other",
                        "kind": { "type": "button", "label": "Other" },
                        "frame": { "x": 100.0, "y": 200.0, "w": 200.0, "h": 48.0 }
                    }
                ],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "c1", "text": "A", "correct": true, "object": "opt1" },
                        { "id": "c2", "text": "B", "correct": false }
                    ]
                },
                "triggers": [{
                    "when": { "event": "click", "object": "other_btn" },
                    "action": { "action": "pause_timeline" }
                }]
            }]
        }]
    }))
    .expect("course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "q1".into();
    let copied = vec![h.editor.session.course.slide("q1").unwrap().triggers[0].clone()];

    h.editor.selection.object = Some("opt1".into());
    h.editor.selection.also = vec!["other_btn".into()];
    crate::triggers::paste_triggers_from(&mut h.editor, "q1", None, &copied);
    let q1 = h.editor.session.course.slide("q1").unwrap();
    assert_eq!(q1.triggers.len(), 2);
    assert_eq!(
        q1.triggers[1].when,
        CourseEvent::Click {
            object: "other_btn".into()
        }
    );
    assert!(h.editor.session.course.is_playable());
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("skipped 1")),
        "expected skipped 1 status, got {:?}",
        h.editor.ui.status_message
    );
}

#[test]
fn m98_m5_paste_onto_500_objects_stays_fast() {
    let course_with_objects = |count: usize| -> Course {
        let mut objects = Vec::with_capacity(count);
        for i in 0..count {
            objects.push(serde_json::json!({
                "id": format!("obj-{i}"),
                "name": format!("Obj {i}"),
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                "frame": { "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0 }
            }));
        }
        serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "m98-m5-perf",
            "title": "M98 M5 Perf",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": objects,
                    "triggers": [
                        { "when": { "event": "click", "object": "obj-0" }, "action": { "action": "pause_timeline" } },
                        { "when": { "event": "click", "object": "obj-0" }, "action": { "action": "resume_timeline" } },
                        { "when": { "event": "click", "object": "obj-0" }, "action": { "action": "change_state", "object": "obj-0", "state": "hidden" } },
                        { "when": { "event": "click", "object": "obj-0" }, "action": { "action": "change_state", "object": "obj-0", "state": "normal" } },
                        { "when": { "event": "hover_start", "object": "obj-0" }, "action": { "action": "pause_timeline" } }
                    ]
                }]
            }]
        }))
        .expect("course")
    };

    let course_500 = course_with_objects(500);
    let mut h = TestHarness::new(course_500.clone());
    h.editor.selection.slide = "s1".into();
    let all_triggers = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .triggers
        .clone();

    // 1 trigger onto 499 objects.
    h.editor.selection.object = Some("obj-1".into());
    h.editor.selection.also = (2..500).map(|i| format!("obj-{i}")).collect();
    crate::triggers::paste_triggers_from(&mut h.editor, "s1", None, &all_triggers[..1]);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        5 + 499
    );

    // Growth, not a wall-clock limit: scale the slide's object count together
    // with the selected target count (N vs 4N) so per-candidate full-course
    // validation (`O(targets * objects)`) grows ~16x while linear trigger
    // validation grows ~4x (best of 3 on a fresh harness). The smaller time
    // is floored at 50 ms: the larger run may therefore take up to 400 ms
    // before this fails, which a machine several times slower than a fast
    // development machine cannot trip with a few ms at these sizes. The
    // sizes stay at 125/500: measured growth per fourfold step rises toward
    // the limit of eight as the slide grows, so larger sizes would consume
    // the margin instead of widening it.
    let measure = |base: &Course, object_count: usize| {
        let targets = object_count - 1;
        (0..3)
            .map(|_| {
                let mut h = TestHarness::new(base.clone());
                h.editor.selection.slide = "s1".into();
                h.editor.selection.object = Some("obj-1".into());
                h.editor.selection.also = (2..object_count).map(|i| format!("obj-{i}")).collect();
                let started = std::time::Instant::now();
                crate::triggers::paste_triggers_from(&mut h.editor, "s1", None, &all_triggers);
                let elapsed = started.elapsed();
                assert_eq!(
                    h.editor.session.course.slide("s1").unwrap().triggers.len(),
                    5 + 5 * targets
                );
                elapsed
            })
            .min()
            .unwrap_or_default()
    };
    let course_125 = course_with_objects(125);
    let small = measure(&course_125, 125).max(std::time::Duration::from_millis(50));
    let large = measure(&course_500, 500).max(std::time::Duration::from_millis(50));
    assert!(
        large <= small * 8,
        "pasting grew faster than the slide and targets: 125 objects took {small:?}, 500 took {large:?}"
    );
}

#[test]
fn m98_l1_ctrl_v_pastes_triggers_in_master_view() {
    let mut h = harness_with_triggers(serde_json::json!([]));
    h.editor.ui.master_view = true;
    h.editor.selection.slide = "m1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = Some("ma".into());
    h.editor.selection.also.clear();

    let copied = vec![h.editor.session.course.master("m1").unwrap().triggers[0].clone()];
    let payload = clipboard::Clipboard::for_triggers(Some("m1".into()), None, copied);
    let text = payload.to_text();

    clipboard::paste_text(&mut h.editor, &text);
    assert_eq!(
        h.editor.session.course.master("m1").unwrap().triggers.len(),
        2
    );

    // Edit > Paste / private clipboard also pastes triggers in Master View.
    h.editor.ui.clipboard = Some(payload);
    clipboard::paste_private(&mut h.editor);
    assert_eq!(
        h.editor.session.course.master("m1").unwrap().triggers.len(),
        3
    );

    // Non-trigger clipboard payloads remain refused in Master View.
    let obj = h.editor.session.course.master("m1").unwrap().objects[0].clone();
    h.editor.ui.clipboard = Some(clipboard::Clipboard {
        kind: clipboard::ClipboardKind::Objects,
        source_slide: Some("m1".into()),
        source_layer: None,
        objects: vec![obj],
        triggers: Vec::new(),
        groups: Vec::new(),
        slides: Vec::new(),
        layouts: Vec::new(),
        theme: None,
        media: Vec::new(),
    });
    clipboard::paste_private(&mut h.editor);
    assert_eq!(
        h.editor.session.course.master("m1").unwrap().objects.len(),
        1
    );
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Not available in slide masters")),
        "expected master refusal status, got {:?}",
        h.editor.ui.status_message
    );
}
