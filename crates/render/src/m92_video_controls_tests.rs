use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use coursecraft_course::{ClipMap, Course, Trim, VideoControls};
use coursecraft_logic::{Effect, Input, Player};
use coursecraft_playback::{MediaBackend, MediaFailure, MediaKind, sanitize_volume};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

use crate::access::{AccessRole, build_access_tree};
use crate::compose::{Visual, compose_authoring};
use crate::focus::{ChromeButton, FocusManager, FocusTarget, build_list};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::media_driver::MediaDriver;
use crate::paint::{Highlight, paint};
use crate::player_frame::PlayerFrame;
use crate::video_controls::{
    VideoBarColors, VideoBarView, VideoControlKind, format_mm_ss, paint_video_bar,
    paint_video_bar_preview, seek_ms_from_pos, video_bar_visible, video_controls_layout,
};
use crate::view::SlideView;

#[derive(Default)]
struct RecordingBackendInner {
    calls: Vec<String>,
    positions: HashMap<String, u64>,
    durations: HashMap<String, u64>,
    volume: f32,
    object_volumes: HashMap<String, f32>,
}

#[derive(Clone, Default)]
struct RecordingBackend {
    inner: Arc<Mutex<RecordingBackendInner>>,
}

impl RecordingBackend {
    fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(RecordingBackendInner {
                volume: 1.0,
                ..RecordingBackendInner::default()
            })),
        }
    }

    fn set_position_ms(&self, object: &str, ms: u64) {
        self.inner
            .lock()
            .expect("lock")
            .positions
            .insert(object.to_owned(), ms);
    }

    fn set_duration_ms(&self, object: &str, ms: u64) {
        self.inner
            .lock()
            .expect("lock")
            .durations
            .insert(object.to_owned(), ms);
    }

    fn calls(&self) -> Vec<String> {
        self.inner.lock().expect("lock").calls.clone()
    }

    fn clear_calls(&self) {
        self.inner.lock().expect("lock").calls.clear();
    }

    fn object_volume(&self, object: &str) -> Option<f32> {
        self.inner
            .lock()
            .expect("lock")
            .object_volumes
            .get(object)
            .copied()
    }
}

impl MediaBackend for RecordingBackend {
    fn play(&mut self, object: &str, src: &str, _kind: MediaKind, _bytes: Arc<[u8]>) {
        self.inner
            .lock()
            .expect("lock")
            .calls
            .push(format!("play:{object}:{src}"));
    }

    fn pause(&mut self, object: &str) {
        self.inner
            .lock()
            .expect("lock")
            .calls
            .push(format!("pause:{object}"));
    }

    fn stop(&mut self, object: &str) {
        self.inner
            .lock()
            .expect("lock")
            .calls
            .push(format!("stop:{object}"));
    }

    fn stop_all(&mut self) {
        self.inner
            .lock()
            .expect("lock")
            .calls
            .push("stop_all".to_owned());
    }

    fn seek(&mut self, object: &str, ms: u64) {
        let mut inner = self.inner.lock().expect("lock");
        inner.positions.insert(object.to_owned(), ms);
        inner.calls.push(format!("seek:{object}:{ms}"));
    }

    fn set_volume(&mut self, volume: f32) {
        let volume = sanitize_volume(volume);
        let mut inner = self.inner.lock().expect("lock");
        inner.volume = volume;
        inner.calls.push(format!("volume:{volume}"));
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        let volume = sanitize_volume(volume);
        let mut inner = self.inner.lock().expect("lock");
        inner.object_volumes.insert(object.to_owned(), volume);
        inner
            .calls
            .push(format!("set_object_volume:{object}:{volume}"));
    }

    fn configure_object_fade(
        &mut self,
        object: &str,
        trim_start_ms: u64,
        trim_end_ms: Option<u64>,
        fade_in_ms: u64,
        fade_out_ms: u64,
    ) {
        self.inner.lock().expect("lock").calls.push(format!(
            "configure_object_fade:{object}:{trim_start_ms}:{trim_end_ms:?}:{fade_in_ms}:{fade_out_ms}"
        ));
    }

    fn set_object_fade_gain(&mut self, object: &str, gain: f32) {
        self.inner
            .lock()
            .expect("lock")
            .calls
            .push(format!("set_object_fade_gain:{object}:{gain}"));
    }

    fn take_ended(&mut self) -> Vec<String> {
        Vec::new()
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        Vec::new()
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        self.inner
            .lock()
            .expect("lock")
            .positions
            .get(object)
            .copied()
    }

    fn duration_ms(&self, object: &str) -> Option<u64> {
        self.inner
            .lock()
            .expect("lock")
            .durations
            .get(object)
            .copied()
    }

