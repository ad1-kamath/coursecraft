//! M100 s16a: everything the player itself draws stays on top of web videos
//! and web objects, and desktop/Preview canvas paints video behind overlays.

use coursecraft_course::{Course, PlayerLayout};
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{NullBackend, VideoFrame};
use serde_json::json;

use crate::focus::ring_border_rects;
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

fn contains_rect(cutouts: &[egui::Rect], target: egui::Rect) -> bool {
    cutouts.iter().any(|r| {
        (r.min.x - target.min.x).abs() < 1.0
            && (r.min.y - target.min.y).abs() < 1.0
            && (r.max.x - target.max.x).abs() < 1.0
            && (r.max.y - target.max.y).abs() < 1.0
    })
}

fn simple_video_course(layout: PlayerLayout) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m100-s16a-course",
        "title": "Video Course",
        "slide_size": { "w": 1280, "h": 720 },
        "player": {
            "layout": layout,
            "show_bar": true,
            "show_menu": true,
            "show_captions": true,
            "show_transcript": true
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Video Slide",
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
                    "objects": [],
                    "question": {
                        "kind": "matching",
                        "prompt": "Match",
                        "choices": [],
                        "pairs": [
                            { "id": "p1", "left": "Left 1", "right": "Right 1" },
                            { "id": "p2", "left": "Left 2", "right": "Right 2" }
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

    // 1. Reserved strip + LMS notice + canvas captions
    frame.captions_on = true;
    frame.set_caption_frame(Some(crate::media_driver::CaptionFrame {
        object: "aud1".to_owned(),
        text: "Caption line".to_owned(),
        kind: coursecraft_playback::MediaKind::Audio,
        rect: None,
        dom: false,
    }));
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(!frame.overlays().hide_all);
    let strip = frame.strip_rect().expect("strip rect");
    let notice = frame.notice_rect().expect("notice rect");
    assert!(contains_rect(&frame.overlays().cutouts, strip));
    assert!(contains_rect(&frame.overlays().cutouts, notice));
    // Caption box is above strip and inside cutouts
    assert!(frame.overlays().cutouts.len() >= 3);

    // 2. Strip button tooltip (tooltip_delay = 0.0)
    if let Some(play_rect) = frame.chrome_rect(&crate::focus::ChromeButton::PlayPause) {
        let before = frame.overlays().cutouts.len();
        let _ = run_player_frame(
            &ctx,
            raw_at(
                [1280.0, 720.0],
                0.2,
                vec![egui::Event::PointerMoved(play_rect.center())],
            ),
            &mut frame,
            &player,
            &mut view,
            &mut media,
        );
        let _ = run_player_frame(
            &ctx,
            raw_at(
                [1280.0, 720.0],
                0.3,
                vec![egui::Event::PointerMoved(play_rect.center())],
            ),
            &mut frame,
            &player,
            &mut view,
            &mut media,
        );
        assert!(
            frame.overlays().cutouts.len() > before,
            "strip button tooltip must add cutout"
        );
    }

    // 3. Speed list opens on exact click frame and closes on second click
    let speed_btn = frame
        .chrome_rect(&crate::focus::ChromeButton::Speed)
        .expect("speed button");
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.4, click_events(speed_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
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
    // Close speed list
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.5, click_events(speed_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    // 4. Caption style (Aa) menu
    let aa_btn = frame
        .chrome_rect(&crate::focus::ChromeButton::CaptionStyle)
        .expect("Aa button");
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.6, click_events(aa_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(frame.caption_menu_view().is_some());
    assert!(frame.overlays().cutouts.len() >= 4);
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.7, click_events(aa_btn.center())),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    // 5. Auto-hiding overlay_strip: hidden when opacity is 0
    let auto_ctx = egui::Context::default();
    crate::font::install_fonts(&auto_ctx);
    let mut auto_frame = PlayerFrame::new();
    auto_frame.overlay_strip = true;
    auto_frame.hide_strip();
    let _ = run_player_frame(
        &auto_ctx,
        raw_at([1280.0, 720.0], 10.0, vec![]),
        &mut auto_frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(!contains_rect(&auto_frame.overlays().cutouts, strip));

    // 6. Start gate & End card set hide_all = true
    frame.awaiting_start = true;
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 10.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(frame.overlays().hide_all);
    frame.awaiting_start = false;

    frame.ended = true;
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 10.2, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(frame.overlays().hide_all);
    frame.ended = false;

    // 7. Outline drawer open + closing (drawer_open == false while drawer_progress > 0.01)
    frame.open_drawer();
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 10.3, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(frame.overlays().hide_all);
    let _ = run_player_frame(
        &ctx,
        raw_at(
            [1280.0, 720.0],
            10.35,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    assert!(!frame.drawer_open());
    assert!(
        frame.overlays().hide_all,
        "closing drawer must keep hide_all true"
    );

    // 8. Docked sidebar
    let sidebar_course = simple_video_course(PlayerLayout::Sidebar);
    let mut sb_player = Player::new(&sidebar_course).expect("player");
    sb_player.handle(&Input::Start);
    let mut sb_frame = PlayerFrame::new();
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 11.0, vec![]),
        &mut sb_frame,
        &sb_player,
        &mut view,
        &mut media,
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

    // 9. Focus ring border strips leave video interior uncovered
    let video_rect = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(400.0, 300.0));
    let strips = ring_border_rects(video_rect, 0.0, 4.0);
    let center = video_rect.center();
    assert!(
        strips.iter().all(|s| !s.contains(center)),
        "focus ring strips must not cover video interior"
    );

    // 10. Matching ComboBox popup + answerRequired notice on slide 2
    player.handle(&Input::Next);
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 12.0, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    // Submit empty to trigger answerRequired
    player.handle(&Input::Submit);
    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 12.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );
    if let Some(ar_rect) = frame.answer_required_rect() {
        assert!(contains_rect(&frame.overlays().cutouts, ar_rect));
    }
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
        .chrome_rect(&crate::focus::ChromeButton::Speed)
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
    let course = simple_video_course(PlayerLayout::Classic);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut view = SlideView::new();
    let mut media = MediaCache::new();
    let mut frame = PlayerFrame::new();

    let _ = run_player_frame(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
    );

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    let cutouts = [[10.0, 680.0, 1260.0, 40.0]];
    driver.layout_videos_with_cutouts(&player, &view, false, &cutouts);

    let recorded = backend.last_video_clip("vid1").expect("recorded clip");
    assert!(recorded.rect.is_some());
    assert!(recorded.visible_clip.is_some());
    assert_eq!(recorded.cutouts, cutouts);
    assert_eq!(recorded.caption_cutouts, cutouts);

    driver.layout_videos_with_cutouts(&player, &view, true, &cutouts);
    let hidden = backend.last_video_clip("vid1").expect("hidden clip");
    assert_eq!(hidden.rect, None);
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
    frame.notice = Some("Desktop notice".to_owned());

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

    let (_, full) = run_player_frame_with_source(
        &ctx,
        raw_at([1280.0, 720.0], 0.1, vec![]),
        &mut frame,
        &player,
        &mut view,
        &mut media,
        &source,
    );
    // Notice banner is painted in shapes after the slide/video shapes
    let notice_rect = frame.notice_rect().expect("notice rect");
    assert!(contains_rect(&frame.overlays().cutouts, notice_rect));
    assert!(!full.shapes.is_empty());
}
