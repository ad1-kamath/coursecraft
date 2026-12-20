//! M97 T2: slider handle size drawing, hit testing and authoring/player parity.

use coursecraft_course::{Course, DEFAULT_SLIDER_HANDLE_SIZE, Orientation};
use coursecraft_logic::{Input, Player};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use serde_json::json;

use crate::compose::{
    AnimLook, DrawItem, Hit, Visual, compose, compose_authoring, item_hit_test_scaled, rotate_point,
};
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderOptions, RgbaImage, render_slide_rgba};
use crate::paint::{
    slider_fill_rect, slider_handle_radius, slider_thumb_center, slider_thumb_radius,
    slider_track_rect,
};
use crate::view::SlideView;

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn slider_item(rect: Rect, orientation: Orientation, handle_size: f32, rotation: f32) -> DrawItem {
    DrawItem {
        hit: Hit::Object("vol".into()),
        rect,
        visual: Visual::Slider {
            value: 50.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            orientation,
            handle_size,
        },
        dimmed: false,
        opacity: 1.0,
        clip: None,
        rotation,
        flip_h: false,
        flip_v: false,
        shadow: None,
        glow: None,
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        anim: AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    }
}

#[test]
fn m97_t2_track_and_stops_unchanged_across_handle_sizes() {
    let cases = [
        (
            Orientation::Horizontal,
            Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 24.0)),
        ),
        (
            Orientation::Vertical,
            Rect::from_min_size(pos2(100.0, 100.0), vec2(24.0, 200.0)),
        ),
    ];
    let sizes = [8.0, 20.0, 48.0, 96.0];
    for (orientation, rect) in cases {
        // The handle size must change the drawn thumb, capped at the track inset
        // (half the short side), or this test could not fail.
        let radii: Vec<f32> = sizes
            .iter()
            .map(|size| slider_thumb_radius(rect, *size, 1.0))
            .collect();
        let cap = rect.width().min(rect.height()) * 0.5;
        assert!(
            radii.windows(2).all(|w| w[0] <= w[1]) && radii[0] < radii[1],
            "thumb radius must grow with handle size: {radii:?}"
        );
        assert!(
            radii.iter().all(|r| *r <= cap + 1e-3),
            "thumb radius must stay within the frame (cap {cap}): {radii:?}"
        );
        let track = slider_track_rect(rect, orientation);
        match orientation {
            Orientation::Horizontal => {
                assert!(
                    track.width() > 0.0,
                    "horizontal slider track must have positive width: {track:?}"
                );
            }
            Orientation::Vertical => {
                assert!(
                    track.height() > 0.0,
                    "vertical slider track must have positive height: {track:?}"
                );
            }
        }
        let mut geometry = Vec::new();
        for size in sizes {
            let item = slider_item(rect, orientation, size, 0.0);
            let Visual::Slider {
                value,
                min,
                max,
                orientation,
                ..
            } = &item.visual
            else {
                panic!("expected slider visual");
            };
            let fraction = crate::paint::value_fraction(*value, *min, *max);
            let tracks = (
                slider_track_rect(item.rect, *orientation),
                slider_fill_rect(item.rect, *orientation, fraction),
                slider_thumb_center(item.rect, *orientation, fraction),
            );
            geometry.push((*orientation, tracks));
        }
        let first = &geometry[0].1;
        for (index, (_, tracks)) in geometry.iter().enumerate() {
            assert_eq!(
                tracks, first,
                "orientation {orientation:?}, handle size index {index} changed layout"
            );
        }
        let mut stop_centers = Vec::new();
        for fraction in [0.0_f32, 0.5, 1.0] {
            let base = (
                slider_track_rect(rect, orientation),
                slider_fill_rect(rect, orientation, fraction),
                slider_thumb_center(rect, orientation, fraction),
            );
            stop_centers.push(base.2);
            for size in sizes {
                let item = slider_item(rect, orientation, size, 0.0);
                let Visual::Slider {
                    orientation: item_orientation,
                    ..
                } = &item.visual
                else {
                    panic!("expected slider visual");
                };
                assert_eq!(
                    (
                        slider_track_rect(item.rect, *item_orientation),
                        slider_fill_rect(item.rect, *item_orientation, fraction),
                        slider_thumb_center(item.rect, *item_orientation, fraction),
                    ),
                    base,
                    "fraction {fraction} changed layout for handle size {size}"
                );
            }
        }
        assert_ne!(
            stop_centers[0], stop_centers[1],
            "{orientation:?}: 0.0 and 0.5 thumb centres must differ"
        );
        assert_ne!(
            stop_centers[1], stop_centers[2],
            "{orientation:?}: 0.5 and 1.0 thumb centres must differ"
        );
        assert_ne!(
            stop_centers[0], stop_centers[2],
            "{orientation:?}: 0.0 and 1.0 thumb centres must differ"
        );
    }
    assert_eq!(slider_handle_radius(20.0, 1.0), 10.0);
    assert_eq!(slider_handle_radius(64.0, 1.0), 32.0);
}

fn slider_course(handle_size: Option<f32>, step: f64) -> Course {
    slider_fixture(handle_size, step, 50.0, 200.0, 24.0, false)
}

