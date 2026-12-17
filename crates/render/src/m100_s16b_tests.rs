//! M100 s16b: slide content drawn in front of a video or web object
//! shows and receives clicks above it in the published web player too.

use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{NullBackend, VideoFrame};
use serde_json::json;

use crate::compose::{GroupAnim, Hit, compose};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::media_driver::MediaDriver;
use crate::player_frame::PlayerFrame;
use crate::view::{SlideView, compute_slide_overlay_occlusions};

struct EmptyMedia;
impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

struct StubVideoFrameMedia {
    object: String,
    frame: Arc<VideoFrame>,
}
impl MediaSource for StubVideoFrameMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }

    fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
        (object == self.object).then(|| Arc::clone(&self.frame))
    }
}

fn run_frame_with_source(
    ctx: &egui::Context,
    raw: egui::RawInput,
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    view: &mut SlideView,
    media: &mut MediaCache,
    source: &dyn MediaSource,
) -> (crate::FrameOutput, egui::FullOutput) {
    let mut out = None;
    let mut full = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                out = Some(frame.show(ui, player, view, Some((media, source))));
            });
    });
    full.textures_delta.clear();
    (out.expect("frame output"), full)
}

fn run_frame(
    ctx: &egui::Context,
    raw: egui::RawInput,
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    view: &mut SlideView,
    media: &mut MediaCache,
) -> (crate::FrameOutput, egui::FullOutput) {
    run_frame_with_source(ctx, raw, frame, player, view, media, &EmptyMedia)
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

fn rect_approx_eq(a: egui::Rect, b: egui::Rect, tol: f32) -> bool {
    (a.min.x - b.min.x).abs() <= tol
        && (a.min.y - b.min.y).abs() <= tol
        && (a.max.x - b.max.x).abs() <= tol
        && (a.max.y - b.max.y).abs() <= tol
}

fn flatten_shapes<'a>(shape: &'a egui::epaint::Shape, out: &mut Vec<&'a egui::epaint::Shape>) {
    match shape {
        egui::epaint::Shape::Vec(shapes) => {
            for s in shapes {
                flatten_shapes(s, out);
            }
        }
        other => out.push(other),
    }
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
        .find(|r| r.min.x > panel_screen.min.x + 1.0 && r.max.x < panel_screen.max.x - 1.0)
        .expect("scroll child cutout strictly inside panel");
    assert!(
        child_cutout.max.y <= panel_screen.max.y + 0.5,
        "scroll_child cutout must be clipped to panel bottom: child={child_cutout:?}, panel={panel_screen:?}"
    );
    for r in occ1
        .cutouts
        .iter()
        .filter(|r| r.min.x >= panel_screen.min.x - 0.5 && r.max.x <= panel_screen.max.x + 0.5)
    {
        assert!(
            r.max.y <= panel_screen.max.y + 0.5,
            "all panel cutouts must stay inside panel bottom: r={r:?}, panel={panel_screen:?}"
        );
    }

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
                },
                {
                    "id": "s4",
                    "title": "S4",
                    "objects": [
                        {
                            "id": "drag_item",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                            "frame": { "x": 20.0, "y": 120.0, "w": 60.0, "h": 60.0 },
                            "drag": { "targets": ["drop_target"] }
                        },
                        {
                            "id": "drop_target",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#669933" },
                            "frame": { "x": 300.0, "y": 150.0, "w": 120.0, "h": 100.0 }
                        },
                        {
                            "id": "vid4",
                            "kind": { "type": "video", "src": "a.mp4" },
                            "frame": { "x": 150.0, "y": 100.0, "w": 500.0, "h": 300.0 }
                        }
                    ]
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

    // Slide 4: actively lifted drag item + drop_outline above video are cut out from display.
    player.handle(&Input::Next);
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.4, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let occ4_idle = view.slide_overlay_occlusion("vid4").expect("vid4 idle occ");
    assert!(
        occ4_idle.cutouts.is_empty(),
        "before drag, objects authored behind vid4 must not cut it out: {:?}",
        occ4_idle.cutouts
    );
    let t4 = view.last_transform().expect("t4");
    let drag_start = t4.to_screen_pos(egui::pos2(50.0, 150.0));
    let drag_over = t4.to_screen_pos(egui::pos2(360.0, 200.0));
    // Press on drag_item.
    let _ = run_frame(
        &ctx,
        raw_at(
            [960.0, 540.0],
            0.5,
            vec![
                egui::Event::PointerMoved(drag_start),
                egui::Event::PointerButton {
                    pos: drag_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    // Drag over drop_target (which overlaps vid4) while holding primary button.
    let _ = run_frame(
        &ctx,
        raw_at(
            [960.0, 540.0],
            0.6,
            vec![egui::Event::PointerMoved(drag_over)],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let occ4_drag = view.slide_overlay_occlusion("vid4").expect("vid4 drag occ");
    let expected_lifted = t4.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(330.0, 170.0),
        egui::vec2(60.0, 60.0),
    ));
    let pad = (2.0 * t4.scale()).max(1.0);
    let expected_drop_outline = t4
        .to_screen_rect(egui::Rect::from_min_size(
            egui::pos2(300.0, 150.0),
            egui::vec2(120.0, 100.0),
        ))
        .expand(pad);
    assert!(
        occ4_drag
            .cutouts
            .iter()
            .any(|&r| rect_approx_eq(r, expected_lifted, 2.0)),
        "expected lifted drag item rect {expected_lifted:?} in cutouts {:?}",
        occ4_drag.cutouts
    );
    assert!(
        occ4_drag
            .cutouts
            .iter()
            .any(|&r| rect_approx_eq(r, expected_drop_outline, 2.0)),
        "expected drop_outline rect {expected_drop_outline:?} in cutouts {:?}",
        occ4_drag.cutouts
    );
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
                "layers": [
                    {
                        "id": "std_lay",
                        "name": "BackgroundLayer",
                        "presentation": "standard",
                        "hide_other_layers": false,
                        "objects": [{
                            "id": "vid_on_std",
                            "kind": { "type": "video", "src": "c.mp4", "autoplay": true },
                            "frame": { "x": 100.0, "y": 360.0, "w": 240.0, "h": 140.0 }
                        }]
                    },
                    {
                        "id": "dlg",
                        "name": "Feedback",
                        "presentation": "dialog",
                        "hide_other_layers": false,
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
                            },
                            {
                                "id": "close_dlg",
                                "kind": { "type": "button", "label": "Close" },
                                "frame": { "x": 400.0, "y": 280.0, "w": 80.0, "h": 36.0 }
                            }
                        ],
                        "triggers": [{
                            "when": { "event": "click", "object": "close_dlg" },
                            "action": { "action": "hide_layer", "layer": "dlg" }
                        }]
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "std_lay" }
                    },
                    {
                        "when": { "event": "click", "object": "web_base" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 16 });
    assert!(player.is_media_playing("vid_base"));
    assert!(player.is_media_playing("vid_on_std"));
    player.handle(&Input::Click {
        object: "web_base".to_owned(),
    });
    // Dialog layer pauses base timeline media per M97 runtime rules, while leaving
    // standard-layer media running behind the dialog scrim.
    assert!(!player.is_media_playing("vid_base"));
    assert!(player.is_media_playing("vid_on_std"));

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

    let assert_dialog_covered = |id: &str| {
        let occ = view.slide_overlay_occlusion(id).expect("dialog occ");
        assert!(occ.covered_by_dialog, "{id} should be covered_by_dialog");
        let clip = backend.last_video_clip(id).expect("dialog clip");
        assert_eq!(clip.rect, None);
        assert!(clip.needs_still && clip.covered_by_dialog);
    };
    assert!(
        view.slide_overlay_occlusion("web_base")
            .expect("web_base occ")
            .covered_by_dialog
    );
    assert!(
        !view
            .slide_overlay_occlusion("vid_on_dlg")
            .expect("vid_on_dlg occ")
            .covered_by_dialog
    );
    assert_dialog_covered("vid_base");
    assert_dialog_covered("vid_on_std");

    // Closing the dialog must restore videos and clear still capture in the same frame.
    player.handle(&Input::Click {
        object: "close_dlg".to_owned(),
    });
    assert!(player.is_media_playing("vid_base") && player.is_media_playing("vid_on_std"));
    let _ = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.2, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    driver.layout_videos_with_cutouts(&player, &view, false, &[]);

    let assert_restored = |id: &str| {
        let occ = view.slide_overlay_occlusion(id).expect("restored occ");
        assert!(!occ.covered_by_dialog && occ.cutouts.is_empty());
        let clip = backend.last_video_clip(id).expect("restored clip");
        assert!(clip.rect.is_some() && !clip.needs_still && !clip.covered_by_dialog);
    };
    assert!(
        !view
            .slide_overlay_occlusion("web_base")
            .expect("web_base occ after close")
            .covered_by_dialog
    );
    assert_restored("vid_base");
    assert_restored("vid_on_std");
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
                    },
                    {
                        "id": "vid_hover",
                        "kind": { "type": "video", "src": "b.mp4", "controls": "on_hover", "autoplay": true },
                        "frame": { "x": 540.0, "y": 100.0, "w": 360.0, "h": 240.0 }
                    },
                    {
                        "id": "hover_cover",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 540.0, "y": 100.0, "w": 180.0, "h": 240.0 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 16 });
    assert!(player.is_media_playing("vid_hover"));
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

    // Hovering `top_btn` above `vid`'s control bar emits HoverStart for `top_btn`.
    let btn_pos = t.to_screen_pos(egui::pos2(120.0, 320.0));
    let (out_hover, _) = run_frame(
        &ctx,
        raw_at(
            [960.0, 540.0],
            0.15,
            vec![egui::Event::PointerMoved(btn_pos)],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        out_hover
            .inputs
            .iter()
            .any(|i| matches!(i, Input::HoverStart { object } if object == "top_btn")),
        "expected HoverStart for top_btn, got {:?}",
        out_hover.inputs
    );

    // Click on `top_btn` overlapping the bottom-left play button of `vid`'s control bar.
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

    // Hovering an object covering an `on_hover` playing video must NOT reveal its bar.
    let cover_pos = t.to_screen_pos(egui::pos2(600.0, 200.0));
    let _ = run_frame(
        &ctx,
        raw_at(
            [960.0, 540.0],
            0.25,
            vec![egui::Event::PointerMoved(cover_pos)],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        !view
            .last_video_bars()
            .iter()
            .any(|b| b.object == "vid_hover"),
        "hovering object above on_hover video must not reveal its bar"
    );

    // Hovering the uncovered half of the `on_hover` playing video DOES reveal its bar.
    let uncovered_hover_pos = t.to_screen_pos(egui::pos2(820.0, 200.0));
    let _ = run_frame(
        &ctx,
        raw_at(
            [960.0, 540.0],
            0.28,
            vec![egui::Event::PointerMoved(uncovered_hover_pos)],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        view.last_video_bars()
            .iter()
            .any(|b| b.object == "vid_hover"),
        "hovering uncovered portion of on_hover video should reveal its bar"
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
                "background": "#EEFFEE",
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
    let t_web = view_web.last_transform().expect("web transform");
    let web1_screen = t_web.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(100.0, 100.0),
        egui::vec2(320.0, 200.0),
    ));
    let mut flat_web = Vec::new();
    for cs in &full_web.shapes {
        flatten_shapes(&cs.shape, &mut flat_web);
    }
    let has_theme_rect = flat_web.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.fill == egui::Color32::from_rgb(0x12, 0x34, 0x56)
                && rect_approx_eq(r.rect, web1_screen, 1.0)
        }
        _ => false,
    });
    assert!(
        has_theme_rect,
        "expected theme background rect matching web1 screen bounds {web1_screen:?}"
    );

    // When a thumbnail VideoFrame is provided for `web1`, web_dom_overlays paints an image mesh.
    let thumb_source = StubVideoFrameMedia {
        object: "web1".to_owned(),
        frame: Arc::new(VideoFrame {
            pts_ms: 0,
            width: 4,
            height: 4,
            rgba: vec![255; 4 * 4 * 4],
        }),
    };
    let (_, full_web_thumb) = run_frame_with_source(
        &ctx,
        raw_at([960.0, 540.0], 0.3, vec![]),
        &mut frame,
        &player,
        &mut view_web,
        &mut media,
        &thumb_source,
    );
    let mut flat_thumb = Vec::new();
    for cs in &full_web_thumb.shapes {
        flatten_shapes(&cs.shape, &mut flat_thumb);
    }
    assert!(
        !full_web_thumb
            .shapes
            .iter()
            .any(|cs| shape_has_text(&cs.shape, "example.com")),
        "web_dom_overlays thumbnail mode must not paint placeholder text"
    );
    let has_thumb_mesh = flat_thumb.iter().any(|shape| match shape {
        egui::Shape::Mesh(m) => {
            m.texture_id != egui::TextureId::Managed(0) && m.calc_bounds().intersects(web1_screen)
        }
        _ => false,
    });
    assert!(
        has_thumb_mesh,
        "expected image mesh for Visual::Web when MediaSource::video_frame supplies a thumbnail"
    );
    let has_fallback_rect = flat_thumb.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.fill == egui::Color32::from_rgb(0x12, 0x34, 0x56)
                && rect_approx_eq(r.rect, web1_screen, 1.0)
        }
        _ => false,
    });
    assert!(
        !has_fallback_rect,
        "thumbnail frame should replace the theme-background fallback fill"
    );
}

