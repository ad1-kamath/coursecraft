use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{MediaCache, MediaDriver, MediaFetch, MediaSignal, MediaSource};
use coursecraft_course::{BACKGROUND_AUDIO_ID, Course};
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{MediaBackend, MediaFailure, MediaKind, NullBackend};
use serde_json::{Value, json};

struct Ready;
impl MediaSource for Ready {
    fn get(&self, _: &str) -> MediaFetch {
        MediaFetch::Ready(vec![1].into())
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("../tests/data/m100-media.json")).unwrap()
}

fn send(player: &mut Player<'_>, driver: &mut MediaDriver, input: Input) {
    let effects = player.handle(&input);
    assert!(driver.apply(player, &effects, Some(&Ready)).is_empty());
}

fn start(course: &Course) -> (Player<'_>, MediaDriver, NullBackend) {
    let mut player = Player::new(course).unwrap();
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    send(&mut player, &mut driver, Input::Start);
    (player, driver, backend)
}

fn dispatch(player: &mut Player<'_>, driver: &mut MediaDriver, signals: Vec<MediaSignal>) -> usize {
    let mut count = 0;
    for signal in signals {
        if let Some(input) = driver.current_input(signal) {
            send(player, driver, input);
            count += 1;
        }
    }
    count
}

#[test]
fn m100_s16d_batch_and_exit_ignore_old_ends_and_failures() {
    for exit in [false, true] {
        for failure in [
            None,
            Some(MediaFailure::LoadFailed),
            Some(MediaFailure::AutoplayBlocked),
        ] {
            let mut data = fixture();
            let second = &mut data["scenes"][0]["slides"][1];
            second["objects"][0]["kind"]["src"] = json!("other.mp4");
            if !exit {
                second["triggers"] = json!([]);
            }
            let course = serde_json::from_value(data).unwrap();
            let (mut player, mut driver, backend) = start(&course);
            backend.mark_ended("w");
            if let Some(failure) = failure {
                backend.mark_failed("v", failure);
            } else {
                backend.mark_ended("v");
            }
            let batch = driver.poll(Some(&Ready));
            assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
            assert_eq!(player.current_slide().unwrap().id, "b");
            assert!(!player.state().exited);
            assert!(player.is_media_playing("v") && backend.is_playing("v"));
        }
    }
}

#[test]
fn m100_s16d_background_survives_jump_and_same_slide_ends_once() {
    for jump in [true, false] {
        let mut data = fixture();
        data["background_audio"] = json!({"src":"music.wav","loop":false});
        if !jump {
            data["scenes"][0]["slides"][0]["triggers"] = json!([]);
        }
        let course = serde_json::from_value(data).unwrap();
        let (mut player, mut driver, backend) = start(&course);
        for id in ["w", "v", "v", BACKGROUND_AUDIO_ID] {
            backend.mark_ended(id);
        }
        let batch = driver.poll(Some(&Ready));
        assert_eq!(
            dispatch(&mut player, &mut driver, batch),
            if jump { 2 } else { 3 }
        );
        assert!(!player.is_media_playing(BACKGROUND_AUDIO_ID));
        assert_eq!(player.is_media_playing("v"), jump);
        assert!(!player.state().exited);
    }
}

#[test]
fn m100_s16d_replay_ignores_first_end() {
    let course = serde_json::from_value(fixture()).unwrap();
    let (mut player, mut driver, backend) = start(&course);
    backend.mark_ended("v");
    let batch = driver.poll(None);
    assert_eq!(batch.len(), 1);
    for _ in 0..2 {
        send(
            &mut player,
            &mut driver,
            Input::VideoPlayPause { object: "v".into() },
        );
    }
    assert_eq!(dispatch(&mut player, &mut driver, batch), 0);
    assert!(player.is_media_playing("v") && backend.is_playing("v"));
}

#[test]
fn m100_s16d_time_and_lottie_batches_cannot_end_replacement() {
    for lottie in [false, true] {
        let mut data = fixture();
        let slides = &mut data["scenes"][0]["slides"];
        for slide in slides.as_array_mut().unwrap() {
            for obj in slide["objects"].as_array_mut().unwrap() {
                obj["kind"] = if lottie {
                    json!({"type":"lottie","src":"bad.json","autoplay":true})
                } else {
                    json!({"type":"video","src":"v.mp4","autoplay":true,"trim":{"start_ms":0,"end_ms":3000},
                        "cues":[{"id":"q","name":"Q","at_ms":1000}]})
                };
            }
        }
        let course = serde_json::from_value(data).unwrap();
        let (mut player, mut driver, _) = start(&course);
        let reports = if lottie {
            let mut cache = MediaCache::default();
            let _ = cache.lottie_view("bad.json", &Ready);
            cache.lottie_ended(&player)
        } else {
            driver.media_time_inputs(&player, 4000)
        };
        assert_eq!(reports.len(), 2);
        let batch = driver.signals(reports);
        assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
        assert_eq!(player.current_slide().unwrap().id, "b");
        assert!(!player.state().exited && player.is_media_playing("v"));
    }
}

