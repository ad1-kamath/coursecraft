//! M41 task 8: master Preserve, Title checkbox and Insert Placeholder, plus
//! filling a placeholder on a slide that uses the master.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::Session;
use coursecraft_course::{ObjectKind, PlaceholderKind};
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn err(s: &mut Session, id: &str, p: Json) -> crate::EngineError {
    match s.execute(id, &p) {
        Ok(v) => panic!("{id} unexpectedly succeeded: {v}"),
        Err(e) => e,
    }
}

fn add_master(s: &mut Session, title: &str) -> String {
    ok(s, "master.add", json!({ "title": title }))["id"]
        .as_str()
        .expect("master id")
        .to_owned()
}

fn master<'a>(s: &'a Session, id: &str) -> &'a coursecraft_course::Slide {
    s.course.master(id).expect("master")
}

/// Session with master `m` (in use by slide1) and a second unused master.
fn setup() -> (Session, String, String) {
    let mut s = Session::blank("M41 placeholders");
    let used = add_master(&mut s, "Used");
    let unused = add_master(&mut s, "Unused");
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": used }),
    );
    (s, used, unused)
}

fn kind_tag(object: &coursecraft_course::Object) -> &'static str {
    match &object.kind {
        ObjectKind::Text { .. } => "text",
        ObjectKind::Image { .. } => "image",
        ObjectKind::Video { .. } => "video",
        _ => "other",
    }
}

#[test]
fn preserve_flag_sets_serializes_and_undoes() {
    let (mut s, used, _) = setup();
    let before = s.course.clone();
    ok(
        &mut s,
        "master.update",
        json!({ "master": used, "preserve": true }),
    );
    assert!(master(&s, &used).preserve);
    let value = serde_json::to_value(&s.course).expect("course json");
    assert_eq!(value["masters"][0]["preserve"], json!(true));
    s.undo().unwrap();
    assert_eq!(s.course, before);
    assert!(!master(&s, &used).preserve);
    // Omitted from JSON when false, so old courses stay byte-identical.
    let value = serde_json::to_value(&s.course).expect("course json");
    assert!(value["masters"][0].get("preserve").is_none());
}

#[test]
fn master_update_unknown_master_and_missing_preserve_are_errors() {
    let (mut s, used, _) = setup();
    let before = s.course.clone();
    err(
        &mut s,
        "master.update",
        json!({ "master": "nope", "preserve": true }),
    );
    err(&mut s, "master.update", json!({ "master": used }));
    err(
        &mut s,
        "master.update",
        json!({ "master": used, "preserve": "yes" }),
    );
    assert_eq!(s.course, before);
}

#[test]
fn delete_unused_removes_only_unused_unpreserved_masters() {
    let (mut s, used, unused) = setup();
    let preserved = add_master(&mut s, "Kept");
    ok(
        &mut s,
        "master.update",
        json!({ "master": preserved, "preserve": true }),
    );
    // A template using a master counts as using it.
    let templated = add_master(&mut s, "Templated");
    let mut template = master(&s, &templated).clone();
    template.id = "tpl1".into();
    template.title = "Tpl".into();
    template.master = Some(templated.clone());
    s.course.templates.push(template);

    let before = s.course.clone();
    let removed = ok(&mut s, "master.delete_unused", json!({}))["removed"]
        .as_array()
        .expect("removed list")
        .clone();
    assert_eq!(removed, vec![json!(unused.clone())]);
    assert!(s.course.master(&used).is_some());
    assert!(s.course.master(&preserved).is_some());
    assert!(s.course.master(&templated).is_some());
    assert!(s.course.master(&unused).is_none());

    // Nothing left to remove is not an error.
    let again = ok(&mut s, "master.delete_unused", json!({}));
    assert_eq!(again["removed"], json!([]));

    // One undo step restores the removed master (the second, empty call added none).
    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn add_placeholder_creates_matching_object_for_each_kind() {
    let (mut s, used, _) = setup();
    for (kind_name, want_kind, want_tag) in [
        ("text", PlaceholderKind::Text, "text"),
        ("picture", PlaceholderKind::Picture, "image"),
        ("media", PlaceholderKind::Media, "video"),
        ("content", PlaceholderKind::Content, "text"),
    ] {
        let id = ok(
            &mut s,
            "master.add_placeholder",
            json!({ "master": used, "kind": kind_name }),
        )["id"]
            .as_str()
            .expect("placeholder id")
            .to_owned();
        let object = master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == id)
            .expect("placeholder object");
        assert_eq!(object.placeholder, Some(want_kind), "{kind_name}");
        assert_eq!(kind_tag(object), want_tag, "{kind_name}");
        assert!(object.frame.w > 0.0 && object.frame.h > 0.0, "{kind_name}");
        assert!(
            object.frame.x >= 0.0 && object.frame.y >= 0.0,
            "{kind_name}"
        );
    }
    assert!(s.course.is_playable(), "course with placeholders validates");
}

