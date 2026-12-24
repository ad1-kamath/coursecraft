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

#[test]
fn m110_s1_feedback_card_over_image_or_gradient_fixes_heading_contrast() {
    // Question slide in light theme with a full-bleed base image and a submit button beneath
    // Correct and Incorrect feedback cards.
    let mut c = course(
        json!([
            { "id": "bg_img", "kind": { "type": "image", "src": "images/map.png" },
              "frame": { "x": 0, "y": 0, "w": 1280, "h": 720 } },
            { "id": "submit_btn", "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" },
              "frame": { "x": 540, "y": 320, "w": 200, "h": 56 } }
        ]),
        json!({ "theme": { "accent": "#2F6FEB", "background": "#FFFFFF", "text": "#1F1F1F" } }),
    );
    let slide_size = c.slide_size;
    let theme_clone = c.theme.clone();
    let _ = crate::scaffold::make_feedback_card_layer(
        &mut c.scenes[0].slides[0],
        &theme_clone,
        slide_size,
        crate::FeedbackKind::Correct,
    );
    let _ = crate::scaffold::make_feedback_card_layer(
        &mut c.scenes[0].slides[0],
        &theme_clone,
        slide_size,
        crate::FeedbackKind::Incorrect,
    );

    let night = Theme {
        accent: Color("#F2B13A".into()),
        background: Color("#1B1F27".into()),
        text: Color("#F1F3F6".into()),
        ..c.theme.clone()
    };
    let (out, report) = apply_theme(&c, &night).expect("apply");
    let bg = parse_color(&Color("#1B1F27".into())).expect("bg");
    assert!(report.contrast_fixes >= 2, "{report:?}");
    for layer in &out.scenes[0].slides[0].layers {
        let heading = layer
            .objects
            .iter()
            .find(|o| o.id.starts_with("feedback_heading"))
            .expect("heading");
        let ObjectKind::Text { style, .. } = &heading.kind else {
            panic!("text");
        };
        assert_eq!(style.color.0, "#F1F3F6");
        let fg = parse_color(&style.color).expect("fg");
        assert!(contrast_ratio(fg, bg) >= 4.5);
    }

    // Solid opaque card sitting over a gradient slide background.
    let mut grad = course(
        json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
              "frame": { "x": 100, "y": 100, "w": 400, "h": 200 } },
            { "id": "lbl", "kind": { "type": "text", "text": "Notice",
              "style": { "font": "Inter", "size": 20, "color": "#15803D" } },
              "frame": { "x": 120, "y": 120, "w": 300, "h": 40 } }
        ]),
        json!({ "theme": { "accent": "#2F6FEB", "background": "#FFFFFF", "text": "#1F1F1F" } }),
    );
    grad.scenes[0].slides[0].background_fill = Some(crate::FillStyle::Linear {
        angle: 0.0,
        stops: vec![
            crate::GradientStop {
                color: Color("#112233".into()),
                position: 0.0,
            },
            crate::GradientStop {
                color: Color("#445566".into()),
                position: 1.0,
            },
        ],
    });
    let (out, report) = apply_theme(&grad, &night).expect("apply");
    let ObjectKind::Text { style, .. } = &out.scenes[0].slides[0].objects[1].kind else {
        panic!("text");
    };
    assert_eq!(style.color.0, "#F1F3F6");
    let ratio = contrast_ratio(parse_color(&style.color).expect("fg"), bg);
    assert!(ratio >= 4.5, "{ratio}");
    assert_eq!(report.contrast_fixes, 1);
}

#[test]
fn m110_s1_button_state_contrast_uses_runs_and_covers_default_buttons() {
    let c = course(
        json!([
            { "id": "b1", "kind": { "type": "button", "label": "Next", "fill": "#123456",
              "style": { "font": "Inter", "size": 18, "color": "#FAFAFA" } },
              "states": [{ "name": "selected", "fill": "#AA0000" }],
              "frame": { "x": 10, "y": 10, "w": 120, "h": 40 } },
            { "id": "b2", "kind": { "type": "button", "label": "Help", "fill": "#AA0000" },
              "states": [{ "name": "hover", "fill": "#FFFFFF",
                "runs": [{ "text": "Help", "color": "#222222" }] }],
              "frame": { "x": 10, "y": 80, "w": 120, "h": 40 } }
        ]),
        json!({}),
    );
    let new_theme = Theme {
        accent: Color("#FEF08A".into()),
        background: Color("#101010".into()),
        text: Color("#EEEEEE".into()),
        ..c.theme.clone()
    };
    let (out, report) = apply_theme(&c, &new_theme).expect("apply");
    let b1_sel = &out.scenes[0].slides[0].objects[0].states[0];
    let b2_hov = &out.scenes[0].slides[0].objects[1].states[0];
    assert!(b1_sel.text_style.is_none());
    let b1_runs = b1_sel.runs.as_ref().expect("b1 runs");
    assert_eq!(b1_runs.len(), 1);
    assert_eq!(b1_runs[0].text, "Next");
    assert_eq!(
        b1_runs[0].color.as_ref().map(|c| c.0.as_str()),
        Some("#101010")
    );
    assert_eq!(
        b2_hov
            .runs
            .as_ref()
            .and_then(|r| r.first())
            .and_then(|r| r.color.as_ref())
            .map(|c| c.0.as_str()),
        Some("#EEEEEE")
    );
    assert_eq!(report.contrast_fixes, 2);
}

