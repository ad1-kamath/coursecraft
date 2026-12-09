//! M41 task 6: the slide view applies the resolved slide cursor.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{CursorIcon, Event, Pos2, RawInput, Rect, vec2};

use crate::cursor::ResolvedCursor;
use crate::view::SlideView;

fn run_frame(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    x: f32,
    y: f32,
    time: f64,
) -> CursorIcon {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events: vec![Event::PointerMoved(egui::pos2(x, y))],
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        let _ = view.show(ui, player, None);
    });
    out.textures_delta.clear();
    out.platform_output.cursor_icon
}

fn course_with_cursor(cursor: serde_json::Value) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m41-cursor",
        "title": "M41 cursor",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1", "title": "Scene 1",
            "slides": [{
                "id": "s1", "title": "Slide 1",
                "cursor": cursor,
                "objects": [
                    { "id": "plain", "name": "Plain",
                      "frame": { "x": 100, "y": 100, "w": 200, "h": 100 },
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" } },
                    { "id": "btn", "name": "Go",
                      "frame": { "x": 400, "y": 100, "w": 200, "h": 60 },
                      "kind": { "type": "button", "label": "Go" } }
                ]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn builtin_slide_cursor_shows_over_plain_and_hand_over_button() {
    let course = course_with_cursor(serde_json::json!({ "type": "builtin", "kind": "crosshair" }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.1),
        CursorIcon::Crosshair
    );
    assert_eq!(
        view.last_resolved_cursor(),
        Some(&ResolvedCursor::Builtin(
            coursecraft_course::BuiltinCursor::Crosshair
        ))
    );
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.2),
        CursorIcon::PointingHand,
        "a clickable object keeps the hand"
    );
}

#[test]
fn hidden_slide_cursor_hides_even_over_a_button() {
    let course = course_with_cursor(serde_json::json!({ "type": "builtin", "kind": "none" }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.1),
        CursorIcon::None
    );
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.2),
        CursorIcon::None
    );
}

#[test]
fn picture_cursor_resolves_and_falls_back_without_media() {
    let course = course_with_cursor(serde_json::json!({
        "type": "picture", "src": "cursor.png", "hotspot_x": 3, "hotspot_y": 1
    }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    // No media source in this harness: the picture cannot load yet, so the
    // visible arrow stays (and the resolution still reports the picture).
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.1),
        CursorIcon::Default
    );
    assert_eq!(
        view.last_resolved_cursor(),
        Some(&ResolvedCursor::Picture {
            src: "cursor.png".into(),
            hotspot_x: 3,
            hotspot_y: 1,
        })
    );
    // Over the button the hand wins over the picture too.
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.2),
        CursorIcon::PointingHand
    );
}

struct CursorSource(std::collections::HashMap<String, Vec<u8>>);

impl crate::media::MediaSource for CursorSource {
    fn get(&self, src: &str) -> crate::media::MediaFetch {
        match self.0.get(src) {
            Some(bytes) => crate::media::MediaFetch::Ready(std::sync::Arc::from(bytes.as_slice())),
            None => crate::media::MediaFetch::Missing,
        }
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![210u8; (w as usize) * (h as usize) * 4];
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("png encodes")
}

fn run_frame_media(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    cache: &mut crate::media::MediaCache,
    source: &CursorSource,
    pos: Pos2,
    time: f64,
) -> (CursorIcon, Vec<egui::epaint::ClippedShape>) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events: vec![Event::PointerMoved(pos)],
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        let _ = view.show(ui, player, Some((cache, source)));
    });
    let icon = out.platform_output.cursor_icon;
    let shapes = std::mem::take(&mut out.shapes);
    out.textures_delta.clear();
    (icon, shapes)
}

/// The painted rect of the mesh using `texture_id`, if any (egui paints
/// images as textured meshes).
fn mesh_rect(shapes: &[egui::epaint::ClippedShape], texture_id: egui::TextureId) -> Option<Rect> {
    fn walk(shape: &egui::epaint::Shape, texture_id: egui::TextureId) -> Option<Rect> {
        match shape {
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, texture_id)),
            egui::epaint::Shape::Mesh(mesh) if mesh.texture_id == texture_id => {
                let mut min = egui::pos2(f32::INFINITY, f32::INFINITY);
                let mut max = egui::pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
                for vertex in &mesh.vertices {
                    min.x = min.x.min(vertex.pos.x);
                    min.y = min.y.min(vertex.pos.y);
                    max.x = max.x.max(vertex.pos.x);
                    max.y = max.y.max(vertex.pos.y);
                }
                (min.x.is_finite() && max.x.is_finite()).then_some(Rect::from_min_max(min, max))
            }
            _ => None,
        }
    }
    shapes.iter().find_map(|c| walk(&c.shape, texture_id))
}

