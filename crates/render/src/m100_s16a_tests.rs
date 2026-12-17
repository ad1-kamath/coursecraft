//! M100 s16a: everything the player itself draws stays on top of web videos
//! and web objects, and desktop/Preview canvas paints video behind overlays.

use coursecraft_course::{AnimEffect, Animation, Course, Direction, Easing, PlayerLayout};
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{NullBackend, VideoFrame};
use serde_json::json;

use crate::compose::Visual;
use crate::focus::{ChromeButton, FocusTarget, ring_border_rects};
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

fn run_player_frame(
    ctx: &egui::Context,
    raw: egui::RawInput,
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    view: &mut SlideView,
    media: &mut MediaCache,
) -> (crate::FrameOutput, egui::FullOutput) {
    run_player_frame_with_source(ctx, raw, frame, player, view, media, &EmptyMedia)
}

fn run_player_frame_with_source(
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

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn contains_rect(cutouts: &[egui::Rect], target: egui::Rect) -> bool {
    cutouts.iter().any(|r| {
        (r.min.x - target.min.x).abs() < 1.0
            && (r.min.y - target.min.y).abs() < 1.0
            && (r.max.x - target.max.x).abs() < 1.0
            && (r.max.y - target.max.y).abs() < 1.0
    })
}

fn shape_has_non_font_mesh(shape: &egui::epaint::Shape) -> bool {
    match shape {
        egui::epaint::Shape::Mesh(mesh) => mesh.texture_id != egui::TextureId::Managed(0),
        egui::epaint::Shape::Vec(shapes) => shapes.iter().any(shape_has_non_font_mesh),
        _ => false,
    }
}

fn shape_has_text(shape: &egui::epaint::Shape, needle: &str) -> bool {
    match shape {
        egui::epaint::Shape::Text(text) => text.galley.text().contains(needle),
        egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| shape_has_text(s, needle)),
        _ => false,
    }
}

fn simple_video_course(layout: PlayerLayout) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s16a-course",
        "title": "Video Course",
        "slide_size": { "w": 1280, "h": 720 },
        "quiz": { "passing_percent": 50 },
        "resources": [
            { "id": "res1", "title": "Guide", "target": { "kind": "url", "url": "https://example.com/guide" } }
        ],
        "glossary": [
            { "id": "g1", "term": "Overlay", "definition": "Layer above slide" }
        ],
        "player": {
            "layout": layout,
            "show_bar": true,
            "show_menu": true,
            "show_captions": true,
            "show_transcript": true,
            "show_speed": true,
            "show_fullscreen": true
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Video Slide",
                    "duration_ms": 5000,
                    "notes": "Slide transcript text",
                    "objects": [
                        {
                            "id": "vid1",
                            "kind": { "type": "video", "src": "v.mp4", "captions": "v.vtt" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 1280.0, "h": 720.0 }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Match Slide",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn_submit",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 1000.0, "y": 600.0, "w": 180.0, "h": 48.0 }
                        },
                        {
                            "id": "btn_review",
                            "kind": { "type": "button", "label": "Review" },
                            "frame": { "x": 1000.0, "y": 530.0, "w": 180.0, "h": 48.0 }
                        }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } },
                        { "when": { "event": "click", "object": "btn_review" }, "action": { "action": "review_quiz" } }
                    ],
                    "question": {
                        "kind": "matching",
                        "prompt": "Match",
                        "choices": [],
                        "pairs": [
                            { "id": "p1", "left": "Left 1", "right": "Right 1" },
                            { "id": "p2", "left": "Left 2", "right": "Right 2" }
                        ]
                    }
                },
                {
                    "id": "s3",
                    "title": "Overlays Slide",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "zoom_img",
                            "kind": { "type": "image", "src": "pic.png", "alt": "Photo", "zoomable": true },
                            "frame": { "x": 40.0, "y": 40.0, "w": 200.0, "h": 140.0 }
                        },
                        {
                            "id": "open_lb",
                            "kind": { "type": "button", "label": "Open Lightbox" },
                            "frame": { "x": 300.0, "y": 40.0, "w": 180.0, "h": 48.0 }
                        },
                        {
                            "id": "win_vid",
                            "kind": { "type": "video", "src": "win.mp4", "new_window": true },
                            "frame": { "x": 520.0, "y": 40.0, "w": 320.0, "h": 180.0 }
                        }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "open_lb" }, "action": { "action": "lightbox_slide", "slide": "s4" } }
                    ]
                },
                {
                    "id": "s4",
                    "title": "Lightbox Video",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "lb_vid",
                            "kind": { "type": "video", "src": "lb.mp4" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 1280.0, "h": 720.0 }
                        }
                    ]
                },
                {
                    "id": "s5",
                    "title": "Hotspot Slide",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "hs_img",
                            "kind": { "type": "image", "src": "diagram.png", "alt": "Diagram" },
                            "frame": { "x": 100.0, "y": 80.0, "w": 500.0, "h": 360.0 }
                        }
                    ],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "Select region",
                        "choices": [],
                        "hotspot_image": "hs_img",
                        "markers": 1,
                        "regions": [
                            { "id": "r1", "shape": "rect", "x": 120.0, "y": 100.0, "w": 120.0, "h": 100.0, "correct": true, "label": "Region Alpha" },
                            { "id": "r2", "shape": "rect", "x": 300.0, "y": 100.0, "w": 120.0, "h": 100.0, "correct": false, "label": "Region Beta" }
                        ]
                    }
                }
            ]
        }]
    }))
    .expect("valid course")
}

