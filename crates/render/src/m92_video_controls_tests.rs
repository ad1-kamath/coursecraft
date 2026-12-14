use coursecraft_course::{Course, VideoControls};
use coursecraft_logic::{Effect, Input, Player};
use coursecraft_playback::NullBackend;
use egui::{Event, Key, Modifiers, Pos2, Rect, pos2, vec2};

use crate::access::{AccessRole, build_access_tree};
use crate::compose::{Visual, compose_authoring};
use crate::focus::{FocusManager, FocusTarget, build_list};
use crate::layout::SlideTransform;
use crate::media_driver::MediaDriver;
use crate::paint::{Highlight, paint};
use crate::player_frame::PlayerFrame;
use crate::video_controls::{
    VideoControlKind, format_mm_ss, video_bar_visible, video_controls_layout,
};
use crate::view::SlideView;

fn video_course(controls: &str, trim_json: &str, volume: f32) -> Course {
    let json = format!(
        r#"{{
          "schema_version": 1,
          "id": "m92-vid-ctrl",
          "title": "M92 Video Controls",
          "scenes": [{{
            "id": "sc1",
            "title": "Scene",
            "slides": [{{
              "id": "s1",
              "title": "Slide",
              "duration_ms": 30000,
              "objects": [{{
                "id": "vid",
                "name": "Demo Clip",
                "kind": {{
                  "type": "video",
                  "src": "media/demo.mp4",
                  "controls": "{controls}",
                  "volume": {volume}{trim_json}
                }},
                "frame": {{ "x": 100.0, "y": 80.0, "w": 480.0, "h": 270.0 }}
              }}]
            }}]
          }}]
        }}"#
    );
    Course::from_json(&json).expect("valid video course")
}

#[test]
fn m92_t4_video_bar_hostile_40x30_and_zero_sizes_do_not_panic() {
    assert_eq!(
        video_controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(0.0, 0.0)), 1.0),
        None
    );
    assert_eq!(
        video_controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(-20.0, 30.0)), 1.0),
        None
    );
    assert_eq!(
        video_controls_layout(
            Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(200.0, 100.0)),
            1.0
        ),
        None
    );
    assert_eq!(
        video_controls_layout(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0)),
            f32::NAN
        ),
        None
    );
    assert_eq!(
        video_controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0)), 0.0),
        None
    );

    // 40x30: only PlayPause fits; seek, time, and mute are dropped cleanly.
    let tiny = Rect::from_min_size(pos2(10.0, 20.0), vec2(40.0, 30.0));
    let tiny_layout = video_controls_layout(tiny, 1.0).expect("40x30 layout");
    assert!(tiny_layout.bar_rect.is_finite());
    assert!(tiny_layout.play_rect.is_finite());
    assert!(tiny.contains_rect(tiny_layout.bar_rect));
    assert!(tiny_layout.bar_rect.contains_rect(tiny_layout.play_rect));
    assert_eq!(tiny_layout.seek_rect, None);
    assert_eq!(tiny_layout.time_rect, None);
    assert_eq!(tiny_layout.mute_rect, None);

    // 120x80: PlayPause, Seek, and Mute fit; Time is dropped first.
    let medium = Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 80.0));
    let med_layout = video_controls_layout(medium, 1.0).expect("120x80 layout");
    assert!(med_layout.seek_rect.is_some());
    assert!(med_layout.mute_rect.is_some());
    assert_eq!(med_layout.time_rect, None);

    // 320x180: all four controls fit inside bar_rect.
    let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 180.0));
    let full_layout = video_controls_layout(full, 1.0).expect("320x180 layout");
    assert!(full_layout.seek_rect.is_some());
    assert!(full_layout.time_rect.is_some());
    assert!(full_layout.mute_rect.is_some());

    assert_eq!(format_mm_ss(0), "0:00");
    assert_eq!(format_mm_ss(65_000), "1:05");
    let _ = format_mm_ss(u64::MAX);
}

#[test]
fn m92_t4_video_bar_visibility_none_on_hover_and_always() {
    for playing in [false, true] {
        for hovered in [false, true] {
            for focused in [false, true] {
                assert!(!video_bar_visible(
                    VideoControls::None,
                    playing,
                    hovered,
                    focused
                ));
                assert!(video_bar_visible(
                    VideoControls::Always,
                    playing,
                    hovered,
                    focused
                ));
            }
        }
    }
    assert!(!video_bar_visible(
        VideoControls::OnHover,
        true,
        false,
        false
    ));
    assert!(video_bar_visible(VideoControls::OnHover, true, true, false));
    assert!(video_bar_visible(VideoControls::OnHover, true, false, true));
    assert!(video_bar_visible(
        VideoControls::OnHover,
        false,
        false,
        false
    ));
}

