use crate::clipboard;
use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Condition, Course, Event as CourseEvent, Trigger};
use egui::{Key, Modifiers};

fn make_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m94-t1-paste",
        "title": "M94 T1 Paste",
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
                        "id": "shape-a",
                        "name": "Shape A",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "shape-b",
                        "name": "Shape B",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                        "frame": { "x": 260.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "states": [{ "name": "custom-done" }]
                    },
                    {
                        "id": "shape-c",
                        "name": "Shape C",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#9333EA" },
                        "frame": { "x": 420.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "other-box",
                        "name": "Other Box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#F59E0B" },
                        "frame": { "x": 580.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "aud-1",
                        "name": "Audio 1",
                        "kind": { "type": "audio", "src": "a1.mp3" },
                        "frame": { "x": 100.0, "y": 240.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "aud-2",
                        "name": "Audio 2",
                        "kind": { "type": "audio", "src": "a2.mp3" },
                        "frame": { "x": 180.0, "y": 240.0, "w": 48.0, "h": 48.0 }
                    }
                ]
            }]
        }]
    }))
    .expect("valid test course")
}

fn click_change_self(id: &str) -> Trigger {
    Trigger {
        when: CourseEvent::Click {
            object: id.to_owned(),
        },
        action: Action::ChangeState {
            object: id.to_owned(),
            state: "hidden".to_owned(),
        },
        condition: Some(Condition::ObjectState {
            object: id.to_owned(),
            state: "normal".to_owned(),
            is: true,
        }),
        disabled: false,
    }
}

#[test]
fn m94_t1_paste_onto_single_selected_object_rebinds_event_action_condition() {
    let mut h = TestHarness::new(make_course());
    h.editor.ui.copied_triggers = vec![click_change_self("shape-a")];
    h.editor.selection.set_many(["shape-b"]);

    crate::triggers::paste_triggers(&mut h.editor, "s1", None);

    let triggers = &h.editor.session.course.slide("s1").unwrap().triggers;
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0], click_change_self("shape-b"));
}

#[test]
fn m94_t1_paste_onto_multiple_selected_objects_leaves_other_ids_untouched() {
    let mut h = TestHarness::new(make_course());
    h.editor.ui.copied_triggers = vec![Trigger {
        when: CourseEvent::Click {
            object: "shape-a".to_owned(),
        },
        action: Action::ChangeState {
            object: "shape-a".to_owned(),
            state: "hidden".to_owned(),
        },
        condition: Some(Condition::All(vec![
            Condition::ObjectState {
                object: "shape-a".to_owned(),
                state: "normal".to_owned(),
                is: true,
            },
            Condition::ObjectState {
                object: "other-box".to_owned(),
                state: "hidden".to_owned(),
                is: false,
            },
        ])),
        disabled: false,
    }];
    h.editor.selection.set_many(["shape-b", "shape-c"]);

    crate::triggers::paste_triggers(&mut h.editor, "s1", None);

    let triggers = &h.editor.session.course.slide("s1").unwrap().triggers;
    assert_eq!(triggers.len(), 2);
    assert_eq!(
        triggers[0].when,
        CourseEvent::Click {
            object: "shape-b".to_owned()
        }
    );
    assert_eq!(
        triggers[1].when,
        CourseEvent::Click {
            object: "shape-c".to_owned()
        }
    );
    for (idx, expected_id) in [(0, "shape-b"), (1, "shape-c")] {
        assert_eq!(
            triggers[idx].action,
            Action::ChangeState {
                object: expected_id.to_owned(),
                state: "hidden".to_owned(),
            }
        );
        assert_eq!(
            triggers[idx].condition,
            Some(Condition::All(vec![
                Condition::ObjectState {
                    object: expected_id.to_owned(),
                    state: "normal".to_owned(),
                    is: true,
                },
                Condition::ObjectState {
                    object: "other-box".to_owned(),
                    state: "hidden".to_owned(),
                    is: false,
                },
            ]))
        );
    }
}

