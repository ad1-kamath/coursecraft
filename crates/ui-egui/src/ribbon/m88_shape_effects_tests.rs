//! Drawing Tools › Format › Shape Effects ▾ and the Format inspector rows for reflection and
//! soft edges on shapes and buttons (M88 T4).

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1, "id": "se", "title": "Shape effects",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 400, "y": 100, "w": 100, "h": 100 } },
                { "id": "txt", "kind": { "type": "text", "text": "Hi" },
                  "frame": { "x": 100, "y": 300, "w": 100, "h": 40 } }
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

fn select(h: &mut TestHarness, id: &str) {
    h.editor.selection.set_many([id]);
    h.editor.ui.ribbon.tab = "drawing_format";
    frames(h, 3);
}

fn effects(h: &TestHarness) -> (Option<coursecraft_course::Reflection>, Option<f32>) {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("box").expect("box").0.kind {
        ObjectKind::Shape {
            reflection,
            soft_edge,
            ..
        } => (reflection.clone(), *soft_edge),
        _ => (None, None),
    }
}

#[test]
fn the_shape_effects_menu_sets_reflection_and_soft_edges_in_one_undo_step_each() {
    let mut h = harness();
    select(&mut h, "box");
    let button = h.find_text("Shape Effect").expect("Shape Effect button");
    h.click_at(button);
    frames(&mut h, 2);
    let entry = h.find_text_last("Reflection").expect("Reflection entry");
    h.click_at(entry);
    frames(&mut h, 2);
    let preset = h.find_text("Short reflection").expect("preset");
    h.click_at(preset);
    frames(&mut h, 2);
    let (reflection, _) = effects(&h);
    assert!((reflection.expect("reflection").size - 0.4).abs() < 1e-6);

    let button = h.find_text("Shape Effect").expect("button");
    h.click_at(button);
    frames(&mut h, 2);
    let entry = h.find_text_last("Soft Edges").expect("Soft Edges entry");
    h.click_at(entry);
    frames(&mut h, 2);
    let preset = h.find_text("Soft edge 20 px").expect("preset");
    h.click_at(preset);
    frames(&mut h, 2);
    assert_eq!(effects(&h).1, Some(20.0));

    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(effects(&h).1, None);
    assert!(effects(&h).0.is_some());
}

#[test]
fn the_shape_effects_menu_sets_a_shadow() {
    let mut h = harness();
    select(&mut h, "box");
    let button = h.find_text("Shape Effect").expect("button");
    h.click_at(button);
    frames(&mut h, 2);
    let entry = h.find_text_last("Shadow").expect("Shadow entry");
    h.click_at(entry);
    frames(&mut h, 2);
    let soft = h.find_text("Soft").expect("Soft preset");
    h.click_at(soft);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (object, _) = slide.object("box").expect("box");
    assert_eq!(object.shadow.as_ref().map(|s| s.blur), Some(12.0));
}

#[test]
fn the_ribbon_menu_shares_its_pick_across_a_shape_and_a_text_box() {
    let mut h = harness();
    h.editor.selection.set_many(["box", "txt"]);
    h.editor.ui.ribbon.tab = "drawing_format";
    frames(&mut h, 3);
    // A shadow reaches both objects, through the menu itself.
    let button = h.find_text("Shape Effect").expect("Shape Effect button");
    h.click_at(button);
    frames(&mut h, 2);
    let entry = h.find_text_last("Shadow").expect("Shadow entry");
    h.click_at(entry);
    frames(&mut h, 2);
    let soft = h.find_text("Soft").expect("Soft preset");
    h.click_at(soft);
    frames(&mut h, 2);
    // Soft Edges need a shape: only the shape takes it.
    let button = h.find_text("Shape Effect").expect("Shape Effect button");
    h.click_at(button);
    frames(&mut h, 2);
    let entry = h.find_text_last("Soft Edges").expect("Soft Edges entry");
    h.click_at(entry);
    frames(&mut h, 2);
    let preset = h.find_text("Soft edge 20 px").expect("preset");
    h.click_at(preset);
    frames(&mut h, 2);
    assert_eq!(effects(&h).1, Some(20.0));
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(slide.object("box").expect("box").0.shadow.is_some());
    assert!(slide.object("txt").expect("txt").0.shadow.is_some());
    assert!(matches!(
        slide.object("txt").expect("txt").0.kind,
        ObjectKind::Text { .. }
    ));
}

#[test]
fn shape_effect_is_unavailable_while_editing_a_state() {
    use crate::ribbon::spec::UiAction;
    let mut h = harness();
    select(&mut h, "box");
    let action = UiAction::PanelAt(crate::dock::Panel::ShapeStyle, None);
    assert!(crate::ribbon::ui_available(&h.editor, action).is_ok());
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "sl1".to_owned(),
        object_id: "box".to_owned(),
        state_name: "hover".to_owned(),
        selected_extra: None,
    });
    assert!(crate::ribbon::ui_available(&h.editor, action).is_err());
}

#[test]
fn the_inspector_shows_reflection_and_soft_edge_rows_for_a_shape() {
    let mut h = TestHarness::new(harness().editor.session.course.clone());
    h.editor.selection.set_many(["box"]);
    h.idle_frame();
    h.editor.run(
        "object.set_effects",
        serde_json::json!({ "slide": "sl1", "object": "box", "soft_edge": 12, "reflection": {} }),
    );
    let mut seen = Vec::new();
    for _ in 0..30 {
        for cs in h.frame_shapes(Vec::new()) {
            if let egui::epaint::Shape::Text(t) = cs.shape {
                seen.push(t.galley.text().to_owned());
            }
        }
        if seen.iter().any(|t| t == "Reflection size") {
            break;
        }
        h.scroll_over(egui::pos2(1140.0, 400.0), -100.0);
        h.idle_frame();
    }
    for label in ["Soft edge", "Show reflection", "Reflection size"] {
        assert!(seen.iter().any(|t| t == label), "missing {label}: {seen:?}");
    }
}
