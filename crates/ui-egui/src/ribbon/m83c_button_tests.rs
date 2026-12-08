//! Button Tools › Format: Button Icons (docs/ui/contextual-tabs.md).

use super::spec::{Action, CONTEXT_TABS, Context, ContextOp};
use crate::test_harness::TestHarness;
use coursecraft_course::{ButtonIconPosition as Pos, Course, ObjectKind};

fn harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1, "id": "bi", "title": "Button icons",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "btn", "kind": { "type": "button", "label": "Next" },
                  "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 400, "y": 100, "w": 100, "h": 100 } }
            ]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    for _ in 0..2 {
        h.idle_frame();
    }
    h
}

fn select(h: &mut TestHarness, id: &str) {
    h.editor.selection.set_many([id]);
    h.editor.ui.ribbon.tab = "button_format";
    for _ in 0..3 {
        h.idle_frame();
    }
}

fn icon(h: &TestHarness) -> Option<coursecraft_course::ButtonIcon> {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("btn").expect("btn").0.kind {
        ObjectKind::Button { icon, .. } => icon.clone(),
        _ => None,
    }
}

#[test]
fn the_button_icon_controls_are_wired() {
    let tab = CONTEXT_TABS
        .iter()
        .find(|t| t.context == Context::Button)
        .expect("button tab");
    for id in [
        "button_fmt.icons",
        "button_fmt.icon_align",
        "button_fmt.icon_color",
        "button_fmt.icon_remove",
    ] {
        let item = tab
            .tab
            .groups
            .iter()
            .flat_map(|g| g.items.iter())
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id} missing"));
        assert!(
            !matches!(item.action, Action::NotYet(_) | Action::NotPlanned(_)),
            "{id} is still drawn disabled"
        );
    }
}

#[test]
fn the_controls_follow_the_selection_and_the_icon() {
    let mut h = harness();
    select(&mut h, "box");
    for op in [
        ContextOp::ButtonIconPick,
        ContextOp::ButtonIconAlign,
        ContextOp::ButtonIconRemove,
    ] {
        assert!(
            super::contextual::available(&h.editor, op).is_err(),
            "{op:?}"
        );
    }
    select(&mut h, "btn");
    assert!(super::contextual::available(&h.editor, ContextOp::ButtonIconPick).is_ok());
    assert!(
        super::contextual::available(&h.editor, ContextOp::ButtonIconAlign).is_err(),
        "nothing to align before the button has an icon"
    );
    assert!(super::contextual::available(&h.editor, ContextOp::ButtonIconRemove).is_err());
}

#[test]
fn pick_opens_the_picker_and_align_and_remove_are_one_undo_step_each() {
    let mut h = harness();
    select(&mut h, "btn");
    super::contextual::run(&mut h.editor, ContextOp::ButtonIconPick, &mut Vec::new());
    assert!(h.editor.ui.insert_text.icon.open);
    assert!(matches!(
        h.editor.ui.insert_text.icon.mode,
        crate::icon_ui::PickerMode::Button(..)
    ));
    // The picker's choice runs `button.set_icon`.
    h.editor.run(
        "button.set_icon",
        serde_json::json!({ "slide": "sl1", "object": "btn", "name": "arrow_forward" }),
    );
    assert_eq!(icon(&h).expect("icon").position, Pos::Left);
    assert!(super::contextual::available(&h.editor, ContextOp::ButtonIconAlign).is_ok());
    let steps = h.editor.session.undo_len();
    super::contextual::run(&mut h.editor, ContextOp::ButtonIconAlign, &mut Vec::new());
    assert_eq!(icon(&h).expect("icon").position, Pos::Right);
    assert_eq!(h.editor.session.undo_len(), steps + 1);
    for expected in [Pos::Top, Pos::Only, Pos::Left] {
        super::contextual::run(&mut h.editor, ContextOp::ButtonIconAlign, &mut Vec::new());
        assert_eq!(icon(&h).expect("icon").position, expected);
    }
    super::contextual::run(&mut h.editor, ContextOp::ButtonIconRemove, &mut Vec::new());
    assert!(icon(&h).is_none());
    h.editor
        .session
        .execute("edit.undo", &serde_json::json!({}))
        .expect("undo");
    assert!(icon(&h).is_some());
}