#[test]
fn m110_s1_unfilled_layout_placeholder_does_not_block_contrast_fix() {
    let mut c = course(
        json!([
            { "id": "lbl", "kind": { "type": "text", "text": "Hello",
              "style": { "font": "Inter", "size": 20, "color": "#333333" } },
              "frame": { "x": 100, "y": 100, "w": 200, "h": 40 } }
        ]),
        json!({
            "theme": { "accent": "#2F6FEB", "background": "#FFFFFF", "text": "#1F1F1F" },
            "masters": [
                { "id": "m1", "title": "Base", "objects": [] },
                { "id": "l1", "title": "Pic", "master": "m1", "objects": [
                    { "id": "ph_pic", "placeholder": "picture",
                      "kind": { "type": "image", "src": "" },
                      "frame": { "x": 50, "y": 50, "w": 400, "h": 300 } }
                ] }
            ]
        }),
    );
    c.scenes[0].slides[0].master = Some("l1".into());
    let night = Theme {
        accent: Color("#F2B13A".into()),
        background: Color("#1B1F27".into()),
        text: Color("#F1F3F6".into()),
        ..c.theme.clone()
    };
    let (out, report) = apply_theme(&c, &night).expect("apply");
    let ObjectKind::Text { style, .. } = &out.scenes[0].slides[0].objects[0].kind else {
        panic!("text");
    };
    assert_eq!(style.color.0, "#F1F3F6");
    assert_eq!(report.contrast_fixes, 1);
}

#[test]
fn m110_s1_timer_path_text_and_styled_table_runs_keep_contrast() {
    let c = course(
        json!([
            { "id": "tm", "kind": { "type": "timer",
              "style": { "font": "Inter", "size": 24, "color": "#333333" } },
              "frame": { "x": 10, "y": 10, "w": 120, "h": 40 } },
            { "id": "pth", "kind": { "type": "path", "closed": true, "fill": "#AA0000",
              "points": [{"x":0,"y":0},{"x":100,"y":0},{"x":100,"y":50},{"x":0,"y":50}],
              "outline": { "color": "#111111", "width": 1 },
              "text": { "text": "Hi", "style": { "font": "Inter", "size": 20, "color": "#FAFAFA" } } },
              "frame": { "x": 10, "y": 100, "w": 100, "h": 50 } },
            { "id": "tbl", "kind": { "type": "table", "columns": [1.0],
              "header_row": true,
              "style": { "preset": "dark1", "color": "#AA0000" },
              "rows": [{ "height": 1.0, "cells": [{
                  "text": "Warn",
                  "style": { "font": "Inter", "size": 16, "color": "#111111" },
                  "runs": [{ "text": "Warn", "color": "#222222" }]
              }] }] },
              "frame": { "x": 10, "y": 200, "w": 200, "h": 50 } },
            { "id": "host", "kind": { "type": "shape", "shape": "rectangle", "fill": "#AA0000" },
              "frame": { "x": 300, "y": 10, "w": 200, "h": 100 },
              "states": [{ "name": "hover", "extras": [
                  { "id": "ex_txt", "frame": { "x": 10, "y": 10, "w": 180, "h": 30 },
                    "kind": { "type": "text", "text": "Badge",
                      "style": { "font": "Inter", "size": 16, "color": "#FAFAFA" } } },
                  { "id": "ex_sh", "frame": { "x": 10, "y": 50, "w": 180, "h": 40 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#AA0000",
                      "text": { "text": "Pill",
                        "style": { "font": "Inter", "size": 16, "color": "#FAFAFA" } } } }
              ] }] }
        ]),
        json!({}),
    );
    let new_theme = Theme {
        accent: Color("#FEF08A".into()),
        background: Color("#101010".into()),
        text: Color("#EEEEEE".into()),
        ..c.theme.clone()
    };
    let (out, report) = apply_theme(&c, &new_theme).expect("apply");
    let ObjectKind::Timer { style: tm_s, .. } = &out.scenes[0].slides[0].objects[0].kind else {
        panic!("timer");
    };
    assert_eq!(tm_s.color.0, "#EEEEEE");
    let ObjectKind::Path { path } = &out.scenes[0].slides[0].objects[1].kind else {
        panic!("path");
    };
    assert_eq!(path.text.as_ref().expect("t").style.color.0, "#101010");
    let ObjectKind::Table { rows, .. } = &out.scenes[0].slides[0].objects[2].kind else {
        panic!("table");
    };
    assert_eq!(
        rows[0].cells[0].runs[0]
            .color
            .as_ref()
            .map(|c| c.0.as_str()),
        Some("#EEEEEE")
    );
    let extras = &out.scenes[0].slides[0].objects[3].states[0].extras;
    let crate::StateExtraKind::Text { style: ex_ts, .. } = &extras[0].kind else {
        panic!("extra text");
    };
    assert_eq!(ex_ts.color.0, "#101010");
    let crate::StateExtraKind::Shape {
        text: Some(ex_st), ..
    } = &extras[1].kind
    else {
        panic!("extra shape");
    };
    assert_eq!(ex_st.style.color.0, "#101010");
    assert_eq!(report.contrast_fixes, 5);
}

