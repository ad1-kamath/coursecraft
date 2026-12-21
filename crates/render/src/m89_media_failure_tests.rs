//! M89: a media failure is not "media ended". Load failures, blocked autoplay and a
//! real end stay three different things in the driver.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_playback::{MediaFailure, NullBackend};

use crate::media::{MediaFetch, MediaSource};
use crate::media_driver::MediaDriver;

const COURSE: &str = r#"{
  "schema_version": 1,
  "id": "m89-media",
  "title": "Media",
  "scenes": [{
    "id": "sc1",
    "title": "Scene",
    "slides": [{
      "id": "s1",
      "title": "Slide",
      "duration_ms": 5000,
      "objects": [{
        "id": "aud1",
        "kind": { "type": "audio", "src": "media/narration.mp3", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
      }]
    }]
  }]
}"#;

/// A source whose files can be added after the first look, like a fetch that
/// failed and then succeeded.
struct LateSource(RefCell<HashMap<String, Vec<u8>>>, RefCell<Vec<String>>);

impl LateSource {
    fn new(files: HashMap<String, Vec<u8>>) -> Self {
        Self(RefCell::new(files), RefCell::default())
    }
}

impl MediaSource for LateSource {
    fn retry(&self, src: &str) {
        self.1.borrow_mut().push(src.to_owned());
    }

    fn get(&self, src: &str) -> MediaFetch {
        match self.0.borrow().get(src) {
            Some(bytes) => MediaFetch::Ready(Arc::from(bytes.as_slice())),
            None => MediaFetch::Missing,
        }
    }
}

fn ended(inputs: &[Input]) -> usize {
    inputs
        .iter()
        .filter(|input| matches!(input, Input::MediaEnded { .. }))
        .count()
}

fn plays(backend: &NullBackend) -> usize {
    backend
        .recorded_calls()
        .iter()
        .filter(|call| call.starts_with("play:") || call.starts_with("resume:"))
        .count()
}

#[test]
fn m89_default_driver_still_ends_a_failed_play_so_triggers_never_hang() {
    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = LateSource::new(HashMap::new());
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend));
    // Missing bytes: ended right away, as before (editor preview, desktop player).
    let followups = driver.apply(&player, &effects, Some(&source));
    assert_eq!(ended(&followups), 1);
    assert!(driver.issue().is_none());
}

#[test]
fn m89_held_missing_bytes_are_a_failure_not_an_end_and_retry_plays_them() {
    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = LateSource::new(HashMap::new());
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);

    let followups = driver.apply(&player, &effects, Some(&source));
    assert_eq!(ended(&followups), 0, "a failed load is not an end");
    assert_eq!(driver.issue(), Some(("aud1", MediaFailure::LoadFailed)));
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(plays(&backend), 0);

    // The file is there on the second try: Retry starts it and clears the issue.
    source
        .0
        .borrow_mut()
        .insert("media/narration.mp3".into(), vec![1, 2, 3]);
    let retried = driver.retry(&player, "aud1", Some(&source));
    assert_eq!(
        *source.1.borrow(),
        vec!["media/narration.mp3".to_owned()],
        "a failed load asks the source to forget the failure"
    );
    assert_eq!(ended(&retried), 0);
    assert!(driver.issue().is_none());
    assert_eq!(plays(&backend), 1);

    // A retry with nothing to retry does nothing.
    assert!(driver.retry(&player, "aud1", Some(&source)).is_empty());
    assert_eq!(plays(&backend), 1);
}

#[test]
fn m89_blocked_autoplay_waits_for_a_tap_and_a_real_end_still_ends() {
    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = LateSource::new(HashMap::from([(
        "media/narration.mp3".to_owned(),
        vec![1, 2, 3],
    )]));
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    let _ = driver.apply(&player, &effects, Some(&source));
    assert_eq!(plays(&backend), 1);

    // The browser refuses to autoplay: no end, a tap-to-play issue.
    backend.mark_failed("aud1", MediaFailure::AutoplayBlocked);
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(
        driver.issue(),
        Some(("aud1", MediaFailure::AutoplayBlocked))
    );

    // The tap plays it again (the same track, inside the gesture) and clears the issue.
    let tapped = driver.retry(&player, "aud1", Some(&source));
    assert!(
        source.1.borrow().is_empty(),
        "a blocked play refetches nothing"
    );
    assert_eq!(ended(&tapped), 0);
    assert!(driver.issue().is_none());
    assert_eq!(plays(&backend), 2);

    // It plays to the end: that, and only that, is "ended".
    backend.mark_ended("aud1");
    assert_eq!(driver.poll(Some(&source)).len(), 1);
}