#[test]
fn m100_s16d_box_preserves_trimmed_audio_video_and_learner_pause() {
    for kind in ["audio", "video"] {
        for file in ["same", "other"] {
            for paused in [false, true] {
                let mut data = fixture();
                let slides = &mut data["scenes"][0]["slides"];
                slides[0]["objects"][1]["kind"] = json!({"type":kind,"src":"same","autoplay":true,
                    "volume":0.6,"trim":{"start_ms":2000}});
                if kind == "video" {
                    slides[0]["objects"][1]["kind"]["controls"] = json!("always");
                }
                slides[1]["objects"][0]["kind"] = json!({"type":kind,"src":file,"autoplay":true,
                    "volume":0.3,"trim":{"start_ms":800}});
                slides[0]["triggers"] = json!([
                    {"when":{"event":"click","object":"w"},"action":{"action":"lightbox_slide","slide":"b"}},
                    {"when":{"event":"click","object":"v"},"action":{"action":"toggle_media","object":"v"}}
                ]);
                let course = serde_json::from_value(data).unwrap();
                let (mut player, mut driver, backend) = start(&course);
                driver.set_rate(1.5);
                driver.set_volume(0.7);
                backend.set_position_ms("v", 5000);
                let toggle = Input::Click { object: "v".into() };
                if kind == "video" {
                    send(
                        &mut player,
                        &mut driver,
                        Input::VideoToggleMute { object: "v".into() },
                    );
                }
                if paused {
                    send(&mut player, &mut driver, toggle.clone());
                }
                send(
                    &mut player,
                    &mut driver,
                    Input::Click { object: "w".into() },
                );
                assert!(player.lightbox_open());
                assert_eq!(backend.position_ms("v"), Some(800));
                assert_eq!(backend.object_volume("v"), Some(0.3));
                backend.set_position_ms("v", 9000);
                send(&mut player, &mut driver, Input::CloseLightbox);
                if paused {
                    assert!(!backend.is_playing("v"));
                    send(&mut player, &mut driver, toggle);
                }
                assert!(backend.is_playing("v"));
                assert_eq!(backend.position_ms("v"), Some(5000));
                assert_eq!(
                    backend.object_volume("v"),
                    Some(if kind == "video" { 0.0 } else { 0.6 })
                );
                assert_eq!(backend.volume(), 0.7);
                assert!(
                    backend
                        .recorded_play_rates()
                        .iter()
                        .filter(|(id, _)| id == "v")
                        .skip(1)
                        .all(|(_, rate)| *rate == 1.5)
                );
            }
        }
    }
}

struct DecodingBackend {
    inner: NullBackend,
    decoding: Arc<AtomicBool>,
}

impl MediaBackend for DecodingBackend {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        if object == "v" {
            self.decoding.store(true, Ordering::Relaxed);
        }
        self.inner.play(object, src, kind, bytes);
    }

    fn pause(&mut self, object: &str) {
        self.inner.pause(object);
    }

    fn stop(&mut self, object: &str) {
        if object == "v" {
            self.decoding.store(false, Ordering::Relaxed);
        }
        self.inner.stop(object);
    }

    fn stop_all(&mut self) {
        self.decoding.store(false, Ordering::Relaxed);
        self.inner.stop_all();
    }

    fn seek(&mut self, object: &str, ms: u64) {
        self.inner.seek(object, ms);
    }

    fn set_volume(&mut self, volume: f32) {
        self.inner.set_volume(volume);
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        self.inner.set_object_volume(object, volume);
    }

    fn set_rate(&mut self, rate: f32) {
        self.inner.set_rate(rate);
    }

    fn take_ended(&mut self) -> Vec<String> {
        self.inner.take_ended()
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        self.inner.take_failures()
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        self.inner.position_ms(object)
    }

    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
        self.inner.layout_video(object, rect);
    }

    fn is_video_decoding(&self, object: &str) -> bool {
        object == "v" && self.decoding.load(Ordering::Relaxed)
    }
}

#[test]
fn m100_s16d_box_uses_decoded_position_after_pending_cued_video() {
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"][1]["kind"] = json!({
        "type": "video",
        "src": "same.mp4",
        "autoplay": true,
        "controls": "always",
        "trim": {"start_ms": 2000},
        "cues": [{"id": "q", "name": "Q", "at_ms": 4000}]
    });
    slides[0]["triggers"] = json!([
        {"when": {"event": "click", "object": "w"}, "action": {"action": "lightbox_slide", "slide": "b"}}
    ]);
    slides[1]["objects"][0]["kind"] = json!({
        "type": "video",
        "src": "other.mp4",
        "autoplay": true
    });
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let decoding = Arc::new(AtomicBool::new(false));
    let mut driver = MediaDriver::new().with_backend(Box::new(DecodingBackend {
        inner: backend.clone(),
        decoding: Arc::clone(&decoding),
    }));

    // Frame 0 with pending bytes (as in Editor Preview) seeds the fallback clock.
    let effects = player.handle(&Input::Start);
    assert!(driver.apply(&player, &effects, None).is_empty());
    assert!(!decoding.load(Ordering::Relaxed));

    // Bytes arrive in poll(), starting real decoding; advance to 5000 ms.
    assert!(driver.poll(Some(&Ready)).is_empty());
    assert!(decoding.load(Ordering::Relaxed));
    backend.set_position_ms("v", 5000);

    send(
        &mut player,
        &mut driver,
        Input::Click { object: "w".into() },
    );
    assert!(player.lightbox_open());
    assert_eq!(backend.position_ms("v"), Some(0));
    send(&mut player, &mut driver, Input::CloseLightbox);
    assert!(backend.is_playing("v"));
    assert_eq!(backend.position_ms("v"), Some(5000));
}

