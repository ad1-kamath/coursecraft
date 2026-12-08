//! `image.set_style`: one undo step, null clears, bad input changes nothing.

use coursecraft_course::{ObjectKind, PictureAdjust, Recolor, ShapeKind};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn with_image() -> Session {
    let mut s = Session::blank("Style");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "pic",
            "kind": { "type": "image", "src": "media/pic.png", "alt": "A picture" },
            "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
        }),
    );
    s
}

fn picture(s: &Session) -> (Option<PictureAdjust>, Option<ShapeKind>, bool, bool, bool) {
    let object = &s
        .course
        .slide("slide1")
        .expect("slide")
        .object("pic")
        .expect("pic")
        .0;
    let (adjust, shape, outline) = match &object.kind {
        ObjectKind::Image {
            adjust,
            shape,
            outline,
            ..
        } => (adjust.clone(), *shape, outline.is_some()),
        _ => (None, None, false),
    };
    (
        adjust,
        shape,
        outline,
        object.shadow.is_some(),
        object.glow.is_some(),
    )
}

#[test]
fn sets_every_field_in_one_undo_step() {
    let mut s = with_image();
    let before = s.course.clone();
    let result = ok(
        &mut s,
        "image.set_style",
        json!({
            "slide": "slide1",
            "object": "pic",
            "adjust": { "brightness": 0.4, "contrast": -0.2, "recolor": { "type": "sepia" } },
            "shape": "ellipse",
            "outline": { "color": "#FF0000", "width": 4 },
            "shadow": { "color": "#00000080", "offset_x": 4, "offset_y": 4, "blur": 8 },
            "glow": { "color": "#FFFF00", "size": 10 }
        }),
    );
    assert_eq!(result["changed"], 1);
    let (adjust, shape, outline, shadow, glow) = picture(&s);
    let adjust = adjust.expect("adjust");
    assert!((adjust.brightness - 0.4).abs() < 1e-6);
    assert_eq!(adjust.recolor, Recolor::Sepia);
    assert_eq!(shape, Some(ShapeKind::Ellipse));
    assert!(outline && shadow && glow);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    assert!(picture(&s).0.is_some());
}

#[test]
fn missing_fields_stay_and_null_clears() {
    let mut s = with_image();
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "adjust": { "contrast": 0.3 }, "shape": "ellipse" }),
    );
    // Only the shadow changes: adjust and shape are kept.
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic",
            "shadow": { "color": "#000000", "offset_x": 2, "offset_y": 2, "blur": 4 } }),
    );
    let (adjust, shape, _, shadow, _) = picture(&s);
    assert!(adjust.is_some() && shape.is_some() && shadow);
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "adjust": null, "shape": null, "shadow": null }),
    );
    assert_eq!(picture(&s), (None, None, false, false, false));
}

#[test]
fn neutral_adjust_is_stored_as_none_and_is_not_an_undo_step() {
    let mut s = with_image();
    let before = s.course.clone();
    let result = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "adjust": { "brightness": 0, "contrast": 0 } }),
    );
    assert_eq!(result["changed"], 0);
    assert_eq!(s.course, before);
    // Nothing was recorded, so undo has nothing of ours to take back.
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "adjust": { "brightness": 0.1 } }),
    );
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn hostile_numbers_are_capped() {
    let mut s = with_image();
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "adjust": { "brightness": 1e30, "contrast": -1e30 } }),
    );
    let adjust = picture(&s).0.expect("adjust");
    assert_eq!((adjust.brightness, adjust.contrast), (1.0, -1.0));
    assert!(s.course.first_error().is_none());
}

#[test]
fn refuses_bad_input_and_changes_nothing() {
    let mut s = with_image();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "box",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
            "frame": { "x": 10, "y": 10, "w": 100, "h": 80 }
        }),
    );
    let before = s.course.clone();
    for params in [
        // No field at all.
        json!({ "slide": "slide1", "object": "pic" }),
        // Not an image.
        json!({ "slide": "slide1", "object": "box", "adjust": { "brightness": 0.1 } }),
        // One bad object among good ones: nothing is changed.
        json!({ "slide": "slide1", "objects": ["pic", "box"], "adjust": { "brightness": 0.1 } }),
        json!({ "slide": "slide1", "object": "pic", "adjust": { "recolor": { "type": "neon" } } }),
        json!({ "slide": "slide1", "object": "pic", "adjust": { "brightness": "lots" } }),
        json!({ "slide": "slide1", "object": "pic", "adjust": { "recolor": { "type": "duotone", "color": "blue-ish" } } }),
        json!({ "slide": "slide1", "object": "pic", "shape": "no_such_shape" }),
        json!({ "slide": "slide1", "object": "ghost", "adjust": { "brightness": 0.1 } }),
    ] {
        assert!(s.execute("image.set_style", &params).is_err(), "{params}");
        assert_eq!(s.course, before, "{params}");
    }
}

#[test]
fn styles_several_pictures_at_once() {
    let mut s = with_image();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic2",
            "kind": { "type": "image", "src": "media/other.png", "alt": "Another" },
            "frame": { "x": 300, "y": 20, "w": 200, "h": 100 }
        }),
    );
    let result = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "objects": ["pic", "pic2"], "adjust": { "recolor": { "type": "greyscale" } } }),
    );
    assert_eq!(result["changed"], 2);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(picture(&s).0, None);
}

#[test]
fn m84_s1_image_set_style_frame_and_zoomable_undo() {
    let cmd = crate::registry()
        .iter()
        .find(|c| c.id == "image.set_style")
        .expect("image.set_style in registry");
    assert!(
        cmd.params.contains("\"frame\"") && cmd.params.contains("\"zoomable\""),
        "image.set_style REGISTRY params must document both frame and zoomable: {}",
        cmd.params
    );

    let mut s = with_image();
    ok(
        &mut s,
        "image.set_style",
        json!({
            "slide": "slide1",
            "object": "pic",
            "frame": { "kind": "gallery_mat", "color": "#112233", "thickness": 1.5 },
            "zoomable": true
        }),
    );
    let pic = &s
        .course
        .slide("slide1")
        .unwrap()
        .object("pic")
        .unwrap()
        .0
        .kind;
    assert!(matches!(
        pic,
        ObjectKind::Image {
            zoomable: true,
            frame: Some(f),
            ..
        } if f.kind == coursecraft_course::FrameKind::GalleryMat
    ));
    ok(&mut s, "edit.undo", json!({}));
    let pic = &s
        .course
        .slide("slide1")
        .unwrap()
        .object("pic")
        .unwrap()
        .0
        .kind;
    assert!(matches!(
        pic,
        ObjectKind::Image {
            zoomable: false,
            frame: None,
            ..
        }
    ));
}