fn slider_fixture(
    handle_size: Option<f32>,
    step: f64,
    value: f64,
    width: f32,
    height: f32,
    button: bool,
) -> Course {
    let mut kind = json!({
        "type": "slider",
        "variable": "vol",
        "min": 0,
        "max": 100,
        "step": step,
    });
    if let Some(size) = handle_size {
        kind["handle_size"] = json!(size);
    }
    let mut raw = json!({
        "schema_version": 1,
        "id": "m97-t2-slider",
        "title": "M97 T2 Slider",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "vol", "value": value }],
        "theme": { "accent": "#2F6FEB" },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [{
                    "id": "vol_slider",
                    "kind": kind,
                    "frame": { "x": 100.0, "y": 100.0, "w": width, "h": height }
                }]
            }]
        }]
    });
    if button {
        raw["scenes"][0]["slides"][0]["objects"]
            .as_array_mut()
            .unwrap()
            .insert(
                0,
                json!({
                    "id":"btn", "kind":{"type":"button","label":"OK"},
                    "frame":{"x":100,"y":152,"w":200,"h":40}
                }),
            );
    }
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn composed_slider_handle_size(course: &Course, player: &Player<'_>) -> f32 {
    let player_items = compose(player);
    let author_items = compose_authoring(course, &course.scenes[0].slides[0], None);
    let from_player = player_items
        .iter()
        .find_map(|item| match item.visual {
            Visual::Slider { handle_size, .. } => Some(handle_size),
            _ => None,
        })
        .expect("player slider visual");
    let from_author = author_items
        .iter()
        .find_map(|item| match item.visual {
            Visual::Slider { handle_size, .. } => Some(handle_size),
            _ => None,
        })
        .expect("authoring slider visual");
    assert_eq!(
        from_player, from_author,
        "authoring and player sliders agree on handle_size"
    );
    from_player
}

#[test]
fn m97_t2_hit_box_stays_in_frame_and_supports_drag() {
    // Horizontal slider: 24 high, frame y 100..124, track centre y 112.
    let h_rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 24.0));
    let h_point = pos2(200.0, 92.0);
    assert!(h_point.y < h_rect.top(), "point is outside the frame");
    let small = slider_item(
        h_rect,
        Orientation::Horizontal,
        DEFAULT_SLIDER_HANDLE_SIZE,
        0.0,
    );
    let large = slider_item(h_rect, Orientation::Horizontal, 64.0, 0.0);
    assert!(!item_hit_test_scaled(&small, h_point, 1.0));
    assert!(!item_hit_test_scaled(&large, h_point, 1.0));

    // Vertical slider: 24 wide, frame x 500..524, track centre x 512.
    let v_rect = Rect::from_min_size(pos2(500.0, 100.0), vec2(24.0, 200.0));
    let v_point = pos2(492.0, 200.0);
    assert!(v_point.x < v_rect.left(), "point is outside the frame");
    let small = slider_item(
        v_rect,
        Orientation::Vertical,
        DEFAULT_SLIDER_HANDLE_SIZE,
        0.0,
    );
    let large = slider_item(v_rect, Orientation::Vertical, 64.0, 0.0);
    assert!(!item_hit_test_scaled(&small, v_point, 1.0));
    assert!(!item_hit_test_scaled(&large, v_point, 1.0));

    // Rotated 45 degrees: the local point above the thumb turns with the item.
    let centre = h_rect.center();
    let rotated_point = rotate_point(h_point, centre, 45.0);
    let small_rotated = slider_item(
        h_rect,
        Orientation::Horizontal,
        DEFAULT_SLIDER_HANDLE_SIZE,
        45.0,
    );
    let large_rotated = slider_item(h_rect, Orientation::Horizontal, 64.0, 45.0);
    assert!(!item_hit_test_scaled(&small_rotated, rotated_point, 1.0));
    assert!(!item_hit_test_scaled(&large_rotated, rotated_point, 1.0));

    // Press and drag from the enlarged handle in the shared view emits the new value.
    let drag_course = slider_course(Some(64.0), 1.0);
    let mut player = Player::new(&drag_course).expect("player");
    player.handle(&Input::Start);
    let (inputs, [drag_inputs]) = gesture(&player, pos2(200.0, 101.0), [pos2(244.0, 92.0)]);
    assert_eq!(slider_value(&inputs), None);
    // Moving 44 px covers a quarter of the 176 px track.
    assert_eq!(slider_value(&drag_inputs), Some(75.0));
}

fn render(course: &Course) -> RgbaImage {
    render_slide_rgba(course, "s1", &RenderOptions::default(), &NoMedia).expect("slide render")
}

fn accent_pixels(img: &RgbaImage) -> usize {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|&&px| px[0] == 0x2F && px[1] == 0x6F && px[2] == 0xEB)
        .count()
}