#[test]
fn m100_s16b_zero_scale_and_nan_opacity_produce_no_cutout_and_scroll_panel_marker_card_unclipped() {
    let t = SlideTransform::fit(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0)),
        coursecraft_course::Size { w: 960, h: 540 },
    )
    .expect("valid transform");
    let zero_course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-zero-scale",
        "title": "ZeroScale",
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
                        "kind": { "type": "video", "src": "a.mp4" },
                        "frame": { "x": 80.0, "y": 80.0, "w": 600.0, "h": 360.0 }
                    },
                    {
                        "id": "zero_scale",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 120.0, "y": 120.0, "w": 160.0, "h": 100.0 },
                        "shadow": { "blur": 14.0, "offset_x": 8.0, "offset_y": 8.0, "color": "#00000080" }
                    },
                    {
                        "id": "nan_opacity",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 120.0, "y": 120.0, "w": 160.0, "h": 100.0 },
                        "shadow": { "blur": 14.0, "offset_x": 8.0, "offset_y": 8.0, "color": "#00000080" }
                    },
                    {
                        "id": "zero_group_scale",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 120.0, "y": 120.0, "w": 160.0, "h": 100.0 },
                        "shadow": { "blur": 14.0, "offset_x": 8.0, "offset_y": 8.0, "color": "#00000080" }
                    },
                    {
                        "id": "nan_group_opacity",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 120.0, "y": 120.0, "w": 160.0, "h": 100.0 },
                        "shadow": { "blur": 14.0, "offset_x": 8.0, "offset_y": 8.0, "color": "#00000080" }
                    }
                ]
            }]
        }]
    }));
    let mut zplayer = Player::new(&zero_course).expect("valid player");
    zplayer.handle(&Input::Start);
    let mut items = compose(&zplayer);
    for item in &mut items {
        match &item.hit {
            Hit::Object(id) if id == "zero_scale" => {
                item.anim.scale = (0.0, 0.0);
            }
            Hit::Object(id) if id == "nan_opacity" => {
                item.opacity = f32::NAN;
            }
            Hit::Object(id) if id == "zero_group_scale" => {
                item.group_anim = Some(Arc::new(GroupAnim {
                    id: "g_zero".to_owned(),
                    frame: item.rect,
                    sample: coursecraft_logic::ObjectSample {
                        scale: (0.0, 1.0),
                        ..coursecraft_logic::ObjectSample::IDENTITY
                    },
                }));
            }
            Hit::Object(id) if id == "nan_group_opacity" => {
                item.group_anim = Some(Arc::new(GroupAnim {
                    id: "g_nan".to_owned(),
                    frame: item.rect,
                    sample: coursecraft_logic::ObjectSample {
                        opacity: f32::NAN,
                        ..coursecraft_logic::ObjectSample::IDENTITY
                    },
                }));
            }
            _ => {}
        }
    }
    let occ_map = compute_slide_overlay_occlusions(&t, &items, None);
    let occ = occ_map.get("vid").expect("vid occ");
    assert!(
        occ.cutouts.is_empty(),
        "zero-scale and NaN-opacity shadowed items must produce zero cutouts, got {:?}",
        occ.cutouts
    );

    // Open marker inside a scroll panel whose card extends outside the panel over a video.
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-scroll-marker",
        "title": "ScrollMarker",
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
                        "id": "vid_bg",
                        "kind": { "type": "video", "src": "a.mp4" },
                        "frame": { "x": 80.0, "y": 80.0, "w": 700.0, "h": 380.0 }
                    },
                    {
                        "id": "scroll",
                        "kind": { "type": "scroll_panel", "content_height": 400.0 },
                        "frame": { "x": 100.0, "y": 120.0, "w": 100.0, "h": 120.0 }
                    },
                    {
                        "id": "m_scroll",
                        "panel": "scroll",
                        "kind": {
                            "type": "marker",
                            "title": "Card title",
                            "body": "Marker card extending beyond the scroll panel",
                            "label_width": 300.0,
                            "label_side": "right"
                        },
                        "frame": { "x": 130.0, "y": 150.0, "w": 32.0, "h": 32.0 }
                    }
                ]
            }]
        }]
    }));
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::MarkerToggled {
        object: "m_scroll".to_owned(),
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
    let t_scroll = view.last_transform().expect("transform");
    let panel_screen = t_scroll.to_screen_rect(egui::Rect::from_min_size(
        egui::pos2(100.0, 120.0),
        egui::vec2(100.0, 120.0),
    ));
    let occ_bg = view.slide_overlay_occlusion("vid_bg").expect("vid_bg occ");
    let expected_card_width = 300.0 * t_scroll.scale();
    assert!(
        occ_bg.cutouts.iter().any(|r| {
            r.max.x > panel_screen.max.x + expected_card_width * 0.5
                && r.width() >= expected_card_width * 0.9
        }),
        "open marker card inside scroll panel must not be clipped to panel bounds: panel={panel_screen:?}, cutouts={:?}",
        occ_bg.cutouts
    );
}

