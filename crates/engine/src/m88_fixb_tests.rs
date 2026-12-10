//! M88 review fixes (batch B): effects through Reset to Master and the Format Painter.

use coursecraft_course::{Effect3d, ObjectKind, Outline, Reflection};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

type Fx = (Option<Reflection>, Option<f32>, Option<Effect3d>);

fn fx_of(s: &Session, slide: &str, id: &str) -> Fx {
    match &s.course.slide(slide).unwrap().object(id).unwrap().0.kind {
        ObjectKind::Shape {
            reflection,
            soft_edge,
            effect_3d,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            effect_3d,
            ..
        }
        | ObjectKind::Image {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => (reflection.clone(), *soft_edge, effect_3d.clone()),
        other => panic!("no effects on {other:?}"),
    }
}

fn button_outline(s: &Session, id: &str) -> Option<Outline> {
    match &s.course.slide("slide1").unwrap().object(id).unwrap().0.kind {
        ObjectKind::Button { outline, .. } => outline.clone(),
        other => panic!("{other:?}"),
    }
}

fn add(s: &mut Session, slide: &str, id: &str, kind: Json) {
    ok(
        s,
        "object.add",
        json!({ "slide": slide, "id": id, "kind": kind,
                "frame": { "x": 10, "y": 20, "w": 200, "h": 100 } }),
    );
}

const FX: &str = r#"{ "reflection": {}, "soft_edge": 12, "effect_3d": { "rot_x": 20 } }"#;

fn with_fx(mut kind: Json) -> Json {
    let fx: Json = serde_json::from_str(FX).unwrap();
    for (k, v) in fx.as_object().unwrap() {
        kind[k] = v.clone();
    }
    kind
}

#[test]
fn reset_to_master_restores_shape_and_button_effects() {
    let mut s = Session::blank("Reset");
    ok(&mut s, "master.add", json!({ "title": "M", "id": "m1" }));
    let m = s.course.masters[0].id.clone();
    add(
        &mut s,
        &m,
        "box",
        with_fx(json!({ "type": "shape", "shape": "rectangle", "fill": "#112233" })),
    );
    add(
        &mut s,
        &m,
        "btn",
        with_fx(json!({ "type": "button", "label": "Go" })),
    );
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": m }),
    );
    add(
        &mut s,
        "slide1",
        "box",
        json!({ "type": "shape", "shape": "rectangle", "fill": "#FF0000" }),
    );
    add(
        &mut s,
        "slide1",
        "btn",
        json!({ "type": "button", "label": "Go" }),
    );
    assert_eq!(fx_of(&s, "slide1", "box"), (None, None, None));
    ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    for id in ["box", "btn"] {
        let (reflection, soft, e3) = fx_of(&s, "slide1", id);
        assert!(reflection.is_some(), "{id} reflection");
        assert_eq!(soft, Some(12.0), "{id} soft edge");
        assert_eq!(e3.map(|e| e.rot_x), Some(20.0), "{id} 3-D");
    }
}

#[test]
fn the_format_painter_carries_effects_and_button_borders() {
    let mut s = Session::blank("Painter");
    add(
        &mut s,
        "slide1",
        "b1",
        with_fx(json!({ "type": "button", "label": "A",
            "outline": { "color": "#00AA00", "width": 3.0 } })),
    );
    add(
        &mut s,
        "slide1",
        "b2",
        json!({ "type": "button", "label": "B" }),
    );
    add(
        &mut s,
        "slide1",
        "sh",
        json!({ "type": "shape", "shape": "rectangle", "fill": "#112233" }),
    );
    add(
        &mut s,
        "slide1",
        "pic",
        with_fx(json!({ "type": "image", "src": "media/p.png", "alt": "p" })),
    );
    add(
        &mut s,
        "slide1",
        "pic2",
        json!({ "type": "image", "src": "media/q.png", "alt": "q" }),
    );
    let paint = |s: &mut Session, from: &str, to: &str| {
        ok(
            s,
            "object.apply_style",
            json!({ "slide": "slide1", "source_slide": "slide1", "source": from, "objects": [to] }),
        );
    };
    paint(&mut s, "b1", "b2");
    assert!(button_outline(&s, "b2").is_some(), "button border copied");
    let (r, soft, e3) = fx_of(&s, "slide1", "b2");
    assert!(r.is_some() && soft == Some(12.0) && e3.is_some());
    // A button's effects reach a shape; its border does not.
    paint(&mut s, "b1", "sh");
    assert_eq!(fx_of(&s, "slide1", "sh").2.map(|e| e.rot_x), Some(20.0));
    // Picture to picture.
    paint(&mut s, "pic", "pic2");
    assert_eq!(fx_of(&s, "slide1", "pic2").1, Some(12.0));
    // Painting from a plain button clears the target's effects and border.
    add(
        &mut s,
        "slide1",
        "plain",
        json!({ "type": "button", "label": "P" }),
    );
    paint(&mut s, "plain", "b2");
    assert_eq!(fx_of(&s, "slide1", "b2"), (None, None, None));
    assert!(button_outline(&s, "b2").is_none());
}

#[test]
fn a_caption_style_patch_that_changes_nothing_leaves_no_undo_step() {
    let mut s = Session::blank("Captions");
    ok(
        &mut s,
        "course.set_player",
        json!({ "caption_style": { "size_permille": 70 } }),
    );
    let before = s.undo_len();
    ok(
        &mut s,
        "course.set_player",
        json!({ "caption_style": { "size_permille": 70 } }),
    );
    assert_eq!(s.undo_len(), before, "same size: no step");
    ok(
        &mut s,
        "course.set_player",
        json!({ "caption_style": { "size_permille": 80 } }),
    );
    assert_eq!(s.undo_len(), before + 1, "a real change is one step");
}

#[test]
fn a_lowercase_caption_colour_is_accepted_and_stored_upper_case() {
    let mut s = Session::blank("Captions");
    ok(
        &mut s,
        "course.set_player",
        json!({ "caption_style": { "text_color": "#ffcc00", "background_color": "#0a0b0c" } }),
    );
    let style = &s.course.player.caption_style;
    assert_eq!(style.text_color, "#FFCC00");
    assert_eq!(style.background_color, "#0A0B0C");
    assert!(s.course.first_error().is_none());
}
