//! Brightness, contrast and recolour reach the drawn pixels, for plain and shaped pictures,
//! and the pass is made once per adjustment.

use coursecraft_course::Course;

use crate::media::{MediaCache, MediaFetch, MediaSource, MediaView};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba};
use crate::picture_adjust::{PixelAdjust, PixelRecolor};

/// A 40x20 picture: left half mid red, right half mid blue.
struct Halves;

impl MediaSource for Halves {
    fn get(&self, src: &str) -> MediaFetch {
        if src != "media/pic.png" {
            return MediaFetch::Missing;
        }
        let (w, h) = (40u32, 20u32);
        let mut pixels = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&if x < 20 {
                    [200, 40, 40, 255]
                } else {
                    [40, 40, 200, 255]
                });
            }
        }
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

fn course(shape: Option<&str>, adjust: Option<serde_json::Value>) -> Course {
    let mut kind = serde_json::json!({ "type": "image", "src": "media/pic.png" });
    if let Some(shape) = shape {
        kind["shape"] = serde_json::json!(shape);
    }
    if let Some(adjust) = adjust {
        kind["adjust"] = adjust;
    }
    let json = serde_json::json!({
        "schema_version": 1, "id": "pa", "title": "Adjusted pictures",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "img", "kind": kind,
                "frame": { "x": 100, "y": 100, "w": 200, "h": 200 }
            }]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn render(c: &Course) -> RgbaImage {
    let opts = RenderOptions {
        width: 1280,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(1000),
    };
    render_slide_rgba(c, "slide1", &opts, &Halves).expect("render")
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
}

fn close(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= tolerance)
}

#[test]
fn an_unadjusted_picture_keeps_its_colours() {
    let img = render(&course(None, None));
    assert!(close(px(&img, 150, 200), [200, 40, 40], 6));
    assert!(close(px(&img, 250, 200), [40, 40, 200], 6));
}

#[test]
fn brightness_lifts_the_drawn_pixels() {
    let img = render(&course(
        None,
        Some(serde_json::json!({ "brightness": 0.2 })),
    ));
    // 200 + 51 = 251; 40 + 51 = 91.
    assert!(close(px(&img, 150, 200), [251, 91, 91], 6));
}

#[test]
fn greyscale_removes_colour_for_plain_and_shaped_pictures() {
    for shape in [None, Some("ellipse")] {
        let img = render(&course(
            shape,
            Some(serde_json::json!({ "recolor": { "type": "greyscale" } })),
        ));
        for x in [150, 250] {
            let [r, g, b] = px(&img, x, 200);
            assert!(
                r.abs_diff(g) <= 3 && g.abs_diff(b) <= 3,
                "grey at {x} for {shape:?}: {r},{g},{b}"
            );
        }
        // Red and blue are different greys, so the halves are still told apart.
        assert!(px(&img, 150, 200)[0].abs_diff(px(&img, 250, 200)[0]) > 10);
    }
}

#[test]
fn duotone_uses_the_chosen_colour() {
    let img = render(&course(
        None,
        Some(serde_json::json!({ "recolor": { "type": "duotone", "color": "#00AA00" } })),
    ));
    let [r, g, b] = px(&img, 150, 200);
    assert!(g > r && g > b, "greenish: {r},{g},{b}");
}

#[test]
fn the_pass_runs_once_per_adjustment_and_the_plain_picture_is_untouched() {
    let ctx = egui::Context::default();
    let mut cache = MediaCache::new();
    #[cfg(debug_assertions)]
    crate::media::test_counts::reset_all();
    let up = PixelAdjust {
        brightness: 20,
        contrast: 0,
        recolor: PixelRecolor::None,
    };
    let more = PixelAdjust {
        brightness: 21,
        ..up
    };
    cache.begin_frame();
    for _ in 0..3 {
        let view = cache.texture_for_adjusted(&ctx, "media/pic.png", &Halves, (40, 20), Some(&up));
        assert!(matches!(view, MediaView::Ready { .. }));
    }
    #[cfg(debug_assertions)]
    assert_eq!(crate::media::test_counts::picture_adjust_count(), 1);
    // A different percent is its own picture.
    let _ = cache.texture_for_adjusted(&ctx, "media/pic.png", &Halves, (40, 20), Some(&more));
    #[cfg(debug_assertions)]
    assert_eq!(crate::media::test_counts::picture_adjust_count(), 2);
    // No adjustment: the plain entry, no pass.
    let _ = cache.texture_for(&ctx, "media/pic.png", &Halves, (40, 20));
    let _ = cache.texture_for_adjusted(&ctx, "media/pic.png", &Halves, (40, 20), None);
    #[cfg(debug_assertions)]
    assert_eq!(crate::media::test_counts::picture_adjust_count(), 2);
    // Dropping the source drops the adjusted variants with it.
    cache.retain_slice(&["other.png"]);
    assert!(cache.is_empty());
}

#[test]
fn stale_variants_are_dropped_while_a_slider_is_dragged() {
    let ctx = egui::Context::default();
    let mut cache = MediaCache::new();
    for percent in 1..=12i8 {
        cache.begin_frame();
        let adjust = PixelAdjust {
            brightness: percent,
            contrast: 0,
            recolor: PixelRecolor::None,
        };
        let _ = cache.texture_for_adjusted(&ctx, "media/pic.png", &Halves, (40, 20), Some(&adjust));
    }
    assert!(
        cache.len() <= 3,
        "only recent variants stay: {}",
        cache.len()
    );
}
