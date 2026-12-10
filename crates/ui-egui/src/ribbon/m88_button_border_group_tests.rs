//! Button Tools › Format › Button Border ▾ and Selection Group ▾ (M88 T6).

use super::spec::{Action, CONTEXT_TABS, Context};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1, "id": "bg", "title": "Border and group",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "a", "kind": { "type": "button", "label": "A" },
                  "states": [{ "name": "selected", "fill": "#112233" }],
                  "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } },
                { "id": "b", "kind": { "type": "button", "label": "B" },
                  "frame": { "x": 100, "y": 200, "w": 200, "h": 60 } },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 400, "y": 100, "w": 100, "h": 100 } }
            ]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    h
}

fn select(h: &mut TestHarness, ids: &[&str]) {
    h.editor.selection.set_many(ids.iter().copied());
    h.editor.ui.ribbon.tab = "button_format";
    frames(h, 3);
}

fn border(h: &TestHarness, id: &str) -> Option<coursecraft_course::Outline> {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object(id).expect("object").0.kind {
        ObjectKind::Button { outline, .. } => outline.clone(),
        _ => None,
    }
}

fn set_of(h: &TestHarness, id: &str) -> Option<String> {
    h.editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object(id)
        .expect("object")
        .0
        .button_set
        .clone()
}

#[test]
fn the_border_and_group_controls_are_wired() {
    let tab = CONTEXT_TABS
        .iter()
        .find(|t| t.context == Context::Button)
        .expect("button tab");
    for id in ["button_fmt.border", "button_fmt.selection_group"] {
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
fn button_border_sets_a_weight_and_no_border_clears_it() {
    let mut h = harness();
    select(&mut h, &["a", "b"]);
    let undo = h.editor.session.undo_len();
    let button = h.find_text("Button Border").expect("Button Border");
    h.click_at(button);
    frames(&mut h, 2);
    let weight = h.find_text("Weight").expect("Weight");
    h.click_at(weight);
    frames(&mut h, 2);
    let four = h.find_text("4 px").expect("4 px");
    h.click_at(four);
    frames(&mut h, 2);
    assert_eq!(border(&h, "a").map(|o| o.width), Some(4.0));
    assert_eq!(border(&h, "b").map(|o| o.width), Some(4.0));
    assert_eq!(h.editor.session.undo_len(), undo + 1, "one step for both");

    let button = h.find_text("Button Border").expect("Button Border");
    h.click_at(button);
    frames(&mut h, 2);
    let none = h.find_text("No Border").expect("No Border");
    h.click_at(none);
    frames(&mut h, 2);
    assert_eq!(border(&h, "a"), None);
    assert_eq!(border(&h, "b"), None);
}

#[test]
fn selection_group_create_names_the_selected_buttons_in_one_undo_step() {
    let mut h = harness();
    select(&mut h, &["a", "b"]);
    let undo = h.editor.session.undo_len();
    let button = h
        .find_text_containing("Selection")
        .expect("Selection Group");
    h.click_at(button);
    frames(&mut h, 2);
    let field = h.find_text("Group name").expect("name field");
    h.type_field_then_enter(field, "tabs");
    frames(&mut h, 2);
    assert_eq!(set_of(&h, "a").as_deref(), Some("tabs"));
    assert_eq!(set_of(&h, "b").as_deref(), Some("tabs"));
    assert_eq!(h.editor.session.undo_len(), undo + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(set_of(&h, "a"), None);
}

#[test]
fn selection_group_add_to_and_remove_use_the_existing_sets() {
    let mut h = harness();
    h.editor
        .run(
            "object.set_button_set",
            serde_json::json!({ "slide": "sl1", "object": "a", "button_set": "tabs" }),
        )
        .expect("set");
    select(&mut h, &["b"]);
    let button = h
        .find_text_containing("Selection")
        .expect("Selection Group");
    h.click_at(button);
    frames(&mut h, 2);
    let add = h.find_text("Add to").expect("Add to");
    h.click_at(add);
    frames(&mut h, 2);
    let tabs = h.find_text("tabs").expect("existing set");
    h.click_at(tabs);
    frames(&mut h, 2);
    assert_eq!(set_of(&h, "b").as_deref(), Some("tabs"));

    let button = h
        .find_text_containing("Selection")
        .expect("Selection Group");
    h.click_at(button);
    frames(&mut h, 2);
    let remove = h.find_text("Remove from group").expect("Remove");
    h.click_at(remove);
    frames(&mut h, 2);
    assert_eq!(set_of(&h, "b"), None);
    assert_eq!(
        set_of(&h, "a").as_deref(),
        Some("tabs"),
        "the other member stays"
    );
}

#[test]
fn a_selection_spanning_layers_cannot_join_one_group() {
    let json = serde_json::json!({
        "schema_version": 1, "id": "bg", "title": "Layers",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [{ "id": "a", "kind": { "type": "button", "label": "A" },
                "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } }],
            "layers": [{ "id": "l1", "name": "Layer", "objects": [
                { "id": "b", "kind": { "type": "button", "label": "B" },
                  "frame": { "x": 100, "y": 200, "w": 200, "h": 60 } }] }]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.set_many(["a", "b"]);
    assert!(crate::selection_group::applies(&h.editor));
    assert_eq!(
        crate::selection_group::blocked(&h.editor),
        Some("The selected objects are on different layers")
    );
    h.editor.selection.set_many(["a"]);
    assert_eq!(crate::selection_group::blocked(&h.editor), None);
}

#[test]
fn a_state_being_edited_takes_its_own_border() {
    let mut h = harness();
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({ "slide": "sl1", "object": "b", "state": { "name": "hover" } }),
        )
        .expect("state");
    select(&mut h, &["b"]);
    h.editor.enter_edit_state("sl1", "b", "hover");
    frames(&mut h, 2);
    let button = h.find_text("Button Border").expect("Button Border");
    h.click_at(button);
    frames(&mut h, 2);
    let weight = h.find_text("Weight").expect("Weight");
    h.click_at(weight);
    frames(&mut h, 2);
    let six = h.find_text("6 px").expect("6 px");
    h.click_at(six);
    frames(&mut h, 2);
    assert_eq!(border(&h, "b"), None, "the base button keeps no border");
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let hover = slide
        .object("b")
        .expect("b")
        .0
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    assert_eq!(hover.outline.as_ref().map(|o| o.width), Some(6.0));
}