    fn layout_video(&mut self, _object: &str, _rect: Option<[f32; 4]>) {}
}

struct ToggleBytesSource {
    ready: AtomicBool,
    position_ms: Option<u64>,
    duration_ms: Option<u64>,
}

impl ToggleBytesSource {
    fn new(ready: bool, position_ms: Option<u64>, duration_ms: Option<u64>) -> Self {
        Self {
            ready: AtomicBool::new(ready),
            position_ms,
            duration_ms,
        }
    }

    fn set_ready(&self, ready: bool) {
        self.ready.store(ready, Ordering::SeqCst);
    }
}

impl MediaSource for ToggleBytesSource {
    fn get(&self, _src: &str) -> MediaFetch {
        if self.ready.load(Ordering::SeqCst) {
            MediaFetch::Ready(Arc::from(b"mp4".as_slice()))
        } else {
            MediaFetch::Pending
        }
    }

    fn media_position_ms(&self, _object: &str) -> Option<u64> {
        self.position_ms
    }

    fn media_duration_ms(&self, _object: &str) -> Option<u64> {
        self.duration_ms
    }
}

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
fn m92_t4_video_bar_paint_at_small_and_hostile_scales_does_not_panic() {
    let ctx = egui::Context::default();
    let rects = [
        Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 30.0)),
        Rect::from_min_size(pos2(10.0, 20.0), vec2(320.0, 180.0)),
    ];
    let scales = [0.5_f32, 0.25, 0.1, 0.0, f32::NAN];
    let colors = VideoBarColors {
        bar: egui::Color32::from_rgb(20, 24, 30),
        text: egui::Color32::WHITE,
        accent: egui::Color32::from_rgb(47, 111, 235),
    };

    for rect in rects {
        let base_layout = video_controls_layout(rect, 1.0).expect("valid base layout");
        for scale in scales {
            let full = ctx.run_ui(egui::RawInput::default(), |ui| {
                paint_video_bar_preview(
                    ui.painter(),
                    rect,
                    scale,
                    colors.bar,
                    colors.text,
                    colors.accent,
                );
                let view = VideoBarView {
                    object: "vid".to_owned(),
                    video_rect: rect,
                    layout: base_layout,
                    colors,
                    playing: true,
                    muted: false,
                    trim_start_ms: 0,
                    clip_end_ms: Some(30_000),
                    elapsed_ms: 10_000,
                    duration_ms: Some(30_000),
                    clip_map: ClipMap::new(None, &[], Some(30_000)),
                    time_text: "0:10 / 0:30".to_owned(),
                    focused_control: None,
                    scale,
                };
                paint_video_bar(ui.painter(), &view);
            });
            full.drop_without_applying_deltas();
        }
    }

    // Non-finite bar_rect is safely skipped without panic.
    let bad_rect = Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(200.0, 30.0));
    let full = ctx.run_ui(egui::RawInput::default(), |ui| {
        let mut layout = video_controls_layout(rects[1], 1.0).expect("layout");
        layout.bar_rect = bad_rect;
        let view = VideoBarView {
            object: "vid".to_owned(),
            video_rect: rects[1],
            layout,
            colors,
            playing: false,
            muted: false,
            trim_start_ms: 0,
            clip_end_ms: Some(30_000),
            elapsed_ms: 0,
            duration_ms: Some(30_000),
            clip_map: ClipMap::new(None, &[], Some(30_000)),
            time_text: "0:00 / 0:30".to_owned(),
            focused_control: None,
            scale: 1.0,
        };
        paint_video_bar(ui.painter(), &view);
    });
    full.drop_without_applying_deltas();

    // Non-finite pointer or seek_rect returns trim_start_ms.
    let valid_seek = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 20.0));
    assert_eq!(
        seek_ms_from_pos(pos2(f32::NAN, 0.0), valid_seek, 1500, 10_000),
        1500
    );
    assert_eq!(
        seek_ms_from_pos(pos2(50.0, 0.0), bad_rect, 1500, 10_000),
        1500
    );
}

