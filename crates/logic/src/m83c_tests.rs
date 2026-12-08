//! M83 step C: zoom picture and button sets (docs/spec/triggers.md).

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn course_of(slides: Json) -> Course {
    let course = json!({
        "schema_version": 1, "id": "m83c", "title": "M83c",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&course.to_string()).expect("valid course")
}

fn pic(id: &str, zoomable: bool) -> Json {
    json!({ "id": id, "kind": { "type": "image", "src": "media/p.png", "alt": "A cat",
        "zoomable": zoomable }, "frame": { "x": 100, "y": 100, "w": 200, "h": 120 } })
}

fn mug(id: &str, zoomable: bool) -> Json {
    json!({ "id": id, "kind": { "type": "image", "src": "media/m.png", "zoomable": zoomable },
        "frame": { "x": 400, "y": 100, "w": 100, "h": 100 } })
}

fn btn(id: &str, y: u32) -> Json {
    json!({ "id": id, "kind": { "type": "button", "label": id },
        "frame": { "x": 10, "y": y, "w": 80, "h": 30 } })
}

fn zoom_course() -> Course {
    course_of(json!([
        { "id": "s1", "title": "One", "objects": [
            pic("cat", true), pic("dog", false), mug("mug", true), mug("plain", false), btn("other", 400), btn("go", 440),
            { "id": "deco", "decorative": true, "kind": { "type": "image", "src": "m.png",
              "zoomable": true }, "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } },
            { "id": "off", "initial_state": "disabled", "states": [{ "name": "disabled" }],
              "kind": { "type": "image", "src": "m.png", "zoomable": true },
              "frame": { "x": 0, "y": 50, "w": 40, "h": 40 } }
        ], "triggers": [
            { "when": { "event": "click", "object": "cat" },
              "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 } },
            { "when": { "event": "click", "object": "other" },
              "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10 } },
            { "when": { "event": "click", "object": "go" },
              "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
            { "when": { "event": "hover_start", "object": "other" },
              "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 100 } },
            { "when": { "event": "click", "object": "dog" },
              "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1000 } }
        ] },
        { "id": "s2", "title": "Two", "objects": [] }
    ]))
}

fn hits(p: &Player<'_>) -> i64 {
    match p.variable("hits") {
        Some(Value::Number(n)) => *n as i64,
        other => panic!("hits is {other:?}"),
    }
}

fn started(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

#[test]
fn clicking_a_zoomable_picture_opens_it_after_its_triggers() {
    let c = zoom_course();
    let mut p = started(&c);
    assert_eq!(p.zoomed_object(), None);
    let fx = p.handle(&click("cat"));
    assert_eq!(p.zoomed_object(), Some("cat"));
    assert!(
        fx.contains(&Effect::ZoomOpened {
            object: "cat".into()
        }),
        "{fx:?}"
    );
    assert_eq!(hits(&p), 1, "the click trigger still ran");
}

#[test]
fn a_picture_that_is_not_zoomable_does_not_open() {
    let c = zoom_course();
    let mut p = started(&c);
    p.handle(&click("dog"));
    assert_eq!(p.zoomed_object(), None);
    assert_eq!(hits(&p), 1000);
}

#[test]
fn decorative_and_disabled_pictures_do_not_zoom() {
    let c = zoom_course();
    let mut p = started(&c);
    p.handle(&click("deco"));
    assert_eq!(p.zoomed_object(), None);
    p.handle(&click("off"));
    assert_eq!(p.zoomed_object(), None);
    assert!(!p.keyboard_objects().contains(&"deco".to_owned()));
}

#[test]
fn a_zoomable_picture_is_a_keyboard_stop() {
    let c = zoom_course();
    let mut p = started(&c);
    let stops = p.keyboard_objects();
    assert!(stops.contains(&"mug".to_owned()), "{stops:?}");
    assert!(!stops.contains(&"plain".to_owned()), "{stops:?}");
    p.handle(&click("mug"));
    assert!(
        p.keyboard_objects().is_empty(),
        "the slide is out of reach while zoomed"
    );
}

#[test]
fn the_slide_takes_no_clicks_hover_or_keys_while_zoomed() {
    let c = zoom_course();
    let mut p = started(&c);
    p.handle(&click("cat"));
    let before = hits(&p);
    p.handle(&click("other"));
    p.handle(&Input::HoverStart {
        object: "other".into(),
    });
    p.handle(&Input::Key { key: "x".into() });
    assert_eq!(hits(&p), before);
    assert_eq!(p.zoomed_object(), Some("cat"));
    assert_eq!(p.handle(&click("cat")), Vec::new(), "no second open");
}

#[test]
fn escape_and_close_zoom_close_it() {
    let c = zoom_course();
    let mut p = started(&c);
    p.handle(&click("cat"));
    let fx = p.handle(&Input::Key {
        key: "Escape".into(),
    });
    assert_eq!(p.zoomed_object(), None);
    assert_eq!(
        fx,
        vec![Effect::ZoomClosed {
            object: "cat".into()
        }]
    );
    p.handle(&click("cat"));
    let fx = p.handle(&Input::CloseZoom);
    assert_eq!(p.zoomed_object(), None);
    assert_eq!(
        fx,
        vec![Effect::ZoomClosed {
            object: "cat".into()
        }]
    );
    assert!(
        p.handle(&Input::CloseZoom).is_empty(),
        "closing twice is silent"
    );
    // The slide takes clicks again.
    p.handle(&click("other"));
    assert_eq!(hits(&p), 2 + 10);
}

#[test]
fn leaving_the_slide_clears_the_zoom() {
    let c = zoom_course();
    let mut p = started(&c);
    p.handle(&click("cat"));
    let fx = p.handle(&Input::Jump { slide: "s2".into() });
    assert_eq!(p.zoomed_object(), None);
    assert!(
        fx.contains(&Effect::ZoomClosed {
            object: "cat".into()
        }),
        "{fx:?}"
    );
}

#[test]
fn a_click_that_changes_slide_does_not_zoom() {
    let c = course_of(json!([
        { "id": "s1", "title": "One", "objects": [pic("cat", true)], "triggers": [
            { "when": { "event": "click", "object": "cat" },
              "action": { "action": "jump_to_slide", "target": { "id": "s2" } } }] },
        { "id": "s2", "title": "Two", "objects": [] }
    ]));
    let mut p = started(&c);
    p.handle(&click("cat"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(p.zoomed_object(), None);
}

#[test]
fn a_zoomable_picture_in_an_interactive_group_follows_the_group() {
    let c = course_of(json!([
        { "id": "s1", "title": "One", "groups": [{ "id": "g", "interactive": true }],
          "objects": [
            { "id": "cat", "group": "g", "kind": { "type": "image", "src": "m.png",
              "zoomable": true }, "frame": { "x": 0, "y": 0, "w": 50, "h": 50 } },
            { "id": "lab", "group": "g", "kind": { "type": "text", "text": "x" },
              "frame": { "x": 60, "y": 0, "w": 50, "h": 50 } }
        ] }
    ]));
    let mut p = started(&c);
    p.handle(&click("cat"));
    assert_eq!(p.zoomed_object(), None);
}

#[test]
fn escape_closes_the_zoom_before_the_lightbox() {
    let c = course_of(json!([
        { "id": "s1", "title": "One", "objects": [btn("open", 10)], "triggers": [
            { "when": { "event": "click", "object": "open" },
              "action": { "action": "lightbox_slide", "slide": "box" } }] },
        { "id": "box", "title": "Box", "objects": [pic("cat", true)] }
    ]));
    let mut p = started(&c);
    p.handle(&click("open"));
    assert!(p.lightbox_open());
    p.handle(&click("cat"));
    assert_eq!(p.zoomed_object(), Some("cat"));
    p.handle(&Input::Key {
        key: "Escape".into(),
    });
    assert_eq!(p.zoomed_object(), None);
    assert!(p.lightbox_open(), "first Escape closed only the picture");
    p.handle(&Input::Key {
        key: "Escape".into(),
    });
    assert!(!p.lightbox_open());
}

#[test]
fn a_picture_that_becomes_hidden_while_zoomed_closes_the_zoom() {
    let c = course_of(json!([
        { "id": "s1", "title": "One", "duration_ms": 5000, "objects": [pic("cat", true)],
          "triggers": [
            { "when": { "event": "timeline_reaches", "ms": 1000 },
              "action": { "action": "change_state", "object": "cat", "state": "hidden" } }] }
    ]));
    let mut p = started(&c);
    p.handle(&click("cat"));
    assert_eq!(p.zoomed_object(), Some("cat"));
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.zoomed_object(), None);
}

#[test]
fn the_zoom_is_not_saved_with_the_progress() {
    let c = zoom_course();
    let mut p = started(&c);
    let plain = crate::suspend::encode_suspend(&c, p.state());
    p.handle(&click("mug"));
    assert_eq!(p.zoomed_object(), Some("mug"));
    assert_eq!(crate::suspend::encode_suspend(&c, p.state()), plain);
}

// ----------------------------------------------------------------- button sets

fn radio(id: &str, y: u32, set: Option<&str>) -> Json {
    let mut o = json!({ "id": id, "kind": { "type": "button", "label": id },
        "states": [{ "name": "selected" }],
        "frame": { "x": 10, "y": y, "w": 80, "h": 30 } });
    if let Some(set) = set {
        o["button_set"] = json!(set);
    }
    o
}

fn set_course() -> Course {
    course_of(json!([
        { "id": "s1", "title": "One", "objects": [
            radio("a", 10, Some("size")), radio("b", 50, Some("size")), radio("c", 90, Some("size")),
            radio("free", 130, None), radio("other", 170, Some("colour")),
            radio("g1", 210, Some("pick")), radio("g2", 250, None), radio("solo", 290, Some("pick")),
            { "id": "dis", "initial_state": "disabled", "states": [{ "name": "selected" }, { "name": "disabled" }],
              "button_set": "size", "kind": { "type": "button", "label": "dis" },
              "frame": { "x": 300, "y": 10, "w": 80, "h": 30 } }
        ] },
    ]))
}

fn state_of(p: &Player<'_>, id: &str) -> String {
    p.object_state(id).unwrap_or("?").to_owned()
}

#[test]
fn choosing_a_set_member_deselects_the_others() {
    let c = set_course();
    let mut p = started(&c);
    p.handle(&click("a"));
    assert_eq!(state_of(&p, "a"), "selected");
    let fx = p.handle(&click("b"));
    assert_eq!(state_of(&p, "b"), "selected");
    assert_eq!(state_of(&p, "a"), "normal");
    assert!(
        fx.contains(&Effect::StateChanged {
            object: "a".into(),
            state: "normal".into()
        }),
        "{fx:?}"
    );
}

#[test]
fn clicking_the_selected_member_keeps_it_selected() {
    let c = set_course();
    let mut p = started(&c);
    p.handle(&click("a"));
    let fx = p.handle(&click("a"));
    assert_eq!(state_of(&p, "a"), "selected");
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::StateChanged { .. })),
        "{fx:?}"
    );
}

#[test]
fn objects_outside_the_set_still_toggle() {
    let c = set_course();
    let mut p = started(&c);
    p.handle(&click("a"));
    p.handle(&click("free"));
    assert_eq!(
        state_of(&p, "a"),
        "selected",
        "an unset object leaves the set alone"
    );
    p.handle(&click("other"));
    assert_eq!(state_of(&p, "a"), "selected", "another set leaves it alone");
    p.handle(&click("free"));
    assert_eq!(
        state_of(&p, "free"),
        "normal",
        "no set: the click still toggles"
    );
}

#[test]
fn a_set_leaves_disabled_peers_alone() {
    let c = set_course();
    let mut p = started(&c);
    p.handle(&click("a"));
    assert_eq!(state_of(&p, "dis"), "disabled");
}

#[test]
fn only_the_click_rule_deselects_peers() {
    let c = course_of(json!([
        { "id": "s1", "title": "One", "objects": [
            radio("a", 10, Some("size")), radio("b", 50, Some("size")),
            { "id": "setb", "kind": { "type": "button", "label": "x" },
              "frame": { "x": 300, "y": 10, "w": 80, "h": 30 } }
        ], "triggers": [
            { "when": { "event": "click", "object": "setb" },
              "action": { "action": "change_state", "object": "b", "state": "selected" } }
        ] }
    ]));
    let mut p = started(&c);
    p.handle(&click("a"));
    p.handle(&click("setb"));
    assert_eq!(state_of(&p, "b"), "selected");
    assert_eq!(
        state_of(&p, "a"),
        "selected",
        "a trigger does not apply the radio rule"
    );
}

#[test]
fn a_group_in_a_set_changes_once_for_all_its_members() {
    let mut course = serde_json::to_value(set_course()).expect("json");
    {
        course["scenes"][0]["slides"][0]["groups"] = json!([{ "id": "grp", "interactive": true }]);
        let objs = course["scenes"][0]["slides"][0]["objects"]
            .as_array_mut()
            .expect("objects");
        for o in objs.iter_mut() {
            if o["id"] == "g1" || o["id"] == "g2" {
                o["group"] = json!("grp");
            }
        }
    }
    let c = Course::from_json(&course.to_string()).expect("course");
    let mut p = started(&c);
    p.handle(&click("g1"));
    assert_eq!(state_of(&p, "grp"), "selected");
    let fx = p.handle(&click("solo"));
    assert_eq!(state_of(&p, "solo"), "selected");
    assert_eq!(state_of(&p, "grp"), "normal");
    let n = fx
        .iter()
        .filter(|e| matches!(e, Effect::StateChanged { object, .. } if object == "grp"))
        .count();
    assert_eq!(n, 1, "{fx:?}");
}

#[test]
fn resume_keeps_one_selected_member_per_set() {
    let mut course = serde_json::to_value(set_course()).expect("json");
    {
        let objs = course["scenes"][0]["slides"][0]["objects"]
            .as_array_mut()
            .expect("objects");
        for o in objs.iter_mut() {
            if o["id"] == "a" || o["id"] == "b" || o["id"] == "c" {
                o["initial_state"] = json!("selected");
            }
        }
    }
    let c = Course::from_json(&course.to_string()).expect("course");
    let p = started(&c);
    let saved = crate::suspend::encode_suspend(&c, p.state());
    let st = crate::suspend::decode_suspend(&c, &saved).expect("decode");
    let r = Player::resume(&c, st).expect("resume");
    assert_eq!(state_of(&r, "a"), "selected");
    assert_eq!(state_of(&r, "b"), "normal");
    assert_eq!(state_of(&r, "c"), "normal");
}