#[test]
fn m100_s16b_animated_group_with_two_videos_paints_both_control_bars() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s16b-group-bars",
        "title": "GroupBars",
        "slide_size": { "w": 960, "h": 540 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 3000,
                "groups": [{
                    "id": "g1",
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" }
                }],
                "objects": [
                    {
                        "id": "vid_a",
                        "group": "g1",
                        "kind": { "type": "video", "src": "a.mp4", "controls": "always" },
                        "frame": { "x": 60.0, "y": 80.0, "w": 320.0, "h": 200.0 }
                    },
                    {
                        "id": "vid_b",
                        "group": "g1",
                        "kind": { "type": "video", "src": "b.mp4", "controls": "always" },
                        "frame": { "x": 440.0, "y": 80.0, "w": 320.0, "h": 200.0 }
                    },
                    {
                        "id": "front_cover",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF00AA" },
                        "frame": { "x": 60.0, "y": 230.0, "w": 700.0, "h": 80.0 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    // Mid-entrance so `group_anim` is active on both videos in `g1`.
    player.handle(&Input::Tick { ms: 500 });

    let mut view = SlideView::new();
    let mut frame = PlayerFrame::new();
    let mut media = MediaCache::new();
    let ctx = egui::Context::default();
    let (_, full) = run_frame(
        &ctx,
        raw_at([960.0, 540.0], 0.5, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    let bar_a = view
        .last_video_bars()
        .iter()
        .find(|b| b.object == "vid_a")
        .expect("vid_a bar")
        .clone();
    let bar_b = view
        .last_video_bars()
        .iter()
        .find(|b| b.object == "vid_b")
        .expect("vid_b bar")
        .clone();

    let mut flat = Vec::new();
    for cs in &full.shapes {
        flatten_shapes(&cs.shape, &mut flat);
    }
    let bar_a_idx = flat.iter().position(|shape| match shape {
        egui::Shape::Rect(r) => rect_approx_eq(r.rect, bar_a.layout.bar_rect, 1.5),
        _ => false,
    });
    let bar_b_idx = flat.iter().position(|shape| match shape {
        egui::Shape::Rect(r) => rect_approx_eq(r.rect, bar_b.layout.bar_rect, 1.5),
        _ => false,
    });
    let front_idx = flat.iter().position(|shape| match shape {
        egui::Shape::Rect(r) => r.fill == egui::Color32::from_rgb(0xFF, 0x00, 0xAA),
        egui::Shape::Path(p) => p.fill == egui::Color32::from_rgb(0xFF, 0x00, 0xAA),
        _ => false,
    });
    let (Some(idx_a), Some(idx_b), Some(idx_front)) = (bar_a_idx, bar_b_idx, front_idx) else {
        panic!(
            "expected both video bars and front_cover to paint: a={bar_a_idx:?}, b={bar_b_idx:?}, front={front_idx:?}"
        );
    };
    assert!(
        idx_front > idx_a && idx_front > idx_b,
        "front_cover ({idx_front}) must paint above both grouped video bars ({idx_a}, {idx_b})"
    );
}
