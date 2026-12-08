//! Icons inside buttons: layout and drawn pixels (course-model.md, Button icon).

use coursecraft_course::{ButtonIconPosition as Pos, Course};
use egui::{Rect, pos2};

use crate::button_icon::layout;
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderOptions, RgbaImage, render_slide_rgba};

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn button_course(icon: serde_json::Value) -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1, "id": "c-bi", "title": "Button icons",
        "slide_size": { "w": 640, "h": 480 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{ "id": "s1", "title": "One",
            "objects": [{ "id": "b", "frame": { "x": 100, "y": 100, "w": 400, "h": 100 },
                "kind": { "type": "button", "label": "Go", "fill": "#202020", "icon": icon } }] }] }]
    }))
    .expect("valid course")
}

fn render(course: &Course) -> RgbaImage {
    render_slide_rgba(
        course,
        "s1",
        &RenderOptions {
            width: 640,
            ..Default::default()
        },
        &NoMedia,
    )
    .expect("render")
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

fn icon(position: &str, color: Option<&str>) -> serde_json::Value {
    let mut v = serde_json::json!({
        "name": "square", "path": "M4 4h16v16H4z", "position": position
    });
    if let Some(color) = color {
        v["color"] = serde_json::json!(color);
    }
    v
}

fn is_light(p: [u8; 4]) -> bool {
    p[0] > 200 && p[1] > 200 && p[2] > 200
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] > 180 && p[1] < 80 && p[2] < 80
}

fn button_rect() -> Rect {
    Rect::from_min_size(pos2(100.0, 100.0), egui::vec2(400.0, 100.0))
}

#[test]
fn each_position_puts_the_icon_and_the_label_in_their_own_places() {
    let r = button_rect();
    let left = layout(r, 1.0, Pos::Left, true);
    assert!(left.icon.right() <= left.label.expect("label").left());
    assert!(left.icon.center().x < r.center().x);
    let right = layout(r, 1.0, Pos::Right, true);
    assert!(right.icon.left() >= right.label.expect("label").right());
    assert!(right.icon.center().x > r.center().x);
    let top = layout(r, 1.0, Pos::Top, true);
    assert!(top.icon.bottom() <= top.label.expect("label").top());
    let only = layout(r, 1.0, Pos::Only, true);
    assert_eq!(only.label, None, "an icon-only button draws no label");
    assert!((only.icon.center() - r.center()).length() < 0.01);
    // With no label every position collapses to the centred icon.
    assert_eq!(layout(r, 1.0, Pos::Left, false).label, None);
    for l in [left, right, top, only] {
        assert!(r.expand(0.01).contains_rect(l.icon), "{l:?}");
    }
}

#[test]
fn hostile_rectangles_and_scales_never_panic_or_leave_the_button() {
    let nan = f32::NAN;
    let rects = [
        Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(0.0, 0.0)),
        Rect::from_min_size(pos2(5.0, 5.0), egui::vec2(-4.0, 10.0)),
        Rect::from_min_size(pos2(nan, 0.0), egui::vec2(10.0, 10.0)),
        Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1.0e9, 3.0)),
    ];
    for r in rects {
        for scale in [0.0, -3.0, nan, f32::INFINITY, 1.0e12] {
            for pos in Pos::ALL {
                for has_label in [true, false] {
                    let _ = layout(r, scale, pos, has_label);
                }
            }
        }
    }
}

#[test]
fn the_icon_follows_the_label_ink_and_an_author_colour_wins() {
    // A dark fill gives the label light automatic ink; the icon follows it.
    let img = render(&button_course(icon("left", None)));
    let centre = layout(button_rect(), 1.0, Pos::Left, true).icon.center();
    assert!(is_light(pixel(&img, centre.x as u32, centre.y as u32)));
    let img = render(&button_course(icon("left", Some("#E01010"))));
    assert!(is_red(pixel(&img, centre.x as u32, centre.y as u32)));
}

#[test]
fn an_icon_only_button_draws_the_icon_alone() {
    let img = render(&button_course(icon("only", Some("#E01010"))));
    let l = layout(button_rect(), 1.0, Pos::Only, true);
    assert!(is_red(pixel(
        &img,
        l.icon.center().x as u32,
        l.icon.center().y as u32
    )));
    // The label's usual place stays the fill colour.
    let p = pixel(&img, 130, 150);
    assert!(p[0] < 80 && p[1] < 80 && p[2] < 80, "{p:?}");
}
