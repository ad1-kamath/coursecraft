//! Bug hunt Part A (States, Layers, Gradients) — rendering & player view proofs.

use crate::compose::{compose, compose_authoring};
use crate::layout::SlideTransform;
use crate::offscreen::render_ui;
use crate::paint::{Highlight, paint};
use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use serde_json::json;

fn render_slide_pixels(course: &Course) -> crate::offscreen::RgbaImage {
    let slide = course.slide("s1").expect("slide");
    let items = compose_authoring(course, slide, None);
    let size = course.slide_size;
    render_ui(
        size.w,
        size.h,
        1.0,
        |_| {},
        |ctx| {
            ctx.root_ui(|ui| {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(size.w as f32, size.h as f32),
                );
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
                let transform = SlideTransform::fit(rect, size).expect("transform");
                paint(
                    &painter,
                    &transform,
                    &items,
                    Highlight::default(),
                    None,
                    Some(&course.theme),
                    None,
                );
            });
        },
    )
    .expect("offscreen render")
}

fn pixel_rgba(img: &crate::offscreen::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y as usize) * (img.width as usize) + x as usize) * 4;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

#[test]
#[ignore = "BH-A22: hard-step linear gradient at position 0.0 bleeds left stop colour into interior edge triangles"]
fn linear_gradient_hard_step_at_zero_bleeds_left_stop_into_shape() {
    // Hard step at position 0.0: (0.0, Red) -> (0.0, Blue) -> (1.0, Blue).
    // Every interior pixel (t > 0) should be pure Blue (#0000FF), with no Red bleed.
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "g1",
            "title": "Hard step at 0",
            "slide_size": { "w": 400, "h": 200 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "r1",
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#000000",
                            "fill_style": {
                                "type": "linear",
                                "angle": 0.0,
                                "stops": [
                                    { "color": "#FF0000", "position": 0.0 },
                                    { "color": "#0000FF", "position": 0.0 },
                                    { "color": "#0000FF", "position": 1.0 }
                                ]
                            }
                        }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let img = render_slide_pixels(&course);
    // Sample 1px inside left edge (x=1 of 400 -> t=0.0025, strictly past 0.0).
    let [r, _g, b, _a] = pixel_rgba(&img, 1, 100);
    assert!(
        r < 10 && b > 240,
        "hard step at 0.0 should paint pure blue past t=0, but got rgba=({r},{_g},{b},{_a})"
    );
}

#[test]
#[ignore = "BH-A22: hard-step linear gradient at position 1.0 bleeds right stop colour into interior edge triangles"]
fn linear_gradient_hard_step_at_one_bleeds_right_stop_into_shape() {
    // Hard step at position 1.0: (0.0, Blue) -> (1.0, Blue) -> (1.0, Red).
    // Every interior pixel (t < 1) should be pure Blue (#0000FF), with no Red bleed.
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "g2",
            "title": "Hard step at 1",
            "slide_size": { "w": 400, "h": 200 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "r1",
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#000000",
                            "fill_style": {
                                "type": "linear",
                                "angle": 0.0,
                                "stops": [
                                    { "color": "#0000FF", "position": 0.0 },
                                    { "color": "#0000FF", "position": 1.0 },
                                    { "color": "#FF0000", "position": 1.0 }
                                ]
                            }
                        }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let img = render_slide_pixels(&course);
    // Sample 1px inside right edge (x=398 of 400 -> t=0.995, strictly before 1.0).
    let [r, _g, b, _a] = pixel_rgba(&img, 398, 100);
    assert!(
        r < 10 && b > 240,
        "hard step at 1.0 should paint pure blue before t=1, but got rgba=({r},{_g},{b},{_a})"
    );
}

#[test]
#[ignore = "BH-A9: player view PointerState emits HoverStart on base objects under a prevent_base_clicks modal layer"]
fn player_view_hover_hits_base_object_under_prevent_base_clicks_modal_layer() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m1",
            "title": "Modal hover view",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "base_btn",
                        "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 60.0 },
                        "kind": { "type": "button", "label": "Base" },
                        "states": [{ "name": "hover", "fill": "#00FF00" }]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "modal" }
                    }],
                    "layers": [{
                        "id": "modal",
                        "name": "Modal",
                        "prevent_base_clicks": true,
                        "objects": []
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    assert_eq!(player.state().visible_layers, vec!["modal".to_owned()]);
    let items = compose(&player);
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 360.0));
    let transform = SlideTransform::fit(rect, course.slide_size).expect("transform");

    let mut pointer = crate::view::PointerState::new();
    pointer.base_clicks_prevented = true;
    let mut inputs = Vec::new();
    let move_ev = egui::Event::PointerMoved(egui::pos2(180.0, 130.0));
    pointer.handle_event(&move_ev, &transform, &items, &|_| false, &mut inputs);
    assert!(
        !inputs
            .iter()
            .any(|i| matches!(i, Input::HoverStart { object } if object == "base_btn")),
        "hovering a base object under a prevent_base_clicks modal layer should not emit HoverStart, got: {inputs:?}"
    );
}

#[test]
fn unsorted_and_transparent_gradients_render_cleanly() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "g3",
            "title": "Unsorted and transparent gradients",
            "slide_size": { "w": 400, "h": 200 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "r1",
                            "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 200.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#000000",
                                "fill_style": {
                                    "type": "linear",
                                    "angle": 0.0,
                                    "stops": [
                                        { "color": "#0000FF", "position": 1.0 },
                                        { "color": "#FF0000", "position": 0.0 }
                                    ]
                                }
                            }
                        },
                        {
                            "id": "r2",
                            "frame": { "x": 200.0, "y": 0.0, "w": 200.0, "h": 200.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "ellipse",
                                "fill": "#000000",
                                "fill_style": {
                                    "type": "radial",
                                    "center": [0.5, 0.5],
                                    "stops": [
                                        { "color": "#FF0000FF", "position": 0.0 },
                                        { "color": "#FF000000", "position": 1.0 }
                                    ]
                                }
                            }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let img = render_slide_pixels(&course);
    // Unsorted stops sorted by compose: left is Red, right is Blue.
    let left = pixel_rgba(&img, 10, 100);
    let right = pixel_rgba(&img, 190, 100);
    assert!(
        left[0] > 200 && left[2] < 50,
        "left should be red: {left:?}"
    );
    assert!(
        right[2] > 200 && right[0] < 50,
        "right should be blue: {right:?}"
    );
    // Radial center is opaque red, outer fades toward white background.
    let center = pixel_rgba(&img, 300, 100);
    assert!(
        center[0] > 220 && center[1] < 40,
        "radial center should be red: {center:?}"
    );
}