#[test]
fn m92_t4_media_driver_video_mute_composes_with_volume_fades_and_player_mute() {
    let course = video_course("always", r#", "fade_in_ms": 1000"#, 0.6);
    let mut player = Player::new(&course).expect("player");
    let start_fx = player.handle(&Input::Start);

    let backend = RecordingBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_volume(0.5);
    driver.apply(&player, &start_fx, None);

    let ready_source = ToggleBytesSource::new(true, None, None);

    // Mute via real Player input while paused, then play with Ready bytes:
    // object volume starts at 0 while fade config + initial fade gain still apply.
    let fx_mute = player.handle(&Input::VideoToggleMute {
        object: "vid".to_owned(),
    });
    assert!(fx_mute.contains(&Effect::MediaMute {
        object: "vid".to_owned(),
        muted: true,
    }));
    driver.apply(&player, &fx_mute, Some(&ready_source));
    assert_eq!(backend.object_volume("vid"), Some(0.0));

    let fx_play = player.handle(&Input::VideoPlayPause {
        object: "vid".to_owned(),
    });
    driver.apply(&player, &fx_play, Some(&ready_source));

    let calls = backend.calls();
    assert!(calls.contains(&"volume:0.5".to_owned()));
    assert!(calls.contains(&"set_object_volume:vid:0".to_owned()));
    assert!(calls.contains(&"configure_object_fade:vid:0:None:1000:0".to_owned()));
    assert!(calls.contains(&"set_object_fade_gain:vid:0".to_owned()));
    assert!(calls.contains(&"play:vid:media/demo.mp4".to_owned()));

    // Unmuting restores the authored object volume (0.6), and player mute (0.0)
    // composes independently without clobbering the object's volume.
    let fx_unmute = player.handle(&Input::VideoToggleMute {
        object: "vid".to_owned(),
    });
    driver.apply(&player, &fx_unmute, Some(&ready_source));
    assert_eq!(backend.object_volume("vid"), Some(0.6));
    assert!(
        backend
            .calls()
            .contains(&"set_object_volume:vid:0.6".to_owned())
    );

    driver.set_volume(0.0);
    assert!(backend.calls().contains(&"volume:0".to_owned()));
    assert_eq!(backend.object_volume("vid"), Some(0.6));

    // PlaybackMediaSource forwards media_position_ms and media_duration_ms from the backend.
    backend.set_position_ms("vid", 4_200);
    backend.set_duration_ms("vid", 25_000);
    let pms = driver.as_media_source(&ready_source);
    assert_eq!(pms.media_position_ms("vid"), Some(4_200));
    assert_eq!(pms.media_duration_ms("vid"), Some(25_000));

    // Pending -> poll() while muted also starts at object volume 0.
    let mut player_pending = Player::new(&course).expect("player_pending");
    player_pending.handle(&Input::Start);
    let pending_backend = RecordingBackend::new();
    let mut pending_driver = MediaDriver::new().with_backend(Box::new(pending_backend.clone()));
    let pending_source = ToggleBytesSource::new(false, None, None);

    let fx_mute_p = player_pending.handle(&Input::VideoToggleMute {
        object: "vid".to_owned(),
    });
    pending_driver.apply(&player_pending, &fx_mute_p, Some(&pending_source));
    let fx_play_p = player_pending.handle(&Input::VideoPlayPause {
        object: "vid".to_owned(),
    });
    pending_driver.apply(&player_pending, &fx_play_p, Some(&pending_source));
    assert_eq!(pending_driver.pending_len(), 1);

    pending_backend.clear_calls();
    pending_source.set_ready(true);
    let _ = pending_driver.poll(Some(&pending_source));
    assert_eq!(pending_driver.pending_len(), 0);
    let polled_calls = pending_backend.calls();
    assert!(polled_calls.contains(&"set_object_volume:vid:0".to_owned()));
    assert!(polled_calls.contains(&"play:vid:media/demo.mp4".to_owned()));

    // Lightbox mute state must not leak onto a same-id video on the base slide (and vice versa).
    let lb_course = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "m92-vid-lb",
          "title": "M92 Video Lightbox Mute",
          "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [
              {
                "id": "s_base",
                "title": "Base",
                "duration_ms": 30000,
                "objects": [
                  {
                    "id": "vid",
                    "name": "Base Clip",
                    "kind": {
                      "type": "video",
                      "src": "media/base.mp4",
                      "controls": "always",
                      "volume": 0.6
                    },
                    "frame": { "x": 100.0, "y": 80.0, "w": 480.0, "h": 270.0 }
                  },
                  {
                    "id": "open_lb",
                    "name": "Open Lightbox",
                    "kind": { "type": "button", "label": "Open" },
                    "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 30.0 }
                  }
                ],
                "triggers": [{
                  "when": { "event": "click", "object": "open_lb" },
                  "action": { "action": "lightbox_slide", "slide": "s_lb" }
                }]
              },
              {
                "id": "s_lb",
                "title": "Lightbox",
                "duration_ms": 30000,
                "objects": [{
                  "id": "vid",
                  "name": "Lightbox Clip",
                  "kind": {
                    "type": "video",
                    "src": "media/lb.mp4",
                    "controls": "always",
                    "volume": 0.6
                  },
                  "frame": { "x": 100.0, "y": 80.0, "w": 480.0, "h": 270.0 }
                }]
              }
            ]
          }]
        }"#,
    )
    .expect("valid lightbox course");
    let mut lb_player = Player::new(&lb_course).expect("lb_player");
    let fx = lb_player.handle(&Input::Start);
    let lb_backend = RecordingBackend::new();
    let mut lb_driver = MediaDriver::new().with_backend(Box::new(lb_backend.clone()));
    lb_driver.apply(&lb_player, &fx, Some(&ready_source));

    // Open lightbox, mute "vid" inside lightbox, then close lightbox.
    let fx = lb_player.handle(&Input::Click {
        object: "open_lb".to_owned(),
    });
    lb_driver.apply(&lb_player, &fx, Some(&ready_source));
    assert!(lb_player.lightbox_open());

    let fx = lb_player.handle(&Input::VideoToggleMute {
        object: "vid".to_owned(),
    });
    lb_driver.apply(&lb_player, &fx, Some(&ready_source));
    assert!(lb_player.is_video_muted("vid"));

    let fx = lb_player.handle(&Input::CloseLightbox);
    lb_driver.apply(&lb_player, &fx, Some(&ready_source));
    assert!(!lb_player.lightbox_open());
    assert!(!lb_player.is_video_muted("vid"));

    // Playing the base slide's unmuted "vid" must use volume 0.6, not stale lightbox mute 0.
    lb_backend.clear_calls();
    let fx = lb_player.handle(&Input::VideoPlayPause {
        object: "vid".to_owned(),
    });
    lb_driver.apply(&lb_player, &fx, Some(&ready_source));
    assert_eq!(lb_backend.object_volume("vid"), Some(0.6));
    assert!(
        lb_backend
            .calls()
            .contains(&"set_object_volume:vid:0.6".to_owned())
    );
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

    let mut run_key_mod =
        |focus: &mut FocusManager, key: Key, modifiers: Modifiers| -> Vec<Input> {
            let mut raw = egui::RawInput::default();
            raw.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            });
            raw.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            });
            let mut out = Vec::new();
            let full = ctx.run_ui(raw, |ui| {
                out = focus.update(ui, &player, false, false, &mut drawer_open, None);
            });
            full.drop_without_applying_deltas();
            out
        };

    // First Tab lands on Object("vid"), second Tab lands on PlayPause.
    let _ = run_key_mod(&mut focus, Key::Tab, Modifiers::NONE);
    let _ = run_key_mod(&mut focus, Key::Tab, Modifiers::NONE);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::PlayPause,
        })
    );
    let play_inputs = run_key_mod(&mut focus, Key::Space, Modifiers::NONE);
    assert!(play_inputs.contains(&Input::VideoPlayPause {
        object: "vid".to_owned()
    }));

    // Tab to Seek -> ArrowRight (+5000ms), Shift+ArrowRight (+1000ms), Home (1000), End (20000).
    let _ = run_key_mod(&mut focus, Key::Tab, Modifiers::NONE);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::Seek,
        })
    );
    let seek_right = run_key_mod(&mut focus, Key::ArrowRight, Modifiers::NONE);
    assert!(seek_right.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 6000,
        duration_ms: Some(20000),
    }));
    let seek_fine_right = run_key_mod(&mut focus, Key::ArrowRight, Modifiers::SHIFT);
    assert!(seek_fine_right.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 2000,
        duration_ms: Some(20000),
    }));
    let seek_home = run_key_mod(&mut focus, Key::Home, Modifiers::NONE);
    assert!(seek_home.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 1000,
        duration_ms: Some(20000),
    }));
    let seek_end = run_key_mod(&mut focus, Key::End, Modifiers::NONE);
    assert!(seek_end.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 20000,
        duration_ms: Some(20000),
    }));

    // With a mid-clip elapsed position (elapsed = 10_000 -> file pos 11_000),
    // ArrowLeft steps -5000ms (6000) and Shift+ArrowLeft steps -1000ms (10000).
    let mid_rect = Rect::from_min_size(pos2(100.0, 80.0), vec2(480.0, 270.0));
    let mid_layout = video_controls_layout(mid_rect, 1.0).expect("mid layout");
    focus.set_video_bars(vec![VideoBarView {
        object: "vid".to_owned(),
        video_rect: mid_rect,
        layout: mid_layout,
        colors: VideoBarColors::from_player(&player),
        playing: false,
        muted: false,
        trim_start_ms: 1_000,
        clip_end_ms: Some(20_000),
        elapsed_ms: 10_000,
        duration_ms: Some(19_000),
        clip_map: ClipMap::new(
            Some(Trim {
                start_ms: 1_000,
                end_ms: Some(20_000),
            }),
            &[],
            None,
        ),
        time_text: "0:10 / 0:19".to_owned(),
        focused_control: Some(VideoControlKind::Seek),
        scale: 1.0,
    }]);
    let seek_left = run_key_mod(&mut focus, Key::ArrowLeft, Modifiers::NONE);
    assert!(seek_left.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 6000,
        duration_ms: Some(20000),
    }));
    let seek_fine_left = run_key_mod(&mut focus, Key::ArrowLeft, Modifiers::SHIFT);
    assert!(seek_fine_left.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 10_000,
        duration_ms: Some(20000),
    }));

    // Tab to Mute -> Enter toggles mute.
    let _ = run_key_mod(&mut focus, Key::Tab, Modifiers::NONE);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::Mute,
        })
    );
    let mute_inputs = run_key_mod(&mut focus, Key::Enter, Modifiers::NONE);
    assert!(mute_inputs.contains(&Input::VideoToggleMute {
        object: "vid".to_owned()
    }));
}

