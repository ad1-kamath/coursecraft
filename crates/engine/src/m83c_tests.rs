//! M83 step C commands: Zoom Picture (`image.set_style` `zoomable`), button icons and
//! button sets. One undo step each; bad input changes nothing.

use coursecraft_course::ObjectKind;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn with_image() -> Session {
    let mut s = Session::blank("Zoom");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic",
            "kind": { "type": "image", "src": "media/pic.png", "alt": "A picture" },
            "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
        }),
    );
    s
}

fn zoomable(s: &Session) -> bool {
    match &s
        .course
        .slide("slide1")
        .expect("slide")
        .object("pic")
        .expect("pic")
        .0
        .kind
    {
        ObjectKind::Image { zoomable, .. } => *zoomable,
        _ => panic!("not an image"),
    }
}

#[test]
fn zoom_picture_toggles_with_one_undo_step() {
    let mut s = with_image();
    let before = s.course.clone();
    assert!(!zoomable(&s));
    let r = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    assert_eq!(r["changed"], 1);
    assert!(zoomable(&s));
    // Setting it again changes nothing and leaves no undo step.
    let steps = s.undo_len();
    let r = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    assert_eq!(r["changed"], 0);
    assert_eq!(s.undo_len(), steps);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    assert!(zoomable(&s));
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": false }),
    );
    assert!(!zoomable(&s));
}

#[test]
fn zoomable_is_saved_and_omitted_when_false() {
    let mut s = with_image();
    let off = s.course.to_json().expect("json");
    assert!(!off.contains("zoomable"), "omitted when false");
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    let on = s.course.to_json().expect("json");
    assert!(on.contains("\"zoomable\": true") || on.contains("\"zoomable\":true"));
    let back = coursecraft_course::Course::from_json(&on).expect("reload");
    assert_eq!(back, s.course);
}

fn with_buttons() -> Session {
    let mut s = Session::blank("Sets");
    for id in ["b1", "b2"] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1", "id": id,
                "kind": { "type": "button", "label": id },
                "frame": { "x": 10, "y": 20, "w": 100, "h": 30 }
            }),
        );
    }
    s
}

fn set_of(s: &Session, id: &str) -> Option<String> {
    s.course
        .slide("slide1")
        .expect("slide")
        .object(id)
        .expect("object")
        .0
        .button_set
        .clone()
}

#[test]
fn button_set_is_set_cleared_and_undone_in_one_step() {
    let mut s = with_buttons();
    let steps = s.undo_len();
    ok(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "b1", "button_set": "  size  " }),
    );
    assert_eq!(
        set_of(&s, "b1").as_deref(),
        Some("size"),
        "names are trimmed"
    );
    assert_eq!(s.undo_len(), steps + 1);
    ok(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "b1", "button_set": "" }),
    );
    assert_eq!(set_of(&s, "b1"), None, "an empty name leaves the set");
    s.undo().expect("undo");
    assert_eq!(set_of(&s, "b1").as_deref(), Some("size"));
    s.undo().expect("undo");
    assert_eq!(set_of(&s, "b1"), None);
}

#[test]
fn button_set_refuses_a_long_name_and_a_wrong_type() {
    let mut s = with_buttons();
    let long = "x".repeat(coursecraft_course::BUTTON_SET_MAX_NAME + 1);
    for bad in [json!(long), json!(5)] {
        let before = s.course.clone();
        assert!(
            s.execute(
                "object.update",
                &json!({ "slide": "slide1", "object": "b2", "button_set": bad })
            )
            .is_err()
        );
        assert_eq!(s.course, before, "a refused command changes nothing");
    }
}

fn icon_of(s: &Session, id: &str) -> Option<coursecraft_course::ButtonIcon> {
    match &s
        .course
        .slide("slide1")
        .expect("slide")
        .object(id)
        .expect("object")
        .0
        .kind
    {
        ObjectKind::Button { icon, .. } => icon.clone(),
        _ => panic!("not a button"),
    }
}

#[test]
fn button_icon_is_added_restyled_and_removed_with_undo() {
    use coursecraft_course::ButtonIconPosition as Pos;
    let mut s = with_buttons();
    // A first icon needs a name.
    assert!(
        s.execute(
            "button.set_icon",
            &json!({ "slide": "slide1", "object": "b1", "position": "right" })
        )
        .is_err()
    );
    let steps = s.undo_len();
    let r = ok(
        &mut s,
        "button.set_icon",
        json!({ "slide": "slide1", "object": "b1", "name": "arrow_forward",
                "position": "right", "color": "#FF0000" }),
    );
    assert_eq!(r["changed"], 1);
    assert_eq!(s.undo_len(), steps + 1);
    let icon = icon_of(&s, "b1").expect("icon");
    assert_eq!(icon.name, "arrow_forward");
    assert_eq!(icon.position, Pos::Right);
    assert!(!icon.path.is_empty() && icon.path.len() <= coursecraft_course::ICON_MAX_PATH);
    assert_eq!(icon.color.as_ref().map(|c| c.0.as_str()), Some("#FF0000"));
    // Colour back to the label's, position changed: still one step.
    ok(
        &mut s,
        "button.set_icon",
        json!({ "slide": "slide1", "object": "b1", "position": "only", "color": null }),
    );
    let icon = icon_of(&s, "b1").expect("icon");
    assert_eq!((icon.position, icon.color), (Pos::Only, None));
    // A repeat changes nothing and records no step.
    let steps = s.undo_len();
    let r = ok(
        &mut s,
        "button.set_icon",
        json!({ "slide": "slide1", "object": "b1", "position": "only" }),
    );
    assert_eq!(r["changed"], 0);
    assert_eq!(s.undo_len(), steps);
    ok(
        &mut s,
        "button.set_icon",
        json!({ "slide": "slide1", "object": "b1", "icon": null }),
    );
    assert_eq!(icon_of(&s, "b1"), None);
    s.undo().expect("undo remove");
    assert!(icon_of(&s, "b1").is_some());
    let json_text = s.course.to_json().expect("json");
    assert!(json_text.contains("\"icon\""), "{json_text}");
}

#[test]
fn button_icon_refuses_bad_input_and_changes_nothing() {
    let mut s = with_buttons();
    let before = s.course.clone();
    for bad in [
        json!({ "slide": "slide1", "object": "b1", "name": "no_such_icon_here" }),
        json!({ "slide": "slide1", "object": "b1", "name": "home", "color": "red" }),
        json!({ "slide": "slide1", "object": "b1", "name": "home", "position": "middle" }),
    ] {
        assert!(s.execute("button.set_icon", &bad).is_err(), "{bad}");
        assert_eq!(s.course, before);
    }
    let mut s = with_image();
    assert!(
        s.execute(
            "button.set_icon",
            &json!({ "slide": "slide1", "object": "pic", "name": "home" })
        )
        .is_err(),
        "a picture is not a button"
    );
}
