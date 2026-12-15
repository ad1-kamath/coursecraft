use crate::test_harness::TestHarness;
use crate::triggers::{ActionTag, EventKindTag, TriggerFormState, describe};
use coursecraft_course::{Action, Course, Event as CourseEvent, Trigger};

fn make_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m94-t2-editor",
        "title": "M94 T2 Editor",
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
                        "id": "btn-a",
                        "name": "Button A",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "states": [{ "name": "hover" }]
                    }
                ]
            }, {
                "id": "s2",
                "title": "Slide 2",
                "duration_ms": 5000,
                "objects": []
            }]
        }]
    }))
    .expect("valid course")
}

#[test]
fn m94_t2_checkbox_shown_only_for_hover_start_with_change_state() {
    let course = make_course();
    let mut harness = TestHarness::new_with_size(course, (1280.0, 720.0));
    harness.editor.selection.slide = "s1".into();
    harness.editor.selection.layer = None;
    harness.idle_frame();

    let slide = harness
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .clone();
    let mut form = TriggerFormState::new_for_owner(&slide, None, &harness.editor.session.course);
    form.action_tag = ActionTag::ChangeState;
    form.event_tag = EventKindTag::HoverStart;
    form.event_object = "btn-a".to_owned();
    harness.editor.ui.trigger_form = Some(form);
    harness.idle_frame();
    harness.idle_frame();

    let label = "Restore when the mouse leaves";
    let pos = harness
        .find_text(label)
        .expect("checkbox should be visible for HoverStart + ChangeState");
    harness.click_at(pos);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .ui
            .trigger_form
            .as_ref()
            .expect("form")
            .event_hover_restore,
        "clicking checkbox should toggle event_hover_restore to true"
    );

    // Switch action to JumpToSlide -> checkbox disappears.
    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .action_tag = ActionTag::JumpToSlide;
    harness.idle_frame();
    assert!(
        harness.find_text(label).is_none(),
        "checkbox must disappear when action is JumpToSlide"
    );

    // Switch back to ChangeState, event to Click -> checkbox disappears.
    {
        let form = harness.editor.ui.trigger_form.as_mut().expect("form");
        form.action_tag = ActionTag::ChangeState;
        form.event_tag = EventKindTag::Click;
    }
    harness.idle_frame();
    assert!(
        harness.find_text(label).is_none(),
        "checkbox must disappear when event is Click"
    );
}

#[test]
fn m94_t2_trigger_form_round_trips_restore_on_end() {
    let course = make_course();
    let slide = course.slide("s1").expect("s1");
    let trigger = Trigger {
        when: CourseEvent::HoverStart {
            object: "btn-a".to_owned(),
            restore_on_end: true,
        },
        action: Action::ChangeState {
            object: "btn-a".to_owned(),
            state: "hover".to_owned(),
        },
        condition: None,
        disabled: false,
    };

    let mut form = TriggerFormState::from_existing(0, &trigger, slide, None, &course);
    assert!(form.event_hover_restore);

    let built = form.build_trigger(&course).expect("build trigger");
    assert_eq!(
        built.when,
        CourseEvent::HoverStart {
            object: "btn-a".to_owned(),
            restore_on_end: true,
        }
    );

    form.action_tag = ActionTag::JumpToSlide;
    let built_jump = form.build_trigger(&course).expect("build jump trigger");
    assert_eq!(
        built_jump.when,
        CourseEvent::HoverStart {
            object: "btn-a".to_owned(),
            restore_on_end: false,
        }
    );
}

#[test]
fn m94_t2_describe_and_live_summary_mention_restore() {
    let course = make_course();
    let slide = course.slide("s1").expect("s1");

    let with_restore = Trigger {
        when: CourseEvent::HoverStart {
            object: "btn-a".to_owned(),
            restore_on_end: true,
        },
        action: Action::ChangeState {
            object: "btn-a".to_owned(),
            state: "hover".to_owned(),
        },
        condition: None,
        disabled: false,
    };
    let desc_with = describe(&with_restore, slide);
    assert!(
        desc_with.contains("restore when the mouse leaves"),
        "expected restore wording in describe(): {desc_with}"
    );

    let without_restore = Trigger {
        when: CourseEvent::HoverStart {
            object: "btn-a".to_owned(),
            restore_on_end: false,
        },
        ..with_restore.clone()
    };
    let desc_without = describe(&without_restore, slide);
    assert!(
        !desc_without.contains("restore when the mouse leaves"),
        "did not expect restore wording when restore_on_end is false: {desc_without}"
    );

    // Live summary in the Trigger Editor window also reflects restore_on_end.
    let mut harness = TestHarness::new_with_size(course.clone(), (1280.0, 720.0));
    harness.editor.selection.slide = "s1".into();
    harness.editor.selection.layer = None;
    harness.idle_frame();

    let mut form = TriggerFormState::from_existing(0, &with_restore, slide, None, &course);
    form.editing_index = None;
    harness.editor.ui.trigger_form = Some(form);
    harness.idle_frame();
    harness.idle_frame();

    assert!(
        harness
            .find_text_containing("restore when the mouse leaves")
            .is_some(),
        "live summary should mention restore when the mouse leaves"
    );

    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .event_hover_restore = false;
    harness.idle_frame();
    assert!(
        harness
            .find_text_containing("restore when the mouse leaves")
            .is_none(),
        "live summary should omit restore wording when event_hover_restore is false"
    );
}