#[test]
fn m92_t4_video_window_focus_and_access_tree_states() {
    // Open video_window modal includes PlayPause, Seek, Mute immediately before CloseVideoWindow.
    let nw_course = video_course("always", r#", "new_window": true"#, 1.0);
    let mut nw_player = Player::new(&nw_course).expect("nw_player");
    nw_player.handle(&Input::Start);
    nw_player.handle(&Input::Click {
        object: "vid".to_owned(),
    });
    assert_eq!(nw_player.video_window_object(), Some("vid"));
    let nw_list = build_list(&nw_player, false, false, false);
    assert_eq!(
        nw_list,
        vec![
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
            FocusTarget::Chrome(ChromeButton::CloseVideoWindow),
        ]
    );

    // AccessTree includes PlayPause, Seek (Slider with value + min/max/now), and Mute (pressed).
    let course = video_course(
        "always",
        r#", "trim": { "start_ms": 1000, "end_ms": 20000 }"#,
        1.0,
    );
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let mut cache = MediaCache::new();
    let source = ToggleBytesSource::new(true, Some(6_000), Some(30_000));
    let full = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = frame.show(ui, &player, &mut view, Some((&mut cache, &source)));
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
    assert_eq!(seek_node.value.as_deref(), Some("0:05 / 0:19"));
    assert_eq!(
        seek_node.options,
        vec![
            ("min".to_owned(), "0".to_owned()),
            ("max".to_owned(), "19000".to_owned()),
            ("now".to_owned(), "5000".to_owned()),
        ]
    );

    let mute_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:mute")
        .expect("mute access node");
    assert_eq!(mute_node.role, AccessRole::Button);
    assert_eq!(mute_node.label, course.chrome_string("videoMute"));
    assert_eq!(mute_node.pressed, Some(false));

    // After toggling play and mute, PlayPause switches to videoPause and Mute switches to
    // videoUnmute with pressed: Some(true).
    player.handle(&Input::VideoPlayPause {
        object: "vid".to_owned(),
    });
    player.handle(&Input::VideoToggleMute {
        object: "vid".to_owned(),
    });
    let full = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = frame.show(ui, &player, &mut view, Some((&mut cache, &source)));
    });
    full.drop_without_applying_deltas();
    let tree = build_access_tree(&player, &frame, view.last_items(), false, false);
    let play_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:play")
        .expect("play access node playing");
    assert_eq!(play_node.label, course.chrome_string("videoPause"));
    let mute_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "vidctrl:vid:mute")
        .expect("mute access node muted");
    assert_eq!(mute_node.label, course.chrome_string("videoUnmute"));
    assert_eq!(mute_node.pressed, Some(true));
}

