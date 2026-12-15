use crate::{Action, Condition, Event, Trigger};

#[test]
fn m94_t1_subject_object_matches_expected_events() {
    assert_eq!(
        Event::Click {
            object: "btn-1".into()
        }
        .subject_object(),
        Some("btn-1")
    );
    assert_eq!(
        Event::HoverStart {
            object: "card-1".into(),
            restore_on_end: false,
        }
        .subject_object(),
        Some("card-1")
    );
    assert_eq!(
        Event::HoverEnd {
            object: "card-1".into()
        }
        .subject_object(),
        Some("card-1")
    );
    assert_eq!(
        Event::StateChanges {
            object: "tab-1".into(),
            to: Some("selected".into())
        }
        .subject_object(),
        Some("tab-1")
    );
    assert_eq!(
        Event::MediaEnds {
            object: "aud-1".into()
        }
        .subject_object(),
        Some("aud-1")
    );
    assert_eq!(
        Event::CueReached {
            object: "vid-1".into(),
            cue: "c1".into()
        }
        .subject_object(),
        Some("vid-1")
    );
    assert_eq!(
        Event::DroppedOn {
            object: "drag-1".into(),
            target: "drop-1".into()
        }
        .subject_object(),
        Some("drag-1")
    );
    assert_eq!(
        Event::ObjectsIntersect {
            a: "obj-a".into(),
            b: "obj-b".into()
        }
        .subject_object(),
        Some("obj-a")
    );
    assert_eq!(
        Event::ObjectsStopIntersecting {
            a: "obj-a".into(),
            b: "obj-b".into()
        }
        .subject_object(),
        Some("obj-a")
    );
    assert_eq!(
        Event::AnimationCompletes {
            object: "box-1".into(),
            path: None
        }
        .subject_object(),
        Some("box-1")
    );
    assert_eq!(
        Event::MarkerOpened {
            object: "m-1".into()
        }
        .subject_object(),
        Some("m-1")
    );
    assert_eq!(
        Event::MarkerClosed {
            object: "m-1".into()
        }
        .subject_object(),
        Some("m-1")
    );
    assert_eq!(
        Event::TimerEnds {
            timer: "t-1".into()
        }
        .subject_object(),
        Some("t-1")
    );
    assert_eq!(
        Event::KeyPressed {
            key: "Enter".into(),
            object: Some("input-1".into())
        }
        .subject_object(),
        Some("input-1")
    );
    assert_eq!(
        Event::KeyPressed {
            key: "Enter".into(),
            object: None
        }
        .subject_object(),
        None
    );
    assert_eq!(Event::TimelineStarts { layer: None }.subject_object(), None);
    assert_eq!(Event::TimelineEnds { layer: None }.subject_object(), None);
    assert_eq!(
        Event::TimelineReaches {
            ms: 500,
            layer: None,
            cue: None
        }
        .subject_object(),
        None
    );
    assert_eq!(
        Event::VariableChanges {
            variable: "score".into()
        }
        .subject_object(),
        None
    );
    assert_eq!(Event::Submit.subject_object(), None);
    assert_eq!(
        Event::ChoiceSelected { choice: None }.subject_object(),
        None
    );
}

#[test]
fn m94_t1_rebind_object_rewrites_subject_and_preserves_other_ids() {
    let trigger = Trigger {
        when: Event::Click {
            object: "btn-a".into(),
        },
        action: Action::ChangeState {
            object: "btn-a".into(),
            state: "visited".into(),
        },
        condition: Some(Condition::All(vec![
            Condition::ObjectState {
                object: "btn-a".into(),
                state: "normal".into(),
                is: true,
            },
            Condition::ObjectState {
                object: "other-panel".into(),
                state: "hidden".into(),
                is: false,
            },
        ])),
        disabled: false,
    };

    let rebound = trigger.rebind_object("btn-a", "btn-b");
    assert_eq!(
        rebound.when,
        Event::Click {
            object: "btn-b".into()
        }
    );
    assert_eq!(
        rebound.action,
        Action::ChangeState {
            object: "btn-b".into(),
            state: "visited".into(),
        }
    );
    assert_eq!(
        rebound.condition,
        Some(Condition::All(vec![
            Condition::ObjectState {
                object: "btn-b".into(),
                state: "normal".into(),
                is: true,
            },
            Condition::ObjectState {
                object: "other-panel".into(),
                state: "hidden".into(),
                is: false,
            },
        ]))
    );
    // Original is unchanged; same-id rebind is identical.
    assert_eq!(trigger.rebind_object("btn-a", "btn-a"), trigger);
}