#[test]
fn m100_s16d_box_natural_end_clears_lightbox_track_for_paused_base() {
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"][1]["kind"] = json!({
        "type": "video",
        "src": "same.mp4",
        "autoplay": true,
        "controls": "always",
        "trim": {"start_ms": 2000}
    });
    slides[0]["triggers"] = json!([
        {"when": {"event": "click", "object": "w"}, "action": {"action": "lightbox_slide", "slide": "b"}},
        {"when": {"event": "click", "object": "v"}, "action": {"action": "toggle_media", "object": "v"}}
    ]);
    slides[1]["objects"][0]["kind"] = json!({
        "type": "video",
        "src": "other.mp4",
        "autoplay": true
    });
    slides[1]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let (mut player, mut driver, backend) = start(&course);
    backend.set_position_ms("v", 5000);
    let toggle = Input::Click { object: "v".into() };
    send(&mut player, &mut driver, toggle.clone());

    send(
        &mut player,
        &mut driver,
        Input::Click { object: "w".into() },
    );
    assert!(player.lightbox_open());
    backend.set_position_ms("v", 9000);
    backend.mark_ended("v");
    let batch = driver.poll(Some(&Ready));
    assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
    assert!(!player.is_media_playing("v"));

    let calls_before_close = backend.recorded_calls().len();
    send(&mut player, &mut driver, Input::CloseLightbox);
    assert!(
        backend.recorded_calls()[calls_before_close..]
            .iter()
            .any(|call| call == "stop:v"),
        "closing a lightbox after natural end must stop the lightbox track: {:?}",
        &backend.recorded_calls()[calls_before_close..]
    );
    assert!(!backend.is_playing("v"));
    assert_eq!(backend.position_ms("v"), None);

    send(&mut player, &mut driver, toggle);
    assert!(backend.is_playing("v"));
    assert_eq!(backend.position_ms("v"), Some(5000));
}

struct RetrySpy(RefCell<Vec<String>>);
impl MediaSource for RetrySpy {
    fn get(&self, _: &str) -> MediaFetch {
        MediaFetch::Ready(vec![1].into())
    }
    fn retry(&self, src: &str) {
        self.0.borrow_mut().push(src.to_owned());
    }
}

#[test]
fn m100_s16d_held_failure_clears_on_end_and_slide_change() {
    // 1. Same-poll end + failure on the same slide and across a slide jump.
    for jump in [false, true] {
        let mut data = fixture();
        if !jump {
            data["scenes"][0]["slides"][0]["triggers"] = json!([]);
        }
        data["scenes"][0]["slides"][1]["objects"][0]["kind"]["src"] = json!("other.mp4");
        data["scenes"][0]["slides"][1]["objects"][0]["kind"]["autoplay"] = json!(false);
        let course: Course = serde_json::from_value(data).unwrap();
        let mut player = Player::new(&course).unwrap();
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        driver.set_hold_failures(true);
        let spy = RetrySpy(RefCell::new(Vec::new()));
        let effects = player.handle(&Input::Start);
        assert!(driver.apply(&player, &effects, Some(&spy)).is_empty());

        if jump {
            backend.mark_ended("w");
        }
        backend.mark_ended("v");
        backend.mark_failed("v", MediaFailure::LoadFailed);
        let batch = driver.poll(Some(&spy));
        assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
        assert_eq!(
            player.current_slide().unwrap().id,
            if jump { "b" } else { "a" }
        );
        assert_eq!(driver.issue(), None);
        assert!(spy.0.borrow().is_empty());
    }

    // 2. Earlier held failure on slide a clears on slide jump (no leak or spurious retry
    //    on slide b's autoplaying "v"), while background audio's held failure survives.
    let mut data = fixture();
    data["background_audio"] = json!({"src": "music.wav", "loop": false});
    data["scenes"][0]["slides"][1]["objects"][0]["kind"]["src"] = json!("other.mp4");
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    let spy = RetrySpy(RefCell::new(Vec::new()));
    let effects = player.handle(&Input::Start);
    assert!(driver.apply(&player, &effects, Some(&spy)).is_empty());

    backend.mark_failed("v", MediaFailure::LoadFailed);
    backend.mark_failed(BACKGROUND_AUDIO_ID, MediaFailure::AutoplayBlocked);
    assert!(driver.poll(Some(&spy)).is_empty());
    assert!(driver.issue().is_some());

    backend.mark_ended("w");
    let batch = driver.poll(Some(&spy));
    for signal in batch {
        if let Some(input) = driver.current_input(signal) {
            let effects = player.handle(&input);
            assert!(driver.apply(&player, &effects, Some(&spy)).is_empty());
        }
    }
    assert_eq!(player.current_slide().unwrap().id, "b");
    assert_eq!(
        driver.issue(),
        Some((BACKGROUND_AUDIO_ID, MediaFailure::AutoplayBlocked))
    );
    assert!(spy.0.borrow().is_empty());

    // 3. Earlier held failure clears when that play ends naturally via current_input.
    backend.mark_ended(BACKGROUND_AUDIO_ID);
    let batch = driver.poll(Some(&spy));
    assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
    assert_eq!(driver.issue(), None);
}