#[test]
fn m100_s16a_player_frame_audit_all_overlays() {
    let ctx = egui::Context::default();
    crate::font::install_fonts(&ctx);
    ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);

    let course = simple_video_course(PlayerLayout::Classic);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut media = MediaCache::new();
    let mut frame = PlayerFrame::new();
    frame.can_speed = true;
    frame.can_fullscreen = true;
    frame.can_restart = true;
    frame.notice = Some("Tracking is off".to_owned());

    audit_strip_tooltips_and_menus(&ctx, &player, &mut frame, &mut view, &mut media);
    audit_auto_hide_and_full_overlays(&ctx, &player, &mut frame, &mut view, &mut media);
    audit_sidebar_and_focus_rings(&ctx, &player, &mut media);
    audit_questions_modals_and_hotspot(&ctx, &mut player, &mut frame, &mut view, &mut media);
}

fn audit_strip_tooltips_and_menus(
    ctx: &egui::Context,
    player: &Player<'_>,
    frame: &mut PlayerFrame,
    view: &mut SlideView,
    media: &mut MediaCache,
) {
    // 1. Reserved strip + LMS notice + canvas captions + volume slider on wide viewport
    frame.captions_on = true;
    frame.set_caption_frame(Some(crate::media_driver::CaptionFrame {
        object: "aud1".to_owned(),
        text: "Caption line".to_owned(),
        kind: coursecraft_playback::MediaKind::Audio,
        rect: None,
        dom: false,
    }));
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(!frame.overlays().hide_all);
    let strip = frame.strip_rect().expect("strip rect");
    let notice = frame.notice_rect().expect("notice rect");
    assert!(contains_rect(&frame.overlays().cutouts, strip));
    assert!(contains_rect(&frame.overlays().cutouts, notice));
    assert!(
        frame.chrome_visibility().volume_slider && frame.chrome_visibility().volume,
        "wide strip must include volume slider and mute button"
    );
    assert!(
        frame.chrome_rect(&ChromeButton::Volume).is_some(),
        "volume slider rect must exist on wide viewport"
    );
    // Caption box sits between notice and strip inside cutouts
    assert!(
        frame
            .overlays()
            .cutouts
            .iter()
            .any(|r| r.min.y > notice.max.y && r.max.y < strip.min.y),
        "canvas caption box must be in cutouts: {:?}",
        frame.overlays().cutouts
    );

    // 1b. Collapsed narrow strip (mute only, no volume slider) still reports strip cutout
    let narrow_ctx = egui::Context::default();
    crate::font::install_fonts(&narrow_ctx);
    let mut narrow_frame = PlayerFrame::new();
    let mut narrow_view = SlideView::new();
    let _ = run_player_frame(
        &narrow_ctx,
        raw_at([380.0, 640.0], 0.1, vec![]),
        &mut narrow_frame,
        player,
        &mut narrow_view,
        media,
    );
    assert!(
        narrow_frame.chrome_visibility().volume && !narrow_frame.chrome_visibility().volume_slider,
        "narrow strip must collapse volume slider while keeping mute button"
    );
    let narrow_strip = narrow_frame.strip_rect().expect("narrow strip rect");
    assert!(contains_rect(
        &narrow_frame.overlays().cutouts,
        narrow_strip
    ));

    // 2. Strip button tooltip AND seek bar tooltip (tooltip_delay = 0.0)
    let play_rect = frame
        .chrome_rect(&ChromeButton::PlayPause)
        .expect("play button rect");
    let seek_rect = frame
        .chrome_rect(&ChromeButton::Seek)
        .expect("seek bar rect");
    let base_cutouts = frame.overlays().cutouts.len();
    for (idx, (label, target)) in [("play", play_rect), ("seek", seek_rect)]
        .into_iter()
        .enumerate()
    {
        let t0 = 0.2 + idx as f64 * 0.3;
        let _ = run_player_frame(
            ctx,
            raw_at(
                [1280.0, 720.0],
                t0,
                vec![egui::Event::PointerMoved(target.center())],
            ),
            frame,
            player,
            view,
            media,
        );
        let _ = run_player_frame(
            ctx,
            raw_at(
                [1280.0, 720.0],
                t0 + 0.1,
                vec![egui::Event::PointerMoved(target.center())],
            ),
            frame,
            player,
            view,
            media,
        );
        assert!(
            frame.overlays().cutouts.len() > base_cutouts,
            "{label} tooltip must add a cutout: {:?}",
            frame.overlays().cutouts
        );
    }
    // Move pointer off the strip to clear tooltip
    let _ = run_player_frame(
        ctx,
        raw_at(
            [1280.0, 720.0],
            0.9,
            vec![egui::Event::PointerMoved(egui::pos2(640.0, 360.0))],
        ),
        frame,
        player,
        view,
        media,
    );

    // 3. Speed list opens on exact click frame AND is removed on close
    let speed_btn = frame
        .chrome_rect(&ChromeButton::Speed)
        .expect("speed button");
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 1.0, click_events(speed_btn.center())),
        frame,
        player,
        view,
        media,
    );
    let speed_probe = egui::pos2(speed_btn.center().x, speed_btn.top() - 20.0);
    assert!(
        frame
            .overlays()
            .cutouts
            .iter()
            .any(|r| r.contains(speed_probe)),
        "speed popup must appear in cutouts on exact click frame: {:?}",
        frame.overlays().cutouts
    );
    // Close speed list and verify popup cutout is removed
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 1.1, click_events(speed_btn.center())),
        frame,
        player,
        view,
        media,
    );
    assert!(
        !frame
            .overlays()
            .cutouts
            .iter()
            .any(|r| r.contains(speed_probe)),
        "speed popup cutout must be removed when closed: {:?}",
        frame.overlays().cutouts
    );

    // 4. Caption style (Aa) menu rect appears on open AND is removed on close
    let aa_btn = frame
        .chrome_rect(&ChromeButton::CaptionStyle)
        .expect("Aa button");
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 1.2, click_events(aa_btn.center())),
        frame,
        player,
        view,
        media,
    );
    let aa_view = frame
        .caption_menu_view()
        .expect("caption menu view must be open")
        .clone();
    assert!(
        contains_rect(&frame.overlays().cutouts, aa_view.rect),
        "Aa menu rect {:?} must appear in cutouts: {:?}",
        aa_view.rect,
        frame.overlays().cutouts
    );
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 1.3, click_events(aa_btn.center())),
        frame,
        player,
        view,
        media,
    );
    assert!(frame.caption_menu_view().is_none());
    assert!(
        !contains_rect(&frame.overlays().cutouts, aa_view.rect),
        "Aa menu rect must be removed from cutouts when closed: {:?}",
        frame.overlays().cutouts
    );
}

