//! M100 s16b: slide content drawn in front of a video or web object
//! shows and receives clicks above it in the published web player too.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_playback::NullBackend;
use serde_json::json;

use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::media_driver::MediaDriver;
use crate::player_frame::PlayerFrame;
use crate::view::SlideView;

struct EmptyMedia;
impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn run_frame(
    ctx: &egui::Context,
    raw: egui::RawInput,
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    view: &mut SlideView,
    media: &mut MediaCache,
) -> (crate::FrameOutput, egui::FullOutput) {
    let mut out = None;
    let mut full = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                out = Some(frame.show(ui, player, view, Some((media, &EmptyMedia))));
            });
    });
    full.textures_delta.clear();
    (out.expect("frame output"), full)
}

fn raw_at(size: [f32; 2], time: f64, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size[0], size[1]),
        )),
        time: Some(time),
        events,
        ..Default::default()
    }
}

fn click_events(pos: egui::Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn course_from_value(v: serde_json::Value) -> Course {
    serde_json::from_value(v).expect("valid course json")
}

fn shape_has_text(shape: &egui::epaint::Shape, needle: &str) -> bool {
    match shape {
        egui::epaint::Shape::Text(text) => text.galley.text().contains(needle),
        egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| shape_has_text(s, needle)),
        _ => false,
    }
}

#[test]
fn m100_s16b_slide_occlusion_draw_order_rotation_effects_and_layers() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-occlusion",
        "title": "Occlusion",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    {
                        "id": "behind",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 150.0 }
                    },
                    {
                        "id": "vid1",
                        "kind": { "type": "video", "src": "a.mp4" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 500.0, "h": 300.0 }
                    },
                    {
                        "id": "vid2",
                        "kind": { "type": "video", "src": "b.mp4" },
                        "frame": { "x": 350.0, "y": 200.0, "w": 200.0, "h": 150.0 }
                    },
                    {
                        "id": "front_rot",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 150.0, "y": 150.0, "w": 100.0, "h": 60.0 },
                        "rotation": 35.0,
                        "shadow": { "blur": 12.0, "offset_x": 6.0, "offset_y": 6.0, "color": "#00000080" }
                    },
                    {
                        "id": "scroll",
                        "kind": { "type": "scroll_panel", "content_height": 600.0 },
                        "frame": { "x": 450.0, "y": 120.0, "w": 120.0, "h": 100.0 }
                    },
                    {
                        "id": "scroll_child",
                        "panel": "scroll",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 460.0, "y": 130.0, "w": 80.0, "h": 220.0 }
                    }
                ],
                "layers": [{
                    "id": "lay1",
                    "name": "L1",
                    "presentation": "standard",
                    "objects": [{
                        "id": "layer_badge",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 280.0, "y": 120.0, "w": 80.0, "h": 40.0 }
                    }]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "lay1" }
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    let t = view.last_transform().expect("transform");
    let occ1 = view.slide_overlay_occlusion("vid1").expect("vid1 occ");
    assert!(!occ1.covered_by_dialog);

    // `behind` is behind `vid1`, so it must NOT be in `vid1` cutouts.
    let behind_rect = t.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(100.0, 100.0),
        egui::vec2(200.0, 150.0),
    ));
    assert!(!occ1.cutouts.contains(&behind_rect));

    // `vid2` is above `vid1`, so `vid2` is in `vid1` cutouts, while `vid1` is NOT in `vid2` cutouts.
    let vid2_rect = t.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(350.0, 200.0),
        egui::vec2(200.0, 150.0),
    ));
    assert!(occ1.cutouts.iter().any(|r| r.intersects(vid2_rect)));
    let occ2 = view.slide_overlay_occlusion("vid2").expect("vid2 occ");
    assert!(
        !occ2
            .cutouts
            .contains(&t.to_screen_rect(egui::Rect::from_min_size(
                egui::pos2(100.0, 100.0),
                egui::vec2(500.0, 300.0),
            )))
    );

    // Rotated + shadowed `front_rot` expands beyond its unrotated 100x60 box.
    let unrot = t.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(150.0, 150.0),
        egui::vec2(100.0, 60.0),
    ));
    assert!(
        occ1.cutouts.iter().any(|r| r.intersects(unrot)
            && r.width() > unrot.width()
            && r.height() > unrot.height()),
        "rotated/shadowed object must expand cutout: {:?}",
        occ1.cutouts
    );

    // Clipped scrolling panel child must not extend below the panel's 100px height.
    let panel_screen = t.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(450.0, 120.0),
        egui::vec2(120.0, 100.0),
    ));
    let child_cutout = occ1
        .cutouts
        .iter()
        .find(|r| r.min.x >= panel_screen.min.x && r.max.x <= panel_screen.max.x)
        .expect("scroll child cutout");
    assert!(child_cutout.max.y <= panel_screen.max.y + 0.5);

    // Visible standard layer `lay1` badge above `vid1` is cut out.
    let badge_rect = t.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(280.0, 120.0),
        egui::vec2(80.0, 40.0),
    ));
    assert!(occ1.cutouts.iter().any(|r| r.intersects(badge_rect)));
}