#[test]
fn m97_t2_render_parity_between_default_authoring_and_player() {
    let default_course = slider_course(None, 1.0);
    let explicit_course = slider_course(Some(DEFAULT_SLIDER_HANDLE_SIZE), 1.0);
    let large_course = slider_course(Some(64.0), 1.0);
    let small_course = slider_course(Some(8.0), 1.0);

    let default_img = render(&default_course);
    let explicit_img = render(&explicit_course);
    assert_eq!(
        default_img.pixels, explicit_img.pixels,
        "omitted handle_size and explicit 20 render byte-identical"
    );

    for (course, expected) in [
        (&default_course, DEFAULT_SLIDER_HANDLE_SIZE),
        (&explicit_course, DEFAULT_SLIDER_HANDLE_SIZE),
        (&large_course, 64.0),
        (&small_course, 8.0),
    ] {
        let mut player = Player::new(course).expect("player");
        player.handle(&Input::Start);
        let handle_size = composed_slider_handle_size(course, &player);
        assert!((handle_size - expected).abs() < f32::EPSILON);
    }

    let default_accent = accent_pixels(&default_img);
    let large_accent = accent_pixels(&render(&large_course));
    let small_accent = accent_pixels(&render(&small_course));
    assert!(
        large_accent > default_accent,
        "64 px handle paints more accent pixels ({large_accent}) than default ({default_accent})"
    );
    assert!(
        small_accent < default_accent,
        "8 px handle paints fewer accent pixels ({small_accent}) than default ({default_accent})"
    );
}

fn gesture<const N: usize>(
    player: &Player<'_>,
    at: Pos2,
    moves: [Pos2; N],
) -> (Vec<Input>, [Vec<Input>; N]) {
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    let mut show = |events| {
        let mut inputs = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            inputs = view.show(ui, player, None);
        })
        .drop_without_applying_deltas();
        inputs
    };
    let press = show(vec![
        Event::PointerMoved(at),
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
    ]);
    (press, moves.map(|pos| show(vec![Event::PointerMoved(pos)])))
}

#[test]
fn oversized_slider_paints_inside_frame() {
    let course = slider_fixture(Some(96.0), 1.0, 0.0, 360.0, 48.0, false);
    let img = render_slide_rgba(
        &course,
        "s1",
        &RenderOptions {
            mode: crate::offscreen::RenderMode::Player,
            ..Default::default()
        },
        &NoMedia,
    )
    .unwrap();
    assert_eq!(img.width, 1280);
    assert!(accent_pixels(&img) > 0);
    for (index, pixel) in img.pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel[..3] == [0x2F, 0x6F, 0xEB] {
            let (x, y) = (index % 1280, index / 1280);
            assert!(
                (100..460).contains(&x) && (100..148).contains(&y),
                "accent outside at {x}, {y}"
            );
        }
    }
}

#[test]
fn oversized_slider_leaves_button_press_alone() {
    let course = slider_fixture(Some(96.0), 1.0, 0.0, 360.0, 48.0, true);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let at = pos2(130.0, 165.0);
    assert_eq!(
        crate::view::hit_test(&compose(&player), at),
        Some(Hit::Object("btn".into()))
    );
    let (inputs, _) = gesture(&player, at, []);
    assert!(
        !inputs
            .iter()
            .any(|i| matches!(i, Input::SetInputValue { .. }))
    );
}

fn slider_value(inputs: &[Input]) -> Option<f64> {
    inputs.iter().find_map(|input| match input {
        Input::SetInputValue {
            object,
            value: coursecraft_course::Value::Number(n),
        } if object == "vol_slider" => Some(*n),
        _ => None,
    })
}

#[test]
fn slider_thumb_press_preserves_both_endpoints() {
    for (value, x) in [(0.0, 124.0), (100.0, 436.0)] {
        let course = slider_fixture(None, 1.0, value, 360.0, 48.0, false);
        let mut player = Player::new(&course).unwrap();
        player.handle(&Input::Start);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let transform = crate::layout::SlideTransform::fit(screen, course.slide_size).unwrap();
        let tap = [true, false].map(|pressed| Event::PointerButton {
            pos: pos2(x, 124.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        let inputs = crate::view::PointerState::default().handle_events(
            &tap,
            &transform,
            &compose(&player),
            &|_| false,
        );
        assert_eq!(slider_value(&inputs), None, "at {value}");
    }
}

#[test]
fn slider_thumb_drag_keeps_grab_offset_and_reaches_stops() {
    // The full 96 px handle fits. The track runs from x=148 to x=412.
    let course = slider_fixture(Some(96.0), 1.0, 50.0, 360.0, 96.0, false);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let (press, [moved, high, low]) = gesture(
        &player,
        pos2(320.0, 148.0),
        [pos2(356.0, 148.0), pos2(500.0, 148.0), pos2(80.0, 148.0)],
    );
    assert_eq!(slider_value(&press), None);
    assert_eq!(slider_value(&moved), Some(64.0)); // 50 + 100 * 36 / 264
    assert_eq!(slider_value(&high), Some(100.0));
    assert_eq!(slider_value(&low), Some(0.0));
}

#[test]
fn slider_bare_track_press_uses_inset_stops() {
    let course = slider_fixture(Some(96.0), 1.0, 50.0, 360.0, 48.0, false);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let (press, _) = gesture(&player, pos2(358.0, 124.0), []);
    assert_eq!(slider_value(&press), Some(75.0));
}
