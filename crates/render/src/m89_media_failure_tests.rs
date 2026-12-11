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
    assert_eq!(ended(&driver.poll(Some(&source))), 0);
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
    assert_eq!(ended(&driver.poll(Some(&source))), 0);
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
    assert_eq!(ended(&driver.poll(Some(&source))), 1);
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
    assert_eq!(ended(&driver.poll(Some(&source))), 0);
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
    assert_eq!(ended(&plain.poll(Some(&source))), 1);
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

#[test]
fn m90_t2_media_driver_streams_via_play_url_and_keeps_m89_states() {
    use coursecraft_playback::{MediaBackend, MediaKind};
    use std::cell::Cell;

    struct StreamSource {
        get_calls: Cell<usize>,
    }

    impl MediaSource for StreamSource {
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
        play_urls: Vec<(String, String, String)>,
        failures: Vec<(String, MediaFailure)>,
        ended: Vec<String>,
        stopped: Vec<String>,
    }

    impl MediaBackend for StreamBackend {
        fn play(&mut self, _object: &str, _src: &str, _kind: MediaKind, _bytes: Arc<[u8]>) {}
        fn play_url(&mut self, object: &str, src: &str, _kind: MediaKind, url: &str) -> bool {
            self.inner.borrow_mut().play_urls.push((
                object.to_owned(),
                src.to_owned(),
                url.to_owned(),
            ));
            true
        }
        fn pause(&mut self, _object: &str) {}
        fn stop(&mut self, object: &str) {
            self.inner.borrow_mut().stopped.push(object.to_owned());
        }
        fn stop_all(&mut self) {}
        fn seek(&mut self, _object: &str, _ms: u64) {}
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

    let course = Course::from_json(COURSE).expect("course");
    let mut player = Player::new(&course).expect("player");
    let effects = player.handle(&Input::Start);
    let source = StreamSource {
        get_calls: Cell::new(0),
    };
    let backend = StreamBackend::default();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.set_hold_failures(true);

    let followups = driver.apply(&player, &effects, Some(&source));
    assert_eq!(ended(&followups), 0);
    assert_eq!(
        source.get_calls.get(),
        0,
        "streamed media must not call get()"
    );
    assert_eq!(driver.pending_len(), 0);
    assert_eq!(
        backend.inner.borrow().play_urls,
        vec![(
            "aud1".to_owned(),
            "media/narration.mp3".to_owned(),
            "media/media/narration.mp3".to_owned()
        )]
    );

    // LoadFailed -> shows Retry, retries via play_url after stop().
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::LoadFailed));
    assert_eq!(ended(&driver.poll(Some(&source))), 0);
    assert_eq!(driver.issue(), Some(("aud1", MediaFailure::LoadFailed)));
    let retried = driver.retry(&player, "aud1", Some(&source));
    assert_eq!(ended(&retried), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped, vec!["aud1".to_owned()]);
    assert_eq!(backend.inner.borrow().play_urls.len(), 2);

    // AutoplayBlocked -> resumes without stopping or counting as ended.
    backend
        .inner
        .borrow_mut()
        .failures
        .push(("aud1".to_owned(), MediaFailure::AutoplayBlocked));
    assert_eq!(ended(&driver.poll(Some(&source))), 0);
    assert_eq!(
        driver.issue(),
        Some(("aud1", MediaFailure::AutoplayBlocked))
    );
    let resumed = driver.retry(&player, "aud1", Some(&source));
    assert_eq!(ended(&resumed), 0);
    assert!(driver.issue().is_none());
    assert_eq!(backend.inner.borrow().stopped.len(), 1);
    assert_eq!(backend.inner.borrow().play_urls.len(), 3);

    // Real end -> fires MediaEnded normally.
    backend.inner.borrow_mut().ended.push("aud1".to_owned());
    let done = driver.poll(Some(&source));
    assert_eq!(ended(&done), 1);
    assert_eq!(source.get_calls.get(), 0);
}
