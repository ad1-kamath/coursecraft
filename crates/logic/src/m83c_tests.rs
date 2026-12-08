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
