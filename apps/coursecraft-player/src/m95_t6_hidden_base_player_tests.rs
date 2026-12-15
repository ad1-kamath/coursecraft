use coursecraft_course::{Course, Value};
use coursecraft_logic::{Input, Player};
use coursecraft_render::{
    Hit, PlayerFrame, build_access_tree, compose, compose_with_pointer, hit_test,
};
use serde_json::{Value as Json, json};

fn shape_json(id: &str, x: f32, y: f32, w: f32, h: f32) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id, "fill": "#224466" },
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

fn drawn_object_ids(items: &[coursecraft_render::DrawItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match &item.hit {
            Hit::Object(id) => Some(id.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn m95_t6_preview_and_web_player_agree_on_hidden_base_objects() {
    let doc = json!({
        "schema_version": 1,
        "id": "m95-t6-player",
        "title": "M95 T6 Player",
        "variables": [
            { "name": "clicked", "value": "" }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape_json("b1", 40.0, 40.0, 120.0, 60.0),
                    shape_json("b2", 200.0, 40.0, 120.0, 60.0),
                    shape_json("show-partial", 40.0, 140.0, 120.0, 60.0),
                    shape_json("show-all", 200.0, 140.0, 120.0, 60.0)
                ],
                "triggers": [
                    click_set_var("t-b1", "b1", "b1"),
                    click_set_var("t-b2", "b2", "b2"),
                    {
                        "when": { "event": "click", "object": "show-partial" },
                        "action": { "action": "show_layer", "layer": "l-partial" }
                    },
                    {
                        "when": { "event": "click", "object": "show-all" },
                        "action": { "action": "show_layer", "layer": "l-all" }
                    }
                ],
                "layers": [
                    {
                        "id": "l-partial",
                        "name": "Partial",
                        "hidden_base_objects": ["b1"],
                        "objects": [shape_json("l-btn", 400.0, 40.0, 120.0, 60.0)]
                    },
                    {
                        "id": "l-all",
                        "name": "All",
                        "hide_base_objects": true,
                        "objects": [shape_json("l-all-btn", 400.0, 140.0, 120.0, 60.0)]
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&doc.to_string()).expect("valid course");

    let mut preview_player = Player::new(&course).expect("preview player");
    let mut web_player = Player::new(&course).expect("web player");
    preview_player.handle(&Input::Start);
    web_player.handle(&Input::Start);

    // 1. Show partial layer on both.
    preview_player.handle(&Input::Click {
        object: "show-partial".to_owned(),
    });
    web_player.handle(&Input::Click {
        object: "show-partial".to_owned(),
    });

    let preview_items = compose_with_pointer(&preview_player, None, None);
    let web_items = compose(&web_player);
    assert_eq!(
        drawn_object_ids(&preview_items),
        drawn_object_ids(&web_items)
    );
    assert!(!drawn_object_ids(&preview_items).contains(&"b1".to_owned()));
    assert!(drawn_object_ids(&preview_items).contains(&"b2".to_owned()));

    assert_eq!(hit_test(&preview_items, egui::pos2(100.0, 70.0)), None);
    assert_eq!(
        hit_test(&preview_items, egui::pos2(260.0, 70.0)),
        Some(Hit::Object("b2".to_owned()))
    );

    let frame = PlayerFrame::default();
    let tree = build_access_tree(&web_player, &frame, &web_items, false, false);
    assert!(!tree.nodes.iter().any(|n| n.key.ends_with(":b1")));
    assert!(tree.nodes.iter().any(|n| n.key.ends_with(":b2")));

    // Unhidden sibling b2 is clickable through web player dispatch.
    web_player.handle(&Input::Click {
        object: "b2".to_owned(),
    });
    assert_eq!(
        web_player.variable("clicked"),
        Some(&Value::Text("b2".to_owned()))
    );

    // 2. Show hide_base_objects layer on both.
    preview_player.handle(&Input::Click {
        object: "show-all".to_owned(),
    });
    web_player.handle(&Input::Click {
        object: "show-all".to_owned(),
    });

    let preview_all = compose_with_pointer(&preview_player, None, None);
    let web_all = compose(&web_player);
    assert_eq!(drawn_object_ids(&preview_all), drawn_object_ids(&web_all));
    assert!(!drawn_object_ids(&preview_all).contains(&"b1".to_owned()));
    assert!(!drawn_object_ids(&preview_all).contains(&"b2".to_owned()));
    assert!(drawn_object_ids(&preview_all).contains(&"l-all-btn".to_owned()));
}
