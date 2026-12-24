//! M110 s1: applying a theme to a whole course.

use serde_json::{Value, json};

use crate::{Color, Course, ObjectKind, Theme, apply_theme, contrast_ratio, parse_color};

fn course(objects: Value, extra: Value) -> Course {
    let mut doc = json!({
        "schema_version": 1,
        "id": "c",
        "title": "Course",
        "theme": { "accent": "#AA0000", "background": "#FFFFFF", "text": "#111111" },
        "scenes": [ { "id": "sc", "title": "Main", "slides": [
            { "id": "s1", "title": "One", "objects": objects }
        ] } ]
    });
    if let (Some(doc), Some(extra)) = (doc.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            doc.insert(k.clone(), v.clone());
        }
    }
    Course::from_json(&doc.to_string()).unwrap_or_else(|e| panic!("fixture: {e}"))
}

fn theme(course: &Course, change: Value) -> Theme {
    let mut value = serde_json::to_value(&course.theme).unwrap_or_default();
    if let (Some(value), Some(change)) = (value.as_object_mut(), change.as_object()) {
        for (k, v) in change {
            value.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value(value).unwrap_or_else(|e| panic!("theme: {e}"))
}

fn apply(course: &Course, change: Value) -> (Value, crate::ThemeReport) {
    let (out, report) =
        apply_theme(course, &theme(course, change)).unwrap_or_else(|e| panic!("apply: {e}"));
    (serde_json::to_value(&out).unwrap_or_default(), report)
}

fn shape(id: &str, fill: &str) -> Value {
    json!({ "id": id, "kind": { "type": "shape", "shape": "rectangle", "fill": fill },
            "frame": { "x": 0, "y": 0, "w": 50, "h": 50 } })
}

fn text(id: &str, font: &str, color: &str, x: u32) -> Value {
    json!({ "id": id, "kind": { "type": "text", "text": "Hello",
            "style": { "font": font, "size": 20, "color": color } },
            "frame": { "x": x, "y": 300, "w": 100, "h": 40 } })
}

fn at<'a>(value: &'a Value, path: &str) -> &'a str {
    value.pointer(path).and_then(Value::as_str).unwrap_or("")
}

const OBJECTS: &str = "/scenes/0/slides/0/objects";

#[test]
fn m110_s1_colours_map_at_once_and_keep_alpha() {
    let c = course(
        json!([
            shape("a", "#aa0000"),
            shape("b", "#FFFFFF80"),
            shape("u", "#123456")
        ]),
        json!({}),
    );
    // Accent takes the old background colour and background takes black: a
    // one-after-the-other replacement would turn the accent fill black.
    let (out, report) = apply(&c, json!({ "accent": "#FFFFFF", "background": "#000000" }));
    assert_eq!(at(&out, &format!("{OBJECTS}/0/kind/fill")), "#FFFFFF");
    assert_eq!(at(&out, &format!("{OBJECTS}/1/kind/fill")), "#00000080");
    assert_eq!(at(&out, &format!("{OBJECTS}/2/kind/fill")), "#123456");
    assert_eq!(report.changed, 2);
}

#[test]
fn m110_s1_shared_slot_colour_follows_the_use() {
    let c = course(
        json!([shape("a", "#111111"), text("t", "Inter", "#111111", 400)]),
        json!({ "theme": { "accent": "#111111", "background": "#FFFFFF", "text": "#111111" } }),
    );
    let (out, _) = apply(&c, json!({ "accent": "#0000AA", "text": "#003300" }));
    assert_eq!(at(&out, &format!("{OBJECTS}/0/kind/fill")), "#0000AA");
    assert_eq!(
        at(&out, &format!("{OBJECTS}/1/kind/style/color")),
        "#003300"
    );
}

#[test]
fn m110_s1_stored_slot_beats_a_derived_one() {
    // Link is unset, so it derives to the accent. Accent text stays accent text.
    let c = course(json!([text("t", "Inter", "#AA0000", 0)]), json!({}));
    let (out, _) = apply(&c, json!({ "accent": "#005500", "link": "#000099" }));
    assert_eq!(
        at(&out, &format!("{OBJECTS}/0/kind/style/color")),
        "#005500"
    );
}