#[test]
fn m92_t4_slide_view_video_bar_pointer_cover_and_modal_layer() {
    let course = video_course("always", "", 1.0);
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    let mut cache = MediaCache::new();
    let known_dur = ToggleBytesSource::new(true, Some(2_000), Some(20_000));
    let unknown_dur = ToggleBytesSource::new(true, None, None);

    let screen = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0));
    let run_click = |view: &mut SlideView,
                     player: &Player<'_>,
                     cache: &mut MediaCache,
                     source: &dyn MediaSource,
                     pos: Option<Pos2>,
                     covered_rects: &[Rect]|
     -> Vec<Input> {
        let mut raw = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if let Some(p) = pos {
            raw.events.push(Event::PointerMoved(p));
            raw.events.push(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            });
            raw.events.push(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
        }
        let mut out = Vec::new();
        let full = ctx.run_ui(raw, |ui| {
            out = view.show_covered(ui, player, Some((cache, source)), covered_rects);
        });
        full.drop_without_applying_deltas();
        out
    };

    // Initial pass populates last_video_bars.
    let _ = run_click(&mut view, &player, &mut cache, &known_dur, None, &[]);
    assert_eq!(view.last_video_bars().len(), 1);
    let bar = view.last_video_bars()[0].clone();
    let play_pt = bar.layout.play_rect.center();
    let mute_pt = bar.layout.mute_rect.expect("mute rect").center();
    let seek_pt = bar.layout.seek_rect.expect("seek rect").center();

    // Clicking play, mute, and seek emits the video-bar inputs and never Input::Click on "vid".
    let play_out = run_click(
        &mut view,
        &player,
        &mut cache,
        &known_dur,
        Some(play_pt),
        &[],
    );
    assert!(play_out.contains(&Input::VideoPlayPause {
        object: "vid".to_owned()
    }));
    assert!(!play_out.iter().any(|i| matches!(i, Input::Click { .. })));

    let mute_out = run_click(
        &mut view,
        &player,
        &mut cache,
        &known_dur,
        Some(mute_pt),
        &[],
    );
    assert!(mute_out.contains(&Input::VideoToggleMute {
        object: "vid".to_owned()
    }));
    assert!(!mute_out.iter().any(|i| matches!(i, Input::Click { .. })));

    let seek_out = run_click(
        &mut view,
        &player,
        &mut cache,
        &known_dur,
        Some(seek_pt),
        &[],
    );
    assert!(seek_out.iter().any(|i| matches!(
        i,
        Input::VideoSeek { object, ms, duration_ms: Some(20_000) }
            if object == "vid" && *ms > 5_000 && *ms < 15_000
    )));
    assert!(!seek_out.iter().any(|i| matches!(i, Input::Click { .. })));

    // Clicking seek when duration is unknown must not snap to 0 or emit Input::Click.
    let unknown_seek_out = run_click(
        &mut view,
        &player,
        &mut cache,
        &unknown_dur,
        Some(seek_pt),
        &[],
    );
    assert!(
        !unknown_seek_out
            .iter()
            .any(|i| matches!(i, Input::VideoSeek { .. } | Input::Click { .. }))
    );

    // When covered_rects covers the bar, no video-bar inputs are emitted.
    for pt in [play_pt, mute_pt, seek_pt] {
        let covered_out = run_click(
            &mut view,
            &player,
            &mut cache,
            &known_dur,
            Some(pt),
            &[screen],
        );
        assert!(
            covered_out.is_empty(),
            "covered click emitted {covered_out:?}"
        );
    }

    // Modal layer (prevent_base_clicks) blocks base video bars, and disabled videos have no bar.
    let modal_course = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "m92-vid-modal",
          "title": "M92 Video Modal and Disabled",
          "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
              "id": "s1",
              "title": "Slide",
              "duration_ms": 30000,
              "objects": [
                {
                  "id": "base_vid",
                  "name": "Base Video",
                  "kind": { "type": "video", "src": "media/base.mp4", "controls": "always" },
                  "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
                },
                {
                  "id": "disabled_vid",
                  "name": "Disabled Video",
                  "initial_state": "disabled",
                  "states": [{ "name": "disabled" }],
                  "kind": { "type": "video", "src": "media/dis.mp4", "controls": "always" },
                  "frame": { "x": 400.0, "y": 40.0, "w": 320.0, "h": 180.0 }
                },
                {
                  "id": "show_modal",
                  "name": "Show Modal",
                  "kind": { "type": "button", "label": "Modal" },
                  "frame": { "x": 40.0, "y": 260.0, "w": 100.0, "h": 36.0 }
                }
              ],
              "layers": [{
                "id": "modal_layer",
                "name": "Modal",
                "prevent_base_clicks": true,
                "objects": [{
                  "id": "layer_vid",
                  "name": "Layer Video",
                  "kind": { "type": "video", "src": "media/layer.mp4", "controls": "always" },
                  "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
                }]
              }],
              "triggers": [{
                "when": { "event": "click", "object": "show_modal" },
                "action": { "action": "show_layer", "layer": "modal_layer" }
              }]
            }]
          }]
        }"#,
    )
    .expect("valid modal course");
    let mut modal_player = Player::new(&modal_course).expect("modal_player");
    modal_player.handle(&Input::Start);
    let mut modal_view = SlideView::new();

    // Before modal layer opens: base_vid has a bar, disabled_vid does not.
    let _ = run_click(
        &mut modal_view,
        &modal_player,
        &mut cache,
        &known_dur,
        None,
        &[],
    );
    let ids: Vec<&str> = modal_view
        .last_video_bars()
        .iter()
        .map(|b| b.object.as_str())
        .collect();
    assert_eq!(ids, vec!["base_vid"]);

    // After modal layer opens: base_vid is blocked by prevent_base_clicks, only layer_vid has a bar.
    modal_player.handle(&Input::Click {
        object: "show_modal".to_owned(),
    });
    let _ = run_click(
        &mut modal_view,
        &modal_player,
        &mut cache,
        &known_dur,
        None,
        &[],
    );
    let ids: Vec<&str> = modal_view
        .last_video_bars()
        .iter()
        .map(|b| b.object.as_str())
        .collect();
    assert_eq!(ids, vec!["layer_vid"]);

    // Overlapping videos on the same slide: clicking hits the topmost video's bar.
    let overlap_course = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "m92-vid-overlap",
          "title": "M92 Overlapping Videos",
          "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
              "id": "s1",
              "title": "Slide",
              "duration_ms": 30000,
              "objects": [
                {
                  "id": "bottom_vid",
                  "name": "Bottom",
                  "kind": { "type": "video", "src": "media/b.mp4", "controls": "always" },
                  "frame": { "x": 100.0, "y": 80.0, "w": 320.0, "h": 180.0 }
                },
                {
                  "id": "top_vid",
                  "name": "Top",
                  "kind": { "type": "video", "src": "media/t.mp4", "controls": "always" },
                  "frame": { "x": 100.0, "y": 80.0, "w": 320.0, "h": 180.0 }
                }
              ]
            }]
          }]
        }"#,
    )
    .expect("valid overlap course");
    let mut overlap_player = Player::new(&overlap_course).expect("overlap_player");
    overlap_player.handle(&Input::Start);
    let mut overlap_view = SlideView::new();
    let _ = run_click(
        &mut overlap_view,
        &overlap_player,
        &mut cache,
        &known_dur,
        None,
        &[],
    );
    assert_eq!(overlap_view.last_video_bars().len(), 2);
    let top_play = overlap_view.last_video_bars()[1].layout.play_rect.center();
    let top_click = run_click(
        &mut overlap_view,
        &overlap_player,
        &mut cache,
        &known_dur,
        Some(top_play),
        &[],
    );
    assert_eq!(
        top_click,
        vec![Input::VideoPlayPause {
            object: "top_vid".to_owned()
        }]
    );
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