#[test]
fn m89_load_failure_from_the_backend_is_kept_apart_and_stop_clears_it() {
    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = LateSource::new(HashMap::from([("media/narration.mp3".to_owned(), vec![9])]));
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    let _ = driver.apply(&player, &effects, Some(&source));

    backend.mark_failed("aud1", MediaFailure::LoadFailed);
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(driver.issue(), Some(("aud1", MediaFailure::LoadFailed)));

    // Retry drops the broken track and plays again.
    let _ = driver.retry(&player, "aud1", Some(&source));
    assert!(backend.recorded_calls().contains(&"stop:aud1".to_string()));
    assert_eq!(plays(&backend), 2);

    // Without hold, the same failures end the media (the old behaviour).
    let backend = NullBackend::new();
    let mut plain = MediaDriver::new().with_backend(Box::new(backend.clone()));
    let _ = plain.apply(&player, &effects, Some(&source));
    backend.mark_failed("aud1", MediaFailure::AutoplayBlocked);
    assert_eq!(plain.poll(Some(&source)).len(), 1);
    assert!(plain.issue().is_none());
}

#[test]
fn m89_fix_pausing_clears_a_held_failure_prompt() {
    use coursecraft_logic::{Effect, MediaOp};
    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = LateSource::new(HashMap::from([("media/narration.mp3".to_owned(), vec![1])]));
    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    let _ = driver.apply(&player, &effects, Some(&source));
    backend.mark_failed("aud1", MediaFailure::AutoplayBlocked);
    let _ = driver.poll(Some(&source));
    assert!(driver.issue().is_some());

    let pause = Effect::Media {
        object: "aud1".to_owned(),
        op: MediaOp::Pause,
    };
    let _ = driver.apply(&player, &[pause], Some(&source));
    assert!(driver.issue().is_none(), "no prompt while paused");
    let plays_before = plays(&backend);
    // A late tap on the gone prompt does nothing.
    assert!(driver.retry(&player, "aud1", Some(&source)).is_empty());
    assert_eq!(plays(&backend), plays_before);
}

const STREAM_COURSE: &str = r#"{
  "schema_version": 1,
  "id": "m90-stream-media",
  "title": "Stream Media",
  "scenes": [{
    "id": "sc1",
    "title": "Scene",
    "slides": [{
      "id": "s1",
      "title": "Slide",
      "duration_ms": 5000,
      "objects": [
        {
          "id": "aud1",
          "kind": { "type": "audio", "src": "media/narration.mp3", "autoplay": true },
          "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        },
        {
          "id": "vid1",
          "kind": { "type": "video", "src": "media/clip.mp4", "autoplay": false },
          "frame": { "x": 50.0, "y": 50.0, "w": 320.0, "h": 180.0 }
        }
      ]
    }]
  }]
}"#;

struct StreamSource {
    get_calls: std::cell::Cell<usize>,
    retries: RefCell<Vec<String>>,
}

impl StreamSource {
    fn new() -> Self {
        Self {
            get_calls: std::cell::Cell::new(0),
            retries: RefCell::default(),
        }
    }
}

impl MediaSource for StreamSource {
    fn retry(&self, src: &str) {
        self.retries.borrow_mut().push(src.to_owned());
    }

    fn get(&self, _src: &str) -> MediaFetch {
        self.get_calls.set(self.get_calls.get() + 1);
        MediaFetch::Missing
    }

    fn stream_url(&self, src: &str) -> Option<String> {
        Some(format!("media/{src}"))
    }
}

#[derive(Clone, Default)]
struct StreamBackend {
    inner: Arc<RefCell<StreamBackendState>>,
}

#[derive(Default)]
struct StreamBackendState {
    play_urls: Vec<(String, String, coursecraft_playback::MediaKind, String)>,
    events: Vec<String>,
    failures: Vec<(String, MediaFailure)>,
    ended: Vec<String>,
    stopped: Vec<String>,
    repaint_cb: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl coursecraft_playback::MediaBackend for StreamBackend {
    fn play(
        &mut self,
        _object: &str,
        _src: &str,
        _kind: coursecraft_playback::MediaKind,
        _bytes: Arc<[u8]>,
    ) {
    }
    fn play_url(
        &mut self,
        object: &str,
        src: &str,
        kind: coursecraft_playback::MediaKind,
        url: &str,
    ) -> bool {
        let mut state = self.inner.borrow_mut();
        state
            .play_urls
            .push((object.to_owned(), src.to_owned(), kind, url.to_owned()));
        state.events.push(format!("play_url:{object}:{url}"));
        true
    }
    fn set_repaint_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.inner.borrow_mut().repaint_cb = Some(cb);
    }
    fn pause(&mut self, _object: &str) {}
    fn stop(&mut self, object: &str) {
        let mut state = self.inner.borrow_mut();
        state.stopped.push(object.to_owned());
        state.events.push(format!("stop:{object}"));
    }
    fn stop_all(&mut self) {}
    fn seek(&mut self, object: &str, ms: u64) {
        self.inner
            .borrow_mut()
            .events
            .push(format!("seek:{object}:{ms}"));
    }
    fn set_volume(&mut self, _volume: f32) {}
    fn take_ended(&mut self) -> Vec<String> {
        std::mem::take(&mut self.inner.borrow_mut().ended)
    }
    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        std::mem::take(&mut self.inner.borrow_mut().failures)
    }
    fn position_ms(&self, _object: &str) -> Option<u64> {
        None
    }
    fn layout_video(&mut self, _object: &str, _rect: Option<[f32; 4]>) {}
}

