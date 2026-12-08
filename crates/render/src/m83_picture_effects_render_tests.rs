//! Soft edges and reflections reach the drawn pixels, for plain and shaped pictures, and
//! hostile numbers draw without panicking.

use coursecraft_course::Course;
use serde_json::{Value, json};

use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba};

/// A 40x20 picture, all mid red.
struct Red;

impl MediaSource for Red {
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

/// The picture sits at x 100..300, y 100..200.
fn course(extra: Value, frame: Value, rotation: f32, flip: bool) -> Course {
    let mut kind = json!({ "type": "image", "src": "media/pic.png" });
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            kind[k] = v.clone();
        }
    }
    let json = json!({
        "schema_version": 1, "id": "pe", "title": "Picture effects",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "img", "kind": kind, "frame": frame,
                "rotation": rotation, "flip_h": flip
            }]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn plain(extra: Value) -> Course {
    course(
        extra,
        json!({ "x": 100, "y": 100, "w": 200, "h": 100 }),
        0.0,
        false,
    )
}

fn render(c: &Course) -> RgbaImage {
    let opts = RenderOptions {
        width: 1280,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(1000),
    };
    render_slide_rgba(c, "slide1", &opts, &Red).expect("render")
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
}

#[test]
fn a_soft_edge_fades_the_picture_into_the_background_at_its_edge() {
    for shape in [None, Some("ellipse")] {
        let mut extra = json!({ "soft_edge": 30 });
        if let Some(shape) = shape {
            extra["shape"] = json!(shape);
        }
        let soft = render(&plain(extra));
        let [_, g_mid, _] = px(&soft, 200, 150);
        assert!(g_mid < 70, "centre stays red for {shape:?}: {g_mid}");
        // Near the left edge of the middle row the picture has faded towards white.
        let edge_x = if shape.is_some() { 104 } else { 103 };
        let [_, g_edge, _] = px(&soft, edge_x, 150);
        assert!(g_edge > 150, "edge is pale for {shape:?}: {g_edge}");
    }
    // Without a soft edge the same pixel is solid.
    let hard = render(&plain(json!({})));
    assert!(px(&hard, 103, 150)[1] < 70);
}

#[test]
fn a_soft_edge_of_zero_draws_like_none() {
    let a = render(&plain(json!({ "soft_edge": 0 })));
    let b = render(&plain(json!({})));
    assert_eq!(a.pixels, b.pixels);
}

#[test]
fn a_reflection_fades_below_the_picture() {
    let none = render(&plain(json!({})));
    assert_eq!(px(&none, 200, 205), [255, 255, 255]);
    let c = plain(json!({ "reflection": { "size": 0.5, "opacity": 1.0, "gap": 0, "blur": 0 } }));
    let img = render(&c);
    let near = px(&img, 200, 203);
    let far = px(&img, 200, 245);
    assert!(near[1] < 110, "reddish close to the picture: {near:?}");
    assert!(
        far[1] > near[1] + 60,
        "fades with distance: {near:?} {far:?}"
    );
    // Past `size` (50 px) nothing is drawn.
    assert_eq!(px(&img, 200, 262), [255, 255, 255]);
    // The picture itself is untouched.
    assert!(px(&img, 200, 150)[1] < 70);
}

#[test]
fn the_gap_pushes_the_reflection_down() {
    let c = plain(json!({ "reflection": { "size": 0.5, "opacity": 1.0, "gap": 30, "blur": 0 } }));
    let img = render(&c);
    assert_eq!(px(&img, 200, 215), [255, 255, 255], "inside the gap");
    assert!(
        px(&img, 200, 233)[1] < 200,
        "reflection starts after the gap"
    );
}

#[test]
fn reflection_opacity_scales_its_strength() {
    let strong = render(&plain(
        json!({ "reflection": { "size": 0.5, "opacity": 1.0 } }),
    ));
    let weak = render(&plain(
        json!({ "reflection": { "size": 0.5, "opacity": 0.3 } }),
    ));
    assert!(px(&weak, 200, 205)[1] > px(&strong, 200, 205)[1] + 60);
}

#[test]
fn a_shaped_picture_reflects_too() {
    let c = plain(json!({
        "shape": "ellipse",
        "soft_edge": 10,
        "reflection": { "size": 0.6, "opacity": 0.9, "gap": 4, "blur": 6 }
    }));
    let img = render(&c);
    // Under the middle of the ellipse something is drawn.
    assert!(px(&img, 200, 212)[1] < 250);
}

#[test]
fn hostile_sizes_and_numbers_draw_without_panicking() {
    let effects = json!({
        "soft_edge": 1.0e30,
        "reflection": { "size": 1.0e30, "opacity": 9.0, "gap": -5.0e9, "blur": 1.0e30 }
    });
    for (frame, rotation, flip) in [
        (json!({ "x": 10, "y": 10, "w": 0, "h": 0 }), 0.0, false),
        (
            json!({ "x": 10, "y": 10, "w": 0.001, "h": 0.001 }),
            33.0,
            true,
        ),
        (json!({ "x": 10, "y": 10, "w": 1, "h": 1 }), 0.0, false),
        (
            json!({ "x": 500, "y": 300, "w": 400, "h": 300 }),
            77.0,
            true,
        ),
    ] {
        for shape in [None, Some("star_5")] {
            let mut extra = effects.clone();
            if let Some(shape) = shape {
                extra["shape"] = json!(shape);
            }
            let c = course(extra, frame.clone(), rotation, flip);
            let _ = render(&c);
        }
    }
}