#[test]
fn m104_s8_authoring_play_and_thumb_match_interactive_video() {
    for language in ["he", "en"] {
        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        let mut course = video_course("always", "", 1.0);
        course.language = Some(language.into());
        let items = compose_authoring(&course, &course.scenes[0].slides[0], None);
        let t = SlideTransform::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0)),
            course.slide_size,
        )
        .expect("transform");
        let full = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::set_text_language(ui.ctx(), course.language.as_deref());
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
        let rtl = language == "he";
        let item = items
            .iter()
            .find(|i| matches!(i.visual, Visual::Video { .. }))
            .expect("video");
        let layout = crate::video_controls::video_controls_layout_rtl(
            t.to_screen_rect(item.rect),
            t.scale(),
            rtl,
        )
        .expect("layout");
        let seek = layout.seek_rect.expect("track");
        let x = if rtl {
            seek.right() - 4.0 * t.scale()
        } else {
            seek.left() + 4.0 * t.scale()
        };
        assert!(full.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Circle(c) if c.center.distance(pos2(x, seek.center().y)) < 1.0
        )));
        assert!(full.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == crate::icons::Icon::Play.codepoint().to_string()
                && layout.play_rect.contains(t.pos + t.galley.size() * 0.5)
        )));
        full.drop_without_applying_deltas();
    }
}