#[test]
fn picture_cursor_keeps_its_natural_size_on_a_retina_display() {
    let course = course_with_cursor(serde_json::json!({
        "type": "picture", "src": "cursor.png", "hotspot_x": 8, "hotspot_y": 4
    }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(2.0);
    let mut view = SlideView::default();
    let mut cache = crate::media::MediaCache::new();
    let source = CursorSource(
        [("cursor.png".to_owned(), png(32, 32))]
            .into_iter()
            .collect(),
    );

    // First frame loads the texture; the second draws the cursor.
    let _ = run_frame_media(
        &ctx,
        &mut view,
        &player,
        &mut cache,
        &source,
        egui::pos2(200.0, 150.0),
        0.1,
    );
    let (icon, shapes) = run_frame_media(
        &ctx,
        &mut view,
        &player,
        &mut cache,
        &source,
        egui::pos2(200.0, 150.0),
        0.2,
    );
    assert_eq!(
        icon,
        CursorIcon::None,
        "the OS cursor hides for the picture"
    );
    let texture_id = cache.texture_id("cursor.png").expect("cursor texture");
    let rect = mesh_rect(&shapes, texture_id).expect("cursor picture painted");
    assert_eq!(
        rect.size(),
        vec2(32.0, 32.0),
        "a 32x32 picture draws at 32 points even at 2x"
    );
    assert_eq!(
        rect.min,
        egui::pos2(200.0 - 8.0, 150.0 - 4.0),
        "the hotspot sits at the pointer"
    );
}

#[test]
fn svg_cursor_uses_its_natural_size_not_the_raster_target() {
    let course = course_with_cursor(serde_json::json!({
        "type": "picture", "src": "cursor.svg", "hotspot_x": 16, "hotspot_y": 16
    }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();
    let mut cache = crate::media::MediaCache::new();
    let source = CursorSource(
        [(
            "cursor.svg".to_owned(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\"><rect width=\"32\" height=\"32\" fill=\"#336699\"/></svg>".to_vec(),
        )]
        .into_iter()
        .collect(),
    );

    let _ = run_frame_media(
        &ctx,
        &mut view,
        &player,
        &mut cache,
        &source,
        egui::pos2(200.0, 150.0),
        0.1,
    );
    let (icon, shapes) = run_frame_media(
        &ctx,
        &mut view,
        &player,
        &mut cache,
        &source,
        egui::pos2(200.0, 150.0),
        0.2,
    );
    assert_eq!(
        icon,
        CursorIcon::None,
        "the OS cursor hides for the picture"
    );
    let texture_id = cache.texture_id("cursor.svg").expect("cursor texture");
    let rect = mesh_rect(&shapes, texture_id).expect("cursor picture painted");
    assert_eq!(
        rect.size(),
        vec2(32.0, 32.0),
        "a 32x32 SVG draws at 32 points, not its rasterised target size"
    );
    assert_eq!(rect.min, egui::pos2(200.0 - 16.0, 150.0 - 16.0));
}

#[test]
fn hidden_cursor_stays_hidden_over_a_text_field() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m41-hidden-field",
        "title": "M41 hidden over a field",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "t", "value": "" }],
        "scenes": [{
            "id": "scene-1", "title": "Scene 1",
            "slides": [{
                "id": "s1", "title": "Slide 1",
                "cursor": { "type": "builtin", "kind": "none" },
                "objects": [{
                    "id": "input", "name": "Answer",
                    "frame": { "x": 100, "y": 100, "w": 300, "h": 40 },
                    "kind": { "type": "text_entry", "variable": "t", "placeholder": "Type" }
                }]
            }]
        }]
    }))
    .expect("valid course");
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    // Two frames: the second has the pointer resting over the field, where
    // its text box would otherwise show the I-beam.
    let _ = run_frame(&ctx, &mut view, &player, 200.0, 120.0, 0.1);
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 120.0, 0.2),
        CursorIcon::None,
        "Hidden wins over the text field's I-beam"
    );
}