#[test]
fn m100_s16b_markers_questions_drag_items_and_spotlight_above_video() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-mqs",
        "title": "MarkersAndQuestions",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "S1",
                    "objects": [
                        {
                            "id": "m1",
                            "kind": { "type": "marker", "title": "Info", "body": "Marker body text" },
                            "frame": { "x": 120.0, "y": 120.0, "w": 32.0, "h": 32.0 }
                        },
                        {
                            "id": "vid",
                            "kind": { "type": "video", "src": "a.mp4" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 600.0, "h": 360.0 }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "S2",
                    "objects": [
                        {
                            "id": "vid2",
                            "kind": { "type": "video", "src": "a.mp4" },
                            "frame": { "x": 50.0, "y": 50.0, "w": 700.0, "h": 420.0 }
                        }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "choices": [
                            { "id": "c1", "text": "Alpha", "correct": true },
                            { "id": "c2", "text": "Beta" }
                        ]
                    }
                },
                {
                    "id": "s3",
                    "title": "S3",
                    "objects": [
                        {
                            "id": "vid3",
                            "kind": { "type": "video", "src": "a.mp4" },
                            "frame": { "x": 50.0, "y": 50.0, "w": 700.0, "h": 420.0 }
                        }
                    ],
                    "layers": [{
                        "id": "spot_layer",
                        "name": "Spot",
                        "presentation": "standard",
                        "objects": [{
                            "id": "spot",
                            "kind": {
                                "type": "spotlight",
                                "targets": ["vid3"]
                            },
                            "frame": { "x": 0.0, "y": 0.0, "w": 960.0, "h": 540.0 }
                        }]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "spot_layer" }
                    }]
                }
            ]
        }]
    }));

    // Slide 1: open marker authored before video still cuts out its dot & card above video.
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::MarkerToggled {
        object: "m1".to_owned(),
    });
    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let occ1 = view.slide_overlay_occlusion("vid").expect("vid occ");
    assert!(
        occ1.cutouts.len() >= 2,
        "open marker dot and card should be separate cutouts: {:?}",
        occ1.cutouts
    );

    // Slide 2: question prompt + choice rows above video are cut out.
    player.handle(&Input::Next);
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.2, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let occ2 = view.slide_overlay_occlusion("vid2").expect("vid2 occ");
    assert!(
        occ2.cutouts.len() >= 3,
        "question prompt + choices should cut out video: {:?}",
        occ2.cutouts
    );

    // Slide 3: spotlight veil above video covers the full slide rect.
    player.handle(&Input::Next);
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.3, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let occ3 = view.slide_overlay_occlusion("vid3").expect("vid3 occ");
    let t3 = view.last_transform().expect("t3");
    assert!(occ3.cutouts.contains(&t3.slide_rect()));
}

#[test]
fn m100_s16b_dialog_layer_and_feedback_card_cover_video_with_still() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-dialog",
        "title": "DialogCover",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    {
                        "id": "vid_base",
                        "kind": { "type": "video", "src": "a.mp4", "autoplay": true },
                        "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 240.0 }
                    },
                    {
                        "id": "web_base",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                        "frame": { "x": 520.0, "y": 100.0, "w": 300.0, "h": 240.0 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Feedback",
                    "presentation": "dialog",
                    "pause_base_timeline": false,
                    "objects": [
                        {
                            "id": "card_bg",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                            "frame": { "x": 200.0, "y": 150.0, "w": 300.0, "h": 180.0 }
                        },
                        {
                            "id": "vid_on_dlg",
                            "kind": { "type": "video", "src": "b.mp4" },
                            "frame": { "x": 220.0, "y": 170.0, "w": 160.0, "h": 90.0 }
                        }
                    ]
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "web_base" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 16 });
    assert!(player.is_media_playing("vid_base"));
    player.handle(&Input::Click {
        object: "web_base".to_owned(),
    });

    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    let occ_base = view
        .slide_overlay_occlusion("vid_base")
        .expect("vid_base occ");
    assert!(occ_base.covered_by_dialog);
    let occ_web = view
        .slide_overlay_occlusion("web_base")
        .expect("web_base occ");
    assert!(occ_web.covered_by_dialog);
    let occ_dlg = view
        .slide_overlay_occlusion("vid_on_dlg")
        .expect("vid_on_dlg occ");
    assert!(!occ_dlg.covered_by_dialog);

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.layout_videos_with_cutouts(&player, &view, false, &[]);

    let clip = backend.last_video_clip("vid_base").expect("vid_base clip");
    assert_eq!(clip.rect, None);
    assert!(clip.needs_still);
    assert!(clip.covered_by_dialog);
}

