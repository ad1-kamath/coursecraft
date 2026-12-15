//! M69 S8: a decorative object with a trigger is a warning and an audit error.

use crate::{Course, Event, Severity, Trigger};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn course_with(when: Event, disabled: bool, decorative: bool) -> Course {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    slide.objects[0].decorative = decorative;
    slide.triggers.push(Trigger {
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
        when,
        condition: None,
        disabled,
    });
    c
}

fn decorative_warnings(c: &Course) -> usize {
    c.validate()
        .iter()
        .filter(|i| i.severity == Severity::Warning && i.message.contains("decorative"))
        .count()
}

fn events() -> Vec<Event> {
    vec![
        Event::Click {
            object: "title".into(),
        },
        Event::HoverStart {
            object: "title".into(),
            restore_on_end: false,
        },
        Event::HoverEnd {
            object: "title".into(),
        },
        Event::KeyPressed {
            key: "enter".into(),
            object: Some("title".into()),
        },
    ]
}

#[test]
fn an_enabled_trigger_on_a_decorative_object_warns_but_stays_playable() {
    for when in events() {
        let c = course_with(when.clone(), false, true);
        assert_eq!(decorative_warnings(&c), 1, "{when:?}");
        assert!(c.is_playable(), "{when:?}");
        assert!(
            c.audit()
                .findings
                .iter()
                .any(|f| f.check == "decorative-interactive"),
            "{when:?}"
        );
    }
}

#[test]
fn disabled_triggers_and_non_decorative_objects_do_not_warn() {
    for when in events() {
        let c = course_with(when.clone(), true, true);
        assert_eq!(decorative_warnings(&c), 0, "{when:?}");
        assert!(
            !c.audit()
                .findings
                .iter()
                .any(|f| f.check == "decorative-interactive"),
            "{when:?}"
        );
        let c = course_with(when.clone(), false, false);
        assert_eq!(decorative_warnings(&c), 0, "{when:?}");
    }
}

#[test]
fn a_decorative_linked_text_object_is_an_audit_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    slide.objects[0].decorative = true;
    if let crate::ObjectKind::Text { runs, .. } = &mut slide.objects[0].kind {
        runs.push(
            serde_json::from_value(
                serde_json::json!({ "text": "link", "link": { "type": "url", "url": "https://example.com" } }),
            )
            .unwrap(),
        );
    } else {
        panic!("title is text");
    }
    assert!(
        c.audit()
            .findings
            .iter()
            .any(|f| f.check == "decorative-interactive")
    );
}

#[test]
fn a_decorative_icon_inside_an_interactive_group_does_not_warn() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    slide.objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "ico", "group": "grp", "decorative": true,
            "kind": { "type": "icon", "name": "home", "path": "M0 0h1z" },
            "frame": { "x": 10, "y": 10, "w": 40, "h": 40 }
        }))
        .unwrap(),
    );
    slide.groups.push(
        serde_json::from_value(serde_json::json!({
            "id": "grp", "name": "Home", "interactive": true
        }))
        .unwrap(),
    );
    slide.triggers.push(Trigger {
        action: crate::Action::JumpToSlide {
            target: crate::SlideTarget::Next,
        },
        when: Event::Click {
            object: "grp".into(),
        },
        condition: None,
        disabled: false,
    });
    assert_eq!(decorative_warnings(&c), 0);
    assert!(
        !c.audit()
            .findings
            .iter()
            .any(|f| f.check == "decorative-interactive")
    );
}

#[test]
fn a_decorative_layer_object_with_a_trigger_warns_and_is_an_audit_error() {
    let mut c = Course::from_json(HELLO).unwrap();
    let slide = c.slide_mut("s-intro").unwrap();
    let layer = slide.layers.iter_mut().find(|l| l.id == "about").unwrap();
    let panel = layer
        .objects
        .iter_mut()
        .find(|o| o.id == "about-panel")
        .unwrap();
    panel.decorative = true;
    layer.triggers.push(Trigger {
        action: crate::Action::HideLayer { layer: None },
        when: Event::Click {
            object: "about-panel".into(),
        },
        condition: None,
        disabled: false,
    });
    assert_eq!(decorative_warnings(&c), 1);
    assert!(
        c.audit()
            .findings
            .iter()
            .any(|f| f.check == "decorative-interactive")
    );
}