#[test]
fn m100_s16d_box_untrimmed_starts_at_zero_and_forgets_saved_position() {
    // Part (a): untrimmed lightbox clip with the same file starts at 0, not base's 5000 ms.
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"][1]["kind"] = json!({
        "type": "video",
        "src": "same.mp4",
        "autoplay": true,
        "controls": "always",
        "trim": {"start_ms": 2000}
    });
    slides[0]["triggers"] = json!([
        {"when": {"event": "click", "object": "w"}, "action": {"action": "lightbox_slide", "slide": "b"}}
    ]);
    slides[1]["objects"][0]["kind"] = json!({
        "type": "video",
        "src": "same.mp4",
        "autoplay": true
    });
    slides[1]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let (mut player, mut driver, backend) = start(&course);
    backend.set_position_ms("v", 5000);
    send(
        &mut player,
        &mut driver,
        Input::Click { object: "w".into() },
    );
    assert!(player.lightbox_open());
    assert!(backend.is_playing("v"));
    assert_eq!(backend.position_ms("v"), Some(0));

    // Part (b): stop, seek, restart, and slide change forget a paused base clip's saved 5000 ms.
    enum Invalidate {
        Stop,
        Seek,
        Restart,
        SlideChange,
    }
    for path in [
        Invalidate::Stop,
        Invalidate::Seek,
        Invalidate::Restart,
        Invalidate::SlideChange,
    ] {
        let mut data = fixture();
        let slides = &mut data["scenes"][0]["slides"];
        slides[0]["objects"][1]["kind"] = json!({
            "type": "video",
            "src": "same.mp4",
            "autoplay": true,
            "controls": "always"
        });
        slides[0]["objects"].as_array_mut().unwrap().push(json!({
            "id": "btn_stop",
            "frame": {"x": 200, "y": 0, "w": 50, "h": 50},
            "kind": {"type": "shape", "shape": "rectangle", "fill": "#ffffff"}
        }));
        slides[0]["objects"].as_array_mut().unwrap().push(json!({
            "id": "btn_restart",
            "frame": {"x": 260, "y": 0, "w": 50, "h": 50},
            "kind": {"type": "shape", "shape": "rectangle", "fill": "#ffffff"}
        }));
        slides[0]["triggers"] = json!([
            {"when": {"event": "click", "object": "w"}, "action": {"action": "lightbox_slide", "slide": "b"}},
            {"when": {"event": "click", "object": "v"}, "action": {"action": "toggle_media", "object": "v"}},
            {"when": {"event": "click", "object": "btn_stop"}, "action": {"action": "stop_media", "object": "v"}},
            {"when": {"event": "click", "object": "btn_restart"}, "action": {"action": "restart_course"}}
        ]);
        slides[1]["objects"][0]["kind"] = json!({
            "type": "video",
            "src": "same.mp4",
            "autoplay": true
        });
        slides[1]["triggers"] = json!([]);
        let course: Course = serde_json::from_value(data).unwrap();
        let (mut player, mut driver, backend) = start(&course);
        backend.set_position_ms("v", 5000);
        // Pause base "v", open lightbox, then close it so 5000 ms sits in pending_seeks.
        send(
            &mut player,
            &mut driver,
            Input::Click { object: "v".into() },
        );
        send(
            &mut player,
            &mut driver,
            Input::Click { object: "w".into() },
        );
        send(&mut player, &mut driver, Input::CloseLightbox);
        assert!(!backend.is_playing("v"));

        match path {
            Invalidate::Stop => {
                send(
                    &mut player,
                    &mut driver,
                    Input::Click {
                        object: "btn_stop".into(),
                    },
                );
                send(
                    &mut player,
                    &mut driver,
                    Input::Click { object: "v".into() },
                );
                assert!(backend.is_playing("v"));
                assert_eq!(backend.position_ms("v"), Some(0));
            }
            Invalidate::Seek => {
                send(
                    &mut player,
                    &mut driver,
                    Input::VideoSeek {
                        object: "v".into(),
                        ms: 1200,
                        duration_ms: Some(10_000),
                    },
                );
                send(
                    &mut player,
                    &mut driver,
                    Input::Click { object: "v".into() },
                );
                assert!(backend.is_playing("v"));
                assert_eq!(backend.position_ms("v"), Some(1200));
            }
            Invalidate::Restart => {
                send(
                    &mut player,
                    &mut driver,
                    Input::Click {
                        object: "btn_restart".into(),
                    },
                );
                assert!(backend.is_playing("v"));
                assert_eq!(backend.position_ms("v"), Some(0));
            }
            Invalidate::SlideChange => {
                send(&mut player, &mut driver, Input::Next);
                assert_eq!(player.current_slide().unwrap().id, "b");
                assert!(backend.is_playing("v"));
                assert_eq!(backend.position_ms("v"), Some(0));
            }
        }
    }
}

struct Missing;
impl MediaSource for Missing {
    fn get(&self, _: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

#[test]
fn m100_s16e_missing_cued_desktop_video_ends_and_advances_slide() {
    for has_cues in [true, false] {
        let mut data = fixture();
        let slides = &mut data["scenes"][0]["slides"];
        slides[0]["objects"] = json!([{
            "id": "v",
            "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
            "kind": {
                "type": "video",
                "src": "v.mp4",
                "autoplay": true,
                "controls": "always",
                "trim": {"start_ms": 2000},
                "cues": if has_cues {
                    json!([{"id": "q", "at_ms": 6000, "name": "Q"}])
                } else {
                    json!([])
                }
            }
        }]);
        slides[0]["triggers"] = json!([{
            "when": {"event": "media_ends", "object": "v"},
            "action": {"action": "jump_to_slide", "target": {"id": "b"}}
        }]);
        slides[1]["objects"] = json!([]);
        slides[1]["triggers"] = json!([]);
        let course: Course = serde_json::from_value(data).unwrap();
        let mut player = Player::new(&course).unwrap();
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));

        let start = player.handle(&Input::Start);
        let followups = driver.apply(&player, &start, Some(&Missing));
        assert_eq!(followups, vec![Input::MediaEnded { object: "v".into() }]);
        assert!(driver.poll(Some(&Missing)).is_empty());
        assert!(driver.media_time_inputs(&player, 7000).is_empty());

        for input in followups {
            let fx = player.handle(&input);
            assert!(driver.apply(&player, &fx, Some(&Missing)).is_empty());
        }
        assert_eq!(player.current_slide().unwrap().id, "b");
        assert!(!player.is_media_playing("v"));
        assert!(!backend.is_playing("v"));
    }
}

