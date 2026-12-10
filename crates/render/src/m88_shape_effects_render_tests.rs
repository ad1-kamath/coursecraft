//! Soft edges and reflections reach the drawn pixels of shapes and buttons (M88 T4), for solid,
//! gradient and picture fills, and hostile numbers draw without panicking.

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

/// An object at x 100..300, y 100..200 with `extra` merged into its kind.
fn course(base_kind: Value, extra: Value, frame: Value, rotation: f32, flip: bool) -> Course {
    let mut kind = base_kind;
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            kind[k] = v.clone();
        }
    }
    let json = json!({
        "schema_version": 1, "id": "se", "title": "Shape effects",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "obj", "kind": kind, "frame": frame,
                "rotation": rotation, "flip_h": flip
            }]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn red_shape() -> Value {
    json!({ "type": "shape", "shape": "rectangle", "fill": "#C82828" })
}

fn red_button() -> Value {
    json!({ "type": "button", "label": "", "fill": "#C82828" })
}

fn plain(kind: Value, extra: Value) -> Course {
    course(
        kind,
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
fn a_soft_edge_fades_a_shape_into_the_background_at_its_edge() {
    for kind in [
        red_shape(),
        json!({ "type": "shape", "shape": "ellipse", "fill": "#C82828" }),
        red_button(),
    ] {
        let soft = render(&plain(kind.clone(), json!({ "soft_edge": 30 })));
        let [_, g_mid, _] = px(&soft, 200, 150);
        assert!(g_mid < 70, "centre stays red for {kind}: {g_mid}");
        let [_, g_edge, _] = px(&soft, 106, 150);
        assert!(g_edge > 150, "edge is pale for {kind}: {g_edge}");
        let hard = render(&plain(kind.clone(), json!({})));
        assert!(px(&hard, 106, 150)[1] < 70, "hard edge for {kind}");
    }
}

#[test]
fn a_soft_edge_of_zero_draws_like_none() {
    for kind in [red_shape(), red_button()] {
        let a = render(&plain(kind.clone(), json!({ "soft_edge": 0 })));
        let b = render(&plain(kind, json!({})));
        assert_eq!(a.pixels, b.pixels);
    }
}

#[test]
fn a_reflection_fades_below_a_shape_and_a_button() {
    for kind in [red_shape(), red_button()] {
        let none = render(&plain(kind.clone(), json!({})));
        assert_eq!(px(&none, 200, 205), [255, 255, 255]);
        let c = plain(
            kind.clone(),
            json!({ "reflection": { "size": 0.5, "opacity": 1.0, "gap": 0, "blur": 0 } }),
        );
        let img = render(&c);
        let near = px(&img, 200, 203);
        let far = px(&img, 200, 245);
        assert!(near[1] < 110, "reddish close to the shape: {near:?}");
        assert!(
            far[1] > near[1] + 60,
            "fades with distance: {near:?} {far:?}"
        );
        assert_eq!(px(&img, 200, 262), [255, 255, 255], "nothing past `size`");
        assert!(px(&img, 200, 150)[1] < 70, "the shape itself is untouched");
    }
}

#[test]
fn the_gap_pushes_the_reflection_down() {
    let c = plain(
        red_shape(),
        json!({ "reflection": { "size": 0.5, "opacity": 1.0, "gap": 30, "blur": 0 } }),
    );
    let img = render(&c);
    assert_eq!(px(&img, 200, 215), [255, 255, 255], "inside the gap");
    assert!(
        px(&img, 200, 233)[1] < 200,
        "reflection starts after the gap"
    );
}

#[test]
fn gradient_and_picture_fills_take_the_effects_too() {
    let gradient = json!({
        "fill_style": { "type": "linear", "angle": 0, "stops": [
            { "position": 0.0, "color": "#C82828" }, { "position": 1.0, "color": "#C82828" }
        ] }
    });
    let picture = json!({ "fill_style": { "type": "picture", "src": "media/pic.png" } });
    for fill in [gradient, picture] {
        let c = plain(
            red_shape(),
            json!({
                "fill_style": fill["fill_style"],
                "soft_edge": 24,
                "reflection": { "size": 0.5, "opacity": 1.0 }
            }),
        );
        let img = render(&c);
        assert!(px(&img, 200, 150)[1] < 90, "centre stays red: {fill}");
        assert!(px(&img, 106, 150)[1] > 130, "soft edge: {fill}");
        assert!(px(&img, 200, 215)[1] < 250, "reflection drawn: {fill}");
    }
}

#[test]
fn a_rotated_shape_carries_its_reflection() {
    let c = course(
        red_shape(),
        json!({ "reflection": { "size": 0.5, "opacity": 1.0 } }),
        json!({ "x": 100, "y": 100, "w": 200, "h": 100 }),
        180.0,
        false,
    );
    let img = render(&c);
    assert!(px(&img, 200, 95)[1] < 110, "{:?}", px(&img, 200, 95));
    assert_eq!(px(&img, 200, 205), [255, 255, 255]);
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
        for kind in [
            red_shape(),
            json!({ "type": "shape", "shape": "star_5", "fill": "#C82828" }),
            red_button(),
        ] {
            let c = course(kind, effects.clone(), frame.clone(), rotation, flip);
            let _ = render(&c);
        }
    }
}