fn audit_auto_hide_and_full_overlays(
    ctx: &egui::Context,
    player: &Player<'_>,
    frame: &mut PlayerFrame,
    view: &mut SlideView,
    media: &mut MediaCache,
) {
    // 5. Auto-hiding overlay_strip: visible -> fading (0.01 < opacity < 1.0, no rect jitter) -> hidden
    let auto_ctx = egui::Context::default();
    crate::font::install_fonts(&auto_ctx);
    let mut auto_frame = PlayerFrame::new();
    auto_frame.overlay_strip = true;
    let mut auto_view = SlideView::new();
    // Initial activity shows strip at opacity 1.0
    let _ = run_player_frame(
        &auto_ctx,
        raw_at(
            [1280.0, 720.0],
            1.0,
            vec![egui::Event::PointerMoved(egui::pos2(640.0, 200.0))],
        ),
        &mut auto_frame,
        player,
        &mut auto_view,
        media,
    );
    let full_overlay_strip = auto_frame.strip_rect().expect("overlay strip visible");
    assert!(contains_rect(
        &auto_frame.overlays().cutouts,
        full_overlay_strip
    ));
    // Advance just under AUTO_HIDE_SECONDS (2.5 s) so dt on the next frame is 0.09 s (half of FADE_SECONDS 0.18 s)
    let _ = run_player_frame(
        &auto_ctx,
        raw_at([1280.0, 720.0], 3.49, vec![]),
        &mut auto_frame,
        player,
        &mut auto_view,
        media,
    );
    let _ = run_player_frame(
        &auto_ctx,
        raw_at([1280.0, 720.0], 3.58, vec![]),
        &mut auto_frame,
        player,
        &mut auto_view,
        media,
    );
    let fading_strip = auto_frame
        .strip_rect()
        .expect("fading overlay strip must still be reported");
    assert_eq!(
        fading_strip, full_overlay_strip,
        "fading overlay strip rect must not jitter"
    );
    assert!(
        contains_rect(&auto_frame.overlays().cutouts, fading_strip),
        "fading overlay strip must remain in cutouts"
    );
    // Two more 0.09 s frames finish the fade to opacity 0 naturally (confirming 3.58 was mid-fade)
    for t in [3.67, 3.76] {
        let _ = run_player_frame(
            &auto_ctx,
            raw_at([1280.0, 720.0], t, vec![]),
            &mut auto_frame,
            player,
            &mut auto_view,
            media,
        );
    }
    assert!(
        auto_frame.strip_rect().is_none(),
        "overlay strip must finish fading out to hidden"
    );
    assert!(!contains_rect(
        &auto_frame.overlays().cutouts,
        full_overlay_strip
    ));
    // Also verify explicit hide_strip()
    auto_frame.hide_strip();
    let _ = run_player_frame(
        &auto_ctx,
        raw_at([1280.0, 720.0], 10.0, vec![]),
        &mut auto_frame,
        player,
        &mut auto_view,
        media,
    );
    assert!(!contains_rect(
        &auto_frame.overlays().cutouts,
        full_overlay_strip
    ));

    // 6. Start gate & End card set hide_all = true
    frame.awaiting_start = true;
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 10.1, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(frame.overlays().hide_all);
    frame.awaiting_start = false;

    frame.ended = true;
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 10.2, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(frame.overlays().hide_all);
    frame.ended = false;

    // 7. Outline drawer open + closing (drawer_open == false while drawer_progress > 0.01)
    frame.open_drawer();
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 10.3, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(frame.overlays().hide_all);
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 10.35, vec![key_event(egui::Key::Escape)]),
        frame,
        player,
        view,
        media,
    );
    assert!(!frame.drawer_open());
    assert!(
        frame.overlays().hide_all,
        "closing drawer must keep hide_all true"
    );
    // Let drawer finish closing across several animation frames
    for step in 1..=10 {
        let _ = run_player_frame(
            ctx,
            raw_at([1280.0, 720.0], 10.35 + step as f64 * 0.05, vec![]),
            frame,
            player,
            view,
            media,
        );
    }
    assert!(!frame.overlays().hide_all);
}