#[test]
fn m110_s1_derived_slot_values_move_too() {
    let c = course(json!([]), json!({}));
    let old = c.theme.effective_slot(crate::ThemeColorSlot::Accent4).0;
    let c = course(json!([shape("a", &old)]), json!({}));
    let (out, _) = apply(&c, json!({ "accent_4": "#010203" }));
    assert_eq!(at(&out, &format!("{OBJECTS}/0/kind/fill")), "#010203");
}

#[test]
fn m110_s1_palette_player_bar_duotone_and_plain_text_stay() {
    let c = course(
        json!([
            { "id": "p", "kind": { "type": "image", "src": "images/a.png",
              "adjust": { "recolor": { "type": "duotone", "color": "#AA0000" } } },
              "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } },
            { "id": "t", "kind": { "type": "text", "text": "#AA0000" },
              "frame": { "x": 100, "y": 0, "w": 100, "h": 30 } }
        ]),
        json!({ "theme": { "accent": "#AA0000", "background": "#FFFFFF", "text": "#111111",
                "player": { "bar": "#AA0000" },
                "palette": [ { "id": "one", "name": "One", "color": "#AA0000" } ] } }),
    );
    let (out, _) = apply(&c, json!({ "accent": "#005500" }));
    assert_eq!(
        at(&out, &format!("{OBJECTS}/0/kind/adjust/recolor/color")),
        "#AA0000"
    );
    assert_eq!(at(&out, &format!("{OBJECTS}/1/kind/text")), "#AA0000");
    assert_eq!(at(&out, "/theme/player/bar"), "#AA0000");
    assert_eq!(at(&out, "/theme/palette/0/color"), "#AA0000");
}

#[test]
fn m110_s1_same_theme_changes_nothing() {
    let c = course(json!([shape("a", "#aa0000")]), json!({}));
    let (out, report) = apply_theme(&c, &c.theme).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out, c);
    assert_eq!(report, crate::ThemeReport::default());
}

#[test]
fn m110_s1_fonts_and_weights_follow_their_role() {
    let mut title = text("title", "Inter", "#111111", 0);
    title["placeholder"] = json!("title");
    let mut heavy = text("body", "inter", "#111111", 200);
    heavy["kind"]["style"]["weight"] = json!(300);
    heavy["kind"]["runs"] =
        json!([ { "text": "Hel", "weight": 300 }, { "text": "lo", "font": "Comic" } ]);
    let c = course(
        json!([title, heavy, text("own", "Comic", "#111111", 400)]),
        json!({ "theme": { "font": "Inter", "font_weight": 300 } }),
    );
    let (out, report) = apply(
        &c,
        json!({ "font": "Lora", "heading_font": "Roboto", "font_weight": null }),
    );
    assert_eq!(at(&out, &format!("{OBJECTS}/0/kind/style/font")), "Roboto");
    assert_eq!(at(&out, &format!("{OBJECTS}/1/kind/style/font")), "Lora");
    assert!(
        out.pointer(&format!("{OBJECTS}/1/kind/style/weight"))
            .is_none()
    );
    assert!(
        out.pointer(&format!("{OBJECTS}/1/kind/runs/0/weight"))
            .is_none()
    );
    assert_eq!(at(&out, &format!("{OBJECTS}/1/kind/runs/1/font")), "Comic");
    assert_eq!(at(&out, &format!("{OBJECTS}/2/kind/style/font")), "Comic");
    assert!(report.fonts >= 4);
}

