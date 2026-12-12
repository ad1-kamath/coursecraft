//! GitHub #37: a text placeholder's "Click to add…" prompt sits where typed text will go.

use crate::canvas::placeholder_prompt_placement;
use egui::{Align, Rect, pos2};

fn text_placeholder(style: serde_json::Value) -> coursecraft_course::Object {
    serde_json::from_value(serde_json::json!({
        "id": "ph", "frame": { "x": 0, "y": 0, "w": 400, "h": 100 }, "placeholder": "title",
        "kind": { "type": "text", "text": "", "style": style }
    }))
    .expect("placeholder object")
}

#[test]
fn gh37_prompt_follows_the_text_box_alignment() {
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 100.0));
    let top_left =
        placeholder_prompt_placement(&text_placeholder(serde_json::json!({})), rect, 1.0);
    assert_eq!((top_left.halign, top_left.valign), (Align::Min, Align::Min));
    assert_eq!(top_left.rect, rect);

    let centred = placeholder_prompt_placement(
        &text_placeholder(serde_json::json!({ "align": "center", "valign": "middle" })),
        rect,
        1.0,
    );
    assert_eq!(
        (centred.halign, centred.valign),
        (Align::Center, Align::Center)
    );

    let bottom_right = placeholder_prompt_placement(
        &text_placeholder(serde_json::json!({ "align": "right", "valign": "bottom" })),
        rect,
        1.0,
    );
    assert_eq!(
        (bottom_right.halign, bottom_right.valign),
        (Align::Max, Align::Max)
    );
}

#[test]
fn gh37_prompt_keeps_inside_the_insets_at_the_canvas_scale() {
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 100.0));
    let object = text_placeholder(serde_json::json!({
        "insets": { "left": 10, "top": 5, "right": 20, "bottom": 5 }
    }));
    let placed = placeholder_prompt_placement(&object, rect, 2.0);
    assert_eq!(
        placed.rect,
        Rect::from_min_max(pos2(20.0, 10.0), pos2(360.0, 90.0))
    );
}

#[test]
fn gh37_picture_placeholder_prompt_stays_centred() {
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 100.0));
    let object: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "pic", "frame": { "x": 0, "y": 0, "w": 400, "h": 100 }, "placeholder": "picture",
        "kind": { "type": "image", "src": "" }
    }))
    .expect("picture placeholder");
    let placed = placeholder_prompt_placement(&object, rect, 1.0);
    assert_eq!(
        (placed.halign, placed.valign),
        (Align::Center, Align::Center)
    );
}