#[test]
fn m100_s16c_rate_at_streamed_buffered_and_deferred_starts() {
    let mut raw: serde_json::Value = serde_json::from_str(STREAM_COURSE).unwrap();
    raw["background_audio"] = serde_json::json!({"src":"music.mp3"});
    let slides = &mut raw["scenes"][0]["slides"];
    let mut second = slides[0].clone();
    second["id"] = "second".into();
    second["objects"][1]["kind"]["autoplay"] = true.into();
    second["objects"][1]["kind"]["controls"] = "always".into();
    let mut layer_audio = second["objects"][0].clone();
    layer_audio["id"] = "layer_audio".into();
    second["layers"] = serde_json::json!([{"id":"layer","name":"Layer","objects":[layer_audio]}]);
    second["triggers"] = serde_json::json!([
        {"when":{"event":"timeline_starts"},"action":{"action":"show_layer","layer":"layer"}},
        {"when":{"event":"click","object":"vid1"},"action":{"action":"lightbox_slide","slide":"box"}}
    ]);
    let mut lightbox = slides[0].clone();
    lightbox["id"] = "box".into();
    lightbox["objects"][0]["id"] = "box_audio".into();
    slides.as_array_mut().unwrap().extend([second, lightbox]);
    let course: Course = serde_json::from_value(raw).unwrap();
    let stream = StreamSource::new();
    let bytes = LateSource::new(
        ["media/narration.mp3", "media/clip.mp4", "music.mp3"]
            .map(|src| (src.to_owned(), vec![1]))
            .into(),
    );
    for source in [Some(&stream as &dyn MediaSource), Some(&bytes), None] {
        let mut player = Player::new(&course).unwrap();
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        driver.set_rate(2.0);
        for input in [
            Input::Start,
            Input::Next,
            Input::Click {
                object: "vid1".into(),
            },
        ] {
            let effects = player.handle(&input);
            assert!(driver.apply(&player, &effects, source).is_empty());
            if source.is_none() {
                assert!(driver.pending_len() > 0);
                assert!(driver.poll(Some(&bytes)).is_empty());
            }
        }
        assert!(player.lightbox_open());
        let rates = backend.recorded_play_rates();
        for id in [
            "vid1",
            "layer_audio",
            "box_audio",
            coursecraft_course::BACKGROUND_AUDIO_ID,
        ] {
            assert!(rates.iter().any(|(object, _)| object == id), "{rates:?}");
        }
        assert_eq!(rates.iter().filter(|(id, _)| id == "aud1").count(), 2);
        for (object, rate) in rates {
            assert_eq!(
                rate,
                if object == coursecraft_course::BACKGROUND_AUDIO_ID {
                    1.0
                } else {
                    2.0
                }
            );
        }
    }
    assert_eq!(stream.get_calls.get(), 0);
}