fn audit_sidebar_and_focus_rings(ctx: &egui::Context, player: &Player<'_>, media: &mut MediaCache) {
    // 8. Docked sidebar
    let sidebar_course = simple_video_course(PlayerLayout::Sidebar);
    let mut sb_player = Player::new(&sidebar_course).expect("player");
    sb_player.handle(&Input::Start);
    let mut sb_frame = PlayerFrame::new();
    let mut sb_view = SlideView::new();
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 12.1, vec![]),
        &mut sb_frame,
        &sb_player,
        &mut sb_view,
        media,
    );
    assert!(!sb_frame.overlays().hide_all);
    assert!(
        sb_frame
            .overlays()
            .cutouts
            .iter()
            .any(|r| r.width() >= 200.0 && r.height() >= 600.0),
        "docked sidebar must be in cutouts"
    );

    // 9. Keyboard focus ring on inline video via PlayerFrame (4 hollow border strips, interior uncovered)
    //    plus hostile-input check on ring_border_rects
    assert_eq!(
        ring_border_rects(egui::Rect::NOTHING, f32::NAN, f32::INFINITY),
        [egui::Rect::NOTHING; 4]
    );
    assert_eq!(
        ring_border_rects(
            egui::Rect::from_min_max(egui::pos2(f32::NAN, 0.0), egui::pos2(100.0, 100.0)),
            2.0,
            4.0
        ),
        [egui::Rect::NOTHING; 4]
    );
    let focus_ctx = egui::Context::default();
    crate::font::install_fonts(&focus_ctx);
    let mut focus_frame = PlayerFrame::new();
    let mut focus_view = SlideView::new();
    let _ = run_player_frame(
        &focus_ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut focus_frame,
        player,
        &mut focus_view,
        media,
    );
    // Press Tab to reveal keyboard focus on vid1
    let _ = run_player_frame(
        &focus_ctx,
        raw_at([1280.0, 720.0], 0.2, vec![key_event(egui::Key::Tab)]),
        &mut focus_frame,
        player,
        &mut focus_view,
        media,
    );
    assert!(focus_frame.focus().keyboard_mode());
    assert_eq!(
        focus_frame.focus().focused(),
        Some(&FocusTarget::Object("vid1".to_owned()))
    );
    let ring_strips = focus_frame.focus().ring_cutout_rects();
    assert_eq!(
        ring_strips.len(),
        4,
        "video focus ring must emit 4 border strips, got {ring_strips:?}"
    );
    let slide_center = focus_view
        .last_transform()
        .expect("transform")
        .slide_rect()
        .center();
    for &strip_r in ring_strips {
        assert!(
            contains_rect(&focus_frame.overlays().cutouts, strip_r),
            "focus ring border strip {strip_r:?} must be in cutouts"
        );
        assert!(
            !strip_r.contains(slide_center),
            "focus ring strip {strip_r:?} must leave video interior uncovered"
        );
    }
}

