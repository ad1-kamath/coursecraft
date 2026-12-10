//! The 3-D look reaches the drawn pixels of pictures, shapes and buttons (M88 T5).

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
        let pixels = (0..40 * 20).flat_map(|_| [200u8, 40, 40, 255]).collect();
        match encode_png(&RgbaImage {
            width: 40,
            height: 20,
            pixels,
        }) {
            Ok(bytes) => MediaFetch::Ready(std::sync::Arc::from(bytes)),
            Err(_) => MediaFetch::Missing,
        }
    }
}

/// An object at x 100..300, y 100..200 with `effect_3d` set.
fn course(kind: &Value, effect: &Value) -> Course {
    let mut kind = kind.clone();
    if !effect.is_null() {
        kind["effect_3d"] = effect.clone();
    }
    let json = json!({
        "schema_version": 1, "id": "e3", "title": "3-D",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "obj", "kind": kind,
                "frame": { "x": 100, "y": 100, "w": 200, "h": 100 }
            }]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn shape() -> Value {
    json!({ "type": "shape", "shape": "rectangle", "fill": "#C82828" })
}

fn picture() -> Value {
    json!({ "type": "image", "src": "media/pic.png", "alt": "p" })
}

fn button() -> Value {
    json!({ "type": "button", "label": "", "fill": "#C82828" })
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

fn white(p: [u8; 3]) -> bool {
    p.iter().all(|c| *c > 245)
}

/// Rows in column `x` (within the object's neighbourhood) that are not white.
fn column_height(img: &RgbaImage, x: u32) -> u32 {
    (40..260).filter(|y| !white(px(img, x, *y))).count() as u32
}

#[test]
fn depth_alone_is_edge_on_and_changes_nothing() {
    for kind in [shape(), picture(), button()] {
        let flat = render(&course(&kind, &Value::Null));
        let deep = render(&course(&kind, &json!({ "depth": 60 })));
        assert_eq!(flat.pixels, deep.pixels, "{kind}");
    }
}

#[test]
fn turning_an_object_narrows_it_and_darkens_the_face() {
    for kind in [shape(), picture(), button()] {
        let img = render(&course(&kind, &json!({ "rot_y": 60 })));
        assert!(white(px(&img, 120, 150)), "left part is empty: {kind}");
        assert!(white(px(&img, 280, 150)), "right part is empty: {kind}");
        let [r, g, _] = px(&img, 200, 150);
        assert!(r > 100 && g < 140, "face still reddish: {kind} {r} {g}");
    }
}

#[test]
fn perspective_makes_the_near_edge_taller() {
    // A positive turn moves the right side away: the left edge is taller.
    let img = render(&course(
        &shape(),
        &json!({ "rot_y": 55, "perspective": 60 }),
    ));
    let left = column_height(&img, 160);
    let right = column_height(&img, 238);
    assert!(left > right + 8, "{left} {right}");
}

#[test]
fn a_tilt_moves_the_top_away() {
    let img = render(&course(
        &shape(),
        &json!({ "rot_x": 55, "perspective": 60 }),
    ));
    let wide = |y: u32| (60..340).filter(|x| !white(px(&img, *x, y))).count();
    assert!(wide(172) > wide(128) + 10, "{} {}", wide(172), wide(128));
}

#[test]
fn depth_draws_the_visible_side_in_its_colour() {
    for kind in [shape(), picture()] {
        let img = render(&course(
            &kind,
            &json!({ "rot_y": 40, "depth": 50, "depth_color": "#0000FF" }),
        ));
        let mut bluish = 0;
        for y in 90..210 {
            for x in 60..340 {
                let [r, g, b] = px(&img, x, y);
                if b > 80 && r < 60 && g < 60 {
                    bluish += 1;
                }
            }
        }
        assert!(bluish > 100, "side faces drawn for {kind}: {bluish}");
    }
}

#[test]
fn a_bevel_lights_the_top_edge_and_darkens_the_bottom() {
    for kind in [shape(), picture(), button()] {
        let effect = json!({ "bevel": { "profile": "chamfer", "width": 20, "height": 20 } });
        let flat = render(&course(&kind, &Value::Null));
        let img = render(&course(&kind, &effect));
        assert_eq!(
            px(&img, 200, 150),
            px(&flat, 200, 150),
            "centre unchanged: {kind}"
        );
        let top = px(&img, 200, 104);
        let top_flat = px(&flat, 200, 104);
        assert!(
            top[1] > top_flat[1] + 20,
            "top lighter: {kind} {top:?} {top_flat:?}"
        );
        let bottom = px(&img, 200, 196);
        let bottom_flat = px(&flat, 200, 196);
        assert!(
            bottom[0] + 20 < bottom_flat[0],
            "bottom darker: {kind} {bottom:?}"
        );
    }
}

#[test]
fn every_bevel_profile_draws() {
    for profile in ["round", "chamfer", "step"] {
        let effect = json!({ "bevel": { "profile": profile, "width": 16, "height": 16 } });
        let img = render(&course(&shape(), &effect));
        let flat = render(&course(&shape(), &Value::Null));
        assert_ne!(img.pixels, flat.pixels, "{profile}");
    }
}

#[test]
fn reflection_and_soft_edge_combine_with_a_tilt() {
    let mut kind = shape();
    kind["reflection"] = json!({ "size": 0.5, "opacity": 1.0 });
    kind["soft_edge"] = json!(10);
    let img = render(&course(&kind, &json!({ "rot_y": 30, "perspective": 30 })));
    assert!(!white(px(&img, 200, 150)));
    assert!(!white(px(&img, 200, 215)), "reflection is projected too");
}

#[test]
fn hostile_numbers_draw_without_panicking() {
    let effects = [
        json!({ "rot_x": 1.0e30, "rot_y": -1.0e30, "perspective": 1.0e30, "depth": 1.0e30 }),
        json!({ "rot_x": 80, "rot_y": 80, "perspective": 100, "depth": 200,
                "bevel": { "profile": "round", "width": 1.0e9, "height": 1.0e9 } }),
        json!({ "rot_y": 80, "bevel": { "width": 60, "height": 0 }, "depth_color": "#00FF00" }),
    ];
    for effect in effects {
        for kind in [
            shape(),
            json!({ "type": "shape", "shape": "star_5", "fill": "#C82828" }),
            json!({ "type": "shape", "shape": "ellipse", "fill": "#C82828" }),
            picture(),
            button(),
        ] {
            let mut k = kind.clone();
            k["effect_3d"] = effect.clone();
            let json = json!({
                "schema_version": 1, "id": "e3", "title": "3-D",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
                    "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
                    "objects": [{ "id": "obj", "kind": k,
                        "frame": { "x": 10, "y": 10, "w": 0.01, "h": 300 } }]
                }] }]
            });
            if let Ok(c) = Course::from_json(&json.to_string()) {
                let _ = render(&c);
            }
        }
    }
}

