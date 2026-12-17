use crate::{MediaCache, MediaDriver, MediaFetch, MediaSignal, MediaSource};
use coursecraft_course::{BACKGROUND_AUDIO_ID, Course};
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{MediaBackend, MediaFailure, NullBackend};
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
