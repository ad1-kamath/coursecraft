//! M100 s14a: work-area painting is opt-in, off-viewport items are culled,
//! and learner paths stay clipped to the slide.

use std::cell::Cell;
use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use serde_json::json;

use crate::compose::compose_authoring;
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::offscreen::{OffscreenRenderer, RgbaImage, render_ui};
use crate::paint::{Highlight, PaintClip, paint_with_clip};
use crate::view::SlideView;

const RED: [u8; 4] = [255, 0, 0, 255];

struct CountingSource {
    gets: Cell<usize>,
    frames: Cell<usize>,
}

impl CountingSource {
    fn new() -> Self {
        Self {
            gets: Cell::new(0),
            frames: Cell::new(0),
        }
    }
}

impl MediaSource for CountingSource {
    fn get(&self, _src: &str) -> MediaFetch {
        self.gets.set(self.gets.get() + 1);
        MediaFetch::Missing
    }

    fn video_frame(&self, _object: &str) -> Option<Arc<coursecraft_playback::VideoFrame>> {
        self.frames.set(self.frames.get() + 1);
        None
    }
}

struct NoMedia;

impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y as usize) * (img.width as usize) + x as usize) * 4;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

fn red_pixels(img: &RgbaImage) -> usize {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 80 && p[2] < 80)
        .count()
}

fn red_pixels_in(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut count = 0;
    for y in y0..y1.min(img.height) {
        for x in x0..x1.min(img.width) {
            if px(img, x, y) == RED {
                count += 1;
            }
        }
    }
    count
}

fn work_area_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-render",
            "title": "S14a render",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [
                        {
                            "id": "off",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                            "frame": { "x": -200, "y": 100, "w": 150, "h": 150 }
                        },
                        {
                            "id": "far-image",
                            "kind": { "type": "image", "src": "media/far.png" },
                            "frame": { "x": 5000, "y": 100, "w": 100, "h": 100 }
                        },
                        {
                            "id": "far-video",
                            "kind": { "type": "video", "src": "media/far.mp4" },
                            "frame": { "x": 6000, "y": 100, "w": 100, "h": 100 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn render_clip(course: &Course, clip: PaintClip, source: &dyn MediaSource) -> RgbaImage {
    let slide = course.slide("s1").expect("slide");
    let items = compose_authoring(course, slide, None);
    let mut cache = MediaCache::new();
    render_ui(
        2000,
        720,
        1.0,
        |_| {},
        |ctx| {
            ctx.root_ui(|ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(2000.0, 720.0));
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
                let t = SlideTransform::fit(rect, course.slide_size).expect("transform");
                paint_with_clip(
                    &painter,
                    &t,
                    &items,
                    Highlight::default(),
                    Some((&mut cache, source)),
                    Some(&course.theme),
                    None,
                    clip,
                );
            });
        },
    )
    .expect("offscreen render")
}

#[test]
fn m100_s14a_paint_clip_slide_vs_painter_and_viewport_culling() {
    let course = work_area_course();
    let source = CountingSource::new();
    let painter_img = render_clip(&course, PaintClip::Painter, &source);
    assert_eq!(source.gets.get(), 0, "off-viewport image must not fetch");
    assert_eq!(source.frames.get(), 0, "off-viewport video must not decode");

    // With the larger viewport, the fully off-slide red object is visible in
    // the work area (slide starts at x = 360 in a 2000 x 720 viewport).
    assert!(
        red_pixels_in(&painter_img, 150, 90, 320, 260) > 100,
        "PaintClip::Painter should draw the off-slide object in the viewport"
    );
    assert_eq!(
        red_pixels_in(&painter_img, 360, 0, 1640, 720),
        0,
        "the off-slide object must not paint over the slide"
    );

    let slide_img = render_clip(&course, PaintClip::Slide, &source);
    assert_eq!(
        red_pixels(&slide_img),
        0,
        "PaintClip::Slide must clip the fully off-slide object out completely"
    );
    assert_eq!(
        source.gets.get(),
        0,
        "Slide clip also culls off-viewport media"
    );
    assert_eq!(
        source.frames.get(),
        0,
        "Slide clip also culls off-viewport video"
    );
}

fn fly_in_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-fly",
            "title": "S14a fly-in",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "duration_ms": 3000,
                    "objects": [{
                        "id": "flyer",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": -200, "y": 100, "w": 100, "h": 100 },
                        "motion_paths": [{
                            "id": "p",
                            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 400.0, "y": 0.0 }],
                            "duration_ms": 1000,
                            "easing": "linear",
                            "relative": true
                        }]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "move_on_path", "object": "flyer", "path": "p" }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid fly-in course")
}

#[test]
fn m100_s14a_play_time_fly_in_clipped_at_start_and_visible_at_end() {
    let course = fly_in_course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut renderer = OffscreenRenderer::new();

    let start = renderer
        .render_player(&player, 1280, &[], &NoMedia, Some(0.0))
        .expect("start frame")
        .clone();
    assert_eq!(
        red_pixels(&start),
        0,
        "an object parked off the slide is clipped at t = 0"
    );

    player.handle(&Input::Tick { ms: 1000 });
    let end = renderer
        .render_player(&player, 1280, &[], &NoMedia, Some(1.0))
        .expect("end frame")
        .clone();
    assert_eq!(
        px(&end, 250, 150),
        RED,
        "the motion path brings the object onto the slide by t = duration"
    );
}

fn preview_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-preview",
            "title": "S14a preview",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [{
                        "id": "off",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": -100, "y": 200, "w": 100, "h": 100 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid preview course")
}

#[test]
fn m100_s14a_preview_slide_view_clips_and_ignores_off_slide_pointer() {
    let course = preview_course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 720.0));
    // Slide fits in 1600 x 720 at scale 1, x = 160..1440; the object sits at
    // screen x = 60..160 in the grey canvas around the slide.
    let off_screen = pos2(110.0, 250.0);
    let press = |pressed| Event::PointerButton {
        pos: off_screen,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut time = 0.0;
    let mut inputs = Vec::new();
    for events in [
        vec![Event::PointerMoved(off_screen)],
        vec![press(true)],
        vec![press(false)],
    ] {
        time += 0.1;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut next = Vec::new();
        let output = ctx.run_ui(raw, |ui| {
            next = view.show(ui, &player, None);
        });
        output.drop_without_applying_deltas();
        inputs.extend(next);
    }
    assert!(
        !inputs
            .iter()
            .any(|input| matches!(input, Input::Click { .. } | Input::HoverStart { .. })),
        "an off-slide object in Preview must not hover or click: {inputs:?}"
    );

    // Render the same larger view in Preview and check the grey area outside
    // the slide keeps the player ground instead of red object pixels.
    let mut view = SlideView::new();
    let img = render_ui(
        1600,
        720,
        1.0,
        |_| {},
        |ctx| {
            ctx.root_ui(|ui| {
                let _ = view.show(ui, &player, None);
            });
        },
    )
    .expect("preview render");
    assert_eq!(
        &px(&img, 110, 250)[..3],
        &[0x0E, 0x0E, 0x10],
        "outside the slide stays untouched player ground"
    );
    assert_eq!(
        red_pixels(&img),
        0,
        "Preview never shows off-slide objects outside the slide"
    );
}