#[test]
fn m109_s4_video_bar_seek_spans_the_join_in_clip_time() {
    use crate::video_controls::{seek_clip_ms_from_pos_rtl, seek_file_ms_from_pos_rtl};
    use coursecraft_course::MediaCut;
    // Trim from 1000, removed 3000..5000, file 10000: kept clip is 7000 ms.
    let map = ClipMap::new(
        Some(Trim {
            start_ms: 1000,
            end_ms: None,
        }),
        &[MediaCut {
            start_ms: 3000,
            end_ms: 5000,
        }],
        Some(10_000),
    );
    assert_eq!(map.clip_length_ms(), Some(7000));
    let rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 20.0));
    // Left edge: first kept file position. Middle: clip 3500 is file 6500,
    // past the join, with no dead stretch for the removed part. Right
    // edge: the effective end.
    assert_eq!(
        seek_file_ms_from_pos_rtl(pos2(100.0, 10.0), rect, &map, false),
        1000
    );
    assert_eq!(
        seek_file_ms_from_pos_rtl(pos2(200.0, 10.0), rect, &map, false),
        6500
    );
    assert_eq!(
        seek_file_ms_from_pos_rtl(pos2(300.0, 10.0), rect, &map, false),
        10_000
    );
    // RTL mirrors: the right edge is the start.
    assert_eq!(
        seek_file_ms_from_pos_rtl(pos2(300.0, 10.0), rect, &map, true),
        1000
    );
    // Hostile pointers fall back to the first kept position, never panic.
    assert_eq!(
        seek_file_ms_from_pos_rtl(pos2(f32::NAN, 10.0), rect, &map, false),
        1000
    );
    assert_eq!(
        seek_clip_ms_from_pos_rtl(pos2(150.0, 10.0), rect, 7000, false),
        Some(1750)
    );
    assert_eq!(
        seek_clip_ms_from_pos_rtl(pos2(f32::INFINITY, 10.0), rect, u64::MAX, false),
        None
    );
    let hostile = ClipMap::new(
        None,
        &[MediaCut {
            start_ms: 0,
            end_ms: u64::MAX,
        }],
        Some(u64::MAX),
    );
    let _ = seek_file_ms_from_pos_rtl(pos2(200.0, 10.0), rect, &hostile, false);
    let _ = seek_file_ms_from_pos_rtl(pos2(200.0, 10.0), rect, &hostile, true);
}

