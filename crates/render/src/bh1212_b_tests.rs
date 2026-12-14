#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-render` (text layout, shapes, hostile values).

use crate::compose::ResolvedTextRun;
use crate::text_layout::layout_text;

use coursecraft_course::{Align, Autofit, Course, Paragraph, VAlign};
use coursecraft_logic::Player;
use egui::{Color32, Rect, pos2, vec2};

fn course_from(val: serde_json::Value) -> Course {
    Course::from_json(&val.to_string()).expect("valid json")
}

#[test]
fn layout_text_with_hostile_font_sizes_stays_finite_and_visible() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(300.0, 80.0));
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        for bad_size in [0.0_f32, -50.0, 1e30] {
            let run = ResolvedTextRun {
                text: "Hello world".into(),
                size: bad_size,
                color: Color32::BLACK,
                bold: false,
                weight: None,
                italic: false,
                underline: false,
                font: None,
                link: None,
                strikethrough: false,
                baseline: coursecraft_course::Baseline::Normal,
                letter_spacing: 0.0,
                highlight: None,
                shadow: false,
                caps: coursecraft_course::TextCaps::None,
                underline_style: None,
                underline_color: None,
            };
            let laid = layout_text(
                ui.ctx(),
                rect,
                1.0,
                &[run],
                &[Paragraph::default()],
                Align::Left,
                VAlign::Top,
                Autofit::None,
            );
            assert!(
                laid.width.is_finite() && laid.height.is_finite(),
                "layout_text produced non-finite dimensions for size {bad_size}: w={}, h={}",
                laid.width,
                laid.height
            );
            for p in &laid.paragraphs {
                assert!(
                    p.pos.x.is_finite() && p.pos.y.is_finite(),
                    "layout_text produced non-finite paragraph pos for size {bad_size}: {:?}",
                    p.pos
                );
            }
        }
    });
    out.drop_without_applying_deltas();
}

#[test]
fn player_refuses_course_with_absurd_insets() {
    let course = course_from(serde_json::json!({
        "schema_version": 1, "id": "insets", "title": "Insets",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                "kind": {
                    "type": "text",
                    "text": "Visible",
                    "style": {
                        "color": "#000000",
                        "size": 24.0,
                        "insets": { "left": -500.0, "right": -500.0, "top": 1e30, "bottom": 1e30 }
                    }
                }
            }]
        }] }]
    }));
    // BH-B11: validation now refuses hostile insets, so the player never draws them.
    let refused = Player::new(&course).is_err();
    assert!(
        refused,
        "a course with insets of -500 and 1e30 must be refused"
    );
}

#[test]
fn player_refuses_zero_size_and_huge_coordinate_shapes() {
    let course = course_from(serde_json::json!({
        "schema_version": 1, "id": "stress-render", "title": "Stress",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [
                {
                    "id": "zero",
                    "frame": { "x": 10.0, "y": 10.0, "w": 0.0, "h": 0.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }
                },
                {
                    "id": "huge",
                    "frame": { "x": 1e30, "y": -1e30, "w": 100.0, "h": 50.0 },
                    "kind": { "type": "shape", "shape": "ellipse", "fill": "#00FF00" }
                },
                {
                    "id": "rtl_emoji",
                    "frame": { "x": 40.0, "y": 40.0, "w": 220.0, "h": 60.0 },
                    "kind": {
                        "type": "text",
                        "text": "مرحبا بالعالم 🎉🚀\nEmpty next:\n\nLong line wrapping shrink test 1234567890 abcdefghij klmnopqrst",
                        "autofit": "shrink",
                        "paragraphs": [
                            { "list": "bullet" },
                            { "list": "number" },
                            { "list": "number" },
                            { "list": "number" }
                        ]
                    }
                },
                {
                    "id": "empty_text",
                    "frame": { "x": 40.0, "y": 120.0, "w": 200.0, "h": 40.0 },
                    "kind": { "type": "text", "text": "" }
                },
                {
                    "id": "flipped_shape",
                    "frame": { "x": 300.0, "y": 40.0, "w": 150.0, "h": 80.0 },
                    "flip_h": true,
                    "rotation": 30.0,
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#224488",
                        "text": { "text": "Flipped" }
                    }
                }
            ]
        }] }]
    }));
    // BH-B12: validation now refuses a 0x0 rectangle and 1e30 coordinates, so the player
    // never draws them.
    let refused = Player::new(&course).is_err();
    assert!(
        refused,
        "a course with a 0x0 shape and 1e30 coordinates must be refused"
    );
}