fn audit_questions_modals_and_hotspot(
    ctx: &egui::Context,
    player: &mut Player<'_>,
    frame: &mut PlayerFrame,
    view: &mut SlideView,
    media: &mut MediaCache,
) {
    // 10. Matching ComboBox popup (open + close), answerRequired notice, and review banner on slide 2
    player.handle(&Input::Next);
    frame.notice = None;
    frame.captions_on = false;
    frame.set_caption_frame(None);
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.0, vec![]),
        frame,
        player,
        view,
        media,
    );
    let t = view.last_transform().expect("transform on slide 2");
    let row_rect = view
        .last_items()
        .iter()
        .find_map(|it| {
            matches!(it.visual, Visual::MatchRow { .. }).then(|| t.to_screen_rect(it.rect))
        })
        .expect("match row item");
    let scale = t.scale();
    let combo_w = (row_rect.width() * 0.46).max(1.0);
    let combo_click = egui::pos2(
        row_rect.max.x - combo_w * 0.5 - 8.0 * scale,
        row_rect.center().y,
    );
    let before_combo = frame.overlays().cutouts.len();
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.1, click_events(combo_click)),
        frame,
        player,
        view,
        media,
    );
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.2, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(
        frame.overlays().cutouts.len() > before_combo,
        "opened Matching ComboBox popup must appear in cutouts: {:?}",
        frame.overlays().cutouts
    );
    // Close ComboBox via Escape and confirm its cutout disappears
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.3, vec![key_event(egui::Key::Escape)]),
        frame,
        player,
        view,
        media,
    );
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.4, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert_eq!(
        frame.overlays().cutouts.len(),
        before_combo,
        "closed Matching ComboBox popup must disappear from cutouts: {:?}",
        frame.overlays().cutouts
    );

    // Trigger answerRequired by clicking Submit with nothing answered
    player.handle(&Input::Click {
        object: "btn_submit".to_owned(),
    });
    assert!(player.answer_required());
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.5, vec![]),
        frame,
        player,
        view,
        media,
    );
    let ar_rect = frame
        .answer_required_rect()
        .expect("answer_required_rect must be Some after empty submit");
    assert!(
        contains_rect(&frame.overlays().cutouts, ar_rect),
        "answerRequired notice must be in cutouts"
    );

    // Answer and enter review mode -> review banner must be in cutouts
    player.handle(&Input::MatchSelected {
        left: "p1".to_owned(),
        right: Some("p1".to_owned()),
    });
    player.handle(&Input::MatchSelected {
        left: "p2".to_owned(),
        right: Some("p2".to_owned()),
    });
    player.handle(&Input::Click {
        object: "btn_submit".to_owned(),
    });
    player.handle(&Input::Click {
        object: "btn_review".to_owned(),
    });
    assert!(player.is_reviewing());
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 13.6, vec![]),
        frame,
        player,
        view,
        media,
    );
    let rev_rect = frame
        .review_rect()
        .expect("review banner rect must be Some while reviewing");
    assert!(
        contains_rect(&frame.overlays().cutouts, rev_rect),
        "review banner must be in cutouts"
    );
    player.handle(&Input::ExitReview);

    // 11. Slide 3: Lightbox close button, Zoomed picture (hide_all = true), Video window close button
    player.handle(&Input::GoTo {
        slide: "s3".to_owned(),
    });
    // 11a. Lightbox close button
    player.handle(&Input::Click {
        object: "open_lb".to_owned(),
    });
    assert!(player.lightbox_open());
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 14.0, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(!frame.overlays().hide_all);
    let lb_close = frame
        .lightbox_close_rect()
        .expect("lightbox close button rect");
    assert!(
        contains_rect(&frame.overlays().cutouts, lb_close),
        "lightbox close button must be in cutouts"
    );
    player.handle(&Input::CloseLightbox);

    // 11b. Zoomed picture sets hide_all = true
    player.handle(&Input::Click {
        object: "zoom_img".to_owned(),
    });
    assert_eq!(player.zoomed_object(), Some("zoom_img"));
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 14.1, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(
        frame.overlays().hide_all,
        "zoomed picture must set hide_all = true"
    );
    player.handle(&Input::CloseZoom);

    // 11c. Video window close button appears in cutouts
    player.handle(&Input::Click {
        object: "win_vid".to_owned(),
    });
    assert_eq!(player.video_window_object(), Some("win_vid"));
    let _ = run_player_frame(
        ctx,
        raw_at([1280.0, 720.0], 14.2, vec![]),
        frame,
        player,
        view,
        media,
    );
    assert!(!frame.overlays().hide_all);
    let vw_close = frame
        .video_window_close_rect()
        .expect("video window close button rect");
    assert!(
        contains_rect(&frame.overlays().cutouts, vw_close),
        "video window close button must be in cutouts"
    );
    player.handle(&Input::CloseVideoWindow);

    // 12. HotspotChoice caption pill via PlayerFrame keyboard focus
    player.handle(&Input::GoTo {
        slide: "s5".to_owned(),
    });
    let hs_ctx = egui::Context::default();
    crate::font::install_fonts(&hs_ctx);
    let mut hs_frame = PlayerFrame::new();
    let mut hs_view = SlideView::new();
    let _ = run_player_frame(
        &hs_ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut hs_frame,
        player,
        &mut hs_view,
        media,
    );
    let _ = run_player_frame(
        &hs_ctx,
        raw_at([1280.0, 720.0], 0.2, vec![key_event(egui::Key::Tab)]),
        &mut hs_frame,
        player,
        &mut hs_view,
        media,
    );
    assert!(
        matches!(
            hs_frame.focus().focused(),
            Some(FocusTarget::HotspotChoice(_))
        ),
        "expected HotspotChoice focus, got {:?}",
        hs_frame.focus().focused()
    );
    let hs_ring_cutouts = hs_frame.focus().ring_cutout_rects();
    assert!(
        hs_ring_cutouts.len() >= 5,
        "HotspotChoice must emit 4 ring strips plus caption pill, got {hs_ring_cutouts:?}"
    );
    let pill = *hs_ring_cutouts.last().expect("caption pill rect");
    assert!(
        contains_rect(&hs_frame.overlays().cutouts, pill),
        "HotspotChoice caption pill must appear in frame overlays cutouts"
    );
}