#[test]
fn add_placeholder_custom_frame_and_hostile_params() {
    let (mut s, used, _) = setup();
    let id = ok(
        &mut s,
        "master.add_placeholder",
        json!({
            "master": used, "kind": "text", "id": "my_ph",
            "frame": { "x": 100, "y": 120, "w": 400, "h": 90 }
        }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert_eq!(id, "my_ph");
    let object = master(&s, &used)
        .objects
        .iter()
        .find(|o| o.id == "my_ph")
        .expect("placeholder");
    assert_eq!(object.frame.x, 100.0);
    assert_eq!(object.frame.w, 400.0);

    let before = s.course.clone();
    // Id clash on the master.
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "text", "id": "my_ph" }),
    );
    // Unknown kind and unknown master.
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "chart" }),
    );
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": "nope", "kind": "text" }),
    );
    // Wrong-typed params.
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": 7 }),
    );
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "text", "frame": "big" }),
    );
    assert_eq!(s.course, before);
}

#[test]
fn set_title_placeholder_adds_once_and_removes() {
    let (mut s, used, _) = setup();
    let first = ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": used, "enabled": true }),
    )["id"]
        .as_str()
        .expect("title id")
        .to_owned();
    let object = master(&s, &used)
        .objects
        .iter()
        .find(|o| o.id == first)
        .expect("title placeholder");
    assert_eq!(object.placeholder, Some(PlaceholderKind::Title));
    assert_eq!(kind_tag(object), "text");

    // Enabling again changes nothing and returns the same id; a direct
    // add_placeholder of a second title is refused.
    let second = ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": used, "enabled": true }),
    )["id"]
        .as_str()
        .expect("title id")
        .to_owned();
    assert_eq!(first, second);
    err(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "title" }),
    );
    assert_eq!(
        master(&s, &used)
            .objects
            .iter()
            .filter(|o| o.placeholder == Some(PlaceholderKind::Title))
            .count(),
        1
    );

    let before = s.course.clone();
    let removed = ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": used, "enabled": false }),
    );
    assert_eq!(removed["id"], Json::Null);
    assert!(
        master(&s, &used)
            .objects
            .iter()
            .all(|o| o.placeholder != Some(PlaceholderKind::Title))
    );
    s.undo().unwrap();
    assert_eq!(s.course, before);

    err(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": "nope", "enabled": true }),
    );
    err(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": used }),
    );
}

/// Add a text placeholder with distinctive formatting to the used master.
fn styled_text_placeholder(s: &mut Session, used: &str) -> String {
    let id = ok(
        s,
        "master.add_placeholder",
        json!({
            "master": used, "kind": "text", "id": "ph_text",
            "frame": { "x": 100, "y": 120, "w": 400, "h": 90 }
        }),
    )["id"]
        .as_str()
        .expect("placeholder id")
        .to_owned();
    ok(
        s,
        "object.update",
        json!({
            "slide": used, "object": id,
            "kind": { "type": "text", "text": "",
                "style": { "font": "Inter", "size": 31, "color": "#FF0000", "bold": true } }
        }),
    );
    id
}

fn slide_object<'a>(s: &'a Session, slide: &str, id: &str) -> &'a coursecraft_course::Object {
    s.course
        .play_slide(slide)
        .expect("slide")
        .object(id)
        .expect("object on slide")
        .0
}