#[test]
fn m109_s4_focus_keyboard_steps_in_clip_time_and_sends_file_time() {
    let course = video_course(
        "always",
        r#", "trim": { "start_ms": 1000 }, "cuts": [{ "start_ms": 3000, "end_ms": 5000 }]"#,
        1.0,
    );
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer_open = false;
    let mut run_key = |focus: &mut FocusManager, key: Key, modifiers: Modifiers| -> Vec<Input> {
        let mut raw = egui::RawInput::default();
        raw.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        raw.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        });
        let mut out = Vec::new();
        let full = ctx.run_ui(raw, |ui| {
            out = focus.update(ui, &player, false, false, &mut drawer_open, None);
        });
        full.drop_without_applying_deltas();
        out
    };
    let _ = run_key(&mut focus, Key::Tab, Modifiers::NONE);
    let _ = run_key(&mut focus, Key::Tab, Modifiers::NONE);
    let _ = run_key(&mut focus, Key::Tab, Modifiers::NONE);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::VideoControl {
            object: "vid".to_owned(),
            control: VideoControlKind::Seek,
        })
    );
    // Bar at clip position 2000 (file 5000, just past the join): kept clip
    // is file 1000..11000 minus the cut, 8000 ms long.
    let rect = Rect::from_min_size(pos2(100.0, 80.0), vec2(480.0, 270.0));
    let layout = video_controls_layout(rect, 1.0).expect("layout");
    focus.set_video_bars(vec![VideoBarView {
        object: "vid".to_owned(),
        video_rect: rect,
        layout,
        colors: VideoBarColors::from_player(&player),
        playing: false,
        muted: false,
        trim_start_ms: 1000,
        clip_end_ms: Some(11_000),
        elapsed_ms: 2000,
        duration_ms: Some(8000),
        clip_map: ClipMap::new(
            Some(Trim {
                start_ms: 1000,
                end_ms: None,
            }),
            &[coursecraft_course::MediaCut {
                start_ms: 3000,
                end_ms: 5000,
            }],
            Some(11_000),
        ),
        time_text: "0:02 / 0:08".to_owned(),
        focused_control: Some(VideoControlKind::Seek),
        scale: 1.0,
    }]);
    // ArrowRight steps 5000 ms of clip time: clip 7000 is file 10000.
    let right = run_key(&mut focus, Key::ArrowRight, Modifiers::NONE);
    assert!(
        right.contains(&Input::VideoSeek {
            object: "vid".to_owned(),
            ms: 10_000,
            duration_ms: Some(11_000),
        }),
        "clip step converted to file time: {right:?}"
    );
    // Home goes to the first kept position; End to the effective end.
    let home = run_key(&mut focus, Key::Home, Modifiers::NONE);
    assert!(home.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 1000,
        duration_ms: Some(11_000),
    }));
    let end = run_key(&mut focus, Key::End, Modifiers::NONE);
    assert!(end.contains(&Input::VideoSeek {
        object: "vid".to_owned(),
        ms: 11_000,
        duration_ms: Some(11_000),
    }));
}