fn bluish(img: &RgbaImage) -> usize {
    let mut n = 0;
    for y in 40..400 {
        for x in 40..360 {
            let [r, g, b] = px(img, x, y);
            if b > 80 && r < 60 && g < 60 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_reflection_does_not_paint_over_the_extruded_bottom() {
    let effect = json!({ "rot_x": 45, "depth": 30, "depth_color": "#0000FF" });
    let plain = shape();
    let mut reflected = shape();
    reflected["reflection"] = json!({ "size": 0.5, "opacity": 1.0, "gap": 0.0 });
    let without = bluish(&render(&course(&plain, &effect)));
    let with = bluish(&render(&course(&reflected, &effect)));
    assert!(without > 200, "the extruded side shows: {without}");
    assert_eq!(with, without, "the reflection leaves the side alone");
}

/// The picture object is 200x200 but the 2:1 picture is fitted into its middle 200x100.
fn square_frame_picture(effect: &Value) -> Course {
    let mut kind = picture();
    if !effect.is_null() {
        kind["effect_3d"] = effect.clone();
    }
    let json = json!({
        "schema_version": 1, "id": "e3", "title": "3-D",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "obj", "kind": kind,
                "frame": { "x": 100, "y": 100, "w": 200, "h": 200 }
            }]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

#[test]
fn a_bevel_on_a_fitted_picture_is_bounded_by_the_picture_not_its_frame() {
    // The picture is 100 px tall, so a band can be 50 px at most; the frame would allow 100.
    let effect = json!({ "bevel": { "profile": "round", "width": 60, "height": 60 } });
    let flat = render(&square_frame_picture(&Value::Null));
    let img = render(&square_frame_picture(&effect));
    let (a, b) = (px(&img, 200, 200), px(&flat, 200, 200));
    assert!(
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3),
        "the centre stays clean: {a:?} {b:?}"
    );
}

/// Render `c` through the paint path with `profile`'s paint quality (as the editor and the
/// player set it).
fn render_with_profile(c: &Course, profile: &crate::design::PerfProfile) -> RgbaImage {
    use crate::compose::compose;
    use crate::layout::SlideTransform;
    use crate::offscreen::render_ui;
    use crate::paint::{Highlight, paint};
    use coursecraft_logic::{Input, Player};
    use egui::{Rect, pos2, vec2};

    let play = c.for_play();
    let mut player = Player::new(&play).expect("player");
    player.handle(&Input::Start);
    let items = compose(&player);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
    let transform = SlideTransform::fit(screen, c.slide_size).expect("fit");
    let mut cache = crate::media::MediaCache::new();
    render_ui(
        1280,
        720,
        1.0,
        |ctx| {
            crate::design::set_render_profile(ctx, profile);
        },
        |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            paint(
                &painter,
                &transform,
                &items,
                Highlight::default(),
                Some((&mut cache, &Red as &dyn MediaSource)),
                Some(&c.theme),
                Some(c.slide_background(c.slide("slide1").expect("slide"))),
            );
        },
    )
    .expect("render")
}

#[test]
fn lite_mode_draws_a_3d_object_flat() {
    use crate::design::{PerfProfile, PerformanceMode};
    let lite = PerfProfile::for_editor(PerformanceMode::Lite, false, false, 1, 0);
    assert!(!lite.projected_3d);
    let standard = PerfProfile::for_editor(PerformanceMode::Standard, false, false, 1, 0);
    assert!(standard.projected_3d);
    for kind in [shape(), picture(), button()] {
        let effect = json!({ "rot_y": 60 });
        let flat = render_with_profile(&course(&kind, &Value::Null), &lite);
        let tilted_lite = render_with_profile(&course(&kind, &effect), &lite);
        assert_eq!(flat.pixels, tilted_lite.pixels, "Lite stays flat: {kind}");
        let tilted = render_with_profile(&course(&kind, &effect), &standard);
        assert_ne!(flat.pixels, tilted.pixels, "Standard projects: {kind}");
    }
}

#[test]
fn a_rotated_or_flipped_3d_object_still_draws_its_effect() {
    let effect = json!({ "rot_y": 50, "depth": 30, "perspective": 40 });
    for (field, value) in [
        ("rotation", json!(30)),
        ("flip_h", json!(true)),
        ("flip_v", json!(true)),
    ] {
        let build = |with_effect: bool| {
            let mut kind = shape();
            if with_effect {
                kind["effect_3d"] = effect.clone();
            }
            let json = json!({
                "schema_version": 1, "id": "e3", "title": "3-D",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
                    "id": "slide1", "title": "Slide", "background": "#FFFFFF",
                    "duration_ms": 3000,
                    "objects": [{
                        "id": "obj", "kind": kind, field: value,
                        "frame": { "x": 100, "y": 100, "w": 200, "h": 100 }
                    }]
                }] }]
            });
            Course::from_json(&json.to_string()).expect("valid course")
        };
        let flat = render(&build(false));
        let deep = render(&build(true));
        assert_ne!(flat.pixels, deep.pixels, "{field}: the effect shows");
        assert!(
            deep.pixels.chunks(4).any(|p| p[0] > 150 && p[1] < 100),
            "{field}: the object is drawn"
        );
    }
}