#[test]
fn m110_s1_white_label_on_a_solid_shape_stays_readable_when_the_theme_turns_dark() {
    let panel = json!({ "id": "panel", "kind": { "type": "shape", "shape": "rectangle", "fill": "#AA0000" },
                        "frame": { "x": 0, "y": 280, "w": 200, "h": 100 } });
    let c = course(json!([panel, text("t", "Inter", "#FFFFFF", 10)]), json!({}));
    let (out, report) = apply(
        &c,
        json!({ "accent": "#FF8888", "background": "#101010", "text": "#EEEEEE" }),
    );
    // White was the background slot; mapped to near black it reads on the light accent.
    let color = at(&out, &format!("{OBJECTS}/1/kind/style/color")).to_owned();
    let fill = parse_color(&Color("#FF8888".into()));
    let ink = parse_color(&Color(color));
    let ratio = fill.zip(ink).map_or(0.0, |(f, i)| contrast_ratio(i, f));
    assert!(ratio >= 4.5, "{ratio}");
    assert_eq!(report.contrast_fixes, 0);
}

#[test]
fn m110_s1_hard_to_read_text_takes_the_theme_text_or_background() {
    // The author's own dark grey text sits on the slide's background.
    let c = course(json!([text("t", "Inter", "#333333", 10)]), json!({}));
    let (out, report) = apply(&c, json!({ "background": "#101010", "text": "#EEEEEE" }));
    assert_eq!(
        at(&out, &format!("{OBJECTS}/0/kind/style/color")),
        "#EEEEEE"
    );
    assert_eq!(report.contrast_fixes, 1);
}

#[test]
fn m110_s1_text_on_a_picture_or_gradient_is_left_alone() {
    let picture = json!({ "id": "p", "kind": { "type": "image", "src": "images/a.png" },
                          "frame": { "x": 0, "y": 280, "w": 200, "h": 100 } });
    let c = course(
        json!([picture, text("t", "Inter", "#333333", 10)]),
        json!({}),
    );
    let (out, report) = apply(&c, json!({ "background": "#101010" }));
    assert_eq!(
        at(&out, &format!("{OBJECTS}/1/kind/style/color")),
        "#333333"
    );
    assert_eq!(report.contrast_fixes, 0);
}

#[test]
fn m110_s1_text_the_change_did_not_touch_stays() {
    let c = course(json!([text("t", "Inter", "#EEEEEE", 10)]), json!({}));
    let (out, report) = apply(&c, json!({ "accent": "#005500" }));
    assert_eq!(
        at(&out, &format!("{OBJECTS}/0/kind/style/color")),
        "#EEEEEE"
    );
    assert_eq!(report.contrast_fixes, 0);
}