struct DurationBackend {
    inner: NullBackend,
    duration: Option<u64>,
}

impl MediaBackend for DurationBackend {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        self.inner.play(object, src, kind, bytes);
    }
    fn pause(&mut self, object: &str) {
        self.inner.pause(object);
    }
    fn stop(&mut self, object: &str) {
        self.inner.stop(object);
    }
    fn stop_all(&mut self) {
        self.inner.stop_all();
    }
    fn seek(&mut self, object: &str, ms: u64) {
        self.inner.seek(object, ms);
    }
    fn set_volume(&mut self, volume: f32) {
        self.inner.set_volume(volume);
    }
    fn set_object_volume(&mut self, object: &str, volume: f32) {
        self.inner.set_object_volume(object, volume);
    }
    fn set_rate(&mut self, rate: f32) {
        self.inner.set_rate(rate);
    }
    fn take_ended(&mut self) -> Vec<String> {
        self.inner.take_ended()
    }
    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        self.inner.take_failures()
    }
    fn position_ms(&self, object: &str) -> Option<u64> {
        self.inner.position_ms(object)
    }
    fn duration_ms(&self, _object: &str) -> Option<u64> {
        self.duration
    }
    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
        self.inner.layout_video(object, rect);
    }
}

#[test]
fn m100_s16e_simulated_cued_video_ends_at_duration_or_trim_and_fails_without_either() {
    for (duration, trim_end, expect_immediate_fail) in [
        (Some(4000), None, false),
        (None, Some(3000), false),
        (None, None, true),
    ] {
        let mut data = fixture();
        let slides = &mut data["scenes"][0]["slides"];
        slides[0]["objects"] = json!([{
            "id": "v",
            "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
            "kind": {
                "type": "video",
                "src": "v.mp4",
                "autoplay": true,
                "trim": trim_end.map_or_else(|| json!(null), |e| json!({"start_ms": 0, "end_ms": e})),
                "cues": [{"id": "q", "at_ms": 1000, "name": "Q"}]
            }
        }]);
        slides[0]["triggers"] = json!([{
            "when": {"event": "media_ends", "object": "v"},
            "action": {"action": "jump_to_slide", "target": {"id": "b"}}
        }]);
        slides[1]["objects"] = json!([]);
        slides[1]["triggers"] = json!([]);
        let course: Course = serde_json::from_value(data).unwrap();
        let mut player = Player::new(&course).unwrap();
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(DurationBackend {
            inner: backend,
            duration,
        }));

        let start = player.handle(&Input::Start);
        let followups = driver.apply(&player, &start, Some(&Ready));
        if expect_immediate_fail {
            assert_eq!(followups, vec![Input::MediaEnded { object: "v".into() }]);
            for input in followups {
                let fx = player.handle(&input);
                let _ = driver.apply(&player, &fx, Some(&Ready));
            }
            assert_eq!(player.current_slide().unwrap().id, "b");
            continue;
        }
        assert!(followups.is_empty());
        let reports = driver.media_time_inputs(&player, 4500);
        let signals = driver.signals(reports);
        let _ = dispatch(&mut player, &mut driver, signals);
        assert_eq!(player.current_slide().unwrap().id, "b");
    }
}

#[test]
fn m109_s4_simulated_clock_skips_the_removed_part() {
    // A cued video that cannot be decoded falls back to the simulated
    // clock; with a removed part that clock must advance in clip time, so
    // its file positions jump over the cut and never rest inside it.
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "v.mp4",
            "autoplay": true,
            "cuts": [{"start_ms": 1000, "end_ms": 3000}],
            "cues": [{"id": "q", "at_ms": 3500, "name": "Q"}]
        }
    }]);
    slides[0]["triggers"] = json!([]);
    slides[1]["objects"] = json!([]);
    slides[1]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(DurationBackend {
        inner: backend,
        duration: Some(6000),
    }));

    let start = player.handle(&Input::Start);
    let followups = driver.apply(&player, &start, Some(&Ready));
    assert!(
        followups.is_empty(),
        "simulated clock starts: {followups:?}"
    );

    // 1500 ms of clip time lands at file 3500 (1000 kept, cut, then 500 more).
    let reports = driver.media_time_inputs(&player, 1500);
    assert_eq!(
        reports,
        vec![Input::MediaTime {
            object: "v".to_owned(),
            at_ms: 3500.0,
        }],
        "the simulated clock jumps over the removed part"
    );
    // Run to the kept end (4000 ms of clip in total): the clock reaches
    // the effective file end and reports the clip ended.
    let reports = driver.media_time_inputs(&player, 2500);
    assert!(
        reports.contains(&Input::MediaEnded {
            object: "v".to_owned()
        }),
        "simulated clock ends at the effective end: {reports:?}"
    );
}

