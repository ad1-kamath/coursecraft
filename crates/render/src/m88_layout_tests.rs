//! M88: a slide using a layout draws the parent master's objects, then the layout's, then
//! its own; backgrounds and the hide flags follow the chain.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};

use crate::compose::{background_item, compose, compose_authoring};

fn text(id: &str, x: f64) -> serde_json::Value {
    serde_json::json!({ "id": id, "kind": { "type": "text", "text": id },
        "frame": { "x": x, "y": 0.0, "w": 50.0, "h": 20.0 } })
}

fn course(layout_hides_parent: bool, slide_hides: bool) -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "m88-draw", "title": "Draw",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            { "id": "p", "title": "Parent", "duration_ms": 5000,
              "background_fill": { "type": "linear", "angle": 0.0, "stops": [
                  { "position": 0.0, "color": "#112233" }, { "position": 1.0, "color": "#445566" }] },
              "objects": [text("p_obj", 10.0)] },
            { "id": "l", "title": "Layout", "duration_ms": 5000, "master": "p",
              "hide_master_graphics": layout_hides_parent,
              "objects": [text("l_obj", 20.0)] }
        ],
        "scenes": [{ "id": "sc0", "title": "Scene", "slides": [{
            "id": "s1", "title": "S", "master": "l", "duration_ms": 3000,
            "hide_master_graphics": slide_hides,
            "objects": [text("own", 30.0)] }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

/// Frame x of each item; the leading 0 is the parent's background fill rectangle.
fn xs(items: &[crate::compose::DrawItem]) -> Vec<i32> {
    items.iter().map(|i| i.rect.min.x.round() as i32).collect()
}

#[test]
fn authoring_draws_parent_then_layout_then_slide() {
    let c = course(false, false);
    let items = compose_authoring(&c, &c.scenes[0].slides[0], None);
    assert_eq!(xs(&items), [0, 10, 20, 30]);
}

#[test]
fn authoring_layout_hide_flag_drops_the_parent_and_slide_flag_drops_both() {
    let c = course(true, false);
    assert_eq!(
        xs(&compose_authoring(&c, &c.scenes[0].slides[0], None)),
        [0, 20, 30]
    );
    let c = course(false, true);
    assert_eq!(
        xs(&compose_authoring(&c, &c.scenes[0].slides[0], None)),
        [0, 30]
    );
}

#[test]
fn play_draws_the_same_chain() {
    let c = course(false, false).for_play().into_owned();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Step past the entrance-less objects: static master objects draw at once.
    assert_eq!(xs(&compose(&p)), [0, 10, 20, 30]);
    let c = course(true, false).for_play().into_owned();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(xs(&compose(&p)), [0, 20, 30]);
}

#[test]
fn background_fill_comes_from_the_parent_through_the_layout() {
    let c = course(false, false);
    assert!(background_item(&c, &c.scenes[0].slides[0]).is_some());
    // The parent's background still applies when its graphics are hidden.
    let c = course(true, false);
    assert!(background_item(&c, &c.scenes[0].slides[0]).is_some());
}