#[test]
fn m90_t2_media_driver_streams_via_play_url_and_keeps_m89_states() {
    use coursecraft_logic::{Effect, MediaOp};
    use coursecraft_playback::MediaKind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let course = Course::from_json(STREAM_COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = StreamSource::new();
    let backend = StreamBackend::default();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);

    // Repaint callback is forwarded to the backend.
    let repaints = Arc::new(AtomicUsize::new(0));
    let repaints_cb = Arc::clone(&repaints);
    driver.set_repaint_callback(Arc::new(move || {
        repaints_cb.fetch_add(1, Ordering::Relaxed);
    }));
    if let Some(cb) = backend.inner.borrow().repaint_cb.as_ref() {
        cb();
    }
    assert_eq!(repaints.load(Ordering::Relaxed), 1);

    // Autoplay audio and pre-seeked video stream via play_url without get().
    assert_eq!(ended(&driver.apply(&player, &effects, Some(&source))), 0);
    let vid_effects = [
        Effect::MediaSeek {
            object: "vid1".to_owned(),
            ms: 2500,
        },
        Effect::Media {
            object: "vid1".to_owned(),
            op: MediaOp::Play,
        },
    ];
    assert_eq!(
        ended(&driver.apply(&player, &vid_effects, Some(&source))),
        0
    );
    assert_eq!(
        source.get_calls.get(),
        0,
        "streamed media must not call get()"
    );
    assert_eq!(driver.pending_len(), 0);
    assert_eq!(
        backend.inner.borrow().play_urls,
        vec![
            (
                "aud1".to_owned(),
                "media/narration.mp3".to_owned(),
                MediaKind::Audio,
                "media/media/narration.mp3".to_owned(),
            ),
            (
                "vid1".to_owned(),
                "media/clip.mp4".to_owned(),
                MediaKind::Video,
                "media/media/clip.mp4".to_owned(),
            ),
        ]
    );
    let events = backend.inner.borrow().events.clone();
    assert_eq!(
        &events[events.len() - 2..],
        &[
            "play_url:vid1:media/media/clip.mp4".to_owned(),
            "seek:vid1:2500".to_owned(),
        ],
        "pending seek must run after streamed play_url"
    );

    // LoadFailed -> shows Retry; retry() stops the failed track and calls play_url.
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::LoadFailed));
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(driver.issue(), Some(("aud1", MediaFailure::LoadFailed)));
    assert_eq!(ended(&driver.retry(&player, "aud1", Some(&source))), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped, vec!["aud1".to_owned()]);
    assert_eq!(
        *source.retries.borrow(),
        vec!["media/narration.mp3".to_owned()]
    );

    // AutoplayBlocked -> retry() resumes without stopping or counting as ended.
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::AutoplayBlocked));
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(
        driver.issue(),
        Some(("aud1", MediaFailure::AutoplayBlocked))
    );
    assert_eq!(ended(&driver.retry(&player, "aud1", Some(&source))), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped.len(), 1);
    assert_eq!(backend.inner.borrow().play_urls.len(), 4);

    // Real end -> fires MediaEnded normally for both audio and video.
    {
        let mut state = backend.inner.borrow_mut();
        state.ended.push("aud1".to_owned());
        state.ended.push("vid1".to_owned());
    }
    assert_eq!(driver.poll(Some(&source)).len(), 2);
    assert_eq!(source.get_calls.get(), 0);
}

#[test]
fn m90_t2_fresh_play_after_load_failed_stops_errored_track_but_not_autoplay_blocked() {
    use coursecraft_logic::{Effect, MediaOp};

    let course = Course::from_json(STREAM_COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = StreamSource::new();
    let backend = StreamBackend::default();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);

    let _ = driver.apply(&player, &effects, Some(&source));
    let fresh_play = Effect::Media {
        object: "aud1".to_owned(),
        op: MediaOp::Play,
    };

    // LoadFailed followed by a fresh Play effect (not driver.retry) must stop
    // the errored track and notify source.retry() before calling play_url.
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::LoadFailed));
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(driver.issue(), Some(("aud1", MediaFailure::LoadFailed)));
    let replayed = driver.apply(&player, std::slice::from_ref(&fresh_play), Some(&source));
    assert_eq!(ended(&replayed), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped, vec!["aud1".to_owned()]);
    assert_eq!(
        *source.retries.borrow(),
        vec!["media/narration.mp3".to_owned()]
    );
    let events = backend.inner.borrow().events.clone();
    assert_eq!(
        &events[events.len() - 2..],
        &[
            "stop:aud1".to_owned(),
            "play_url:aud1:media/media/narration.mp3".to_owned(),
        ],
        "fresh Play after LoadFailed must stop before re-streaming"
    );

    // Contrast: AutoplayBlocked followed by a fresh Play effect keeps the
    // healthy track without calling stop() or source.retry().
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::AutoplayBlocked));
    assert!(driver.poll(Some(&source)).is_empty());
    assert_eq!(
        driver.issue(),
        Some(("aud1", MediaFailure::AutoplayBlocked))
    );
    let resumed = driver.apply(&player, std::slice::from_ref(&fresh_play), Some(&source));
    assert_eq!(ended(&resumed), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped.len(), 1);
    assert_eq!(source.retries.borrow().len(), 1);
    assert_eq!(backend.inner.borrow().play_urls.len(), 3);
}

#[test]
fn picked_video_restarts_failed_stream_only_when_available() {
    let course = Course::from_json(STREAM_COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let source = StreamSource::new();
    let backend = StreamBackend::default();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);
    let play = coursecraft_logic::Effect::Media {
        object: "vid1".into(),
        op: coursecraft_logic::MediaOp::Play,
    };
    let _ = driver.apply(&player, &[play], Some(&source));
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("vid1".into(), MediaFailure::LoadFailed));
    let _ = driver.poll(Some(&source));
    driver.retry_sources(&player, &["other.mp4".into()], &source);
    assert!(driver.issue().is_some());
    driver.retry_sources(&player, &["media/clip.mp4".into()], &source);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped, ["vid1"]);
}