#[test]
fn fill_text_placeholder_copies_frame_and_formatting_in_one_undo() {
    let (mut s, used, _) = setup();
    let ph = styled_text_placeholder(&mut s, &used);
    let before = s.course.clone();
    let filled = ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": ph }),
    );
    assert_eq!(filled["id"], json!(ph));
    let object = slide_object(&s, "slide1", &ph);
    assert_eq!(object.placeholder, None);
    assert_eq!(object.frame.x, 100.0);
    assert_eq!(object.frame.y, 120.0);
    assert_eq!(object.frame.w, 400.0);
    match &object.kind {
        ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "");
            assert_eq!(style.size, 31.0);
            assert_eq!(style.color.0, "#FF0000");
            assert!(style.bold);
        }
        other => panic!("filled kind is {other:?}"),
    }
    assert!(s.course.is_playable());
    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn fill_title_placeholder_prefills_the_slide_title() {
    let (mut s, used, _) = setup();
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "title": "My Title" }),
    );
    let title_id = ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": used, "enabled": true }),
    )["id"]
        .as_str()
        .expect("title id")
        .to_owned();
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": title_id }),
    );
    let object = slide_object(&s, "slide1", &title_id);
    match &object.kind {
        ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "My Title");
            assert!(style.bold, "title placeholder starts bold");
        }
        other => panic!("filled kind is {other:?}"),
    }
}

#[test]
fn fill_picture_and_media_require_the_picked_kind() {
    let (mut s, used, _) = setup();
    let pic = ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "picture", "id": "ph_pic" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let before = s.course.clone();
    // No kind, and the wrong kind, both refuse cleanly.
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": pic }),
    );
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": pic,
            "kind": { "type": "text", "text": "hi" }
        }),
    );
    assert_eq!(s.course, before);

    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": pic,
            "kind": { "type": "image", "src": "pic.png", "alt": "A picture" }
        }),
    );
    let object = slide_object(&s, "slide1", &pic);
    match &object.kind {
        ObjectKind::Image { src, .. } => assert_eq!(src, "pic.png"),
        other => panic!("filled kind is {other:?}"),
    }
    let pic_frame = master(&s, &used)
        .objects
        .iter()
        .find(|o| o.id == pic)
        .expect("placeholder")
        .frame;
    assert_eq!(object.frame, pic_frame);

    let media = ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "media", "id": "ph_media" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": media,
            "kind": { "type": "image", "src": "pic.png", "alt": "" }
        }),
    );
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": media,
            "kind": { "type": "video", "src": "movie.mp4", "autoplay": false }
        }),
    );
    let object = slide_object(&s, "slide1", &media);
    match &object.kind {
        ObjectKind::Video { src, .. } => assert_eq!(src, "movie.mp4"),
        other => panic!("filled kind is {other:?}"),
    }
    assert!(s.course.is_playable());
}

#[test]
fn fill_content_defaults_to_text_and_accepts_a_picture() {
    let (mut s, used, _) = setup();
    let ph = ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "content", "id": "ph_content" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": ph }),
    );
    assert_eq!(kind_tag(slide_object(&s, "slide1", &ph)), "text");

    let ph2 = ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": used, "kind": "content", "id": "ph_content2" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    // A video does not fit a content placeholder.
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": ph2,
            "kind": { "type": "video", "src": "m.mp4", "autoplay": false }
        }),
    );
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": "slide1", "placeholder": ph2,
            "kind": { "type": "image", "src": "p.png", "alt": "" }
        }),
    );
    assert_eq!(kind_tag(slide_object(&s, "slide1", &ph2)), "image");
}

#[test]
fn fill_refuses_id_clash_unknowns_and_non_placeholders() {
    let (mut s, used, _) = setup();
    let ph = styled_text_placeholder(&mut s, &used);
    // A plain master object is not a placeholder.
    let plain = ok(
        &mut s,
        "object.add",
        json!({
            "slide": used,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
            "frame": { "x": 10, "y": 10, "w": 50, "h": 50 }
        }),
    )["id"]
        .as_str()
        .expect("shape id")
        .to_owned();
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": plain }),
    );
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "nope", "placeholder": ph }),
    );
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "nope" }),
    );
    // Filling happens on a slide using the master, not in Master View.
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": used, "placeholder": ph }),
    );

    // The slide already has an object with the placeholder's id: refuse cleanly.
    ok(
        &mut s,
        "object.add",
        json!({
            "id": ph, "slide": "slide1",
            "kind": { "type": "text", "text": "mine" },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 }
        }),
    );
    let before = s.course.clone();
    err(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": ph }),
    );
    assert_eq!(s.course, before);
}