#[test]
fn m94_t1_paste_skips_unfit_triggers_and_reports_count() {
    let mut h = TestHarness::new(make_course());
    h.editor.ui.copied_triggers = vec![Trigger {
        when: CourseEvent::StateChanges {
            object: "shape-c".to_owned(),
            to: Some("custom-done".to_owned()),
        },
        action: Action::ChangeState {
            object: "other-box".to_owned(),
            state: "hidden".to_owned(),
        },
        condition: None,
        disabled: false,
    }];
    // shape-a has no "custom-done" state; shape-b does.
    h.editor.selection.set_many(["shape-a", "shape-b"]);

    crate::triggers::paste_triggers(&mut h.editor, "s1", None);

    let triggers = &h.editor.session.course.slide("s1").unwrap().triggers;
    assert_eq!(triggers.len(), 1);
    assert_eq!(
        triggers[0].when,
        CourseEvent::StateChanges {
            object: "shape-b".to_owned(),
            to: Some("custom-done".to_owned()),
        }
    );
    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.as_str())
        .unwrap_or("");
    assert!(
        status.contains("Pasted 1 trigger onto 1 object; skipped 1"),
        "unexpected status: {status}"
    );
}

#[test]
fn m94_t1_paste_is_one_undo_step() {
    let mut h = TestHarness::new(make_course());
    h.editor.ui.copied_triggers = vec![click_change_self("shape-a")];
    h.editor.selection.set_many(["shape-b", "shape-c"]);

    let undo_before = h.editor.session.undo_len();
    crate::triggers::paste_triggers(&mut h.editor, "s1", None);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );

    h.press(Key::Z, Modifiers::COMMAND);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        0
    );
}

#[test]
fn m94_t1_paste_with_no_selection_or_no_subject_behaves_as_before() {
    let mut h = TestHarness::new(make_course());
    let timeline_trigger = Trigger {
        when: CourseEvent::TimelineStarts { layer: None },
        action: Action::ChangeState {
            object: "shape-a".to_owned(),
            state: "hidden".to_owned(),
        },
        condition: None,
        disabled: false,
    };

    // No selection: pastes click trigger untouched.
    h.editor.selection.clear_objects();
    h.editor.ui.copied_triggers = vec![click_change_self("shape-a")];
    crate::triggers::paste_triggers(&mut h.editor, "s1", None);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers,
        vec![click_change_self("shape-a")]
    );

    // Selection present, but trigger has no subject object: pastes once untouched.
    h.editor.selection.set_many(["shape-b", "shape-c"]);
    h.editor.ui.copied_triggers = vec![timeline_trigger.clone()];
    crate::triggers::paste_triggers(&mut h.editor, "s1", None);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1],
        timeline_trigger
    );
}

#[test]
fn m94_t1_ctrl_v_with_triggers_on_clipboard_pastes_onto_selection() {
    let mut h = TestHarness::new(make_course());
    clipboard::copy_triggers(&mut h.editor, vec![click_change_self("shape-a")]);
    h.editor.selection.set_many(["shape-b", "shape-c"]);

    let text = h.editor.ui.clipboard_text.clone().expect("clipboard text");
    clipboard::paste_text(&mut h.editor, &text);

    let triggers = &h.editor.session.course.slide("s1").unwrap().triggers;
    assert_eq!(triggers.len(), 2);
    assert_eq!(triggers[0], click_change_self("shape-b"));
    assert_eq!(triggers[1], click_change_self("shape-c"));
}

#[test]
fn m94_t1_status_line_names_triggers_and_objects() {
    let mut h = TestHarness::new(make_course());
    h.editor.ui.copied_triggers = vec![click_change_self("shape-a")];
    h.editor.selection.set_many(["shape-b", "shape-c"]);

    crate::triggers::paste_triggers(&mut h.editor, "s1", None);

    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.as_str())
        .unwrap_or("");
    assert_eq!(status, "Pasted 2 triggers onto 2 objects");
}