#[test]
fn m100_s16e_retry_restores_trim_seek_and_settings() {
    for failure in [MediaFailure::LoadFailed, MediaFailure::AutoplayBlocked] {
        // 1. Trimmed clip: retry restores trim.start_ms and volume/mute/rate.
        let mut data = fixture();
        let slides = &mut data["scenes"][0]["slides"];
        slides[0]["objects"] = json!([{
            "id": "v",
            "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
            "kind": {
                "type": "video",
                "src": "v.mp4",
                "autoplay": true,
                "controls": "always",
                "volume": 0.4,
                "trim": {"start_ms": 2000}
            }
        }]);
        slides[0]["triggers"] = json!([]);
        let course: Course = serde_json::from_value(data).unwrap();
        let mut player = Player::new(&course).unwrap();
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        driver.set_hold_failures(true);
        driver.set_volume(0.75);
        driver.set_rate(1.5);
        send(&mut player, &mut driver, Input::Start);
        send(
            &mut player,
            &mut driver,
            Input::VideoToggleMute { object: "v".into() },
        );

        let calls_before = backend.recorded_calls().len();
        backend.mark_failed("v", failure);
        assert!(driver.poll(Some(&Ready)).is_empty());
        assert_eq!(driver.issue(), Some(("v", failure)));
        assert!(driver.retry(&player, "v", Some(&Ready)).is_empty());
        assert_eq!(driver.issue(), None);
        assert_eq!(backend.position_ms("v"), Some(2000));
        let retry_calls = &backend.recorded_calls()[calls_before..];
        let play_idx = retry_calls
            .iter()
            .position(|c| c.starts_with("play:v:"))
            .expect("retry plays");
        let seek_idx = retry_calls
            .iter()
            .position(|c| c == "seek:v:2000")
            .expect("retry seeks to trim start");
        assert!(
            seek_idx > play_idx,
            "seek must happen after replacement starts"
        );
        assert_eq!(backend.volume(), 0.75);
        assert_eq!(backend.object_volume("v"), Some(0.0));
        assert_eq!(
            backend.recorded_play_rates().last(),
            Some(&("v".into(), 1.5))
        );

        // Unmute and seek by learner, then fail and retry -> uses learner's seek.
        send(
            &mut player,
            &mut driver,
            Input::VideoToggleMute { object: "v".into() },
        );
        send(
            &mut player,
            &mut driver,
            Input::VideoSeek {
                object: "v".into(),
                ms: 5500,
                duration_ms: Some(10_000),
            },
        );
        backend.mark_failed("v", failure);
        assert!(driver.poll(Some(&Ready)).is_empty());
        assert!(driver.retry(&player, "v", Some(&Ready)).is_empty());
        assert_eq!(backend.position_ms("v"), Some(5500));
        assert_eq!(backend.object_volume("v"), Some(0.4));
    }

    // 2. Untrimmed clip without seek: retry sends no needless seek.
    let mut data = fixture();
    data["scenes"][0]["slides"][0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {"type": "video", "src": "v.mp4", "autoplay": true}
    }]);
    data["scenes"][0]["slides"][0]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    send(&mut player, &mut driver, Input::Start);
    let calls_before = backend.recorded_calls().len();
    backend.mark_failed("v", MediaFailure::LoadFailed);
    assert!(driver.poll(Some(&Ready)).is_empty());
    assert!(driver.retry(&player, "v", Some(&Ready)).is_empty());
    let retry_calls = &backend.recorded_calls()[calls_before..];
    assert!(
        !retry_calls.iter().any(|c| c.starts_with("seek:v:")),
        "untrimmed retry must not send a needless seek: {retry_calls:?}"
    );
}

#[test]
fn m100_s16e_lottie_and_video_same_id_across_slides() {
    // Video on slide a, Lottie with same id on slide b -> old video stops.
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {"type": "video", "src": "v.mp4", "autoplay": true, "trim": {"start_ms": 2000}}
    }]);
    slides[0]["triggers"] = json!([]);
    slides[1]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {"type": "lottie", "src": "b.json", "autoplay": true}
    }]);
    let course: Course = serde_json::from_value(data).unwrap();
    let (mut player, mut driver, backend) = start(&course);
    assert!(backend.is_playing("v"));
    send(&mut player, &mut driver, Input::Next);
    assert_eq!(player.current_slide().unwrap().id, "b");
    assert!(!backend.is_playing("v"));

    // Reverse: Lottie on slide a, video with same id on slide b -> video plays.
    let mut rev = fixture();
    let rev_slides = &mut rev["scenes"][0]["slides"];
    rev_slides[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {"type": "lottie", "src": "a.json", "autoplay": true}
    }]);
    rev_slides[0]["triggers"] = json!([]);
    rev_slides[1]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {"type": "video", "src": "v.mp4", "autoplay": true}
    }]);
    let rev_course: Course = serde_json::from_value(rev).unwrap();
    let (mut rev_player, mut rev_driver, rev_backend) = start(&rev_course);
    assert!(!rev_backend.is_playing("v"));
    send(&mut rev_player, &mut rev_driver, Input::Next);
    assert_eq!(rev_player.current_slide().unwrap().id, "b");
    assert!(rev_player.is_media_playing("v"));
    assert!(rev_backend.is_playing("v"));
}

struct AsyncDecodeBackend {
    inner: NullBackend,
    decoding: Arc<AtomicBool>,
    error: Arc<AtomicBool>,
}