#[test]
fn filled_placeholder_resets_to_master_for_free() {
    // Task 1's slide.reset_to_master restores frame and formatting for slide
    // objects sharing a master object's id — a filled placeholder is exactly
    // that, so reset works on it with no extra code.
    let (mut s, used, _) = setup();
    let ph = styled_text_placeholder(&mut s, &used);
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": ph }),
    );
    // Move it and restyle it (keeping its own text).
    ok(
        &mut s,
        "object.set_frame",
        json!({
            "slide": "slide1", "object": ph,
            "frame": { "x": 500, "y": 400, "w": 200, "h": 60 }
        }),
    );
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1", "object": ph,
            "kind": { "type": "text", "text": "Hello",
                "style": { "font": "Inter", "size": 10, "color": "#111111" } }
        }),
    );
    let result = ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    assert_eq!(result["master"], json!(used));
    assert!(result["reset"].as_u64().expect("reset count") >= 1);
    let object = slide_object(&s, "slide1", &ph);
    assert_eq!(object.frame.x, 100.0);
    assert_eq!(object.frame.y, 120.0);
    assert_eq!(object.frame.w, 400.0);
    match &object.kind {
        ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "Hello", "reset keeps the slide object's content");
            assert_eq!(style.size, 31.0, "reset restores placeholder formatting");
            assert_eq!(style.color.0, "#FF0000");
        }
        other => panic!("filled kind is {other:?}"),
    }
}

#[test]
fn object_add_update_and_paste_refuse_placeholders_off_masters() {
    let (mut s, used, _) = setup();
    let text_kind = json!({ "type": "text", "text": "" });
    let frame = json!({ "x": 10, "y": 10, "w": 200, "h": 50 });

    // object.add on a slide refuses a placeholder; on the master it works.
    let before = s.course.clone();
    err(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "kind": text_kind, "frame": frame,
            "placeholder": "text"
        }),
    );
    assert_eq!(s.course, before);
    let ph = ok(
        &mut s,
        "object.add",
        json!({
            "slide": used, "kind": text_kind, "frame": frame,
            "placeholder": "text", "id": "ph_via_add"
        }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert_eq!(
        master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == ph)
            .expect("placeholder via add")
            .placeholder,
        Some(PlaceholderKind::Text)
    );
    // Mismatched kind on the master refuses too.
    err(
        &mut s,
        "object.add",
        json!({
            "slide": used, "kind": text_kind, "frame": frame,
            "placeholder": "picture"
        }),
    );
    err(
        &mut s,
        "object.add",
        json!({
            "slide": used, "kind": text_kind, "frame": frame,
            "placeholder": "chart"
        }),
    );

    // object.update: setting on a slide refuses; on the master it sets and clears.
    let slide_text = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "kind": text_kind, "frame": frame, "id": "slide_text"
        }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    err(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": slide_text, "placeholder": "text" }),
    );
    err(
        &mut s,
        "object.update",
        json!({ "slide": used, "object": ph, "placeholder": "media" }),
    );
    ok(
        &mut s,
        "object.update",
        json!({ "slide": used, "object": ph, "placeholder": null }),
    );
    assert_eq!(
        master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == ph)
            .expect("object")
            .placeholder,
        None
    );
    ok(
        &mut s,
        "object.update",
        json!({ "slide": used, "object": ph, "placeholder": "content" }),
    );
    assert_eq!(
        master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == ph)
            .expect("object")
            .placeholder,
        Some(PlaceholderKind::Content)
    );

    // object.paste: a placeholder payload refuses on a slide, lands on the master.
    let payload = serde_json::to_value(
        master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == ph)
            .expect("placeholder")
            .clone(),
    )
    .expect("object json");
    let before = s.course.clone();
    err(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": [payload.clone()] }),
    );
    assert_eq!(s.course, before);
    let pasted = ok(
        &mut s,
        "object.paste",
        json!({ "slide": used, "objects": [payload] }),
    );
    let pasted_id = pasted["id"].as_str().expect("pasted id").to_owned();
    assert_ne!(pasted_id, ph);
    assert_eq!(
        master(&s, &used)
            .objects
            .iter()
            .find(|o| o.id == pasted_id)
            .expect("pasted object")
            .placeholder,
        Some(PlaceholderKind::Content)
    );
    assert!(s.course.is_playable());
}