#[test]
fn a_3d_object_in_an_animated_group_draws() {
    let build = |with_effect: bool| {
        let mut kind = shape();
        if with_effect {
            kind["effect_3d"] = json!({ "rot_y": 50, "depth": 20 });
        }
        let json = json!({
            "schema_version": 1, "id": "e3", "title": "3-D",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
                "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
                "groups": [{ "id": "g1",
                    "entrance": { "effect": { "type": "zoom" }, "duration_ms": 1000,
                                  "easing": "linear" } }],
                "objects": [
                    { "id": "a", "group": "g1", "kind": kind,
                      "frame": { "x": 200, "y": 260, "w": 200, "h": 200 } },
                    { "id": "b", "group": "g1", "kind": shape(),
                      "frame": { "x": 600, "y": 260, "w": 200, "h": 200 } }
                ]
            }] }]
        });
        Course::from_json(&json.to_string()).expect("valid course")
    };
    let opts = RenderOptions {
        width: 1280,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(500),
    };
    let flat = render_slide_rgba(&build(false), "slide1", &opts, &Red).expect("flat");
    let deep = render_slide_rgba(&build(true), "slide1", &opts, &Red).expect("deep");
    assert_ne!(flat.pixels, deep.pixels, "the grouped object is projected");
    let reddish = |img: &RgbaImage| {
        img.pixels
            .chunks(4)
            .filter(|p| i32::from(p[0]) > i32::from(p[1]) + 30)
            .count()
    };
    assert!(
        reddish(&flat) > 100,
        "the group draws at all: {}",
        reddish(&flat)
    );
    assert!(
        reddish(&deep) > 100,
        "the projected object draws: {}",
        reddish(&deep)
    );
}