#[test]
fn a_rotated_picture_carries_its_reflection() {
    let c = course(
        json!({ "reflection": { "size": 0.5, "opacity": 1.0 } }),
        json!({ "x": 100, "y": 100, "w": 200, "h": 100 }),
        180.0,
        false,
    );
    let img = render(&c);
    // Turned half a circle about the picture's centre, the reflection is above it.
    assert!(px(&img, 200, 95)[1] < 110, "{:?}", px(&img, 200, 95));
    assert_eq!(px(&img, 200, 205), [255, 255, 255]);
}

#[test]
fn a_soft_edge_on_a_rounded_picture_is_smooth_on_every_edge() {
    let cases = [
        (
            json!({ "shape": "rounded_rectangle", "soft_edge": 14 }),
            0u32,
        ),
        (
            json!({
                "frame": { "kind": "soft_card", "thickness": 2.0 }, "soft_edge": 14
            }),
            4u32,
        ),
    ];
    for (extra, inset) in cases {
        let c = course(
            extra.clone(),
            json!({ "x": 100, "y": 100, "w": 240, "h": 170 }),
            0.0,
            false,
        );
        let opts = RenderOptions {
            width: 2560,
            mode: RenderMode::Player,
            layers: Vec::new(),
            at_ms: Some(1000),
        };
        let img = render_slide_rgba(&c, "slide1", &opts, &Red).expect("render");

        // All four straight middle sections at multiple depths across the 28px feather band
        // (including both high-curvature knees near d = 7 and d = 22, plus the midpoint d = 14).
        // On a flat solid-red picture over white, every pixel along a straight slice at fixed
        // depth `d` has the same ideal alpha, so both adjacent steps and total min-to-max
        // spread must stay tight.
        for d in [7u32, 14, 22] {
            let slices: [(&str, Vec<u8>); 4] = [
                (
                    "left",
                    (260..=480).map(|y| px(&img, 200 + d, y)[1]).collect(),
                ),
                (
                    "right",
                    (260..=480).map(|y| px(&img, 680 - d, y)[1]).collect(),
                ),
                (
                    "top",
                    (260..=620).map(|x| px(&img, x, 200 + d)[1]).collect(),
                ),
                (
                    "bottom",
                    (260..=620).map(|x| px(&img, x, 540 - d)[1]).collect(),
                ),
            ];
            for (side, values) in slices {
                let mut min_g = u8::MAX;
                let mut max_g = 0u8;
                let mut prev_g = values[0];
                for (idx, &g) in values.iter().enumerate() {
                    min_g = min_g.min(g);
                    max_g = max_g.max(g);
                    if d == 14 {
                        assert!(
                            g > 60 && g < 230,
                            "{side} edge d={d} step={idx} out of feather range: {g} for {extra}"
                        );
                    }
                    if idx > 0 {
                        assert!(
                            g.abs_diff(prev_g) <= 4,
                            "{side} edge d={d} saw-tooth at step={idx}: {prev_g} -> {g} for {extra}"
                        );
                    }
                    prev_g = g;
                }
                assert!(
                    max_g - min_g <= 8,
                    "{side} edge d={d} spread too wide: min={min_g}, max={max_g} (spread {}) for {extra}",
                    max_g - min_g
                );
            }
        }

        // Horizontal monotonicity scans through the bottom-left rounded corner feather band
        // (catches pixel-to-pixel vertical pin-striping from convex-fan slivers).
        for (y, x_start_corner) in [(524u32, 213u32), (516, 208)] {
            let mut prev_g = px(&img, x_start_corner, y)[1];
            for x in (x_start_corner + 1)..=260 {
                let g = px(&img, x, y)[1];
                assert!(
                    g <= prev_g.saturating_add(2),
                    "bottom-left corner non-monotonic at ({x}, {y}): {prev_g} -> {g} for {extra}"
                );
                prev_g = g;
            }
            assert!(
                px(&img, x_start_corner, y)[1] > 200 && px(&img, 260, y)[1] < 180,
                "bottom-left corner row y={y} did not cross feather ramp: start={}, end={} for {extra}",
                px(&img, x_start_corner, y)[1],
                px(&img, 260, y)[1]
            );
        }

        // No T-junction pinholes anywhere inside the full-opacity interior plateau.
        for y in 232..=508 {
            for x in 232..=648 {
                let g = px(&img, x, y)[1];
                assert!(g < 60, "interior pinhole at ({x}, {y}): g={g} for {extra}");
            }
        }

        // Scan horizontally inward from the content's left edge across the middle row (y = 370).
        let x_start = 200 + inset;
        let mut prev_g = px(&img, x_start, 370)[1];
        assert!(
            prev_g > 200,
            "left inward fade did not start pale: {prev_g} for {extra}"
        );
        for x in (x_start + 1)..=240 {
            let g = px(&img, x, 370)[1];
            assert!(
                g <= prev_g.saturating_add(2),
                "left inward fade non-monotonic at x={x}: {prev_g} -> {g} for {extra}"
            );
            prev_g = g;
        }
        assert!(
            prev_g < 60,
            "left inward fade did not reach solid red: {prev_g} for {extra}"
        );

        // Scan vertically upward from the content's bottom edge across the middle column (x = 440).
        let y_end = 540 - inset;
        let mut prev_g = px(&img, 440, y_end)[1];
        assert!(
            prev_g > 200,
            "bottom upward fade did not start pale: {prev_g} for {extra}"
        );
        for y in (500..y_end).rev() {
            let g = px(&img, 440, y)[1];
            assert!(
                g <= prev_g.saturating_add(2),
                "bottom upward fade non-monotonic at y={y}: {prev_g} -> {g} for {extra}"
            );
            prev_g = g;
        }
        assert!(
            prev_g < 60,
            "bottom upward fade did not reach solid red: {prev_g} for {extra}"
        );
    }
}
