#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-render` (text layout, shapes, hostile values).

use crate::compose::ResolvedTextRun;
use crate::offscreen::render_ui;
use crate::text_layout::layout_text;
use crate::{Highlight, MediaSource, SlideTransform, compose, paint};
use coursecraft_course::{Align, Autofit, Course, Paragraph, Size, VAlign};
use coursecraft_logic::{Input, Player};
use egui::{Color32, Pos2, Rect, pos2, vec2};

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
fn render_course_with_absurd_insets_keeps_text_inside_box() {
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
    let mut player = Player::new(&course).expect("valid course");
    let _ = player.handle(&Input::Start);
    let items = compose::compose(&player);
    let img = render_ui(
        640,
        360,
        1.0,
        |ctx| crate::apply_style(ctx, crate::ThemeMode::Light),
        |ctx| {
            ctx.root_ui(|ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 360.0));
                let t = SlideTransform::fit(rect, Size { w: 1280, h: 720 }).unwrap();
                paint(
                    ui.painter(),
                    &t,
                    &items,
                    Highlight::default(),
                    None,
                    None,
                    None,
                );
            });
        },
    )
    .expect("offscreen render");
    // The text box is at (100..300, 100..180) in 1280x720 -> (50..150, 50..90) in 640x360.
    // With top=1e30 insets accepted by validation, text is pushed off-screen and disappears!
    let mut dark_pixels_in_box = 0usize;
    for y in 50..90 {
        for x in 50..150 {
            let idx = (y * img.width as usize + x) * 4;
            if img.pixels[idx] < 120 && img.pixels[idx + 1] < 120 && img.pixels[idx + 2] < 120 {
                dark_pixels_in_box += 1;
            }
        }
    }
    assert!(
        dark_pixels_in_box > 10,
        "Text with hostile insets (top: 1e30) disappeared completely from its box ({dark_pixels_in_box} dark pixels)"
    );
}

#[test]
fn checked_render_zero_size_huge_coord_rtl_emoji_and_autofit_do_not_panic() {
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
    let mut player = Player::new(&course).expect("valid");
    let _ = player.handle(&Input::Start);
    let items = compose::compose(&player);
    let img = render_ui(
        640,
        360,
        1.0,
        |ctx| crate::apply_style(ctx, crate::ThemeMode::Light),
        |ctx| {
            ctx.root_ui(|ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 360.0));
                let t = SlideTransform::fit(rect, Size { w: 1280, h: 720 }).unwrap();
                paint(
                    ui.painter(),
                    &t,
                    &items,
                    Highlight::default(),
                    None,
                    None,
                    None,
                );
            });
        },
    )
    .expect("offscreen render");
    assert_eq!(img.width, 640);
    assert_eq!(img.height, 360);
    let _: Option<&dyn MediaSource> = None;
}
