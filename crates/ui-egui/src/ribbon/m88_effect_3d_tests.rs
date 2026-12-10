//! Drawing Tools › Format › Shape Effects ▾ 3-D Rotation, Bevel and Depth (M88 T5).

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

fn effect(h: &TestHarness) -> Option<coursecraft_course::Effect3d> {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("box").expect("box").0.kind {
        ObjectKind::Shape { effect_3d, .. } => effect_3d.clone(),
        _ => None,
    }
}

fn pick(h: &mut TestHarness, menu: &str, entry: &str) {
    let button = h.find_text("Shape Effect").expect("Shape Effect button");
    h.click_at(button);
    frames(h, 2);
    let submenu = h.find_text(menu).expect("submenu");
    h.click_at(submenu);
    frames(h, 2);
    let item = h.find_text(entry).expect("preset");
    h.click_at(item);
    frames(h, 2);
}

#[test]
fn the_shape_effects_menu_sets_rotation_bevel_and_depth_one_undo_step_each() {
    let mut h = harness();
    select(&mut h, "box");
    pick(&mut h, "3-D Rotation", "Corner Right");
    let e = effect(&h).expect("rotation");
    assert_eq!((e.rot_x, e.rot_y, e.perspective), (20.0, 30.0, 35.0));
    pick(&mut h, "Bevel", "Soft Round");
    let e = effect(&h).expect("bevel");
    assert!(e.bevel.is_some() && e.rot_y == 30.0, "rotation kept");
    pick(&mut h, "Depth", "Medium");
    assert_eq!(effect(&h).expect("depth").depth, 30.0);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(effect(&h).expect("still there").depth, 0.0);
    h.editor.run("edit.undo", serde_json::json!({}));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(effect(&h), None);
}

#[test]
fn choosing_no_rotation_and_no_bevel_clears_the_look() {
    let mut h = harness();
    select(&mut h, "box");
    pick(&mut h, "3-D Rotation", "Swing Left");
    pick(&mut h, "Bevel", "Chiselled");
    pick(&mut h, "3-D Rotation", "No 3-D Rotation");
    let e = effect(&h).expect("bevel stays");
    assert_eq!((e.rot_x, e.rot_y, e.perspective), (0.0, 0.0, 0.0));
    pick(&mut h, "Bevel", "No Bevel");
    assert_eq!(effect(&h), None, "an all-flat look is stored as none");
}
