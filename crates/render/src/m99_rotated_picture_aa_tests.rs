//! Pixel-level regression tests for smooth edges on rotated pictures (#48).

use coursecraft_course::{Course, Size};
use coursecraft_logic::{Input, Player};
use serde_json::{Value, json};

use crate::Highlight;
use crate::compose::compose;
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::offscreen::{
    RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba, render_ui,
};
use crate::paint::paint;

/// A 40x20 solid opaque red picture.
struct SolidRed;

impl MediaSource for SolidRed {
    fn get(&self, src: &str) -> MediaFetch {
        if src != "media/pic.png" {
            return MediaFetch::Missing;
        }
        let (w, h) = (40u32, 20u32);
        let pixels = (0..w * h).flat_map(|_| [200u8, 40, 40, 255]).collect();
        match encode_png(&RgbaImage {
            width: w,
            height: h,
            pixels,
        }) {
            Ok(bytes) => MediaFetch::Ready(std::sync::Arc::from(bytes)),
            Err(_) => MediaFetch::Missing,
        }
    }
}

fn course_with_picture(extra: Value, frame: Value, rotation: f32) -> Course {
    let mut kind = json!({ "type": "image", "src": "media/pic.png" });
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            kind[k] = v.clone();
        }
    }
    let json = json!({
        "schema_version": 1,
        "id": "m99-aa",
        "title": "Rotated picture AA",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "s1",
            "title": "Scene",
            "slides": [{
                "id": "slide1",
                "title": "Slide",
                "background": "#FFFFFF",
                "duration_ms": 3000,
                "objects": [{
                    "id": "img",
                    "kind": kind,
                    "frame": frame,
                    "rotation": rotation
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn render_mode(c: &Course, mode: RenderMode) -> RgbaImage {
    let opts = RenderOptions {
        width: 1280,
        mode,
        layers: Vec::new(),
        at_ms: (mode == RenderMode::Player).then_some(1000),
    };
    render_slide_rgba(c, "slide1", &opts, &SolidRed).expect("render")
}

fn count_blended_in_rect(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut count = 0usize;
    for y in y0..y1.min(img.height) {
        for x in x0..x1.min(img.width) {
            let i = ((y * img.width + x) * 4) as usize;
            let g = img.pixels[i + 1];
            if (55..=240).contains(&g) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn m99_rotated_picture_has_blended_edge_pixels_while_unrotated_stays_crisp() {
    let frame = json!({ "x": 100, "y": 100, "w": 200, "h": 100 });
    for mode in [RenderMode::Authoring, RenderMode::Player] {
        let rotated = render_mode(&course_with_picture(json!({}), frame.clone(), 17.0), mode);
        let blended_rot = count_blended_in_rect(&rotated, 60, 50, 340, 250);
        assert!(
            blended_rot >= 100,
            "mode={mode:?}: expected smooth blended edge pixels on 17 deg picture, got {blended_rot}"
        );

        for angle in [0.0_f32, 90.0] {
            let crisp = render_mode(&course_with_picture(json!({}), frame.clone(), angle), mode);
            let blended_crisp = count_blended_in_rect(&crisp, 60, 20, 340, 280);
            assert_eq!(
                blended_crisp, 0,
                "mode={mode:?}, angle={angle}: expected 0 blended pixels, got {blended_crisp}"
            );
        }
    }
}

#[test]
fn m99_rotated_picture_reflection_also_has_blended_edges() {
    let frame = json!({ "x": 200, "y": 100, "w": 200, "h": 100 });
    let centre = egui::pos2(300.0, 150.0);
    let inv_rot = egui::emath::Rot2::from_angle(-17.0_f32.to_radians());

    for size in [0.5_f32, 0.33_f32] {
        let extra = json!({
            "reflection": { "size": size, "opacity": 1.0, "gap": 10, "blur": 0 }
        });
        let img = render_mode(
            &course_with_picture(extra, frame.clone(), 17.0),
            RenderMode::Authoring,
        );
        let refl_bottom = 210.0 + 100.0 * size;
        // Count blended pixels strictly outside the unrotated reflection rectangle
        // (and below y = 205 so the picture's own bottom feather is excluded).
        // Without reflection AA every pixel in this region is pure white (g == 255).
        let mut outside_blended = 0usize;
        for y in 150..360.min(img.height) {
            for x in 120..480.min(img.width) {
                let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                let local = centre + inv_rot * (p - centre);
                if local.y <= 205.0 {
                    continue;
                }
                let inside_refl = local.x >= 200.0 - 1e-3
                    && local.x <= 400.0 + 1e-3
                    && local.y >= 210.0 - 1e-3
                    && local.y <= refl_bottom + 1e-3;
                if inside_refl {
                    continue;
                }
                let i = ((y * img.width + x) * 4) as usize;
                let g = img.pixels[i + 1];
                if (55..=240).contains(&g) {
                    outside_blended += 1;
                }
            }
        }
        assert!(
            outside_blended >= 40,
            "size={size}: expected blended edge pixels strictly outside rotated reflection, got {outside_blended}"
        );
    }
}

#[test]
fn m99_rotated_soft_edge_and_shaped_picture_render_cleanly() {
    let frame = json!({ "x": 100, "y": 100, "w": 200, "h": 100 });
    for extra in [json!({ "soft_edge": 14 }), json!({ "shape": "ellipse" })] {
        let img = render_mode(
            &course_with_picture(extra.clone(), frame.clone(), 17.0),
            RenderMode::Authoring,
        );
        let blended = count_blended_in_rect(&img, 60, 50, 340, 250);
        assert!(
            blended >= 100,
            "extra={extra}: expected blended edge pixels, got {blended}"
        );
    }
}

#[test]
fn m99_rotated_picture_aa_scales_with_pixels_per_point() {
    let mut c = course_with_picture(
        json!({}),
        json!({ "x": 50, "y": 70, "w": 100, "h": 60 }),
        17.0,
    );
    c.slide_size = Size { w: 200, h: 200 };
    let slide = c.slide("slide1").expect("slide");
    let play = c.for_play();
    let mut player = Player::new(&play).expect("player");
    player.handle(&Input::Start);
    let items = compose(&player);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 200.0));
    let transform = SlideTransform::fit(screen, c.slide_size).expect("fit");

    let mut per_row_avg = [0.0_f32; 2];
    for (idx, ppp) in [1.0_f32, 2.0_f32].into_iter().enumerate() {
        let mut cache = MediaCache::default();
        let img = render_ui(
            200,
            200,
            ppp,
            |_| {},
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                paint(
                    &painter,
                    &transform,
                    &items,
                    Highlight::default(),
                    Some((&mut cache, &SolidRed)),
                    None,
                    slide.background.as_ref(),
                );
            },
        )
        .expect("render_ui");

        // Sample middle band of rows where scanlines cross the two slanted side edges.
        let y_start = (85.0 * ppp).round() as u32;
        let y_end = (115.0 * ppp).round() as u32;
        let rows = (y_end - y_start) as f32;
        let blended = count_blended_in_rect(&img, 0, y_start, img.width, y_end) as f32;
        per_row_avg[idx] = blended / rows;
    }

    assert!(
        per_row_avg[0] >= 1.5 && per_row_avg[0] <= 3.0,
        "ppp=1.0 average blended px/row out of range: {}",
        per_row_avg[0]
    );
    assert!(
        per_row_avg[1] >= 1.5 && per_row_avg[1] <= 3.0,
        "ppp=2.0 average blended px/row should stay ~1 physical px per edge (not doubled): {}",
        per_row_avg[1]
    );
    assert!(
        per_row_avg[1] <= per_row_avg[0] * 1.4,
        "ppp=2.0 band ({}) should not double relative to ppp=1.0 ({})",
        per_row_avg[1],
        per_row_avg[0]
    );
}