#[test]
fn m92_t4_media_driver_video_mute_composes_with_volume_fades_and_player_mute() {
    let course = video_course("always", r#", "fade_in_ms": 1000"#, 0.6);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_volume(0.5);

    // Mute while paused/before play, then unmute, and verify object volume is restored.
    let fx_mute = vec![Effect::MediaMute {
        object: "vid".to_owned(),
        muted: true,
    }];
    driver.apply(&player, &fx_mute, None);
    let fx_unmute = vec![Effect::MediaMute {
        object: "vid".to_owned(),
        muted: false,
    }];
    driver.apply(&player, &fx_unmute, None);

    let calls = backend.recorded_calls();
    assert!(calls.contains(&"volume:0.5".to_owned()));
    assert!(calls.contains(&"set_object_volume:vid:0".to_owned()));
    assert!(calls.contains(&"set_object_volume:vid:0.6".to_owned()));
}

#[test]
fn m92_t4_focus_order_keyboard_and_access_tree_video_controls() {
    let course = video_course(
        "always",
        r#", "trim": { "start_ms": 1000, "end_ms": 20000 }"#,
        1.0,
    );
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let list = build_list(&player, false, false, false);
    let vid_pos = list
        .iter()
        .position(|t| *t == FocusTarget::Object("vid".to_owned()))
        .expect("video in focus list");
    assert_eq!(
        list[vid_pos + 1..vid_pos + 4],
        [
            FocusTarget::VideoControl {
                object: "vid".to_owned(),
                control: VideoControlKind::PlayPause,
            },
            FocusTarget::VideoControl {
                object: "vid".to_owned(),
                control: VideoControlKind::Seek,
            },
            FocusTarget::VideoControl {
                object: "vid".to_owned(),
                control: VideoControlKind::Mute,
            },
        ]
    );

    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer_open = false;

    // Tab to video, then Tab to PlayPause, press Space -> VideoPlayPause.
    let mut run_key = |focus: &mut FocusManager, key: Key| -> Vec<Input> {
        let mut raw = egui::RawInput::default();
        raw.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        raw.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let mut out = Vec::new();
        let full = ctx.run_ui(raw, |ui| {
            out = focus.update(ui, &player, false, false, &mut drawer_open, None);
        });
        full.drop_without_applying_deltas();
        out
    };

    // First Tab lands on Object("vid"), second Tab lands on PlayPause.
    let _ = run_key(&mut focus, Key::Tab);
    let _ = run_key(&mut focus, Key::Tab);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::PlayPause,
        })
    );
    let play_inputs = run_key(&mut focus, Key::Space);
    assert!(play_inputs.contains(&Input::VideoPlayPause {
        object: "vid".to_owned()
    }));

    // Tab to Seek -> ArrowRight seeks +5000ms from trim_start (1000 -> 6000), Home -> 1000, End -> 20000.
    let _ = run_key(&mut focus, Key::Tab);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::Seek,
        })
    );
    let seek_right = run_key(&mut focus, Key::ArrowRight);
    assert!(seek_right.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 6000,
        duration_ms: Some(20000),
    }));
    let seek_home = run_key(&mut focus, Key::Home);
    assert!(seek_home.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 1000,
        duration_ms: Some(20000),
    }));
    let seek_end = run_key(&mut focus, Key::End);
    assert!(seek_end.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 20000,
        duration_ms: Some(20000),
    }));

    // Tab to Mute -> Enter toggles mute.
    let _ = run_key(&mut focus, Key::Tab);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::Mute,
        })
    );
    let mute_inputs = run_key(&mut focus, Key::Enter);
    assert!(mute_inputs.contains(&Input::VideoToggleMute {
        object: "vid".to_owned()
    }));

    // AccessTree includes PlayPause, Seek (Slider), and Mute with CHROME_STRINGS names.
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let full = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = frame.show(ui, &player, &mut view, None);
    });
    full.drop_without_applying_deltas();
    let tree = build_access_tree(&player, &frame, view.last_items(), false, false);
    let play_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:play")
        .expect("play access node");
    assert_eq!(play_node.role, AccessRole::Button);
    assert_eq!(play_node.label, course.chrome_string("videoPlay"));

    let seek_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:seek")
        .expect("seek access node");
    assert_eq!(seek_node.role, AccessRole::Slider);
    assert_eq!(seek_node.label, course.chrome_string("videoPosition"));

    let mute_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:mute")
        .expect("mute access node");
    assert_eq!(mute_node.role, AccessRole::Button);
    assert_eq!(mute_node.label, course.chrome_string("videoMute"));
}

#[test]
fn m92_t4_authoring_canvas_draws_faint_bar_only_when_always() {
    let ctx = egui::Context::default();
    let mut counts = Vec::new();
    for controls in ["none", "on_hover", "always"] {
        let course = video_course(controls, "", 1.0);
        let slide = &course.scenes[0].slides[0];
        let items = compose_authoring(&course, slide, None);
        let expected = match controls {
            "none" => VideoControls::None,
            "on_hover" => VideoControls::OnHover,
            _ => VideoControls::Always,
        };
        assert!(items.iter().any(|item| matches!(
            item.visual,
            Visual::Video {
                controls: c,
                show_placeholder: true,
                ..
            } if c == expected
        )));

        let full = ctx.run_ui(egui::RawInput::default(), |ui| {
            let t = SlideTransform::fit(
                Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0)),
                course.slide_size,
            )
            .expect("transform");
            paint(
                ui.painter(),
                &t,
                &items,
                Highlight::default(),
                None,
                None,
                None,
            );
        });
        let total_shapes: usize = full
            .shapes
            .iter()
            .map(|s| match &s.shape {
                egui::epaint::Shape::Vec(v) => v.len(),
                _ => 1,
            })
            .sum();
        full.drop_without_applying_deltas();
        counts.push((controls, total_shapes));
    }
    // Always draws additional shapes for the faint preview bar compared to None / OnHover.
    assert_eq!(counts[0].1, counts[1].1);
    assert!(counts[2].1 > counts[0].1);
}