#[test]
fn m110_s1_derived_button_states_follow_the_new_fill() {
    let accent = Color("#AA0000".into());
    let base = course(json!([]), json!({}));
    let mut button = json!({ "id": "b", "kind": { "type": "button", "label": "Go", "fill": "#AA0000" },
                             "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } });
    button["states"] = serde_json::to_value(crate::default_button_states(&base.theme, &accent))
        .unwrap_or_default();
    let c = course(json!([button]), json!({}));
    let (out, _) = apply(&c, json!({ "accent": "#005500" }));
    let new = theme(&c, json!({ "accent": "#005500" }));
    let want =
        serde_json::to_value(crate::default_button_states(&new, &new.accent)).unwrap_or_default();
    assert_eq!(out.pointer(&format!("{OBJECTS}/0/states")), Some(&want));
}

/// Every colour field of the model and what it colours. A new `Color` field
/// makes this fail until someone decides whether it is drawn as glyphs (then
/// add its key to the walk in `retheme.rs`) and lists it here.
#[test]
fn m110_s1_every_colour_field_has_a_known_role() {
    let sources = [
        include_str!("model/objects.rs"),
        include_str!("model/theme.rs"),
        include_str!("model/types.rs"),
        include_str!("model/questions.rs"),
        include_str!("model/triggers.rs"),
        include_str!("text.rs"),
        include_str!("table_style.rs"),
    ];
    let mut found = 0;
    for source in sources {
        for line in source.lines() {
            let line = line.trim();
            let line = line.strip_prefix("pub ").unwrap_or(line);
            let Some((name, kind)) = line.split_once(": ") else {
                continue;
            };
            if matches!(kind, "Color," | "Option<Color>," | "Vec<Color>,")
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            {
                found += 1;
                assert!(
                    [
                        // Text.
                        "color",
                        "underline_color",
                        "bullet_color",
                        "text",
                        // Fills, outlines, effects and theme slots.
                        "fill",
                        "fg",
                        "bg",
                        "accent",
                        "depth_color",
                        "highlight",
                        "veil",
                        "background",
                        "text_2",
                        "background_2",
                        "accent_2",
                        "accent_3",
                        "accent_4",
                        "accent_5",
                        "accent_6",
                        "link",
                        "visited_link",
                        "bar",
                        "bar_text",
                    ]
                    .contains(&name),
                    "new colour field {name:?}: decide its role in retheme.rs"
                );
            }
        }
    }
    assert!(found > 20, "the scan found only {found} colour fields");
}

#[test]
fn m110_s1_no_old_theme_colour_is_left_in_a_mixed_course() {
    let cell = json!({ "text": "x", "style": { "color": "#111111" }, "fill": "#AA0000" });
    let c = course(
        json!([
            { "id": "tb", "kind": { "type": "table", "columns": [100], "rows": [ { "height": 30, "cells": [cell] } ],
              "style": { "preset": "grid", "color": "#AA0000" } }, "frame": { "x": 0, "y": 0, "w": 100, "h": 30 } },
            { "id": "sh", "kind": { "type": "shape", "shape": "rectangle", "fill": "#AA0000",
              "fill_style": { "type": "linear", "angle": 0, "stops": [ { "color": "#AA0000", "position": 0 }, { "color": "#FFFFFF", "position": 1 } ] },
              "outline": { "color": "#111111", "width": 2 },
              "text": { "text": "Hi", "runs": [ { "text": "Hi", "color": "#AA0000", "highlight": "#FFFFFF", "underline_color": "#111111" } ] } },
              "frame": { "x": 0, "y": 100, "w": 100, "h": 50 },
              "shadow": { "color": "#11111144", "offset_x": 1, "offset_y": 1, "blur": 2 },
              "glow": { "color": "#AA0000", "size": 3 },
              "states": [ { "name": "picked", "fill": "#AA0000", "text_style": { "color": "#111111" } } ] }
        ]),
        json!({
            "masters": [ { "id": "m1", "title": "Layout", "background": "#FFFFFF",
                           "objects": [ shape("mx", "#AA0000") ] } ],
            "templates": [ { "id": "t1", "title": "Saved", "objects": [ shape("tx", "#AA0000") ] } ],
            "banks": [ { "id": "b1", "title": "Bank", "slides": [ { "id": "bs", "title": "Q", "background": "#FFFFFF" } ] } ],
            "text_styles": [ { "id": "mine", "name": "Mine", "style": { "color": "#AA0000" } } ]
        }),
    );
    let (mut out, _) = apply(
        &c,
        json!({ "accent": "#005500", "background": "#FEFEFE", "text": "#222222" }),
    );
    if let Some(theme) = out.pointer_mut("/theme") {
        *theme = Value::Null;
    }
    let saved = out.to_string().to_uppercase();
    for old in ["#AA0000", "\"#FFFFFF\"", "#111111"] {
        assert!(!saved.contains(old), "{old} left in {saved}");
    }
}

#[test]
fn m110_s1_hostile_colours_and_names_do_not_break_the_walk() {
    let mut c = course(
        json!([
            shape("a", "not a colour"),
            shape("b", "#é€é€"),
            text("t", "\u{E000}color:#AA0000", "", 0)
        ]),
        json!({}),
    );
    c.theme.font = String::new();
    let (out, _) = apply(&c, json!({ "accent": "#005500", "font": "Lora" }));
    assert_eq!(at(&out, &format!("{OBJECTS}/0/kind/fill")), "not a colour");
    assert_eq!(at(&out, &format!("{OBJECTS}/1/kind/fill")), "#é€é€");
    assert_eq!(
        at(&out, &format!("{OBJECTS}/2/kind/style/font")),
        "\u{E000}color:#AA0000"
    );
    assert!(matches!(
        c.scenes
            .first()
            .and_then(|s| s.slides.first())
            .and_then(|s| s.objects.first())
            .map(|o| &o.kind),
        Some(ObjectKind::Shape { .. })
    ));
}