#[test]
fn m100_s16b_uncovered_video_requests_no_still_capture() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-uncovered",
        "title": "Uncovered",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "a.mp4" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 240.0 }
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.layout_videos_with_cutouts(&player, &view, false, &[]);

    let clip = backend.last_video_clip("vid").expect("vid clip");
    assert!(clip.rect.is_some());
    assert!(clip.cutouts.is_empty());
    assert!(!clip.needs_still);
}

#[test]
fn m100_s16b_hit_testing_object_above_video_and_video_bar() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-hit",
        "title": "HitTest",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    {
                        "id": "vid",
                        "kind": { "type": "video", "src": "a.mp4", "controls": "always" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 240.0 }
                    },
                    {
                        "id": "top_btn",
                        "kind": { "type": "button", "label": "Click me" },
                        "frame": { "x": 100.0, "y": 290.0, "w": 140.0, "h": 60.0 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();

    // Prime transform & bar layout.
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let t = view.last_transform().expect("transform");

    // Click on `top_btn` overlapping the bottom-left play button of `vid`'s control bar.
    let btn_pos = t.to_screen_pos(egui::pos2(120.0, 320.0));
    let (out, _) = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.2, click_events(btn_pos)),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        out.inputs
            .iter()
            .any(|i| matches!(i, Input::Click { object } if object == "top_btn")),
        "expected Click for top_btn, got {:?}",
        out.inputs
    );
    assert!(
        !out.inputs
            .iter()
            .any(|i| matches!(i, Input::VideoPlayPause { .. } | Input::VideoSeek { .. })),
        "button above bar must not toggle/seek video: {:?}",
        out.inputs
    );

    // Clicking the uncovered portion of the video still toggles playback.
    let vid_pos = t.to_screen_pos(egui::pos2(350.0, 180.0));
    let (out2, _) = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.3, click_events(vid_pos)),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        out2.inputs
            .iter()
            .any(|i| matches!(i, Input::Click { object } if object == "vid")),
        "uncovered video should still receive click: {:?}",
        out2.inputs
    );
}

#[test]
fn m100_s16b_web_object_backing_uses_theme_background_on_web_player() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-web-bg",
        "title": "WebBacking",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "theme": {
            "background": "#123456"
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [{
                    "id": "web1",
                    "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                    "frame": { "x": 100.0, "y": 100.0, "w": 320.0, "h": 200.0 }
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();

    // Default (Preview / desktop): shows editor placeholder text.
    let mut view_preview = SlideView::new();
    let (_, full_preview) = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view_preview,
        &mut media,
    );
    assert!(
        full_preview
            .shapes
            .iter()
            .any(|cs| shape_has_text(&cs.shape, "example.com")),
        "default mode should keep editor web placeholder"
    );

    // Web player (`set_web_dom_overlays(true)`): paints clean theme background, no placeholder text.
    let mut view_web = SlideView::new();
    view_web.set_web_dom_overlays(true);
    let (_, full_web) = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.2, vec![]),
        &mut frame,
        &player,
        &mut view_web,
        &mut media,
    );
    assert!(
        !full_web
            .shapes
            .iter()
            .any(|cs| shape_has_text(&cs.shape, "example.com")),
        "web_dom_overlays mode must not paint placeholder text"
    );
    let has_theme_rect = full_web.shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => r.fill == egui::Color32::from_rgb(0x12, 0x34, 0x56),
        _ => false,
    });
    assert!(
        has_theme_rect,
        "expected theme background rect under web object"
    );
}