#[test]
fn m110_s1_heading_weight_from_none_state_run_weights_and_closed_path_selected() {
    // (a) Setting heading_font_weight from None applies to a bold title placeholder, and
    // subsequent changes / clearing round-trip cleanly.
    let mut title = text("title", "Inter", "#111111", 0);
    title["placeholder"] = json!("title");
    title["kind"]["style"]["bold"] = json!(true);
    let c_title = course(json!([title]), json!({ "theme": { "font": "Inter" } }));
    let t_light = Theme {
        heading_font_weight: Some(300),
        ..c_title.theme.clone()
    };
    let (out1, rep1) = apply_theme(&c_title, &t_light).expect("apply 300");
    let ObjectKind::Text { style: s1, .. } = &out1.scenes[0].slides[0].objects[0].kind else {
        panic!("text");
    };
    assert_eq!(s1.weight, Some(300));
    assert_eq!(rep1.fonts, 1);

    let t_heavy = Theme {
        heading_font_weight: Some(800),
        ..t_light
    };
    let (out2, _) = apply_theme(&out1, &t_heavy).expect("apply 800");
    let ObjectKind::Text { style: s2, .. } = &out2.scenes[0].slides[0].objects[0].kind else {
        panic!("text");
    };
    assert_eq!(s2.weight, Some(800));

    let t_none = Theme {
        heading_font_weight: None,
        ..t_heavy
    };
    let (out3, _) = apply_theme(&out2, &t_none).expect("clear weight");
    let ObjectKind::Text { style: s3, .. } = &out3.scenes[0].slides[0].objects[0].kind else {
        panic!("text");
    };
    assert_eq!(s3.weight, None);

    // (b) StateDef.runs without a sibling text_style still update weights matching old theme,
    // and (c) closed Path derived selected state follows the new fill/accent.
    let mut c = course(
        json!([
            { "id": "p", "kind": { "type": "path", "closed": true, "fill": "#AA0000",
              "points": [{"x":0,"y":0},{"x":50,"y":0},{"x":50,"y":50}],
              "outline": { "color": "#111111", "width": 1 } },
              "frame": { "x": 0, "y": 0, "w": 50, "h": 50 } },
            { "id": "t", "kind": { "type": "text", "text": "Hi",
              "style": { "font": "Inter", "size": 20, "color": "#111111", "weight": 300 } },
              "states": [{ "name": "hover", "runs": [{ "text": "Hover", "weight": 300 }] }],
              "frame": { "x": 100, "y": 0, "w": 100, "h": 40 } }
        ]),
        json!({ "theme": { "accent": "#AA0000", "background": "#FFFFFF", "text": "#111111",
                "font": "Inter", "font_weight": 300 } }),
    );
    let sel = crate::default_selected_state(&c.theme, &c.scenes[0].slides[0].objects[0].kind);
    c.scenes[0].slides[0].objects[0].states.push(sel);
    let new_theme = Theme {
        accent: Color("#005500".into()),
        font: "Lora".into(),
        font_weight: Some(500),
        ..c.theme.clone()
    };
    let (out, _) = apply_theme(&c, &new_theme).expect("apply");
    let path_obj = &out.scenes[0].slides[0].objects[0];
    let want_sel = crate::default_selected_state(&new_theme, &path_obj.kind);
    assert_eq!(path_obj.states[0].fill, want_sel.fill);
    assert_eq!(
        path_obj.states[0].outline.as_ref().map(|o| &o.color),
        want_sel.outline.as_ref().map(|o| &o.color)
    );
    let state_run_weight = out.scenes[0].slides[0].objects[1].states[0]
        .runs
        .as_ref()
        .expect("runs")[0]
        .weight;
    assert_eq!(state_run_weight, Some(500));
}
