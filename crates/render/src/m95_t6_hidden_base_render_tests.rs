use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use serde_json::{Value as Json, json};

use crate::{
    AuthoringPreviewOverride, FocusTarget, Hit, PlayerFrame, build_access_tree, compose,
    compose_authoring_layers_with_override, focus, hit_test,
};

fn shape_json(id: &str, x: f32, y: f32, w: f32, h: f32) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id, "fill": "#335577" },
        "frame": { "x": x, "y": y, "w": w, "h": h },
        "description": id
    })
}

fn click_set_var(_id: &str, object: &str, value: &str) -> Json {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "set_variable", "variable": "clicked", "value": value }
    })
}

#[test]
fn m95_t6_render_focus_access_and_authoring_hide_chosen_base_objects() {
    let doc = json!({
        "schema_version": 1,
        "id": "m95-t6-render",
        "title": "M95 T6 Render",
        "variables": [{ "name": "clicked", "value": "" }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape_json("b1", 40.0, 40.0, 120.0, 60.0),
                    shape_json("b2", 200.0, 40.0, 120.0, 60.0),
                    shape_json("show-l1", 40.0, 140.0, 120.0, 60.0),
                    {
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hidden base note" },
                        "frame": { "x": 40.0, "y": 220.0, "w": 180.0, "h": 40.0 }
                    },
                    {
                        "id": "t2",
                        "kind": { "type": "text", "text": "Visible base note" },
                        "frame": { "x": 240.0, "y": 220.0, "w": 180.0, "h": 40.0 }
                    },
                    {
                        "id": "a1",
                        "kind": { "type": "audio", "src": "a1.mp3", "autoplay": false },
                        "frame": { "x": 40.0, "y": 280.0, "w": 40.0, "h": 40.0 },
                        "description": "Hidden narration"
                    },
                    {
                        "id": "a2",
                        "kind": { "type": "audio", "src": "a2.mp3", "autoplay": false },
                        "frame": { "x": 100.0, "y": 280.0, "w": 40.0, "h": 40.0 },
                        "description": "Visible narration"
                    }
                ],
                "triggers": [
                    click_set_var("t-b1", "b1", "b1"),
                    click_set_var("t-b2", "b2", "b2"),
                    {
                        "when": { "event": "click", "object": "show-l1" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "hidden_base_objects": ["b1", "t1", "a1"],
                    "objects": [shape_json("l1-obj", 400.0, 40.0, 120.0, 60.0)]
                }]
            }]
        }]
    });
    let course = Course::from_json(&doc.to_string()).expect("valid course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    // Before showing l1, non-interactive base content (t1, a1) is in the access tree.
    let frame = PlayerFrame::default();
    let base_items = compose(&player);
    let base_tree = build_access_tree(&player, &frame, &base_items, false, false);
    assert!(base_tree.nodes.iter().any(|n| n.key.ends_with(":t1")));
    assert!(base_tree.nodes.iter().any(|n| n.key.ends_with(":a1")));

    player.handle(&Input::Click {
        object: "show-l1".to_owned(),
    });

    // Runtime composition & hit_test omit b1 and t1, keep b2, t2 and l1-obj.
    let items = compose(&player);
    assert!(!items.iter().any(|i| i.hit == Hit::Object("b1".to_owned())));
    assert!(items.iter().any(|i| i.hit == Hit::Object("b2".to_owned())));
    assert!(!items.iter().any(|i| i.hit == Hit::Object("t1".to_owned())));
    assert!(items.iter().any(|i| i.hit == Hit::Object("t2".to_owned())));
    assert!(
        items
            .iter()
            .any(|i| i.hit == Hit::Object("l1-obj".to_owned()))
    );

    assert_eq!(hit_test(&items, egui::pos2(100.0, 70.0)), None);
    assert_eq!(
        hit_test(&items, egui::pos2(260.0, 70.0)),
        Some(Hit::Object("b2".to_owned()))
    );

    // Renderer focus list & access tree omit hidden base interactive and content objects.
    let focus_list = focus::build_list(&player, false, false, false);
    assert!(!focus_list.contains(&FocusTarget::Object("b1".to_owned())));
    assert!(focus_list.contains(&FocusTarget::Object("b2".to_owned())));

    let tree = build_access_tree(&player, &frame, &items, false, false);
    assert!(!tree.nodes.iter().any(|n| n.key.ends_with(":b1")));
    assert!(tree.nodes.iter().any(|n| n.key.ends_with(":b2")));
    assert!(!tree.nodes.iter().any(|n| n.key.ends_with(":t1")));
    assert!(tree.nodes.iter().any(|n| n.key.ends_with(":t2")));
    assert!(!tree.nodes.iter().any(|n| n.key.ends_with(":a1")));
    assert!(tree.nodes.iter().any(|n| n.key.ends_with(":a2")));

    // Authoring composition omits b1 when focusing l1, shows both on base view.
    let auth_layer = compose_authoring_layers_with_override(
        &course,
        &course.scenes[0].slides[0],
        Some("l1"),
        &[],
        true,
        true,
        &AuthoringPreviewOverride::default(),
    );
    assert!(
        !auth_layer
            .iter()
            .any(|i| i.hit == Hit::Object("b1".to_owned()))
    );
    assert!(
        auth_layer
            .iter()
            .any(|i| i.hit == Hit::Object("b2".to_owned()))
    );

    let auth_base = compose_authoring_layers_with_override(
        &course,
        &course.scenes[0].slides[0],
        None,
        &[],
        true,
        true,
        &AuthoringPreviewOverride::default(),
    );
    assert!(
        auth_base
            .iter()
            .any(|i| i.hit == Hit::Object("b1".to_owned()))
    );
    assert!(
        auth_base
            .iter()
            .any(|i| i.hit == Hit::Object("b2".to_owned()))
    );
}