#[test]
fn m100_s16a_popup_click_over_video_never_toggles_video() {
    let ctx = egui::Context::default();
    crate::font::install_fonts(&ctx);
    let course = simple_video_course(PlayerLayout::Classic);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut media = MediaCache::new();
    let mut frame = PlayerFrame::new();
    frame.can_speed = true;

    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let speed_btn = frame
        .chrome_rect(&ChromeButton::Speed)
        .expect("speed button");
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.2, click_events(speed_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    // Speed popup sits above the full-slide video just above speed_btn
    let popup_row_pos = egui::pos2(speed_btn.center().x, speed_btn.top() - 28.0);
    let (out, _) = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.3, click_events(popup_row_pos)),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(
        out.inputs
            .iter()
            .any(|i| matches!(i, Input::SetSpeed { .. })),
        "expected SetSpeed from speed popup, got {:?}",
        out.inputs
    );
    assert!(
        !out.inputs.iter().any(|i| matches!(i, Input::Click { .. })),
        "speed popup click must not leak Input::Click to video: {:?}",
        out.inputs
    );
}

#[test]
fn m100_s16a_media_driver_passes_cutouts_and_hides_on_full_overlay() {
    let ctx = egui::Context::default();
    crate::font::install_fonts(&ctx);
    let mut course = simple_video_course(PlayerLayout::Classic);
    // Give inline vid1 a 1000 ms linear wipe-from-left entrance so item.clip is active at t=500ms
    course.scenes[0].slides[0].objects[0].entrance = Some(Animation {
        effect: AnimEffect::with_from("wipe", Direction::Left),
        duration_ms: 1000,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut media = MediaCache::new();
    let mut frame = PlayerFrame::new();

    // 1. Inline video mid-wipe animation (500ms of 1000ms -> ~50% width visible_clip)
    player.handle(&Input::Tick { ms: 500 });
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let slide_rect = view.last_transform().expect("transform").slide_rect();
    assert!(
        view.last_items().iter().any(|i| i.clip.is_some()),
        "precondition: wipe animation must produce item.clip at 500ms"
    );

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    let cutouts = [[10.0, 680.0, 1260.0, 40.0]];
    driver.layout_videos_with_cutouts(&player, &view, false, &cutouts);

    let recorded = backend.last_video_clip("vid1").expect("recorded clip");
    assert!(recorded.rect.is_some());
    let vis = recorded.visible_clip.expect("visible_clip");
    assert!(
        vis[2] > slide_rect.width() * 0.4 && vis[2] < slide_rect.width() * 0.6,
        "mid-wipe visible_clip width {} should be ~half of slide width {}",
        vis[2],
        slide_rect.width()
    );
    assert_eq!(recorded.cutouts, cutouts);
    assert_eq!(recorded.caption_cutouts, cutouts);

    // Full overlay hides video
    driver.layout_videos_with_cutouts(&player, &view, true, &cutouts);
    let hidden = backend.last_video_clip("vid1").expect("hidden clip");
    assert_eq!(hidden.rect, None);

    // 2. Lightbox video forwards lightbox close button cutout and lightbox transform
    player.handle(&Input::GoTo {
        slide: "s3".to_owned(),
    });
    player.handle(&Input::Click {
        object: "open_lb".to_owned(),
    });
    assert!(player.lightbox_open());
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.2, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let lb_close = frame.lightbox_close_rect().expect("lightbox close rect");
    let lb_cutouts: Vec<[f32; 4]> = frame
        .overlays()
        .cutouts
        .iter()
        .map(|r| [r.min.x, r.min.y, r.width(), r.height()])
        .collect();
    driver.layout_videos_with_cutouts(&player, &view, false, &lb_cutouts);
    let lb_rec = backend
        .last_video_clip("lb_vid")
        .expect("lightbox video clip");
    assert!(lb_rec.rect.is_some());
    assert!(lb_rec.visible_clip.is_some());
    let lb_close_arr = [
        lb_close.min.x,
        lb_close.min.y,
        lb_close.width(),
        lb_close.height(),
    ];
    assert!(
        lb_rec.cutouts.contains(&lb_close_arr),
        "lightbox video must receive lightbox close cutout"
    );
    player.handle(&Input::CloseLightbox);

    // 3. Video window forwards video window close button cutout
    player.handle(&Input::Click {
        object: "win_vid".to_owned(),
    });
    assert_eq!(player.video_window_object(), Some("win_vid"));
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.3, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    let vw_close = frame
        .video_window_close_rect()
        .expect("video window close rect");
    let vw_cutouts: Vec<[f32; 4]> = frame
        .overlays()
        .cutouts
        .iter()
        .map(|r| [r.min.x, r.min.y, r.width(), r.height()])
        .collect();
    driver.layout_videos_with_cutouts(&player, &view, false, &vw_cutouts);
    let vw_rec = backend
        .last_video_clip("win_vid")
        .expect("video window clip");
    assert!(vw_rec.rect.is_some());
    assert!(vw_rec.visible_clip.is_some());
    let vw_close_arr = [
        vw_close.min.x,
        vw_close.min.y,
        vw_close.width(),
        vw_close.height(),
    ];
    assert!(
        vw_rec.cutouts.contains(&vw_close_arr),
        "video window must receive close button cutout"
    );
}

#[test]
fn m100_s16a_desktop_canvas_paints_video_behind_player_overlays() {
    let ctx = egui::Context::default();
    crate::font::install_fonts(&ctx);
    let course = simple_video_course(PlayerLayout::Classic);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut media = MediaCache::new();
    let mut frame = PlayerFrame::new();
    frame.can_speed = true;
    frame.notice = Some("Desktop notice".to_owned());
    frame.captions_on = true;
    frame.set_caption_frame(Some(crate::media_driver::CaptionFrame {
        object: "vid1".to_owned(),
        text: "Desktop caption".to_owned(),
        kind: coursecraft_playback::MediaKind::Video,
        rect: None,
        dom: false,
    }));

    struct SyntheticVideoMedia(std::sync::Arc<VideoFrame>);
    impl MediaSource for SyntheticVideoMedia {
        fn get(&self, _src: &str) -> MediaFetch {
            MediaFetch::Missing
        }
        fn video_frame(&self, object: &str) -> Option<std::sync::Arc<VideoFrame>> {
            (object == "vid1").then(|| std::sync::Arc::clone(&self.0))
        }
    }

    let vf = std::sync::Arc::new(VideoFrame {
        pts_ms: 0,
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    });
    let source = SyntheticVideoMedia(vf);

    // First frame lays out the strip so we can click the Speed button to open the speed list
    let _ = run_player_frame_with_source(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
        &source,
    );
    let speed_btn = frame
        .chrome_rect(&ChromeButton::Speed)
        .expect("speed button");
    let _ = run_player_frame_with_source(
        &ctx,
        raw_at([1280.0, 720.0], 0.2, click_events(speed_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
        &source,
    );
    // Render with video frame, notice, canvas caption, and open speed list all active together
    let (_, full) = run_player_frame_with_source(
        &ctx,
        raw_at([1280.0, 720.0], 0.3, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
        &source,
    );

    let video_idx = full
        .shapes
        .iter()
        .position(|s| shape_has_non_font_mesh(&s.shape))
        .expect("decoded video frame must paint a textured mesh");
    let notice_idx = full
        .shapes
        .iter()
        .position(|s| shape_has_text(&s.shape, "Desktop notice"))
        .expect("notice banner text must be painted");
    let caption_idx = full
        .shapes
        .iter()
        .position(|s| shape_has_text(&s.shape, "Desktop caption"))
        .expect("canvas caption text must be painted");
    let speed_idx = full
        .shapes
        .iter()
        .position(|s| shape_has_text(&s.shape, "1.5"))
        .expect("open speed list option must be painted");

    assert!(
        video_idx < notice_idx,
        "video shape ({video_idx}) must paint before notice ({notice_idx})"
    );
    assert!(
        video_idx < caption_idx,
        "video shape ({video_idx}) must paint before canvas caption ({caption_idx})"
    );
    assert!(
        video_idx < speed_idx,
        "video shape ({video_idx}) must paint before speed popup ({speed_idx})"
    );
}
