//! Button borders (M88 T6): the border reaches the drawn pixels, each built-in state (selected,
//! visited, disabled, hover, down) can restyle or clear it, and a hostile width draws nothing.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Color32, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use serde_json::{Value, json};

use crate::compose::{Hit, Visual, compose};
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, render_slide_rgba};
use crate::view::SlideView;

struct NoMedia;

impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn red_border() -> Value {
    json!({ "color": "#CC0000", "width": 8 })
}

/// A button at x 100..300, y 100..200.
fn course(kind_extra: Value, states: Value, initial: &str) -> Course {
    let mut kind = json!({ "type": "button", "label": "", "fill": "#2F6FEB" });
    if let Some(map) = kind_extra.as_object() {
        for (k, v) in map {
            kind[k] = v.clone();
        }
    }
    let json = json!({
        "schema_version": 1, "id": "bb", "title": "Button border",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{
                "id": "btn-1", "kind": kind, "initial_state": initial, "states": states,
                "frame": { "x": 100, "y": 100, "w": 200, "h": 100 }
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
    render_slide_rgba(c, "slide1", &opts, &NoMedia).expect("render")
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
}

const RED: [u8; 3] = [0xCC, 0x00, 0x00];
const FILL: [u8; 3] = [0x2F, 0x6F, 0xEB];

fn outline_of(c: &Course) -> Option<crate::ResolvedOutline> {
    let mut player = Player::new(c).expect("player");
    player.handle(&Input::Start);
    match compose(&player)
        .into_iter()
        .find(|i| matches!(&i.hit, Hit::Object(id) if id == "btn-1"))
        .expect("button")
        .visual
    {
        Visual::Button { outline, .. } => outline,
        other => panic!("not a button: {other:?}"),
    }
}

#[test]
fn a_border_is_drawn_along_the_edge_of_the_button() {
    let with = render(&course(
        json!({ "outline": red_border() }),
        json!([]),
        "normal",
    ));
    assert_eq!(px(&with, 97, 150), RED, "left band, outside the frame");
    assert_eq!(px(&with, 200, 97), RED, "top band");
    assert_eq!(px(&with, 200, 150), FILL, "fill in the middle");
    let without = render(&course(json!({}), json!([]), "normal"));
    assert_eq!(px(&without, 97, 150), [255, 255, 255]);
}

#[test]
fn a_zero_or_missing_border_draws_like_none() {
    let a = render(&course(
        json!({ "outline": { "color": "#CC0000", "width": 0 } }),
        json!([]),
        "normal",
    ));
    let b = render(&course(json!({}), json!([]), "normal"));
    assert_eq!(a.pixels, b.pixels);
}

#[test]
fn a_border_follows_an_icon_only_and_a_soft_edged_button_without_panicking() {
    for extra in [
        json!({ "outline": red_border(), "soft_edge": 20 }),
        json!({ "outline": red_border(), "reflection": { "size": 0.5, "opacity": 0.5, "gap": 0, "blur": 0 } }),
        json!({ "outline": { "color": "#CC0000", "width": 8, "dash": "dash" } }),
    ] {
        let img = render(&course(extra, json!([]), "normal"));
        assert_eq!(img.width, 1280);
    }
}

#[test]
fn each_runtime_state_can_restyle_or_clear_the_border() {
    let states = json!([
        { "name": "selected", "outline": { "color": "#00AA00", "width": 4 } },
        { "name": "visited", "clear_outline": true },
        { "name": "disabled", "outline": { "color": "#888888", "width": 2 }, "opacity": 0.5 }
    ]);
    let base = json!({ "outline": red_border() });
    let normal = outline_of(&course(base.clone(), states.clone(), "normal")).expect("normal");
    assert_eq!(normal.color, Color32::from_rgb(0xCC, 0, 0));
    assert!((normal.width - 8.0).abs() < f32::EPSILON);
    let selected = outline_of(&course(base.clone(), states.clone(), "selected")).expect("sel");
    assert_eq!(selected.color, Color32::from_rgb(0, 0xAA, 0));
    assert!((selected.width - 4.0).abs() < f32::EPSILON);
    assert!(outline_of(&course(base.clone(), states.clone(), "visited")).is_none());
    let disabled = outline_of(&course(base, states, "disabled")).expect("disabled");
    assert_eq!(disabled.color, Color32::from_rgb(0x88, 0x88, 0x88));
}

#[test]
fn a_state_can_add_a_border_to_a_button_without_one() {
    let states = json!([{ "name": "selected", "outline": { "color": "#00AA00", "width": 4 } }]);
    assert!(outline_of(&course(json!({}), states.clone(), "normal")).is_none());
    assert!(outline_of(&course(json!({}), states, "selected")).is_some());
}

fn frame(ctx: &egui::Context, view: &mut SlideView, player: &Player<'_>, events: Vec<Event>) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events,
        time: Some(0.0),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        view.show(ui, player, None);
    });
    out.textures_delta.clear();
}

fn button_outline_color(view: &SlideView) -> Option<Color32> {
    match &view.last_items().first()?.visual {
        Visual::Button { outline, .. } => outline.as_ref().map(|o| o.color),
        _ => None,
    }
}

#[test]
fn hover_and_down_restyle_the_border_and_disabled_suppresses_them() {
    let states = json!([
        { "name": "hover", "outline": { "color": "#00AA00", "width": 4 } },
        { "name": "down", "outline": { "color": "#0000AA", "width": 4 } },
        { "name": "disabled" }
    ]);
    let c = course(json!({ "outline": red_border() }), states.clone(), "normal");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerMoved(egui::pos2(5.0, 5.0))],
    );
    assert_eq!(
        button_outline_color(&view),
        Some(Color32::from_rgb(0xCC, 0, 0))
    );
    frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerMoved(egui::pos2(200.0, 150.0))],
    );
    assert_eq!(
        button_outline_color(&view),
        Some(Color32::from_rgb(0, 0xAA, 0))
    );
    frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerButton {
            pos: egui::pos2(200.0, 150.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(
        button_outline_color(&view),
        Some(Color32::from_rgb(0, 0, 0xAA))
    );

    let c = course(json!({ "outline": red_border() }), states, "disabled");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerMoved(egui::pos2(200.0, 150.0))],
    );
    assert_eq!(
        button_outline_color(&view),
        Some(Color32::from_rgb(0xCC, 0, 0))
    );
}

#[test]
fn a_hidden_button_draws_nothing() {
    let c = course(json!({ "outline": red_border() }), json!([]), "hidden");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    assert!(compose(&player).is_empty());
}