impl MediaBackend for AsyncDecodeBackend {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        if object == "v" {
            self.decoding.store(true, Ordering::Relaxed);
            self.error.store(false, Ordering::Relaxed);
        }
        self.inner.play(object, src, kind, bytes);
    }

    fn pause(&mut self, object: &str) {
        self.inner.pause(object);
    }

    fn stop(&mut self, object: &str) {
        if object == "v" {
            self.decoding.store(false, Ordering::Relaxed);
            self.error.store(false, Ordering::Relaxed);
        }
        self.inner.stop(object);
    }

    fn stop_all(&mut self) {
        self.decoding.store(false, Ordering::Relaxed);
        self.error.store(false, Ordering::Relaxed);
        self.inner.stop_all();
    }

    fn seek(&mut self, object: &str, ms: u64) {
        self.inner.seek(object, ms);
    }

    fn set_volume(&mut self, volume: f32) {
        self.inner.set_volume(volume);
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        self.inner.set_object_volume(object, volume);
    }

    fn set_rate(&mut self, rate: f32) {
        self.inner.set_rate(rate);
    }

    fn take_ended(&mut self) -> Vec<String> {
        self.inner.take_ended()
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        self.inner.take_failures()
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        self.inner.position_ms(object)
    }

    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
        self.inner.layout_video(object, rect);
    }

    fn is_video_decoding(&self, object: &str) -> bool {
        object == "v" && self.decoding.load(Ordering::Relaxed)
    }

    fn video_error(&self, object: &str) -> Option<&str> {
        (object == "v" && self.error.load(Ordering::Relaxed)).then_some("decode failed")
    }
}

#[test]
fn m100_s16e_pending_cued_video_ends_on_natural_end_and_async_decode_failure() {
    // Case A: pending cued video starts decoding on Ready, then ends naturally.
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "v.mp4",
            "autoplay": true,
            "trim": {"start_ms": 0, "end_ms": 5000},
            "cues": [{"id": "q", "at_ms": 1000, "name": "Q"}]
        }
    }]);
    slides[0]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let decoding = Arc::new(AtomicBool::new(false));
    let mut driver = MediaDriver::new().with_backend(Box::new(DecodingBackend {
        inner: backend.clone(),
        decoding: Arc::clone(&decoding),
    }));

    let fx = player.handle(&Input::Start);
    assert!(driver.apply(&player, &fx, None).is_empty());
    assert!(!decoding.load(Ordering::Relaxed));
    assert!(driver.poll(Some(&Ready)).is_empty());
    assert!(decoding.load(Ordering::Relaxed));

    decoding.store(false, Ordering::Relaxed);
    backend.mark_ended("v");
    let inputs: Vec<Input> = driver
        .poll(Some(&Ready))
        .into_iter()
        .filter_map(|s| driver.current_input(s))
        .collect();
    assert_eq!(inputs, vec![Input::MediaEnded { object: "v".into() }]);
    assert!(driver.media_time_inputs(&player, 5000).is_empty());

    // Case B: pending cued video without trim.end_ms or duration_ms fails asynchronously on worker.
    let mut data_b = fixture();
    let slides_b = &mut data_b["scenes"][0]["slides"];
    slides_b[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "bad.mp4",
            "autoplay": true,
            "cues": [{"id": "q", "at_ms": 1000, "name": "Q"}]
        }
    }]);
    slides_b[0]["triggers"] = json!([]);
    let course_b: Course = serde_json::from_value(data_b).unwrap();
    let mut player_b = Player::new(&course_b).unwrap();
    let backend_b = NullBackend::new();
    let decoding_b = Arc::new(AtomicBool::new(false));
    let error_b = Arc::new(AtomicBool::new(false));
    let mut driver_b = MediaDriver::new().with_backend(Box::new(AsyncDecodeBackend {
        inner: backend_b.clone(),
        decoding: Arc::clone(&decoding_b),
        error: Arc::clone(&error_b),
    }));

    let fx_b = player_b.handle(&Input::Start);
    assert!(driver_b.apply(&player_b, &fx_b, None).is_empty());
    assert!(!decoding_b.load(Ordering::Relaxed));
    assert!(driver_b.poll(Some(&Ready)).is_empty());
    assert!(decoding_b.load(Ordering::Relaxed));

    error_b.store(true, Ordering::Relaxed);
    decoding_b.store(false, Ordering::Relaxed);
    backend_b.mark_ended("v");
    let inputs_b: Vec<Input> = driver_b
        .poll(Some(&Ready))
        .into_iter()
        .filter_map(|s| driver_b.current_input(s))
        .collect();
    assert_eq!(inputs_b, vec![Input::MediaEnded { object: "v".into() }]);
    assert!(driver_b.media_time_inputs(&player_b, 5000).is_empty());
}

#[test]
fn m100_s16e_stale_cued_sim_ends_does_not_hang_next_slide_and_preserves_seek() {
    // Part 1: cued trimmed video on slide a ends naturally and jumps to slide b,
    // where a non-cued untrimmed video with the same id fails asynchronously.
    let mut data = fixture();
    let slides = &mut data["scenes"][0]["slides"];
    slides[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "a.mp4",
            "autoplay": true,
            "trim": {"start_ms": 0, "end_ms": 5000},
            "cues": [{"id": "q", "at_ms": 1000, "name": "Q"}]
        }
    }]);
    slides[0]["triggers"] = json!([{
        "when": {"event": "media_ends", "object": "v"},
        "action": {"action": "jump_to_slide", "target": {"id": "b"}}
    }]);
    slides[1]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "b.mp4",
            "autoplay": true
        }
    }]);
    slides[1]["triggers"] = json!([]);
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let decoding = Arc::new(AtomicBool::new(false));
    let error = Arc::new(AtomicBool::new(false));
    let mut driver = MediaDriver::new().with_backend(Box::new(AsyncDecodeBackend {
        inner: backend.clone(),
        decoding: Arc::clone(&decoding),
        error: Arc::clone(&error),
    }));

    send(&mut player, &mut driver, Input::Start);
    assert!(decoding.load(Ordering::Relaxed));

    decoding.store(false, Ordering::Relaxed);
    backend.mark_ended("v");
    let batch = driver.poll(Some(&Ready));
    assert_eq!(dispatch(&mut player, &mut driver, batch), 1);
    assert_eq!(player.current_slide().unwrap().id, "b");
    assert!(decoding.load(Ordering::Relaxed));

    error.store(true, Ordering::Relaxed);
    decoding.store(false, Ordering::Relaxed);
    backend.mark_ended("v");
    let inputs: Vec<Input> = driver
        .poll(Some(&Ready))
        .into_iter()
        .filter_map(|s| driver.current_input(s))
        .collect();
    assert_eq!(inputs, vec![Input::MediaEnded { object: "v".into() }]);

    // Part 2: async decode fallback preserves a learner seek applied while live.
    let mut data_2 = fixture();
    let slides_2 = &mut data_2["scenes"][0]["slides"];
    slides_2[0]["objects"] = json!([{
        "id": "v",
        "frame": {"x": 0, "y": 0, "w": 640, "h": 360},
        "kind": {
            "type": "video",
            "src": "a.mp4",
            "autoplay": true,
            "controls": "always",
            "trim": {"start_ms": 0, "end_ms": 5000},
            "cues": [{"id": "q", "at_ms": 1000, "name": "Q"}]
        }
    }]);
    slides_2[0]["triggers"] = json!([]);
    let course_2: Course = serde_json::from_value(data_2).unwrap();
    let mut player_2 = Player::new(&course_2).unwrap();
    let backend_2 = NullBackend::new();
    let decoding_2 = Arc::new(AtomicBool::new(false));
    let error_2 = Arc::new(AtomicBool::new(false));
    let mut driver_2 = MediaDriver::new().with_backend(Box::new(AsyncDecodeBackend {
        inner: backend_2.clone(),
        decoding: Arc::clone(&decoding_2),
        error: Arc::clone(&error_2),
    }));

    send(&mut player_2, &mut driver_2, Input::Start);
    assert!(decoding_2.load(Ordering::Relaxed));
    send(
        &mut player_2,
        &mut driver_2,
        Input::VideoSeek {
            object: "v".into(),
            ms: 3000,
            duration_ms: Some(10_000),
        },
    );

    error_2.store(true, Ordering::Relaxed);
    decoding_2.store(false, Ordering::Relaxed);
    backend_2.mark_ended("v");
    assert!(driver_2.poll(Some(&Ready)).is_empty());
    assert_eq!(
        driver_2.media_time_inputs(&player_2, 500),
        vec![Input::MediaTime {
            object: "v".into(),
            at_ms: 3500.0,
        }]
    );
}

/// A cue-bearing cut clip that falls back to the simulated clock: after it
/// ends at a trailing cut, the runtime's skip seek to the cut's end must not
/// leave a stale pending seek that makes the replay start at the end of the
/// file and fire every cue at once.
#[test]
#[ignore = "break-it hunt bug, fixed in b4"]
fn huntm109_d_simulated_trailing_cut_replay_does_not_start_at_end() {
    let mut data = json!({
        "schema_version": 1,
        "id": "hunt-d-sim",
        "title": "Hunt D sim",
        "variables": [
            { "name": "hit", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 20000,
                "objects": [{
                    "id": "v",
                    "frame": { "x": 0.0, "y": 0.0, "w": 640.0, "h": 360.0 },
                    "kind": {
                        "type": "video",
                        "src": "v.mp4",
                        "autoplay": true,
                        "cuts": [{ "start_ms": 2000, "end_ms": 4000 }],
                        "cues": [{ "id": "q", "at_ms": 1000.0, "name": "Q" }]
                    }
                }],
                "triggers": [{
                    "when": { "event": "cue_reached", "object": "v", "cue": "q" },
                    "action": { "action": "set_variable", "variable": "hit", "op": "add", "value": 1 }
                }]
            }]
        }]
    });
    data["scenes"][0]["slides"][0]["objects"][0]["frame"] =
        json!({"x":0.0,"y":0.0,"w":640.0,"h":360.0});
    let course: Course = serde_json::from_value(data).unwrap();
    let mut player = Player::new(&course).unwrap();
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(DurationBackend {
        inner: backend,
        duration: Some(4000),
    }));
    let start = player.handle(&Input::Start);
    let followups = driver.apply(&player, &start, Some(&Ready));
    assert!(followups.is_empty(), "simulated start: {followups:?}");
    // Advance simulated time past the trailing cut's effective end (2000).
    let reports = driver.media_time_inputs(&player, 5000);
    let signals = driver.signals(reports);
    assert_eq!(dispatch(&mut player, &mut driver, signals), 2);
    assert!(!player.is_media_playing("v"));
    // Replay the video from stopped.
    send(
        &mut player,
        &mut driver,
        Input::VideoPlayPause { object: "v".into() },
    );
    assert!(player.is_media_playing("v"));
    let reports = driver.media_time_inputs(&player, 16);
    assert!(
        !reports
            .iter()
            .any(|i| matches!(i, Input::MediaEnded { object } if object == "v")),
        "replay started at the end of the clip: {reports:?}"
    );
    let at = reports.iter().find_map(|i| match i {
        Input::MediaTime { object, at_ms } if object == "v" => Some(*at_ms),
        _ => None,
    });
    assert!(
        at.is_some_and(|ms| ms < 1000.0),
        "replay clock must start at the first kept position, got {reports:?}"
    );
}
