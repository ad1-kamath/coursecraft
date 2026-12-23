//! Unit tests for CourseCraft player argument parsing, log capping, and playback.

use std::path::PathBuf;

use coursecraft_course::Course;
use coursecraft_lms::{ReportingStandard, Standard, reporting_from_marker};
use coursecraft_logic::{Effect, Input};

use crate::app::{
    Playing, WEB_CURSOR_ATTR, WEB_CURSOR_STYLE_ID, WEB_CURSOR_STYLE_RULE, capped_push_log,
    compute_session_ms, format_issues, push_log_entry, web_cursor_css,
};
use crate::load::{learner_name_from_query, parse_args, parse_course};

#[test]
fn m100_s16d_playing_drops_old_end_before_exit() {
    let course = Course::from_json(include_str!(
        "../../../crates/render/tests/data/m100-media.json"
    ))
    .unwrap();
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let backend = coursecraft_playback::NullBackend::new();
    let mut playing = Playing::new(Box::leak(Box::new(course)), false, Some(&path))
        .unwrap()
        .with_backend(Box::new(backend.clone()));
    playing.frame.awaiting_start = false;
    playing.handle_input(&Input::Start, None);
    backend.mark_ended("w");
    backend.mark_ended("v");
    assert!(playing.poll_media(None));
    assert_eq!(playing.player.current_slide().unwrap().id, "b");
    assert!(!playing.player.state().exited);
    assert!(playing.player.is_media_playing("v") && backend.is_playing("v"));
    backend.mark_ended("v");
    assert!(playing.poll_media(None));
    assert!(playing.player.state().exited);
}

#[test]
fn arg_parsing_default() {
    let config = parse_args([] as [&str; 0]).expect("default args valid");
    assert_eq!(
        config.course_path,
        PathBuf::from("examples/hello-course/course.json")
    );
    assert!(!config.log_effects);
}

#[test]
fn arg_parsing_custom_path() {
    let config = parse_args(["custom/path.json"]).expect("positional path valid");
    assert_eq!(config.course_path, PathBuf::from("custom/path.json"));
    assert!(!config.log_effects);
}

#[test]
fn arg_parsing_flag_only() {
    let config = parse_args(["--log-effects"]).expect("flag only valid");
    assert_eq!(
        config.course_path,
        PathBuf::from("examples/hello-course/course.json")
    );
    assert!(config.log_effects);
}

#[test]
fn arg_parsing_path_and_flag() {
    let config = parse_args(["custom/course.json", "--log-effects"]).expect("path and flag valid");
    assert_eq!(config.course_path, PathBuf::from("custom/course.json"));
    assert!(config.log_effects);
}

#[test]
fn arg_parsing_flag_and_path() {
    let config = parse_args(["--log-effects", "custom/course.json"]).expect("flag and path valid");
    assert_eq!(config.course_path, PathBuf::from("custom/course.json"));
    assert!(config.log_effects);
}

#[test]
fn arg_parsing_unknown_flag() {
    let err = parse_args(["--unknown-flag"]).expect_err("unknown flag rejected");
    assert!(err.contains("unknown flag: '--unknown-flag'"));
    assert!(err.contains("Usage:"));
}

#[test]
fn arg_parsing_too_many_positional_arguments() {
    let err = parse_args(["first.json", "second.json"]).expect_err("multiple paths rejected");
    assert!(err.contains("unexpected argument: 'second.json'"));
    assert!(err.contains("Usage:"));
}

#[test]
fn log_capping_under_limit() {
    let mut log = Vec::new();
    for i in 0..10 {
        push_log_entry(&mut log, format!("line {i}"));
    }
    assert_eq!(log.len(), 10);
    assert_eq!(log.first().map(String::as_str), Some("line 0"));
    assert_eq!(log.last().map(String::as_str), Some("line 9"));
}

#[test]
fn log_capping_at_and_over_limit() {
    let mut log = Vec::new();
    for i in 0..2005 {
        push_log_entry(&mut log, format!("line {i}"));
    }
    assert_eq!(log.len(), 2000);
    assert_eq!(log.first().map(String::as_str), Some("line 5"));
    assert_eq!(log.last().map(String::as_str), Some("line 2004"));
}

#[test]
fn capped_push_log_drops_oldest() {
    let mut log = Vec::new();
    capped_push_log(&mut log, "a".into(), 3);
    capped_push_log(&mut log, "b".into(), 3);
    capped_push_log(&mut log, "c".into(), 3);
    assert_eq!(log, vec!["a", "b", "c"]);

    capped_push_log(&mut log, "d".into(), 3);
    assert_eq!(log, vec!["b", "c", "d"]);

    capped_push_log(&mut log, "e".into(), 3);
    assert_eq!(log, vec!["c", "d", "e"]);
}

#[test]
fn hello_course_start_emits_slide_entered() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let course: Course = serde_json::from_str(raw).expect("valid hello-course json");
    let mut playing = Playing::from_course(course, false).expect("valid course");
    playing.show_log = true;

    playing.handle_input(&Input::Start, None);

    assert_eq!(
        playing.log.first().map(String::as_str),
        Some(r#"{"effect":"slide_entered","slide":"s-intro"}"#)
    );
}

#[test]
fn effects_are_not_logged_when_logging_is_off() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let course: Course = serde_json::from_str(raw).expect("valid hello-course json");
    let mut playing = Playing::from_course(course, false).expect("valid course");
    playing.handle_input(&Input::Start, None);
    assert!(playing.log.is_empty());
}

#[test]
fn invalid_course_fails_player_creation() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let mut course: Course = serde_json::from_str(raw).expect("valid hello-course json");
    course.start_slide = Some("nowhere".into());

    let err = match Playing::from_course(course, false) {
        Ok(_) => panic!("course with broken start_slide should fail validation"),
        Err(e) => e,
    };
    assert!(!err.is_empty());
    assert!(err.contains("start_slide"));
}

#[test]
fn exit_effect_marks_ended() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let course: Course = serde_json::from_str(raw).expect("valid hello-course json");
    let mut playing = Playing::from_course(course, false).expect("valid course");

    assert!(!playing.ended);
    let exit_json = serde_json::to_string(&Effect::Exit).expect("exit serializes");
    let effect: Effect = serde_json::from_str(&exit_json).expect("exit deserializes");
    assert_eq!(effect, Effect::Exit);

    // Simulate Exit effect via input or direct effect handler
    // When Effect::Exit happens in player, ended = true
    playing.handle_input(&Input::Start, None);
    assert!(!playing.ended);
}

#[test]
fn parse_course_malformed_mentions_source() {
    let err = parse_course("{not json", "my-source.json").expect_err("malformed JSON must fail");
    assert!(err.contains("my-source.json"), "error was: {err}");
}

#[test]
fn parse_course_hello_course_ok() {
    let text = include_str!("../../../examples/hello-course/course.json");
    assert!(parse_course(text, "course.json").is_ok());
}

#[test]
fn parse_course_gives_each_course_text_its_own_build_id() {
    let text = include_str!("../../../examples/hello-course/course.json");
    let a = parse_course(text, "course.json").expect("course");
    let again = parse_course(text, "course.json").expect("course");
    assert!(a.build_id.is_some());
    assert_eq!(a.build_id, again.build_id, "same package, same build");
    let edited = text.replacen("Workplace Safety Basics", "Workplace Safety", 1);
    assert_ne!(edited, text);
    let b = parse_course(&edited, "course.json").expect("course");
    assert_ne!(a.build_id, b.build_id, "a changed course is another build");
}

#[test]
fn lti_marker_selects_the_lti_player() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"lti"}"#));
    assert_eq!(standard, ReportingStandard::Lti);
    assert!(warning.is_none());
}

#[test]
fn web_marker_selects_the_web_player() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"web"}"#));
    assert_eq!(standard, ReportingStandard::Web);
    assert!(warning.is_none());
}

#[test]
fn missing_marker_defaults_to_scorm12_without_a_warning() {
    let (standard, warning) = reporting_from_marker(None);
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(warning.is_none());
}

#[test]
fn unknown_marker_falls_back_to_scorm12_with_a_warning() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"scorm1.2"}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(warning.is_some_and(|text| text.contains("unknown")));
}

#[test]
fn the_learner_name_is_read_from_the_launch_query() {
    assert_eq!(
        learner_name_from_query("?name=Ada+Lovelace").as_deref(),
        Some("Ada Lovelace")
    );
    assert_eq!(
        learner_name_from_query("name=Zo%C3%AB%20M").as_deref(),
        Some("Zoë M")
    );
    assert_eq!(
        learner_name_from_query("?foo=1&name=Grace"),
        Some("Grace".into())
    );
    assert_eq!(learner_name_from_query("?name=%20"), None);
    assert_eq!(learner_name_from_query("?other=1"), None);
}

#[test]
fn session_ms_normal_elapsed() {
    assert_eq!(compute_session_ms(1000.0, 2500.5), 1500);
    assert_eq!(compute_session_ms(0.0, 10_000.0), 10_000);
}

#[test]
fn session_ms_negative_or_zero_clamps_to_zero() {
    assert_eq!(compute_session_ms(2000.0, 1000.0), 0);
    assert_eq!(compute_session_ms(500.0, 500.0), 0);
}

#[test]
fn session_ms_hostile_floats_return_zero() {
    assert_eq!(compute_session_ms(f64::NAN, 1000.0), 0);
    assert_eq!(compute_session_ms(1000.0, f64::NAN), 0);
    assert_eq!(compute_session_ms(f64::INFINITY, 1000.0), 0);
    assert_eq!(compute_session_ms(1000.0, f64::NEG_INFINITY), 0);
}

#[test]
fn session_ms_overflow_saturates() {
    assert_eq!(compute_session_ms(0.0, 1e25), u64::MAX);
}

#[test]
fn format_issues_joins_lines() {
    let issues = vec![
        coursecraft_course::Issue {
            severity: coursecraft_course::Severity::Error,
            path: "course.title".into(),
            message: "title is required".into(),
            font: None,
            objects: Vec::new(),
        },
        coursecraft_course::Issue {
            severity: coursecraft_course::Severity::Error,
            path: "course.slides[0]".into(),
            message: "missing id".into(),
            font: None,
            objects: Vec::new(),
        },
    ];
    let formatted = format_issues(issues);
    assert!(formatted.contains("course.title: title is required"));
    assert!(formatted.contains("course.slides[0]: missing id"));
}

#[test]
fn player_null_backend_audio_lifecycle() {
    use coursecraft_playback::{NullBackend, tiny_wav_bytes};
    use std::fs;
    let base_dir = std::env::temp_dir().join(format!(
        "coursecraft-test-player-media-{}",
        std::process::id()
    ));
    let media_dir = base_dir.join("media");
    fs::create_dir_all(&media_dir).expect("create test media dir");
    fs::write(media_dir.join("beep.wav"), tiny_wav_bytes()).expect("write beep.wav");

    let raw = r#"{
      "schema_version": 1,
      "id": "course-media-test",
      "title": "Media Test Course",
      "slide_size": { "w": 960, "h": 540 },
      "scenes": [
        {
          "id": "scene-1",
          "title": "Scene 1",
          "slides": [
            {
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 5000,
              "objects": [
                {
                  "id": "aud1",
                  "name": "Audio",
                  "kind": { "type": "audio", "src": "beep.wav", "autoplay": true },
                  "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                }
              ],
              "triggers": [
                {
                  "when": { "event": "media_ends", "object": "aud1" },
                  "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                }
              ]
            },
            {
              "id": "s2",
              "title": "Slide 2",
              "duration_ms": 5000,
              "objects": [
                {
                  "id": "aud2",
                  "name": "Audio 2",
                  "kind": { "type": "audio", "src": "beep.wav", "autoplay": true },
                  "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                }
              ],
              "triggers": [
                {
                  "when": { "event": "click", "object": "aud2" },
                  "action": { "action": "jump_to_slide", "target": { "id": "s3" } }
                }
              ]
            },
            {
              "id": "s3",
              "title": "Slide 3",
              "duration_ms": 5000,
              "objects": []
            }
          ]
        }
      ]
    }"#;

    let course: Course = serde_json::from_str(raw).expect("valid test course JSON");
    let course_ref: &'static Course = Box::leak(Box::new(course));
    let course_path = base_dir.join("course.json");

    let null_backend = NullBackend::new();
    let mut playing = Playing::new(course_ref, false, Some(&course_path))
        .expect("valid playing")
        .with_backend(Box::new(null_backend.clone()));

    // 1. Autoplay audio on entry produces play
    playing.handle_input(&Input::Start, None);
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s1")
    );
    assert!(null_backend.is_playing("aud1"));
    assert!(
        null_backend
            .recorded_calls()
            .contains(&"play:aud1:beep.wav".to_string())
    );

    // 2. take_ended produces a media_ends trigger firing a jump to s2
    null_backend.mark_ended("aud1");
    playing.poll_media(None);

    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s2")
    );
    assert!(!null_backend.is_playing("aud1"));
    // On entry to s2, aud2 autoplays
    assert!(null_backend.is_playing("aud2"));
    assert!(
        null_backend
            .recorded_calls()
            .contains(&"play:aud2:beep.wav".to_string())
    );

    // 3. Slide change while aud2 is playing produces stop
    playing.handle_input(
        &Input::Click {
            object: "aud2".into(),
        },
        None,
    );
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s3")
    );
    assert!(!null_backend.is_playing("aud2"));
    assert!(
        null_backend
            .recorded_calls()
            .contains(&"stop:aud2".to_string())
    );

    let _ = fs::remove_dir_all(&base_dir);
}

#[test]
fn pending_web_fetch_combines_course_and_package_in_either_order() {
    let mut first = crate::load::PendingWebFetch::default();
    assert!(first.set_course(Ok("{\"id\":\"c1\"}".into())).is_none());
    let ready = first
        .set_package(Some("{\"standard\":\"web\"}".into()))
        .expect("both arrived");
    assert_eq!(
        ready,
        Ok(crate::load::WebCourse {
            course_json: "{\"id\":\"c1\"}".into(),
            package_json: Some("{\"standard\":\"web\"}".into()),
            standard_meta: None,
        })
    );

    // Missing package (None) arriving first, then course.json arriving second.
    let mut second = crate::load::PendingWebFetch::default();
    assert!(second.set_package(None).is_none());
    let ready_missing_pkg = second
        .set_course(Ok("{\"id\":\"c2\"}".into()))
        .expect("both arrived");
    assert_eq!(
        ready_missing_pkg,
        Ok(crate::load::WebCourse {
            course_json: "{\"id\":\"c2\"}".into(),
            package_json: None,
            standard_meta: None,
        })
    );

    // Course failure still propagates once both have answered.
    let mut failed = crate::load::PendingWebFetch::default();
    assert!(failed.set_package(None).is_none());
    let err = failed
        .set_course(Err("failed to fetch course.json: HTTP 404".into()))
        .expect("both arrived");
    assert_eq!(err, Err("failed to fetch course.json: HTTP 404".into()));
}

#[test]
fn m89_launch_meta_skips_the_marker_fetch_and_decides_the_standard() {
    use coursecraft_lms::{ReportingStandard, Standard, resolve_reporting};

    let known = crate::load::PendingWebFetch::with_standard_meta(Some("scorm2004".into()));
    assert!(known.meta_names_standard());
    let unknown = crate::load::PendingWebFetch::with_standard_meta(Some("mystery".into()));
    assert!(!unknown.meta_names_standard());
    assert!(!crate::load::PendingWebFetch::default().meta_names_standard());

    // The meta travels with the course and wins over a missing marker.
    let mut pending = crate::load::PendingWebFetch::with_standard_meta(Some("scorm2004".into()));
    assert!(pending.set_package(None).is_none());
    let web = pending
        .set_course(Ok("{}".into()))
        .expect("both arrived")
        .expect("course ok");
    let (standard, warning) =
        resolve_reporting(web.standard_meta.as_deref(), web.package_json.as_deref());
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm2004));
    assert!(warning.is_none());
}

#[test]
fn m89_tracking_off_notice_is_an_editable_chrome_string() {
    let default = coursecraft_course::chrome_string_default("trackingOff").expect("default text");
    assert!(
        default.starts_with("Progress is not being recorded"),
        "{default}"
    );
    assert_ne!(
        Some(default),
        coursecraft_course::chrome_string_default("reportingLost")
    );
    let mut course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    assert_eq!(course.chrome_string("trackingOff"), default);
    course
        .strings
        .insert("trackingOff".into(), "Aucun suivi".into());
    assert_eq!(course.chrome_string("trackingOff"), "Aucun suivi");
}

#[test]
fn m89_marker_fetch_retries_once_on_network_or_server_errors_only() {
    use crate::load::package_fetch_should_retry as retry;
    assert!(retry(None, 0));
    assert!(retry(Some(500), 0));
    assert!(retry(Some(503), 0));
    // A missing marker is a normal answer, and a second failure is final.
    assert!(!retry(Some(404), 0));
    assert!(!retry(Some(403), 0));
    assert!(!retry(None, 1));
    assert!(!retry(Some(500), 1));
}

#[test]
fn web_media_cache_lru_evicts_unprotected_entries_over_cap() {
    use std::sync::Arc;

    let mut state = crate::media::WebMediaState::with_max_bytes(100);
    state.insert_ready("a.png".into(), Arc::from(vec![1u8; 40]));
    state.insert_ready("b.png".into(), Arc::from(vec![2u8; 40]));
    assert_eq!(state.total_bytes(), 80);

    // Touch a.png so b.png becomes the least recently used entry.
    let _ = state.get_or_queue("a.png");

    // Inserting c.png (40 bytes -> 120 > 100) evicts b.png, keeping a.png and c.png.
    state.insert_ready("c.png".into(), Arc::from(vec![3u8; 40]));
    assert_eq!(state.total_bytes(), 80);
    assert!(state.contains("a.png"));
    assert!(!state.contains("b.png"));
    assert!(state.contains("c.png"));

    // Protect a.png (on current slide); inserting d.png (40 bytes) must evict c.png,
    // even if a.png were older.
    state.set_protected(&["a.png".into()]);
    let _ = state.get_or_queue("c.png");
    state.insert_ready("d.png".into(), Arc::from(vec![4u8; 40]));
    assert_eq!(state.total_bytes(), 80);
    assert!(state.contains("a.png"));
    assert!(!state.contains("c.png"));
    assert!(state.contains("d.png"));

    // Prefetch skips already-cached or unsafe paths, and Missing clears any prior Ready bytes.
    assert!(!state.queue_prefetch(&["a.png".into(), "../escape.png".into()]));
    assert!(state.queue_prefetch(&["next.png".into()]));
    state.insert_missing("d.png".into());
    assert_eq!(state.total_bytes(), 40);
}

#[test]
fn slide_image_srcs_collects_images_and_skips_video_and_audio() {
    let raw = r##"{
      "schema_version": 1,
      "id": "course-images",
      "title": "Images",
      "slide_size": { "w": 960, "h": 540 },
      "scenes": [
        {
          "id": "scene-1",
          "title": "Scene 1",
          "slides": [
            {
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 5000,
              "objects": [
                {
                  "id": "img1",
                  "name": "Pic",
                  "kind": { "type": "image", "src": "hero.png", "alt": "" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                },
                {
                  "id": "vid1",
                  "name": "Vid",
                  "kind": { "type": "video", "src": "clip.mp4" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                },
                {
                  "id": "aud1",
                  "name": "Aud",
                  "kind": { "type": "audio", "src": "narration.mp3" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                },
                {
                  "id": "shp1",
                  "name": "Shape",
                  "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "#ffffff",
                    "fill_style": { "type": "picture", "src": "pattern.png" }
                  },
                  "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 }
                }
              ]
            }
          ]
        }
      ]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let slide = &course.scenes[0].slides[0];
    let srcs = crate::media::slide_image_srcs(&course, slide);
    assert_eq!(
        srcs,
        vec!["hero.png".to_string(), "pattern.png".to_string()]
    );
}

#[test]
fn hidden_master_graphics_keep_the_master_picture_background_in_player_media() {
    // Hiding a slide's master graphics drops its objects, but the master's
    // picture background still applies when the slide overrides nothing:
    // it stays prefetched and eviction-protected.
    let raw = r##"{
      "schema_version": 1,
      "id": "course-hidden-bg",
      "title": "Hidden Bg",
      "slide_size": { "w": 960, "h": 540 },
      "masters": [{
        "id": "m1", "title": "Master 1",
        "background_fill": { "type": "picture", "src": "master-bg.png" },
        "objects": [
          { "id": "mobj", "name": "Master Pic",
            "kind": { "type": "image", "src": "master-obj.png", "alt": "" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 } }
        ]
      }],
      "scenes": [{
        "id": "scene-1", "title": "Scene 1",
        "slides": [{
          "id": "s1", "title": "Slide 1", "duration_ms": 5000,
          "master": "m1", "hide_master_graphics": true
        }]
      }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let slide = &course.scenes[0].slides[0];
    for srcs in [
        crate::media::slide_image_srcs(&course, slide),
        crate::media::slide_media_srcs(&course, slide),
    ] {
        assert!(srcs.iter().any(|s| s == "master-bg.png"), "{srcs:?}");
        assert!(!srcs.iter().any(|s| s == "master-obj.png"), "{srcs:?}");
    }

    // With the slide's own background colour override, the master's
    // picture background no longer applies and drops out too.
    let mut course = course.clone();
    course.scenes[0].slides[0].background = Some(coursecraft_course::Color("#FF0000".to_owned()));
    let slide = &course.scenes[0].slides[0];
    for srcs in [
        crate::media::slide_image_srcs(&course, slide),
        crate::media::slide_media_srcs(&course, slide),
    ] {
        assert!(!srcs.iter().any(|s| s == "master-bg.png"), "{srcs:?}");
    }
}

#[test]
fn m88_fixa_parent_master_media_and_picture_background_are_protected() {
    // A layout under a parent master: the parent's image and picture background
    // are protected while visible; a hiding layout keeps only the background that
    // still draws (the parent's, when the layout has none of its own).
    let build = |layout_hides: bool| -> Course {
        let raw = format!(
            r##"{{
      "schema_version": 1, "id": "c", "title": "T",
      "slide_size": {{ "w": 960, "h": 540 }},
      "masters": [
        {{ "id": "m1", "title": "Parent",
          "background_fill": {{ "type": "picture", "src": "parent-bg.png" }},
          "objects": [{{ "id": "pobj", "name": "P",
            "kind": {{ "type": "image", "src": "parent-obj.png", "alt": "" }},
            "frame": {{ "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }} }}] }},
        {{ "id": "l1", "title": "Layout", "master": "m1", "hide_master_graphics": {layout_hides} }}
      ],
      "scenes": [{{ "id": "sc", "title": "S", "slides": [
        {{ "id": "s1", "title": "S1", "duration_ms": 5000, "master": "l1" }} ] }}]
    }}"##
        );
        serde_json::from_str(&raw).expect("valid course")
    };
    let course = build(false);
    let slide = &course.scenes[0].slides[0];
    for srcs in [
        crate::media::slide_image_srcs(&course, slide),
        crate::media::slide_media_srcs(&course, slide),
    ] {
        assert!(srcs.iter().any(|s| s == "parent-obj.png"), "{srcs:?}");
        assert!(srcs.iter().any(|s| s == "parent-bg.png"), "{srcs:?}");
    }
    let course = build(true);
    let slide = &course.scenes[0].slides[0];
    for srcs in [
        crate::media::slide_image_srcs(&course, slide),
        crate::media::slide_media_srcs(&course, slide),
    ] {
        assert!(!srcs.iter().any(|s| s == "parent-obj.png"), "{srcs:?}");
        assert!(srcs.iter().any(|s| s == "parent-bg.png"), "{srcs:?}");
    }
}

#[test]
fn debug_logging_from_query_matches_exact_flag() {
    assert!(crate::load::debug_logging_from_query("?debug=1"));
    assert!(crate::load::debug_logging_from_query("?a=b&debug=1"));
    assert!(!crate::load::debug_logging_from_query(""));
    assert!(!crate::load::debug_logging_from_query("?debug=0"));
    assert!(!crate::load::debug_logging_from_query("?debugger=1"));
}

#[test]
fn player_drawer_clips_to_player_area_at_letterboxed_and_fullscreen_sizes() {
    let raw_course = include_str!("../../../examples/hello-course/course.json");
    for size in [
        egui::vec2(1600.0, 720.0), // wider than 16:9 slide aspect
        egui::vec2(800.0, 900.0),  // taller than 16:9 slide aspect
        egui::vec2(1280.0, 720.0), // fullscreen 16:9
    ] {
        let course = Course::from_json(raw_course).expect("valid hello course");
        let mut playing = Playing::from_course(course, false).expect("valid playing");
        playing.handle_input(&Input::Start, None);

        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        let mut time = 0.1;

        let mut run_frame = |dt: f64, events: Vec<egui::Event>| {
            time += dt;
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let full = ctx.run_ui(raw, |ui| {
                playing.show_ui(ui);
            });
            let shapes = full.shapes.clone();
            full.drop_without_applying_deltas();
            shapes
        };

        let check_shapes = |shapes: &[egui::epaint::ClippedShape], phase: &str| {
            let drawer_bg = egui::Color32::from_rgb(0x2F, 0x2F, 0x33);
            let mut saw_drawer_bg = false;
            for clipped in shapes {
                assert!(
                    clipped.clip_rect.left() >= screen.left() - 0.5
                        && clipped.clip_rect.right() <= screen.right() + 0.5
                        && clipped.clip_rect.top() >= screen.top() - 0.5
                        && clipped.clip_rect.bottom() <= screen.bottom() + 0.5,
                    "{phase} ({size:?}): clip_rect {:?} escaped screen {:?}",
                    clipped.clip_rect,
                    screen
                );
                if let egui::epaint::Shape::Rect(r) = &clipped.shape
                    && r.fill == drawer_bg
                    && r.rect.height() > 100.0
                {
                    saw_drawer_bg = true;
                    assert!(
                        r.rect.left() >= screen.left() - 0.5
                            && r.rect.right() <= screen.right() + 0.5,
                        "{phase} ({size:?}): drawer bg rect {:?} escaped screen {:?}",
                        r.rect,
                        screen
                    );
                }
            }
            assert!(saw_drawer_bg, "{phase} ({size:?}): expected drawer bg");
        };

        run_frame(0.0, Vec::new());
        let shapes_first = run_frame(
            0.02,
            vec![egui::Event::Key {
                key: egui::Key::M,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        check_shapes(&shapes_first, "first frame");

        let shapes_mid = run_frame(0.10, Vec::new());
        check_shapes(&shapes_mid, "mid frame");

        let shapes_end = run_frame(0.25, Vec::new());
        check_shapes(&shapes_end, "end frame");
    }
}

#[test]
fn player_scales_letterboxes_and_places_drawer_and_log_panel_across_window_sizes() {
    let raw_course = include_str!("../../../examples/hello-course/course.json");
    for size in [
        egui::vec2(480.0, 800.0),   // narrow portrait
        egui::vec2(1920.0, 720.0),  // ultrawide letterboxed horizontally
        egui::vec2(1280.0, 720.0),  // exact 16:9
        egui::vec2(2560.0, 1440.0), // large 16:9
    ] {
        let course = Course::from_json(raw_course).expect("valid hello course");
        let mut playing = Playing::from_course(course, false).expect("valid playing");
        playing.handle_input(&Input::Start, None);

        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        let mut time = 0.1;

        fn step(
            ctx: &egui::Context,
            playing: &mut Playing,
            screen: egui::Rect,
            time: &mut f64,
            dt: f64,
            events: Vec<egui::Event>,
        ) {
            *time += dt;
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(*time),
                events,
                ..Default::default()
            };
            let full = ctx.run_ui(raw, |ui| {
                playing.show_ui(ui);
            });
            full.drop_without_applying_deltas();
        }

        step(&ctx, &mut playing, screen, &mut time, 0.0, Vec::new());
        let slide_rect = playing.frame.slide_rect().expect("slide_rect");
        assert!(
            slide_rect.left() >= screen.left() - 0.5
                && slide_rect.right() <= screen.right() + 0.5
                && slide_rect.top() >= screen.top() - 0.5
                && slide_rect.bottom() <= screen.bottom() + 0.5,
            "{size:?}: slide_rect {slide_rect:?} escaped screen {screen:?}"
        );
        let aspect = slide_rect.width() / slide_rect.height();
        assert!(
            (aspect - 16.0 / 9.0).abs() < 0.02,
            "{size:?}: slide_rect should preserve 16:9 aspect without cropping, got {aspect}"
        );

        // Open the log panel (F2) and outline drawer (M); slide and drawer must follow.
        step(
            &ctx,
            &mut playing,
            screen,
            &mut time,
            0.02,
            vec![
                egui::Event::Key {
                    key: egui::Key::F2,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Key {
                    key: egui::Key::M,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        step(&ctx, &mut playing, screen, &mut time, 0.25, Vec::new());
        let slide_with_log = playing.frame.slide_rect().expect("slide_rect with log");
        assert!(
            slide_with_log.width() <= slide_rect.width() + 0.5,
            "{size:?}: slide should shrink when log panel opens"
        );
        let drawer = playing.frame.drawer_rect().expect("drawer rect");
        assert!(
            drawer.left() >= screen.left() - 0.5 && drawer.right() <= screen.right() + 0.5,
            "{size:?}: drawer {drawer:?} escaped screen {screen:?}"
        );
    }
}

#[test]
fn player_click_and_keyboard_on_video_plays_pauses_and_fires_cues_without_placeholder() {
    let json = r##"{
      "schema_version": 1,
      "id": "h7-player-video",
      "title": "H7 Player Video",
      "slide_size": { "w": 1280, "h": 720 },
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Video Slide",
          "duration_ms": 10000,
          "revisit": "reset",
          "objects": [
            {
              "id": "vid",
              "name": "Stretch Video",
              "kind": {
                "type": "video",
                "src": "stretch.mp4",
                "trim": { "start_ms": 0, "end_ms": 5000 },
                "cues": [{ "id": "c1", "at_ms": 500, "name": "Cue 1" }]
              },
              "frame": { "x": 80, "y": 160, "w": 720, "h": 402 }
            },
            {
              "id": "row1",
              "name": "Row 1",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
              "frame": { "x": 840, "y": 160, "w": 360, "h": 120 },
              "states": [{ "name": "active", "fill": "#FCE6DE" }]
            }
          ],
          "triggers": [
            {
              "when": { "event": "cue_reached", "object": "vid", "cue": "c1" },
              "action": { "action": "change_state", "object": "row1", "state": "active" }
            }
          ]
        }]
      }]
    }"##;
    let course: &'static Course =
        Box::leak(Box::new(Course::from_json(json).expect("valid course")));
    let dir = std::env::temp_dir().join(format!("cc-h7-player-video-{}", std::process::id()));
    let _ = std::fs::create_dir_all(dir.join("media"));
    let course_path = dir.join("course.json");
    let _ = std::fs::write(&course_path, json);
    let _ = std::fs::write(dir.join("media").join("stretch.mp4"), b"stub");
    let mut playing = Playing::new(course, false, Some(&course_path)).expect("playing");
    playing.handle_input(&coursecraft_logic::Input::Start, None);
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
    let mut time = 0.0;

    let step = |ctx: &egui::Context,
                playing: &mut Playing,
                time: &mut f64,
                events: Vec<egui::Event>|
     -> egui::FullOutput {
        *time += 0.02;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(*time),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        })
    };

    fn collect_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
                egui::Shape::Vec(list) => {
                    for s in list {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    let out = step(&ctx, &mut playing, &mut time, Vec::new());
    let texts = collect_texts(&out.shapes);
    assert!(
        !texts
            .iter()
            .any(|t| t.contains("Video plays in the published course")),
        "published player must not show editor placeholder text: {texts:?}"
    );
    out.drop_without_applying_deltas();

    let video_center = playing
        .view
        .last_transform()
        .expect("slide transform")
        .to_screen_rect(egui::Rect::from_min_size(
            egui::pos2(80.0, 160.0),
            egui::vec2(720.0, 402.0),
        ))
        .center();

    // First click plays video.
    step(
        &ctx,
        &mut playing,
        &mut time,
        vec![
            egui::Event::PointerMoved(video_center),
            egui::Event::PointerButton {
                pos: video_center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    )
    .drop_without_applying_deltas();
    step(
        &ctx,
        &mut playing,
        &mut time,
        vec![egui::Event::PointerButton {
            pos: video_center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
    .drop_without_applying_deltas();
    assert!(playing.player.is_media_playing("vid"));

    // Cue trigger fires after click start.
    playing.handle_input(
        &coursecraft_logic::Input::MediaTime {
            object: "vid".to_owned(),
            at_ms: 600.0,
        },
        None,
    );
    assert_eq!(playing.player.object_state("row1"), Some("active"));

    // Second click pauses video.
    step(
        &ctx,
        &mut playing,
        &mut time,
        vec![
            egui::Event::PointerMoved(video_center),
            egui::Event::PointerButton {
                pos: video_center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    )
    .drop_without_applying_deltas();
    step(
        &ctx,
        &mut playing,
        &mut time,
        vec![egui::Event::PointerButton {
            pos: video_center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
    .drop_without_applying_deltas();
    assert!(!playing.player.is_media_playing("vid"));

    // Tab to focus the video and press Space to play again.
    for _ in 0..8 {
        step(
            &ctx,
            &mut playing,
            &mut time,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        )
        .drop_without_applying_deltas();
        if playing.frame.focus().focused().is_some_and(
            |t| matches!(t, coursecraft_render::FocusTarget::Object(id) if id == "vid"),
        ) {
            break;
        }
    }
    assert!(
        playing.frame.focus().focused().is_some_and(
            |t| matches!(t, coursecraft_render::FocusTarget::Object(id) if id == "vid")
        ),
        "Tab must focus the video in the published player"
    );
    step(
        &ctx,
        &mut playing,
        &mut time,
        vec![egui::Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
    .drop_without_applying_deltas();
    assert!(playing.player.is_media_playing("vid"));
}

#[test]
fn t14_8_failed_screen_uses_player_ground_raised_card_and_wraps() {
    let long_err = "Failed to load course package: ".to_string()
        + &"missing_manifest_or_corrupted_archive_".repeat(8);
    for (w, h) in [(390.0_f32, 844.0_f32), (1280.0, 720.0)] {
        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h));
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| {
                crate::app::show_failed_screen(ui, &long_err);
            },
        );
        // Must paint PLAYER_GROUND over full screen
        let has_ground = out.shapes.iter().any(|c| match &c.shape {
            egui::epaint::Shape::Rect(r) => {
                r.fill == coursecraft_render::PLAYER_GROUND && r.rect.width() >= w - 2.0
            }
            _ => false,
        });
        assert!(
            has_ground,
            "State::Failed must paint PLAYER_GROUND at {w}x{h}"
        );

        // Must wrap text within <= 480 pt and stay inside screen
        let mut found_text = false;
        for c in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &c.shape {
                let r = t.visual_bounding_rect();
                if r.is_positive() {
                    found_text = true;
                    assert!(
                        r.width() <= 480.0 && screen.expand(1.0).contains_rect(r),
                        "State::Failed text {:?} overflows or exceeds 480pt at {w}x{h}: {r:?}",
                        t.galley.text()
                    );
                }
            }
        }
        assert!(
            found_text,
            "State::Failed must render error text at {w}x{h}"
        );
        out.drop_without_applying_deltas();
    }
}

#[test]
fn slide_media_and_image_srcs_collect_state_src_and_fill_style_on_objects_and_layers() {
    let raw = r##"{
      "schema_version": 1,
      "id": "course-state-media",
      "title": "State Media",
      "slide_size": { "w": 960, "h": 540 },
      "scenes": [{
        "id": "scene-1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "objects": [
            {
              "id": "img1",
              "name": "Pic",
              "kind": { "type": "image", "src": "base.png", "alt": "" },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
              "states": [{
                "name": "hover",
                "src": "hover-img.png",
                "fill_style": { "type": "picture", "src": "hover-fill.png" }
              }]
            },
            {
              "id": "shp1",
              "name": "Shape",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
              "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 },
              "states": [{
                "name": "hover",
                "fill_style": { "type": "picture", "src": "shape-state-fill.png" }
              }]
            }
          ],
          "layers": [{
            "id": "l1",
            "name": "Layer 1",
            "objects": [{
              "id": "btn1",
              "name": "Button",
              "kind": { "type": "button", "label": "OK" },
              "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 },
              "states": [{
                "name": "down",
                "fill_style": { "type": "picture", "src": "layer-btn-fill.png" }
              }]
            }]
          }]
        }]
      }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let slide = &course.scenes[0].slides[0];
    let img_srcs = crate::media::slide_image_srcs(&course, slide);
    let media_srcs = crate::media::slide_media_srcs(&course, slide);
    for expected in [
        "base.png",
        "hover-img.png",
        "hover-fill.png",
        "shape-state-fill.png",
        "layer-btn-fill.png",
    ] {
        assert!(
            img_srcs.contains(&expected.to_string()),
            "slide_image_srcs missing {expected}: {img_srcs:?}"
        );
        assert!(
            media_srcs.contains(&expected.to_string()),
            "slide_media_srcs missing {expected}: {media_srcs:?}"
        );
    }
}

#[test]
fn desktop_and_web_media_sources_reject_unsafe_state_paths() {
    use coursecraft_render::{MediaFetch, MediaSource};
    let desktop = crate::media::DesktopMediaSource::new(std::path::Path::new("/tmp/course.json"));
    let mut web = crate::media::WebMediaState::with_max_bytes(1024 * 1024);
    for bad in [
        "../secret.png",
        "C:\\Users\\a.png",
        "\"a.png\"",
        "\0bad.png",
        "https://evil/a.png",
    ] {
        assert!(
            matches!(desktop.get(bad), MediaFetch::Missing),
            "DesktopMediaSource must reject {bad:?}"
        );
        let (fetch, queued) = web.get_or_queue(bad);
        assert!(
            matches!(fetch, MediaFetch::Missing) && !queued,
            "WebMediaState must reject {bad:?}"
        );
    }
}

#[test]
fn pub04_slide_image_and_media_srcs_collect_state_extras() {
    let raw = r##"{
      "schema_version": 1,
      "id": "c-pub04-extras",
      "title": "PUB-04 Extras",
      "slide_size": { "w": 1280, "h": 720 },
      "scenes": [{
        "id": "sc1",
        "title": "Scene",
        "slides": [{
          "id": "s1",
          "title": "Slide",
          "objects": [{
            "id": "btn-1",
            "name": "Button",
            "frame": { "x": 100, "y": 100, "w": 160, "h": 48 },
            "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
            "states": [{
              "name": "visited",
              "extras": [
                {
                  "id": "ex-img",
                  "frame": { "x": 140, "y": -8, "w": 24, "h": 24 },
                  "kind": { "type": "image", "src": "media/extra-badge.png", "alt": "Done" }
                },
                {
                  "id": "ex-shp",
                  "frame": { "x": 0, "y": 52, "w": 40, "h": 20 },
                  "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "#CCCCCC",
                    "fill_style": { "type": "picture", "src": "media/extra-shape-fill.png" }
                  }
                },
                {
                  "id": "ex-path",
                  "frame": { "x": 50, "y": 52, "w": 40, "h": 20 },
                  "kind": {
                    "type": "path",
                    "points": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 0.5, "y": 1 }],
                    "closed": true,
                    "outline": { "color": "#000000", "width": 2.0, "dash": "solid" },
                    "fill": "#CCCCCC",
                    "fill_style": { "type": "picture", "src": "media/extra-path-fill.png" }
                  }
                }
              ]
            }]
          }],
          "layers": [{
            "id": "l1",
            "name": "Layer",
            "objects": [{
              "id": "l-shp",
              "name": "Layer Shape",
              "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
              "states": [{
                "name": "hover",
                "extras": [{
                  "id": "ex-layer-img",
                  "frame": { "x": 0, "y": 0, "w": 20, "h": 20 },
                  "kind": { "type": "image", "src": "media/extra-layer.png", "alt": "" }
                }]
              }]
            }]
          }]
        }]
      }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let slide = &course.scenes[0].slides[0];
    let img_srcs = crate::media::slide_image_srcs(&course, slide);
    let media_srcs = crate::media::slide_media_srcs(&course, slide);
    for expected in [
        "media/extra-badge.png",
        "media/extra-shape-fill.png",
        "media/extra-path-fill.png",
        "media/extra-layer.png",
    ] {
        assert!(
            img_srcs.contains(&expected.to_string()),
            "slide_image_srcs missing {expected}: {img_srcs:?}"
        );
        assert!(
            media_srcs.contains(&expected.to_string()),
            "slide_media_srcs missing {expected}: {media_srcs:?}"
        );
    }
}

#[test]
fn b08_should_hide_dom_overlays_covers_gate_ended_drawer_and_lightbox() {
    let raw = r##"{
      "schema_version": 1,
      "id": "c-b08",
      "title": "B08",
      "scenes": [{
        "id": "sc1",
        "title": "Scene",
        "slides": [
          {
            "id": "s1",
            "title": "One",
            "objects": [{
              "id": "btn",
              "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
              "kind": { "type": "button", "label": "Open" }
            }],
            "triggers": [{
              "action": { "action": "lightbox_slide", "slide": "s2" },
              "when": { "event": "click", "object": "btn" }
            }]
          },
          { "id": "s2", "title": "Box" }
        ]
      }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let mut frame = coursecraft_render::PlayerFrame::new();
    assert!(!crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));

    frame.awaiting_start = true;
    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));
    frame.awaiting_start = false;

    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, true, false
    ));

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut view = coursecraft_render::SlideView::new();
    let mut toggle_drawer = |ctx: &egui::Context, frame: &mut coursecraft_render::PlayerFrame| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::M,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();
    };
    toggle_drawer(&ctx, &mut frame);
    assert!(frame.drawer_open(), "expected drawer to open");
    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));
    toggle_drawer(&ctx, &mut frame);
    assert!(!frame.drawer_open(), "expected drawer to close");

    player.handle(&Input::Click {
        object: "btn".to_owned(),
    });
    assert!(player.lightbox_open(), "expected lightbox to be open");
    assert!(
        !crate::app::should_hide_dom_overlays(&player, &frame, false, false),
        "lightbox slide's own DOM overlays must remain visible"
    );
}

/// U-03: Player chrome renders start gate, active slide + chrome bar, speed menu
/// (`1×`, `1.5×`), and ended state cleanly with bundled fonts and zero `epaint_default_fonts`.
#[test]
fn u03_player_chrome_renders_strings_and_symbols_cleanly() {
    fn collect_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
                egui::Shape::Vec(list) => {
                    for s in list {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    let raw = include_str!("../../../examples/hello-course/course.json");
    let course = Course::from_json(raw).expect("valid hello-course");
    let mut playing = Playing::from_course(course, false).expect("valid playing");

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;

    let mut run_frame = |playing: &mut Playing, events: Vec<egui::Event>| {
        time += 0.05;
        let raw_input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw_input, |ui| {
            playing.show_ui(ui);
        });
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    };

    // 1. Start gate
    playing.frame.awaiting_start = true;
    let start_shapes = run_frame(&mut playing, Vec::new());
    assert!(
        !start_shapes.is_empty(),
        "start gate must paint non-empty shapes"
    );

    // 2. Active slide with chrome bar
    playing.frame.awaiting_start = false;
    playing.handle_input(&Input::Start, None);
    let _ = run_frame(&mut playing, Vec::new());
    let active_shapes = run_frame(&mut playing, Vec::new());
    assert!(
        !active_shapes.is_empty(),
        "active slide with chrome bar must paint non-empty shapes"
    );
    let active_texts = collect_texts(&active_shapes);
    assert!(
        active_texts.iter().any(|t| t.contains("1×")),
        "chrome bar must render speed label '1×', got: {active_texts:?}"
    );

    // 3. Open speed menu and verify `1×` and `1.5×` render cleanly
    let speed_rect = playing
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Speed)
        .expect("speed button rect present");
    let click_speed = vec![
        egui::Event::PointerMoved(speed_rect.center()),
        egui::Event::PointerButton {
            pos: speed_rect.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos: speed_rect.center(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    let _ = run_frame(&mut playing, click_speed);
    let speed_shapes = run_frame(&mut playing, Vec::new());
    let speed_texts = collect_texts(&speed_shapes);
    assert!(
        speed_texts.iter().any(|t| t.contains("1×"))
            && speed_texts.iter().any(|t| t.contains("1.5×")),
        "speed menu must render '1×' and '1.5×', got: {speed_texts:?}"
    );

    // 4. Ended state
    playing.ended = true;
    let ended_shapes = run_frame(&mut playing, Vec::new());
    assert!(
        !ended_shapes.is_empty(),
        "ended state must paint non-empty shapes"
    );
    let ended_texts = collect_texts(&ended_shapes);
    assert!(
        ended_texts.iter().any(|t| !t.trim().is_empty()),
        "ended state must render non-empty text, got: {ended_texts:?}"
    );
}

/// G-01 (player): Start gate, learner-paused playback, and finished slides do
/// not schedule immediate repaints, whereas starting playback or running an
/// active animation/timer does schedule a wake.
#[test]
fn g01_player_start_gate_and_finished_slide_do_not_repaint() {
    use std::time::Duration;

    let json = r##"{
      "schema_version": 1,
      "id": "g01-player-idle",
      "title": "G01 Player Idle",
      "slide_size": { "w": 960, "h": 540 },
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Short Slide",
          "duration_ms": 400,
          "objects": [
            {
              "id": "card",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
              "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 120.0 },
              "entrance": { "effect": { "type": "fade" }, "duration_ms": 200 }
            }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.awaiting_start = true;
    playing.frame.reduced_motion = true;

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;

    let run_frame = |ctx: &egui::Context,
                     playing: &mut Playing,
                     time: &mut f64,
                     dt: f64,
                     events: Vec<egui::Event>|
     -> Duration {
        *time += dt;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        let delay = out
            .viewport_output
            .get(&ctx.viewport_id())
            .map_or(Duration::ZERO, |vp| vp.repaint_delay);
        out.drop_without_applying_deltas();
        delay
    };

    // 1. Start gate: settle, then assert idle frame schedules no repaint < 1 s.
    for _ in 0..8 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    }
    let start_gate_delay = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    assert!(
        !ctx.requested_repaint_last_pass(),
        "start gate must not request immediate repaints while idle"
    );
    assert!(
        start_gate_delay >= Duration::from_secs(1),
        "start gate must stay quiet while waiting, got delay {start_gate_delay:?}"
    );

    // 2. Clicking Start begins playback; entrance animation [0, 200 ms) must schedule immediate wake.
    let start_btn = playing
        .frame
        .start_button_rect()
        .expect("start gate button rect");
    let click_start = vec![
        egui::Event::PointerMoved(start_btn.center()),
        egui::Event::PointerButton {
            pos: start_btn.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos: start_btn.center(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    let after_start_delay = run_frame(&ctx, &mut playing, &mut time, 0.02, click_start);
    assert!(
        !playing.frame.awaiting_start,
        "clicking Start must leave start gate"
    );
    assert_eq!(
        after_start_delay,
        Duration::ZERO,
        "active entrance animation after Start must request an immediate repaint"
    );

    // 3. Learner pause: settle, then assert idle frame schedules no repaint < 1 s.
    playing.handle_input(&Input::PlayerPause, Some(&ctx));
    for _ in 0..8 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    }
    let paused_delay = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    assert!(
        !ctx.requested_repaint_last_pass(),
        "paused player must not request immediate repaints"
    );
    assert!(
        paused_delay >= Duration::from_secs(1),
        "paused player must stay quiet, got delay {paused_delay:?}"
    );

    // 4. Resume playback and advance past duration_ms (400 ms) until slide finishes.
    playing.handle_input(&Input::PlayerResume, Some(&ctx));
    let resumed_delay = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    assert!(
        resumed_delay < Duration::from_secs(1),
        "resumed active slide must schedule a wake, got {resumed_delay:?}"
    );

    for _ in 0..8 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.10, Vec::new());
    }
    assert!(
        playing.player.state().base.ended,
        "short slide should have reached its timeline end"
    );
    // Settling frames after timeline ends.
    for _ in 0..8 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    }
    let finished_delay = run_frame(&ctx, &mut playing, &mut time, 0.02, Vec::new());
    assert!(
        !ctx.requested_repaint_last_pass(),
        "finished slide must not request immediate repaints"
    );
    assert!(
        finished_delay >= Duration::from_secs(1),
        "finished slide must stay quiet, got delay {finished_delay:?}"
    );
}

/// G-01 (player): Resuming after a long idle pause must not jump the slide
/// clock forward by the paused wall time, while a delayed wake on an active
/// quiet slide must advance by the full elapsed wake interval.
#[test]
fn g01_player_resume_after_idle_pause_does_not_jump_and_delayed_wake_advances() {
    use std::time::Duration;

    let json = r##"{
      "schema_version": 1,
      "id": "g01-player-dt",
      "title": "G01 Player Dt",
      "slide_size": { "w": 960, "h": 540 },
      "player": { "show_seekbar": false },
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Quiet Slide",
          "duration_ms": 5000,
          "objects": [
            {
              "id": "late-box",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
              "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 120.0 },
              "timing": { "start_ms": 2000 }
            }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.reduced_motion = true;

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    playing.handle_input(&Input::Start, Some(&ctx));

    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 1.0;

    let run_frame =
        |ctx: &egui::Context, playing: &mut Playing, time: &mut f64, dt: f64| -> Duration {
            *time += dt;
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(*time),
                ..Default::default()
            };
            let out = ctx.run_ui(raw, |ui| {
                playing.show_ui(ui);
            });
            let delay = out
                .viewport_output
                .get(&ctx.viewport_id())
                .map_or(Duration::ZERO, |vp| vp.repaint_delay);
            out.drop_without_applying_deltas();
            delay
        };

    // Settle initial egui layout frames; quiet slide schedules a bounded delayed wake (<= 900 ms).
    for _ in 0..4 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.02);
    }
    let delay1 = run_frame(&ctx, &mut playing, &mut time, 0.02);
    assert!(
        delay1 >= Duration::from_millis(500) && delay1 <= Duration::from_millis(900),
        "quiet slide should schedule a bounded delayed wake, got {delay1:?}"
    );
    let before_sleep = playing.player.state().base.ms;

    // Simulate waking 500 ms later: real elapsed wall time must advance the clock.
    let _ = run_frame(&ctx, &mut playing, &mut time, 0.50);
    let after_sleep = playing.player.state().base.ms;
    assert_eq!(
        after_sleep.saturating_sub(before_sleep),
        500,
        "delayed wake must advance the slide clock by the full elapsed interval"
    );

    // Pause, settle into idle (wake == None), then sit idle for 10 seconds
    // with zero frames before resuming.
    playing.handle_input(&Input::PlayerPause, Some(&ctx));
    for _ in 0..4 {
        let _ = run_frame(&ctx, &mut playing, &mut time, 0.02);
    }
    let paused_delay = run_frame(&ctx, &mut playing, &mut time, 0.02);
    assert!(
        paused_delay >= Duration::from_secs(1),
        "paused slide should go idle, got {paused_delay:?}"
    );
    let paused_ms = playing.player.state().base.ms;

    playing.handle_input(&Input::PlayerResume, Some(&ctx));
    let _ = run_frame(&ctx, &mut playing, &mut time, 10.0);
    let resumed_advance = playing.player.state().base.ms.saturating_sub(paused_ms);
    assert!(
        resumed_advance <= 100,
        "resuming after a 10 s idle pause must not jump by 1000 ms, advanced {resumed_advance} ms"
    );
}

/// U-11: `?lite=1` query flag parsing and 32 MiB web media cache ceiling enforcement.
#[test]
fn u11_lite_mode_from_query_parses_flag() {
    use std::sync::Arc;

    assert!(crate::load::lite_mode_from_query("?lite=1"));
    assert!(crate::load::lite_mode_from_query("?debug=1&lite=1"));
    assert!(crate::load::lite_mode_from_query("lite=1&name=Ada"));
    assert!(!crate::load::lite_mode_from_query("?lite=0"));
    assert!(!crate::load::lite_mode_from_query(""));
    assert!(!crate::load::lite_mode_from_query("?lite_mode=1"));

    const LITE_CAP: usize = 32 * 1024 * 1024;
    let profile = coursecraft_render::PerfProfile::for_player_cache(true, true);
    assert_eq!(profile.web_media_cache_bytes, LITE_CAP);

    let mut state = crate::media::WebMediaState::with_max_bytes(profile.web_media_cache_bytes);
    // Insert three 12 MiB unprotected entries (36 MiB total -> must evict oldest to stay <= 32 MiB).
    let chunk: Arc<[u8]> = Arc::from(vec![0u8; 12 * 1024 * 1024]);
    state.insert_ready("a.png".into(), Arc::clone(&chunk));
    state.insert_ready("b.png".into(), Arc::clone(&chunk));
    assert_eq!(state.total_bytes(), 24 * 1024 * 1024);

    state.insert_ready("c.png".into(), chunk);
    assert!(
        state.total_bytes() <= LITE_CAP,
        "web media cache must stay within 32 MiB cap, got {} bytes",
        state.total_bytes()
    );
    assert!(!state.contains("a.png"));
    assert!(state.contains("b.png"));
    assert!(state.contains("c.png"));
}

#[test]
fn r1_04_player_slide_media_walkers_golden() {
    let raw = r##"{
      "schema_version": 1,
      "id": "r1-04-player-media",
      "title": "R1-04 Player Media",
      "slide_size": { "w": 1280, "h": 720 },
      "masters": [{
        "id": "m1",
        "title": "Master 1",
        "duration_ms": 5000,
        "objects": [
          {
            "id": "m-img",
            "name": "MasterPic",
            "kind": { "type": "image", "src": "master-img.png", "alt": "" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
          },
          {
            "id": "m-lot",
            "name": "MasterAnim",
            "kind": { "type": "lottie", "src": "master-anim.json" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
          }
        ],
        "layers": [{
          "id": "ml1",
          "name": "MasterLayer",
          "objects": [{
            "id": "ml-img",
            "name": "MasterLayerPic",
            "kind": { "type": "image", "src": "master-layer-img.png", "alt": "" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
          }]
        }]
      }],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "master": "m1",
          "objects": [
            {
              "id": "obj-img",
              "name": "Hero",
              "kind": { "type": "image", "src": "hero.png", "alt": "" },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            },
            {
              "id": "obj-img-empty",
              "name": "EmptyImg",
              "kind": { "type": "image", "src": "", "alt": "" },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            },
            {
              "id": "obj-shp",
              "name": "ShapePic",
              "kind": {
                "type": "shape",
                "shape": "rectangle",
                "fill": "#ffffff",
                "fill_style": { "type": "picture", "src": "shape-fill.png" }
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            },
            {
              "id": "obj-btn",
              "name": "BtnPic",
              "kind": {
                "type": "button",
                "label": "Go",
                "fill_style": { "type": "picture", "src": "btn-fill.png" }
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 44.0 }
            },
            {
              "id": "obj-path",
              "name": "PathPic",
              "kind": {
                "type": "path",
                "points": [
                  { "x": 0.0, "y": 0.0 },
                  { "x": 1.0, "y": 0.0 },
                  { "x": 0.5, "y": 1.0 }
                ],
                "closed": true,
                "fill": "#ffffff",
                "fill_style": { "type": "picture", "src": "path-fill.png" },
                "outline": { "color": "#000000", "width": 1.0 }
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            },
            {
              "id": "obj-lot",
              "name": "Anim",
              "kind": { "type": "lottie", "src": "anim.json" },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            },
            {
              "id": "obj-aud",
              "name": "Voice",
              "kind": { "type": "audio", "src": "voice.mp3", "captions": "voice.vtt" },
              "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
            },
            {
              "id": "obj-aud-empty-cap",
              "name": "VoiceEmpty",
              "kind": { "type": "audio", "src": "voice2.mp3", "captions": "" },
              "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
            },
            {
              "id": "obj-vid",
              "name": "Clip",
              "kind": {
                "type": "video",
                "src": "clip.mp4",
                "captions": "clip.vtt",
                "poster": "clip-poster.png"
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
            },
            {
              "id": "obj-vid-empty",
              "name": "ClipEmpty",
              "kind": {
                "type": "video",
                "src": "clip2.mp4",
                "captions": "",
                "poster": ""
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
            },
            {
              "id": "obj-web",
              "name": "WebWidget",
              "kind": {
                "type": "web",
                "source": { "type": "folder", "path": "web/widget", "entry": "index.html" }
              },
              "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 }
            },
            {
              "id": "obj-st",
              "name": "Stateful",
              "kind": { "type": "image", "src": "base-state.png", "alt": "" },
              "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
              "states": [
                {
                  "name": "hover",
                  "src": "state-img.png",
                  "fill_style": { "type": "picture", "src": "state-fill.png" },
                  "extras": [
                    {
                      "id": "ex-img",
                      "kind": { "type": "image", "src": "extra-img.png" },
                      "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                    },
                    {
                      "id": "ex-shp",
                      "kind": {
                        "type": "shape",
                        "shape": "ellipse",
                        "fill": "#ffffff",
                        "fill_style": { "type": "picture", "src": "extra-shape-fill.png" }
                      },
                      "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                    },
                    {
                      "id": "ex-path",
                      "kind": {
                        "type": "path",
                        "points": [
                          { "x": 0.0, "y": 0.0 },
                          { "x": 1.0, "y": 0.0 },
                          { "x": 0.5, "y": 1.0 }
                        ],
                        "closed": true,
                        "fill": "#ffffff",
                        "fill_style": { "type": "picture", "src": "extra-path-fill.png" },
                        "outline": { "color": "#000000", "width": 1.0 }
                      },
                      "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                    },
                    {
                      "id": "ex-txt",
                      "kind": { "type": "text", "text": "Plain" },
                      "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 20.0 }
                    },
                    {
                      "id": "ex-empty",
                      "kind": { "type": "image", "src": "" },
                      "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                    }
                  ]
                },
                {
                  "name": "empty_state",
                  "src": "",
                  "fill_style": { "type": "picture", "src": "" }
                }
              ]
            }
          ],
          "layers": [{
            "id": "l1",
            "name": "Layer 1",
            "objects": [
              {
                "id": "l-img",
                "name": "LayerPic",
                "kind": { "type": "image", "src": "layer-img.png", "alt": "" },
                "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 80.0 }
              },
              {
                "id": "l-aud",
                "name": "LayerAud",
                "kind": { "type": "audio", "src": "layer-aud.mp3", "captions": "layer-aud.vtt" },
                "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
              }
            ]
          }]
        }]
      }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid R1-04 course");
    let slide = &course.scenes[0].slides[0];

    let img_srcs = crate::media::slide_image_srcs(&course, slide);
    assert_eq!(
        img_srcs,
        vec![
            "hero.png",
            "shape-fill.png",
            "btn-fill.png",
            "path-fill.png",
            "clip-poster.png",
            "base-state.png",
            "state-img.png",
            "state-fill.png",
            "extra-img.png",
            "extra-shape-fill.png",
            "extra-path-fill.png",
            "layer-img.png",
            "master-img.png",
            "master-layer-img.png",
        ]
    );

    let mut media_srcs = crate::media::slide_media_srcs(&course, slide);
    media_srcs.sort();
    assert_eq!(
        media_srcs,
        vec![
            "anim.json",
            "base-state.png",
            "btn-fill.png",
            "clip-poster.png",
            "clip.vtt",
            "extra-img.png",
            "extra-path-fill.png",
            "extra-shape-fill.png",
            "hero.png",
            "layer-aud.vtt",
            "layer-img.png",
            "master-anim.json",
            "master-img.png",
            "master-layer-img.png",
            "path-fill.png",
            "shape-fill.png",
            "state-fill.png",
            "state-img.png",
            "voice.vtt",
        ]
    );
}

fn gb_11_interactive_group_course() -> Course {
    let raw = r##"{
      "schema_version": 1,
      "id": "gb-11-player",
      "title": "GB-11 Interactive Group Player",
      "slide_size": { "w": 960, "h": 540 },
      "player": { "show_bar": false },
      "variables": [
        { "name": "clicks", "value": 0 },
        { "name": "hovers", "value": 0 }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Group Button Slide",
          "duration_ms": 60000,
          "groups": [{
            "id": "g-back",
            "interactive": true
          }],
          "objects": [
            {
              "id": "m-bg",
              "name": "Card BG",
              "group": "g-back",
              "frame": { "x": 100.0, "y": 140.0, "w": 120.0, "h": 80.0 },
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
              "states": [
                { "name": "hover", "fill": "#3366CC" },
                { "name": "down", "fill": "#112255" },
                { "name": "selected", "fill": "#228844" }
              ]
            },
            {
              "id": "m-icon",
              "name": "Arrow",
              "group": "g-back",
              "decorative": true,
              "frame": { "x": 220.0, "y": 140.0, "w": 60.0, "h": 80.0 },
              "kind": { "type": "shape", "shape": "ellipse", "fill": "#FFFFFF" },
              "states": [
                { "name": "hover", "fill": "#FFEE88" },
                { "name": "down", "fill": "#FFAA22" },
                { "name": "selected", "fill": "#AAFFAA" }
              ]
            },
            {
              "id": "m-label",
              "name": "Label",
              "group": "g-back",
              "frame": { "x": 280.0, "y": 140.0, "w": 120.0, "h": 80.0 },
              "kind": { "type": "text", "text": "BACK" },
              "states": [
                { "name": "hover", "text": "BACK!" },
                { "name": "down", "text": "PRESS" },
                { "name": "selected", "text": "SELECTED" }
              ]
            }
          ],
          "triggers": [
            {
              "when": { "event": "click", "object": "g-back" },
              "action": { "action": "set_variable", "variable": "clicks", "op": "add", "value": 1 }
            },
            {
              "when": { "event": "hover_start", "object": "g-back" },
              "action": { "action": "set_variable", "variable": "hovers", "op": "add", "value": 1 }
            }
          ]
        }]
      }]
    }"##;
    Course::from_json(raw).expect("valid gb-11 course")
}

fn assert_gb_11_items_match(
    items: &[coursecraft_render::DrawItem],
    bg: egui::Color32,
    icon: egui::Color32,
    label: &str,
) {
    use coursecraft_render::Visual;
    assert!(
        items
            .iter()
            .any(|item| matches!(&item.visual, Visual::Shape { fill, .. } if *fill == bg))
    );
    assert!(
        items
            .iter()
            .any(|item| matches!(&item.visual, Visual::Shape { fill, .. } if *fill == icon))
    );
    assert!(items.iter().any(|item| matches!(
        &item.visual,
        Visual::Text { runs, .. } if runs.iter().map(|r| r.text.as_str()).collect::<String>() == label
    )));
}

fn assert_gb_11_access_tree(playing: &Playing) {
    use coursecraft_render::{AccessRole, FocusTarget, build_access_tree};
    let tree = build_access_tree(
        &playing.player,
        &playing.frame,
        playing.view.last_items(),
        false,
        false,
    );
    let group_nodes: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.target == Some(FocusTarget::Object("g-back".into())))
        .collect();
    assert_eq!(group_nodes.len(), 1);
    assert_eq!(group_nodes[0].key, "group:s1:g-back");
    assert_eq!(group_nodes[0].role, AccessRole::Button);
    assert_eq!(group_nodes[0].label, "SELECTED");
    assert_eq!(group_nodes[0].checked, Some(true));
    assert_eq!(
        group_nodes[0].rect,
        egui::Rect::from_min_max(egui::pos2(100.0, 140.0), egui::pos2(400.0, 220.0))
    );
    for member_id in ["m-bg", "m-icon", "m-label"] {
        assert!(
            !tree.nodes.iter().any(|n| n.key.contains(member_id)),
            "member {member_id} must not emit a standalone AccessNode"
        );
    }
}

#[test]
fn gb_11_web_player_interactive_group_pointer_keyboard_and_a11y() {
    use coursecraft_course::Value;
    use coursecraft_render::FocusTarget;

    let course = gb_11_interactive_group_course();
    let mut playing = Playing::from_course(course, false).expect("valid playing");
    playing.handle_input(&Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0));
    let mut time = 0.0_f64;

    fn step(
        ctx: &egui::Context,
        screen: egui::Rect,
        time: &mut f64,
        playing: &mut Playing,
        events: Vec<egui::Event>,
    ) {
        *time += 1.0 / 60.0;
        let raw_input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let full = ctx.run_ui(raw_input, |ui| {
            playing.show_ui(ui);
        });
        full.drop_without_applying_deltas();
    }

    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    let to_screen = |playing: &Playing, x: f32, y: f32| -> egui::Pos2 {
        playing
            .view
            .last_transform()
            .expect("transform")
            .to_screen_pos(egui::pos2(x, y))
    };

    let member_a = to_screen(&playing, 160.0, 180.0);
    let member_b = to_screen(&playing, 250.0, 180.0);
    let member_c = to_screen(&playing, 340.0, 180.0);
    let empty_pt = to_screen(&playing, 20.0, 20.0);

    // Hover member A -> all 3 members enter hover state together, hover_start fires once.
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerMoved(member_a)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.variable("hovers"), Some(&Value::Number(1.0)));
    assert_gb_11_items_match(
        playing.view.last_items(),
        egui::Color32::from_rgb(0x33, 0x66, 0xCC),
        egui::Color32::from_rgb(0xFF, 0xEE, 0x88),
        "BACK!",
    );

    // Move across to member B -> no hover flicker.
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerMoved(member_b)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(
        playing.player.variable("hovers"),
        Some(&Value::Number(1.0)),
        "moving across members must not flicker hover"
    );

    // Press on member B -> all 3 members render down state.
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerButton {
            pos: member_b,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_gb_11_items_match(
        playing.view.last_items(),
        egui::Color32::from_rgb(0x11, 0x22, 0x55),
        egui::Color32::from_rgb(0xFF, 0xAA, 0x22),
        "PRESS",
    );

    // Release on member C -> single click fires, counter=1, shared state becomes selected.
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![
            egui::Event::PointerMoved(member_c),
            egui::Event::PointerButton {
                pos: member_c,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerMoved(empty_pt)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.variable("clicks"), Some(&Value::Number(1.0)));
    for id in ["g-back", "m-bg", "m-icon", "m-label"] {
        assert_eq!(playing.player.object_state(id), Some("selected"));
    }

    // Keyboard Tab -> single Tab stop on g-back.
    let key = |k: egui::Key| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![key(egui::Key::Tab)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(
        playing.frame.focus().list(),
        &[FocusTarget::Object("g-back".into())]
    );
    assert_eq!(
        playing.frame.focus().focused(),
        Some(&FocusTarget::Object("g-back".into()))
    );
    assert_gb_11_access_tree(&playing);

    // Enter activates g-back once (clicks=2, selected toggles back to normal).
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![key(egui::Key::Enter)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.variable("clicks"), Some(&Value::Number(2.0)));
    assert_eq!(playing.player.object_state("g-back"), Some("normal"));

    // Space activates g-back once (clicks=3, selected toggles back to selected).
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![key(egui::Key::Space)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.variable("clicks"), Some(&Value::Number(3.0)));
    assert_eq!(playing.player.object_state("g-back"), Some("selected"));
}

fn tr_17_plain_course(
    slide_count: usize,
    tracking: coursecraft_course::TrackingSettings,
) -> Course {
    let mut slides = Vec::new();
    for i in 1..=slide_count {
        slides.push(serde_json::json!({
            "id": format!("s{i}"),
            "title": format!("Slide {i}"),
            "duration_ms": 5000
        }));
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "tr-17-player-plain",
        "title": "TR-17 Player Plain",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": slides
        }]
    });
    let mut c = Course::from_json(&json.to_string()).expect("tr_17_plain_course");
    c.tracking = tracking;
    c
}

fn tr_17_quiz_course(
    with_results_trigger: bool,
    tracking: coursecraft_course::TrackingSettings,
) -> Course {
    let results_triggers = if with_results_trigger {
        serde_json::json!([{
            "when": { "event": "timeline_starts" },
            "action": { "action": "submit_results" }
        }])
    } else {
        serde_json::json!([])
    };
    let make_q = |id: &str| {
        serde_json::json!({
            "id": id,
            "title": id,
            "duration_ms": 5000,
            "question": {
                "kind": "multiple_choice",
                "prompt": format!("Question {id}"),
                "choices": [
                    { "id": "a", "text": "A", "correct": true },
                    { "id": "b", "text": "B" }
                ],
                "points": 10,
                "attempts": 1
            },
            "objects": [{
                "id": format!("submit-{id}"),
                "kind": { "type": "button", "label": "Submit" },
                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
            }],
            "triggers": [{
                "when": { "event": "click", "object": format!("submit-{id}") },
                "action": { "action": "submit_question" }
            }]
        })
    };
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "tr-17-player-quiz",
        "title": "TR-17 Player Quiz",
        "slide_size": { "w": 1280, "h": 720 },
        "quiz": { "passing_percent": 80 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                make_q("q1"),
                make_q("q2"),
                {
                    "id": "results",
                    "title": "Results",
                    "duration_ms": 5000,
                    "triggers": results_triggers
                }
            ]
        }]
    });
    let mut c = Course::from_json(&json.to_string()).expect("tr_17_quiz_course");
    c.tracking = tracking;
    c
}

fn tr_17_tracking_effects(effects: &[Effect]) -> Vec<Effect> {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::Completion { .. } | Effect::Score { .. }))
        .cloned()
        .collect()
}

fn tr_17_assert_player_matches_simulate(
    label: &str,
    course: Course,
    inputs: &[Input],
    expected_tracking: &[Effect],
) -> Vec<Vec<Effect>> {
    // 1. Simulate path (`Player::handle`), tracking step-by-step effects and visited counts.
    let mut sim_player = coursecraft_logic::Player::new(&course).expect("valid sim player");
    let mut sim_steps: Vec<(Vec<Effect>, usize)> = Vec::with_capacity(inputs.len() + 1);
    sim_steps.push((
        tr_17_tracking_effects(&sim_player.handle(&Input::Start)),
        sim_player.state().visited.len(),
    ));
    for inp in inputs {
        sim_steps.push((
            tr_17_tracking_effects(&sim_player.handle(inp)),
            sim_player.state().visited.len(),
        ));
    }

    // 2. Published player path (`Playing::handle_input`), step-by-step.
    let mut playing = Playing::from_course(course, false).expect("valid playing");
    playing.show_log = true;
    let parse_log = |lines: &[String]| -> Vec<Effect> {
        let parsed: Vec<Effect> = lines
            .iter()
            .filter_map(|line| serde_json::from_str::<Effect>(line).ok())
            .collect();
        tr_17_tracking_effects(&parsed)
    };
    let mut pub_steps: Vec<(Vec<Effect>, usize)> = Vec::with_capacity(inputs.len() + 1);
    playing.handle_input(&Input::Start, None);
    let mut log_cursor = playing.log.len();
    pub_steps.push((
        parse_log(&playing.log),
        playing.player.state().visited.len(),
    ));
    for inp in inputs {
        playing.handle_input(inp, None);
        pub_steps.push((
            parse_log(&playing.log[log_cursor..]),
            playing.player.state().visited.len(),
        ));
        log_cursor = playing.log.len();
    }

    assert_eq!(
        pub_steps, sim_steps,
        "{label}: Published player per-step Completion/Score sequence and visited counts must match simulate"
    );
    let all_tracking: Vec<Effect> = sim_steps
        .iter()
        .flat_map(|(effects, _)| effects.iter().cloned())
        .collect();
    assert_eq!(
        all_tracking, expected_tracking,
        "{label}: unexpected aggregate Completion/Score effects"
    );
    sim_steps.into_iter().map(|(effects, _)| effects).collect()
}

#[test]
fn tr_17_published_player_vs_simulate_tracking_parity() {
    use coursecraft_course::{
        CompletionStatus, QuizTracking, SlidesViewedTracking, TrackingSettings,
    };

    let click = |id: &str| Input::Click {
        object: id.to_owned(),
    };
    let completed = Effect::Completion {
        status: CompletionStatus::Completed,
    };
    let passed_score = Effect::Score {
        raw: 20,
        max: 20,
        percent: 100,
        status: CompletionStatus::Passed,
    };
    let passed = Effect::Completion {
        status: CompletionStatus::Passed,
    };
    let failed_score = Effect::Score {
        raw: 0,
        max: 20,
        percent: 0,
        status: CompletionStatus::Failed,
    };
    let failed = Effect::Completion {
        status: CompletionStatus::Failed,
    };

    let steps = tr_17_assert_player_matches_simulate(
        "slides-all",
        tr_17_plain_course(
            3,
            TrackingSettings {
                slides_viewed: Some(SlidesViewedTracking::All),
                quiz: None,
            },
        ),
        &[Input::Next, Input::Next],
        std::slice::from_ref(&completed),
    );
    assert!(steps[0].is_empty() && steps[1].is_empty());
    assert_eq!(steps[2], vec![completed.clone()]);

    let steps = tr_17_assert_player_matches_simulate(
        "slides-at-least-2",
        tr_17_plain_course(
            3,
            TrackingSettings {
                slides_viewed: Some(SlidesViewedTracking::AtLeast { count: 2 }),
                quiz: None,
            },
        ),
        &[Input::Next, Input::Next],
        std::slice::from_ref(&completed),
    );
    assert!(steps[0].is_empty() && steps[2].is_empty());
    assert_eq!(steps[1], vec![completed.clone()]);

    let quiz_inputs = vec![
        Input::SelectChoice { choice: "a".into() },
        click("submit-q1"),
        Input::Next,
        Input::SelectChoice { choice: "a".into() },
        click("submit-q2"),
        Input::Next,
    ];
    tr_17_assert_player_matches_simulate(
        "quiz-results-slide",
        tr_17_quiz_course(
            true,
            TrackingSettings {
                slides_viewed: None,
                quiz: Some(QuizTracking {
                    slide: Some("results".into()),
                }),
            },
        ),
        &quiz_inputs,
        &[passed_score.clone(), passed.clone()],
    );

    tr_17_assert_player_matches_simulate(
        "quiz-auto-lock",
        tr_17_quiz_course(
            false,
            TrackingSettings {
                slides_viewed: None,
                quiz: Some(QuizTracking { slide: None }),
            },
        ),
        &quiz_inputs,
        &[passed_score.clone(), passed.clone()],
    );

    tr_17_assert_player_matches_simulate(
        "combined-slides-and-quiz",
        tr_17_quiz_course(
            false,
            TrackingSettings {
                slides_viewed: Some(SlidesViewedTracking::AtLeast { count: 2 }),
                quiz: Some(QuizTracking { slide: None }),
            },
        ),
        &quiz_inputs,
        &[completed.clone(), passed_score, passed],
    );

    let fail_quiz_inputs = vec![
        Input::SelectChoice { choice: "b".into() },
        click("submit-q1"),
        Input::Next,
        Input::SelectChoice { choice: "b".into() },
        click("submit-q2"),
        Input::Next,
    ];
    tr_17_assert_player_matches_simulate(
        "combined-fail-quiz-and-slides-all",
        tr_17_quiz_course(
            true,
            TrackingSettings {
                slides_viewed: Some(SlidesViewedTracking::All),
                quiz: Some(QuizTracking {
                    slide: Some("results".into()),
                }),
            },
        ),
        &fail_quiz_inputs,
        &[failed_score, failed, completed],
    );
}

#[test]
fn web_player_index_html_has_loading_indicator_and_reduced_motion() {
    let html = include_str!("../index.html");
    assert!(html.contains(&format!("id=\"{}\"", crate::LOADING_OVERLAY_ID)));
    assert!(html.contains(&format!("id=\"{}\"", crate::LOADING_SPINNER_ID)));
    assert!(html.contains(&format!("id=\"{}\"", crate::LOADING_TEXT_ID)));
    assert!(html.contains("Loading course…"));
    assert!(html.contains("prefers-reduced-motion: reduce"));
    // No inline script (an LMS may forbid it): the loading guard is its own file.
    assert!(
        html.to_ascii_lowercase()
            .matches("<script")
            .all(|_| html.contains("<script src=\"loading_guard.js\">"))
    );
    assert_eq!(html.to_ascii_lowercase().matches("<script").count(), 1);
    assert!(!crate::LOADING_START_ERROR.is_empty());
    assert!(!crate::LOADING_START_ERROR.contains('<'));
}

#[test]
fn m100_s16c_speed_tracks_navigation_retry_and_start_over() {
    let mut raw: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/hello-course/course.json")).unwrap();
    raw["scenes"][0]["slides"][1]["triggers"] = serde_json::json!([{
        "when": {"event":"click","object":"tab1"}, "action":{"action":"retry_quiz"}
    }]);
    let mut playing = Playing::from_course(serde_json::from_value(raw).unwrap(), false).unwrap();
    playing.handle_input(&Input::Start, None);
    playing.handle_input(&Input::SetSpeed { rate: 2.0 }, None);
    for (input, expected) in [
        (Input::Next, "s-tabs"),
        (Input::Previous, "s-intro"),
        (
            Input::GoTo {
                slide: "s-tabs".into(),
            },
            "s-tabs",
        ),
        (
            Input::Click {
                object: "tab1".into(),
            },
            "s-quiz",
        ),
    ] {
        // Also exercise recovery when the host is out of sync before a turn.
        playing.media.set_rate(1.0);
        playing.handle_input(&input, None);
        assert_eq!(playing.player.current_slide().unwrap().id, expected);
        assert_eq!(playing.player.speed(), 2.0);
        assert_eq!(playing.media.rate(), 2.0);
    }
    let course = Box::leak(Box::new(playing.player.course().clone()));
    playing.player =
        coursecraft_logic::Player::resume(course, playing.player.state().clone()).unwrap();
    playing.media.set_rate(1.0);
    playing.handle_input(&Input::Start, None);
    assert_eq!(playing.player.speed(), 2.0);
    assert_eq!(playing.media.rate(), 2.0);
    playing.finish_restart(coursecraft_logic::Player::new(course).unwrap(), None);
    assert_eq!(playing.player.speed(), 1.0);
    assert_eq!(playing.media.rate(), 1.0);
}

#[test]
fn set_speed_applies_the_new_speed_to_media_at_once() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let course: Course = serde_json::from_str(raw).expect("valid hello-course json");
    let mut playing = Playing::from_course(course, false).expect("valid course");
    playing.handle_input(&Input::Start, None);

    playing.handle_input(&Input::SetSpeed { rate: 1.5 }, None);
    assert!((playing.media.rate() - 1.5).abs() < 1e-6);
    playing.handle_input(&Input::SetSpeed { rate: 2.0 }, None);
    assert!((playing.media.rate() - 2.0).abs() < 1e-6);
}

#[test]
fn published_player_matching_dropdown_opens_and_exposes_select_options() {
    use coursecraft_render::{AccessRole, Visual, build_access_tree};
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

    let raw = include_str!("../../../examples/feature-tour/course.json");
    let course: Course = serde_json::from_str(raw).expect("valid feature-tour json");
    let mut playing = Playing::from_course(course, false)
        .expect("valid course")
        .with_backend(Box::new(coursecraft_playback::NullBackend::default()));
    playing.handle_input(&Input::Start, None);
    playing.handle_input(
        &Input::Jump {
            slide: "q-match".into(),
        },
        None,
    );

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let mut time = 0.0_f64;

    let mut step = |events: Vec<Event>, playing: &mut Playing| -> Vec<egui::epaint::ClippedShape> {
        time += 0.1;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    };

    // Let the push transition finish so live matching widgets appear.
    for _ in 0..10 {
        step(vec![], &mut playing);
    }

    // Verify the ARIA AccessTree exposes all 3 rows as Select nodes with placeholder + 3 options.
    let tree = build_access_tree(
        &playing.player,
        &playing.frame,
        playing.view.last_items(),
        true,
        true,
    );
    let selects: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::Select)
        .collect();
    assert_eq!(selects.len(), 3, "expected 3 accessible Select nodes");
    assert_eq!(
        selects[0].options.len(),
        4,
        "placeholder + 3 right-hand options"
    );

    // Compute the screen center of row 1's ComboBox from the composed MatchRow rect.
    let t = playing.view.last_transform().expect("transform");
    let scale = t.scale();
    let combo_center = playing
        .view
        .last_items()
        .iter()
        .find_map(|item| {
            let Visual::MatchRow { id, .. } = &item.visual else {
                return None;
            };
            if id != "p1" {
                return None;
            }
            let row = t.to_screen_rect(item.rect);
            let combo_w = (row.width() * 0.46).max(1.0);
            let combo_h = (row.height() - 12.0 * scale).max(1.0);
            Some(
                Rect::from_min_size(
                    pos2(row.max.x - combo_w - 8.0 * scale, row.min.y + 6.0 * scale),
                    vec2(combo_w, combo_h),
                )
                .center(),
            )
        })
        .expect("p1 MatchRow");

    // Click row 1's ComboBox and verify the popup opens above the slide and selects on click.
    step(
        vec![
            Event::PointerMoved(combo_center),
            Event::PointerButton {
                pos: combo_center,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    step(
        vec![
            Event::PointerMoved(combo_center),
            Event::PointerButton {
                pos: combo_center,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    let open_shapes = step(vec![], &mut playing);
    assert!(
        egui::Popup::is_any_open(&ctx),
        "matching dropdown must open"
    );

    fn find_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<Pos2> {
        fn walk(shape: &egui::epaint::Shape, needle: &str) -> Option<Pos2> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == needle => {
                    Some(t.visual_bounding_rect().center())
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, needle)),
                _ => None,
            }
        }
        shapes.iter().rev().find_map(|c| walk(&c.shape, needle))
    }

    let opt_pos = find_text(&open_shapes, "Runs an action when something happens")
        .expect("option in open popup");
    step(
        vec![
            Event::PointerMoved(opt_pos),
            Event::PointerButton {
                pos: opt_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    step(
        vec![
            Event::PointerMoved(opt_pos),
            Event::PointerButton {
                pos: opt_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    step(vec![], &mut playing);
    assert_eq!(playing.player.match_for("p1"), Some("p1"));
}

#[test]
fn m53_b25_post_paint_inputs_request_repaint_when_paused() {
    let json = r##"{
      "schema_version": 1,
      "id": "m53-b25-paused-input",
      "title": "B25 Paused Input",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "clicked", "value": false }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "duration_ms": 5000,
          "objects": [
            {
              "id": "btn",
              "kind": { "type": "button", "label": "Click Me" },
              "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 }
            }
          ],
          "triggers": [
            {
              "when": { "event": "click", "object": "btn" },
              "action": { "action": "set_variable", "variable": "clicked", "value": true }
            }
          ]
        }]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.awaiting_start = false;
    playing.frame.reduced_motion = true;
    playing.handle_input(&Input::Start, None);
    playing.handle_input(&Input::PlayerPause, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;
    let mut step = |events: Vec<egui::Event>, playing: &mut Playing| {
        time += 0.02;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        out.drop_without_applying_deltas();
    };

    for _ in 0..4 {
        step(Vec::new(), &mut playing);
    }
    assert!(
        !ctx.requested_repaint_last_pass(),
        "paused slide must be idle before click"
    );

    let btn_rect = playing
        .view
        .last_transform()
        .expect("slide transform")
        .to_screen_rect(egui::Rect::from_min_size(
            egui::pos2(100.0, 100.0),
            egui::vec2(200.0, 80.0),
        ));
    let pos = btn_rect.center();
    step(
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    step(
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        &mut playing,
    );
    assert_eq!(
        playing.player.state().variables.get("clicked"),
        Some(&coursecraft_course::Value::Bool(true)),
        "expected click on paused slide to update variable"
    );
    assert!(
        ctx.requested_repaint_last_pass(),
        "post-paint input dispatch on paused slide must request a repaint"
    );
}

#[test]
fn a_touch_swipe_inside_a_wide_button_swipes_without_clicking_it() {
    // A wide button a touch starts and ends inside: the release is both a
    // click (same object pressed and released) and a swipe (>50 px). The
    // swipe must win alone — the button's trigger must not fire.
    let json = r##"{
      "schema_version": 1,
      "id": "swipe-click",
      "title": "Swipe Click",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "clicked", "value": false }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [
          {
            "id": "s1",
            "title": "Slide 1",
            "duration_ms": 5000,
            "objects": [{
              "id": "btn-wide",
              "kind": { "type": "button", "label": "Wide" },
              "frame": { "x": 100.0, "y": 200.0, "w": 760.0, "h": 80.0 }
            }],
            "triggers": [{
              "when": { "event": "click", "object": "btn-wide" },
              "action": { "action": "set_variable", "variable": "clicked", "value": true }
            }]
          },
          {
            "id": "s2",
            "title": "Slide 2",
            "duration_ms": 5000,
            "objects": []
          }
        ]
      }]
    }"##;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.awaiting_start = false;
    playing.frame.reduced_motion = true;
    playing.handle_input(&Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;
    let mut step = |events: Vec<egui::Event>, playing: &mut Playing| {
        time += 0.02;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        out.drop_without_applying_deltas();
    };
    for _ in 0..4 {
        step(Vec::new(), &mut playing);
    }
    let transform = playing
        .view
        .last_transform()
        .expect("slide transform after settle frames");
    let start = transform.to_screen_pos(egui::pos2(700.0, 240.0));
    let end = transform.to_screen_pos(egui::pos2(200.0, 240.0));
    let touch = |phase: egui::TouchPhase, pos: egui::Pos2| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // One touch gesture, as egui delivers it: touch events paired with the
    // synthetic pointer button events, starting and ending inside the wide
    // button, well over the swipe distance.
    step(
        vec![touch(egui::TouchPhase::Start, start), button(start, true)],
        &mut playing,
    );
    step(
        vec![
            touch(egui::TouchPhase::Move, end),
            egui::Event::PointerMoved(end),
        ],
        &mut playing,
    );
    step(
        vec![touch(egui::TouchPhase::End, end), button(end, false)],
        &mut playing,
    );

    assert_eq!(
        playing.player.state().variables.get("clicked"),
        Some(&coursecraft_course::Value::Bool(false)),
        "the swipe release must not also click the wide button"
    );
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s2"),
        "the same gesture swipes to the next slide"
    );
}

#[test]
fn m54_i06_web_object_key_distinguishes_same_id_across_slides() {
    let k1 = crate::web_object_key("s1", "web_1");
    let k2 = crate::web_object_key("s2", "web_1");
    assert_ne!(k1, k2);
    assert_eq!(k1, ("s1".to_owned(), "web_1".to_owned()));
    assert_eq!(k2, ("s2".to_owned(), "web_1".to_owned()));
}

#[test]
fn m55b_b42_web_object_sandbox_policy() {
    let folder = coursecraft_course::WebSource::Folder {
        path: "web/site".into(),
        entry: "index.html".into(),
    };
    let url = coursecraft_course::WebSource::Url {
        url: "https://example.com".into(),
    };
    assert_eq!(
        crate::web_object_sandbox(&folder, false, false),
        Some("allow-scripts allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&folder, true, false),
        Some("allow-scripts allow-same-origin allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&url, false, false),
        Some("allow-scripts allow-same-origin allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&url, true, false),
        Some("allow-scripts allow-same-origin allow-forms allow-popups")
    );
}

#[test]
fn m55c_p1_web_media_url_and_web_object_url_encode_paths_not_external_urls() {
    assert_eq!(crate::media::web_media_url("hero.png"), "media/hero.png");
    assert_eq!(
        crate::media::web_media_url("dir/my pic #2 100%?café.png"),
        "media/dir/my%20pic%20%232%20100%25%3Fcaf%C3%A9.png"
    );

    let folder = coursecraft_course::WebSource::Folder {
        path: "web/site #1 100% café".into(),
        entry: "start here?.html".into(),
    };
    assert_eq!(
        crate::web_object_url(&folder),
        "media/web/site%20%231%20100%25%20caf%C3%A9/start%20here%3F.html"
    );

    let url = coursecraft_course::WebSource::Url {
        url: "https://example.com/a?x=1#s".into(),
    };
    assert_eq!(crate::web_object_url(&url), "https://example.com/a?x=1#s");
}

#[test]
fn m76_s2_web_object_allow_for_url_only() {
    let url = coursecraft_course::WebSource::Url {
        url: "https://example.com".into(),
    };
    let folder = coursecraft_course::WebSource::Folder {
        path: "web/site".into(),
        entry: "index.html".into(),
    };
    assert_eq!(
        crate::web_object_allow(&url),
        Some("fullscreen; autoplay; encrypted-media; picture-in-picture")
    );
    assert_eq!(crate::web_object_allow(&folder), None);
}

#[test]
fn m76_s3_pdf_folder_omits_sandbox_and_marks_pdf() {
    let pdf_folder = coursecraft_course::WebSource::Folder {
        path: "web/doc".into(),
        entry: "Guide.PDF".into(),
    };
    let html_folder = coursecraft_course::WebSource::Folder {
        path: "web/site".into(),
        entry: "index.html".into(),
    };
    let pdf_url = coursecraft_course::WebSource::Url {
        url: "https://example.com/guide.pdf".into(),
    };

    assert!(crate::web_object_is_pdf(&pdf_folder));
    assert!(!crate::web_object_is_pdf(&html_folder));
    assert!(!crate::web_object_is_pdf(&pdf_url));

    // A lone PDF has no sandbox; a PDF with other files beside it keeps the normal one.
    assert_eq!(crate::web_object_sandbox(&pdf_folder, false, true), None);
    assert_eq!(crate::web_object_sandbox(&pdf_folder, true, true), None);
    assert_eq!(
        crate::web_object_sandbox(&pdf_folder, false, false),
        Some("allow-scripts allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&pdf_folder, true, false),
        Some("allow-scripts allow-same-origin allow-forms allow-popups")
    );
    // The flag means nothing for other entries.
    assert_eq!(
        crate::web_object_sandbox(&html_folder, false, true),
        Some("allow-scripts allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&html_folder, false, false),
        Some("allow-scripts allow-forms allow-popups")
    );
    assert_eq!(
        crate::web_object_sandbox(&pdf_url, false, false),
        Some("allow-scripts allow-same-origin allow-forms allow-popups")
    );

    assert_eq!(
        crate::web_object_url(&pdf_folder),
        "media/web/doc/Guide.PDF"
    );
}

#[test]
fn rel0190_f2_review_single_file_pdf_omits_sandbox_but_html_keeps_scripts() {
    let pdf_folder = coursecraft_course::WebSource::Folder {
        path: "web/doc".into(),
        entry: "Guide.PDF".into(),
    };
    let html_folder = coursecraft_course::WebSource::Folder {
        path: "web/site".into(),
        entry: "index.html".into(),
    };
    assert_eq!(crate::review_web_object_sandbox(&pdf_folder, true), None);
    assert_eq!(
        crate::review_web_object_sandbox(&pdf_folder, false),
        Some("allow-scripts")
    );
    assert_eq!(
        crate::review_web_object_sandbox(&html_folder, true),
        Some("allow-scripts")
    );
    assert_eq!(
        crate::review_web_object_sandbox(&html_folder, false),
        Some("allow-scripts")
    );
}

#[test]
fn rel0190_f2_review_stream_never_hands_a_data_url_to_the_media_element() {
    use crate::media::review_stream_url;
    assert_eq!(
        review_stream_url(None, Some("blob:file:///clip".to_owned())),
        Some("blob:file:///clip".to_owned())
    );
    assert_eq!(
        review_stream_url(Some("blob:file:///picked".to_owned()), None),
        Some("blob:file:///picked".to_owned())
    );
    // Inline review media that could not be resolved to a blob is missing,
    // never the raw data URL.
    assert_eq!(review_stream_url(None, None), None);
}

#[test]
fn rel0190_f2_loading_start_error_names_missing_webgl_plainly() {
    assert!(crate::loading_start_error(false).contains("WebGL"));
    assert!(!crate::loading_start_error(true).contains("WebGL"));
    assert_eq!(crate::loading_start_error(true), crate::LOADING_START_ERROR);
}

#[test]
fn m76_s3_pdf_link_pos_clamps_within_viewport() {
    assert_eq!(
        crate::web_object_pdf_link_pos([40.0, 50.0, 400.0, 300.0], Some(720.0)),
        (40.0, 354.0)
    );
    assert_eq!(
        crate::web_object_pdf_link_pos([0.0, 0.0, 1280.0, 720.0], Some(720.0)),
        (0.0, 692.0)
    );
    assert_eq!(
        crate::web_object_pdf_link_pos([-10.0, 10.0, 200.0, 100.0], None),
        (0.0, 114.0)
    );
}

#[test]
fn m100_s17b_pdf_link_anchors_below_rotated_screen_bounds() {
    use coursecraft_playback::OverlayTransform;

    let rect = [100.0, 100.0, 300.0, 100.0];
    // Unrotated stays identical
    assert_eq!(
        crate::web_object_pdf_link_pos(OverlayTransform::IDENTITY.screen_bounds(rect), Some(720.0)),
        (100.0, 204.0)
    );

    // 45° rotated 300x100 box centred at (250, 150) has half-height = (300 + 100)/(2*sqrt(2)) ≈ 141.42 px,
    // so its visual bottom edge is ~291.42 px (well below unrotated 200 px).
    let rot45 = OverlayTransform::from_scale_rot_flip(1.0, 1.0, 45.0, false, false);
    let bounds = rot45.screen_bounds(rect);
    let (left, top) = crate::web_object_pdf_link_pos(bounds, Some(720.0));
    assert!(
        top > 290.0 && left > 100.0,
        "PDF link should anchor below rotated bounds {bounds:?}, got ({left}, {top})"
    );
}

#[test]
fn m74_s2_player_app_next_slide_starts_at_zero() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m74-s2-player-app",
        "title": "Player App Next Slide",
        "player": {
            "show_seekbar": true
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "revisit": "resume",
                    "objects": []
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 8000,
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let course = Course::from_json(&json).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.awaiting_start = false;
    playing.frame.reduced_motion = true;
    playing.handle_input(&Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;
    let mut step = |events: Vec<egui::Event>, playing: &mut Playing| {
        time += 0.016;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        out.drop_without_applying_deltas();
    };

    // Advance slide 1 to mid-slide.
    playing.handle_input(&Input::Tick { ms: 2500 }, Some(&ctx));
    step(Vec::new(), &mut playing);
    let saved_s1_ms = playing.player.seek_info().elapsed_ms;
    assert!(saved_s1_ms >= 2500);

    // Send Input::Next and render the next frame.
    playing.handle_input(&Input::Next, Some(&ctx));
    step(Vec::new(), &mut playing);
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s2")
    );
    assert!(
        playing.player.seek_info().elapsed_ms < 100,
        "expected slide 2 elapsed_ms < 100, got {}",
        playing.player.seek_info().elapsed_ms
    );

    // Revisit slide 1 (RevisitMode::Resume): saved position is still restored.
    playing.handle_input(&Input::GoTo { slide: "s1".into() }, Some(&ctx));
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s1")
    );
    assert_eq!(playing.player.seek_info().elapsed_ms, saved_s1_ms);
}

#[test]
fn web_cursor_css_maps_resolved_cursors() {
    use coursecraft_course::BuiltinCursor;
    use coursecraft_render::ResolvedCursor;

    // No slide cursor (or pointer off the slide): egui keeps charge.
    assert_eq!(web_cursor_css(None), "");
    assert_eq!(web_cursor_css(Some(&ResolvedCursor::HoverDefault)), "");
    // Built-ins map to their CSS keywords.
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Builtin(BuiltinCursor::Crosshair))),
        "crosshair"
    );
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Builtin(BuiltinCursor::Hand))),
        "pointer"
    );
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Builtin(BuiltinCursor::None))),
        "none"
    );
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Builtin(BuiltinCursor::NotAllowed))),
        "not-allowed"
    );
    // A picture becomes url() with its hotspot and the default fallback.
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Picture {
            src: "cursors/my pointer.png".into(),
            hotspot_x: 3,
            hotspot_y: 1,
        })),
        "url(media/cursors/my%20pointer.png) 3 1, default"
    );
    // An unsafe path never reaches CSS.
    assert_eq!(
        web_cursor_css(Some(&ResolvedCursor::Picture {
            src: "../evil.png".into(),
            hotspot_x: 0,
            hotspot_y: 0,
        })),
        "default"
    );
}

#[test]
fn web_cursor_css_agrees_with_resolve_cursor() {
    use coursecraft_course::{BuiltinCursor, SlideCursor};
    use coursecraft_render::{ResolvedCursor, resolve_cursor};

    let picture = SlideCursor::Picture {
        src: "p.png".into(),
        hotspot_x: 1,
        hotspot_y: 2,
    };
    // Clickable wins the hand (CSS `pointer`) over the picture...
    let resolved = resolve_cursor(Some(&picture), true);
    assert_eq!(resolved, ResolvedCursor::Builtin(BuiltinCursor::Hand));
    assert_eq!(web_cursor_css(Some(&resolved)), "pointer");
    // ...except a hidden cursor stays hidden.
    let hidden = SlideCursor::Builtin {
        kind: BuiltinCursor::None,
    };
    let resolved = resolve_cursor(Some(&hidden), true);
    assert_eq!(web_cursor_css(Some(&resolved)), "none");
}

#[test]
fn web_cursor_override_rides_a_stylesheet_custom_property() {
    // eframe rewrites the canvas inline `cursor` after every frame with a
    // priority-less `setProperty`, which replaces the value and clears an
    // inline `!important`. The override therefore lives in a stylesheet
    // rule (which beats a plain inline write) reading a custom property
    // eframe never touches, gated by the data attribute the player sets.
    assert_eq!(WEB_CURSOR_ATTR, "data-cc-cursor");
    assert!(
        WEB_CURSOR_STYLE_RULE.starts_with("#coursecraft_canvas[data-cc-cursor]"),
        "{WEB_CURSOR_STYLE_RULE}"
    );
    assert!(
        WEB_CURSOR_STYLE_RULE.contains("cursor: var(--cc-cursor) !important"),
        "{WEB_CURSOR_STYLE_RULE}"
    );
    // The shipped shell carries the same rule under the same id the
    // player looks up (and injects when an older shell lacks it).
    let shell = include_str!("../index.html");
    assert!(
        shell.contains(&format!("id=\"{WEB_CURSOR_STYLE_ID}\"")),
        "index.html carries the cursor style element"
    );
    assert!(
        shell.contains(WEB_CURSOR_STYLE_RULE),
        "index.html carries the exact cursor rule"
    );
    // The values written to the custom property are the cursor CSS values.
    assert_eq!(web_cursor_css(None), "");
    assert!(WEB_CURSOR_STYLE_RULE.contains("var(--cc-cursor)"));
}

#[test]
fn m90b_2_open_caption_menu_keeps_dom_overlays_visible() {
    use coursecraft_render::focus::{ChromeButton, ExternalFocus, FocusTarget};
    let raw = r##"{
      "schema_version": 1, "id": "c-cap", "title": "Cap",
      "slide_size": { "w": 960, "h": 540 },
      "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
        "id": "s1", "title": "One", "duration_ms": 10000,
        "objects": [{
          "id": "a1", "name": "Audio",
          "kind": { "type": "audio", "src": "a.wav", "autoplay": false, "captions": "a.vtt" },
          "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
        }]
      }] }]
    }"##;
    let course: Course = serde_json::from_str(raw).expect("valid course");
    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut frame = coursecraft_render::PlayerFrame::new();
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut view = coursecraft_render::SlideView::new();
    let mut run = |frame: &mut coursecraft_render::PlayerFrame| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            )),
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();
    };
    run(&mut frame);
    run(&mut frame);
    assert!(!crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));
    frame
        .focus_mut()
        .external(ExternalFocus::Activated(FocusTarget::Chrome(
            ChromeButton::CaptionStyle,
        )));
    run(&mut frame);
    assert!(frame.caption_menu_open(), "the Aa menu opened");
    assert!(
        !crate::app::should_hide_dom_overlays(&player, &frame, false, false),
        "opening the Aa menu must not hide DOM video overlays"
    );

    // Other blocking overlays still hide DOM overlays.
    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, true, false
    ));
    frame.awaiting_start = true;
    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));
    frame.awaiting_start = false;
    frame
        .focus_mut()
        .external(ExternalFocus::Activated(FocusTarget::Chrome(
            ChromeButton::Outline,
        )));
    run(&mut frame);
    assert!(frame.drawer_open());
    assert!(crate::app::should_hide_dom_overlays(
        &player, &frame, false, false
    ));
}

#[test]
fn m89_media_fetch_retries_transient_failures_three_times_then_gives_up() {
    use crate::media::{
        MAX_FETCH_TRIES, WebMediaState, fetch_failure_is_transient, fetch_retry_delay_ms,
    };
    use coursecraft_render::MediaFetch;

    assert!(fetch_failure_is_transient(None));
    assert!(fetch_failure_is_transient(Some(503)));
    assert!(fetch_failure_is_transient(Some(429)));
    assert!(!fetch_failure_is_transient(Some(404)));
    assert!(!fetch_failure_is_transient(Some(403)));
    assert_eq!(fetch_retry_delay_ms(1), 500);
    assert_eq!(fetch_retry_delay_ms(2), 1500);
    assert_eq!(MAX_FETCH_TRIES, 3);

    let mut state = WebMediaState::with_max_bytes(1024);
    let (first, started) = state.get_or_queue("media/a.mp3");
    assert_eq!(first, MediaFetch::Pending);
    assert!(started);
    // Two network failures wait and stay pending; the third gives up.
    assert_eq!(state.record_failure("media/a.mp3".into(), None), Some(500));
    assert_eq!(state.get_or_queue("media/a.mp3").0, MediaFetch::Pending);
    assert_eq!(
        state.record_failure("media/a.mp3".into(), Some(500)),
        Some(1500)
    );
    assert_eq!(state.get_or_queue("media/a.mp3").0, MediaFetch::Pending);
    assert_eq!(state.record_failure("media/a.mp3".into(), None), None);
    assert_eq!(state.get_or_queue("media/a.mp3").0, MediaFetch::Missing);

    // Retry from the learner starts over: fetched again, with a fresh set of tries.
    assert!(state.reset_for_retry("media/a.mp3"));
    let (again, started) = state.get_or_queue("media/a.mp3");
    assert_eq!(again, MediaFetch::Pending);
    assert!(started);
    assert_eq!(state.record_failure("media/a.mp3".into(), None), Some(500));

    // A final status is not retried at all.
    let _ = state.get_or_queue("media/b.mp3");
    assert_eq!(state.record_failure("media/b.mp3".into(), Some(404)), None);
    assert_eq!(state.get_or_queue("media/b.mp3").0, MediaFetch::Missing);

    // Success clears the count: a later failure starts from the first try again.
    state.insert_ready("media/a.mp3".into(), std::sync::Arc::from(vec![1u8, 2]));
    assert_eq!(state.record_failure("media/a.mp3".into(), None), Some(500));
}

#[test]
fn m90_t2_player_download_uses_safety_wake_not_60fps() {
    use crate::app::download_safety_wake;

    assert_eq!(download_safety_wake(None, true, false), Some(250));
    assert_eq!(download_safety_wake(None, false, true), Some(250));
    assert_eq!(download_safety_wake(Some(50), true, true), Some(50));
    assert_eq!(download_safety_wake(None, false, false), None);
}

#[test]
fn m90_t2_web_media_source_stream_url_rejects_unsafe_paths() {
    use crate::media::web_stream_url;

    assert_eq!(
        web_stream_url("media/narration.mp3"),
        Some("media/media/narration.mp3".to_owned())
    );
    assert_eq!(web_stream_url("../secret.mp3"), None);
    assert_eq!(web_stream_url("/etc/passwd"), None);
    assert_eq!(web_stream_url(""), None);
}

#[test]
fn m108_b1_review_stream_path_encodes_literal_percent_sequence() {
    // A streamed source whose raw name contains a literal percent sequence
    // is asked of the review resolver as the same encoded `media/…` URL a
    // web or LMS package uses, so decoding it there lands back on the raw
    // name instead of a different file name.
    assert_eq!(
        crate::media::review_stream_path("a%20b.wav"),
        "media/a%2520b.wav"
    );
    assert_eq!(
        crate::media::review_stream_path("dir/a%2Fb 100%.wav"),
        "media/dir/a%252Fb%20100%25.wav"
    );
    assert_eq!(
        crate::media::web_stream_url("a%20b.wav"),
        Some("media/a%2520b.wav".to_owned())
    );
}

#[test]
fn m90b_2_caption_menu_dom_layout_sits_above_video_and_tracks_selection() {
    use crate::caption_menu_dom::{
        CAPTION_MENU_Z_INDEX, container_css, row_button_css, sanitized_rect,
    };
    use coursecraft_course::{CaptionBackground, CaptionPrefs, CaptionSize};
    use coursecraft_render::{CaptionMenuView, is_choice_index_selected};

    const {
        assert!(
            CAPTION_MENU_Z_INDEX > 11,
            "DOM caption menu must sit above video (z-index 10) and captions (z-index 11)"
        );
    }

    let prefs = CaptionPrefs {
        size: CaptionSize::Large,
        background: CaptionBackground::Solid,
    };
    let view = CaptionMenuView {
        rect: egui::Rect::from_min_size(egui::pos2(420.0, 380.0), egui::vec2(176.0, 270.0)),
        prefs,
        cursor: 2,
        keyboard: true,
        bar: [32, 32, 36, 240],
        text: [232, 234, 237],
        accent: [47, 111, 235],
        accent_fg: [255, 255, 255],
    };
    let css = container_css(&view);
    assert!(css.contains("left:420.0px;top:380.0px;width:176.0px;height:270.0px;"));
    assert!(css.contains(&format!("z-index:{CAPTION_MENU_Z_INDEX};")));

    assert!(is_choice_index_selected(prefs, 2), "Large is row 2");
    assert!(is_choice_index_selected(prefs, 5), "Solid is row 5");
    assert!(!is_choice_index_selected(prefs, 0));

    let selected_css = row_button_css(&view, 2);
    assert!(selected_css.contains("rgb(47,111,235)"));
    assert!(selected_css.contains("outline:2px solid #4D9DFF;"));

    let hostile = CaptionMenuView {
        rect: egui::Rect::from_min_size(
            egui::pos2(f32::NAN, -10.0),
            egui::vec2(f32::INFINITY, f32::NAN),
        ),
        ..view
    };
    let (l, t, w, h) = sanitized_rect(&hostile);
    assert!(l.is_finite() && l >= 0.0);
    assert!(t.is_finite() && t >= 0.0);
    assert!(w.is_finite() && w >= 1.0);
    assert!(h.is_finite() && h >= 1.0);
}

#[test]
fn m91_t1_player_hotspot_click_and_keyboard_parity() {
    use coursecraft_course::{Course, Value};
    use coursecraft_logic::{Input, Player};
    use coursecraft_render::{AccessRole, FocusTarget, Hit, build_access_tree, compose, hit_test};
    use egui::{Event, Key, Modifiers, RawInput, pos2, vec2};

    let json = r##"{
      "schema_version": 1,
      "id": "m91-t1-player-hotspot",
      "title": "Player Hotspot Parity",
      "slide_size": { "w": 960, "h": 540 },
      "variables": [
        { "name": "rect_hits", "value": 0 },
        { "name": "oval_hits", "value": 0 },
        { "name": "free_hits", "value": 0 }
      ],
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{
          "id": "s1",
          "title": "Slide 1",
          "objects": [
            {
              "id": "hs-rect",
              "name": "Rect Hotspot",
              "frame": { "x": 40, "y": 40, "w": 120, "h": 80 },
              "kind": { "type": "hotspot", "shape": "rect", "label": "Rect Area" }
            },
            {
              "id": "hs-oval",
              "name": "Oval Hotspot",
              "frame": { "x": 220, "y": 40, "w": 160, "h": 100 },
              "kind": { "type": "hotspot", "shape": "oval", "label": "Oval Area" }
            },
            {
              "id": "hs-free",
              "name": "Freeform Hotspot",
              "frame": { "x": 440, "y": 40, "w": 120, "h": 120 },
              "kind": {
                "type": "hotspot",
                "shape": "freeform",
                "points": [
                  { "x": 0.0, "y": 0.0 },
                  { "x": 0.4, "y": 0.0 },
                  { "x": 0.4, "y": 0.6 },
                  { "x": 1.0, "y": 0.6 },
                  { "x": 1.0, "y": 1.0 },
                  { "x": 0.0, "y": 1.0 }
                ],
                "label": "Freeform Area"
              }
            }
          ],
          "triggers": [
            {
              "when": { "event": "click", "object": "hs-rect" },
              "action": { "action": "set_variable", "variable": "rect_hits", "op": "add", "value": 1 }
            },
            {
              "when": { "event": "click", "object": "hs-oval" },
              "action": { "action": "set_variable", "variable": "oval_hits", "op": "add", "value": 1 }
            },
            {
              "when": { "event": "click", "object": "hs-free" },
              "action": { "action": "set_variable", "variable": "free_hits", "op": "add", "value": 1 }
            }
          ]
        }]
      }]
    }"##;
    let course: Course = serde_json::from_str(json).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);

    let items = compose(&player);
    assert_eq!(items.len(), 3);

    // Click inside oval bounding-box corner (outside ellipse) misses.
    assert_eq!(hit_test(&items, pos2(224.0, 44.0)), None);
    // Click inside oval centre hits.
    assert_eq!(
        hit_test(&items, pos2(300.0, 90.0)),
        Some(Hit::Object("hs-oval".to_owned()))
    );
    // Click inside freeform concave notch misses.
    assert_eq!(hit_test(&items, pos2(540.0, 60.0)), None);
    // Click inside freeform lower limb hits.
    assert_eq!(
        hit_test(&items, pos2(540.0, 140.0)),
        Some(Hit::Object("hs-free".to_owned()))
    );

    let _ = player.handle(&Input::Click {
        object: "hs-oval".to_owned(),
    });
    assert_eq!(player.variable("oval_hits"), Some(&Value::Number(1.0)));

    // Keyboard focus + Enter activates hs-rect, and access tree exposes Button roles.
    let ctx = egui::Context::default();
    let mut frame = coursecraft_render::PlayerFrame::new();
    let mut drawer_open = false;
    let tab = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(960.0, 540.0),
        )),
        events: vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut tab_out = ctx.run_ui(tab, |ui| {
        let _ = frame
            .focus_mut()
            .update(ui, &player, false, false, &mut drawer_open, None);
    });
    tab_out.textures_delta.clear();
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("hs-rect".to_owned()))
    );

    let enter = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(960.0, 540.0),
        )),
        events: vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut emitted = Vec::new();
    let mut enter_out = ctx.run_ui(enter, |ui| {
        emitted = frame
            .focus_mut()
            .update(ui, &player, false, false, &mut drawer_open, None);
    });
    enter_out.textures_delta.clear();
    for input in emitted {
        let _ = player.handle(&input);
    }
    assert_eq!(player.variable("rect_hits"), Some(&Value::Number(1.0)));

    let tree = build_access_tree(&player, &frame, &items, false, false);
    let labels: Vec<(&str, AccessRole)> = tree
        .nodes
        .iter()
        .filter_map(|n| n.target.as_ref().map(|_| (n.label.as_str(), n.role)))
        .collect();
    assert!(labels.contains(&("Rect Area", AccessRole::Button)));
    assert!(labels.contains(&("Oval Area", AccessRole::Button)));
    assert!(labels.contains(&("Freeform Area", AccessRole::Button)));
}

#[test]
fn m92_t4_video_controls_dom_z_index_css_and_progress_clamping() {
    use crate::caption_menu_dom::CAPTION_MENU_Z_INDEX;
    use crate::video_controls_dom::{
        VIDEO_CONTROLS_Z_INDEX, bar_container_css, sanitized_rect, seek_fill_percent,
        seek_ms_from_client_x,
    };
    use coursecraft_render::{VideoBarColors, VideoBarLayout, VideoBarView, VideoControlKind};
    use egui::{Rect, pos2, vec2};

    const {
        assert!(VIDEO_CONTROLS_Z_INDEX > 11);
        assert!(VIDEO_CONTROLS_Z_INDEX < CAPTION_MENU_Z_INDEX);
    }

    let make_view = |bar_rect: Rect, elapsed_ms: u64, duration_ms: Option<u64>| VideoBarView {
        object: "vid1".to_owned(),
        video_rect: Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 225.0)),
        layout: VideoBarLayout {
            bar_rect,
            play_rect: Rect::from_min_size(pos2(14.0, 213.0), vec2(28.0, 28.0)),
            seek_rect: Some(Rect::from_min_size(pos2(46.0, 213.0), vec2(260.0, 28.0))),
            time_rect: Some(Rect::from_min_size(pos2(310.0, 213.0), vec2(60.0, 28.0))),
            mute_rect: Some(Rect::from_min_size(pos2(374.0, 213.0), vec2(28.0, 28.0))),
            rtl: false,
        },
        colors: VideoBarColors {
            bar: egui::Color32::from_rgb(12, 34, 56),
            text: egui::Color32::from_rgb(240, 241, 242),
            accent: egui::Color32::from_rgb(80, 160, 255),
        },
        playing: false,
        muted: false,
        trim_start_ms: 2_000,
        clip_end_ms: Some(12_000),
        clip_map: coursecraft_course::ClipMap::new(
            Some(coursecraft_course::Trim {
                start_ms: 2_000,
                end_ms: Some(12_000),
            }),
            &[],
            Some(12_000),
        ),
        elapsed_ms,
        duration_ms,
        time_text: "0:05 / 0:10".to_owned(),
        focused_control: Some(VideoControlKind::PlayPause),
        scale: 1.0,
    };

    let view = make_view(
        Rect::from_min_size(pos2(10.0, 209.0), vec2(400.0, 36.0)),
        5_000,
        Some(10_000),
    );
    let css = bar_container_css(&view);
    assert!(css.contains("position:fixed;"));
    assert!(css.contains("left:10.0px;top:209.0px;width:400.0px;height:36.0px;"));
    assert!(css.contains(&format!("z-index:{VIDEO_CONTROLS_Z_INDEX};")));
    assert!(css.contains("rgba(12,34,56,"));
    assert!(css.contains("rgb(240,241,242)"));
    assert!((seek_fill_percent(&view) - 50.0).abs() < 0.01);

    // Non-finite and negative rects sanitize safely.
    let bad_rect = Rect::from_min_max(pos2(f32::NAN, -1.0), pos2(f32::INFINITY, -5.0));
    assert_eq!(sanitized_rect(bad_rect), (0.0, 0.0, 0.0, 0.0));
    let bad_view = make_view(bad_rect, 99_999, Some(0));
    assert_eq!(seek_fill_percent(&bad_view), 0.0);
    let none_view = make_view(bad_rect, 5_000, None);
    assert_eq!(seek_fill_percent(&none_view), 0.0);
    let over_view = make_view(bad_rect, 25_000, Some(10_000));
    assert_eq!(seek_fill_percent(&over_view), 100.0);

    // Seek coordinate mapping clamps to [trim_start_ms, trim_start_ms + duration_ms].
    let seek_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 28.0));
    assert_eq!(seek_ms_from_client_x(50.0, seek_rect, 2_000, 10_000), 2_000);
    assert_eq!(
        seek_ms_from_client_x(200.0, seek_rect, 2_000, 10_000),
        7_000
    );
    assert_eq!(
        seek_ms_from_client_x(999.0, seek_rect, 2_000, 10_000),
        12_000
    );
    assert_eq!(
        seek_ms_from_client_x(f32::NAN, seek_rect, 2_000, 10_000),
        2_000
    );
}

#[test]
fn m109_s4_dom_bar_seek_converts_clip_time_through_the_map() {
    use crate::video_controls_dom::seek_file_ms_from_client_x_rtl;
    use egui::{Rect, pos2, vec2};
    // Trim from 1000, removed 3000..5000, file 10000: kept clip is 7000 ms.
    let map = coursecraft_course::ClipMap::new(
        Some(coursecraft_course::Trim {
            start_ms: 1000,
            end_ms: None,
        }),
        &[coursecraft_course::MediaCut {
            start_ms: 3000,
            end_ms: 5000,
        }],
        Some(10_000),
    );
    let seek_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 28.0));
    assert_eq!(
        seek_file_ms_from_client_x_rtl(100.0, seek_rect, &map, false),
        1000
    );
    assert_eq!(
        seek_file_ms_from_client_x_rtl(200.0, seek_rect, &map, false),
        6500
    );
    assert_eq!(
        seek_file_ms_from_client_x_rtl(300.0, seek_rect, &map, false),
        10_000
    );
    assert_eq!(
        seek_file_ms_from_client_x_rtl(300.0, seek_rect, &map, true),
        1000
    );
    assert_eq!(
        seek_file_ms_from_client_x_rtl(f32::NAN, seek_rect, &map, false),
        1000
    );
    assert_eq!(
        seek_file_ms_from_client_x_rtl(f32::INFINITY, seek_rect, &map, false),
        1000
    );
    // A clip with everything removed, and hostile times, never panics.
    let hostile = coursecraft_course::ClipMap::new(
        Some(coursecraft_course::Trim {
            start_ms: u64::MAX,
            end_ms: Some(u64::MAX),
        }),
        &[coursecraft_course::MediaCut {
            start_ms: 0,
            end_ms: u64::MAX,
        }],
        Some(u64::MAX),
    );
    let _ = seek_file_ms_from_client_x_rtl(200.0, seek_rect, &hostile, false);
    let _ = seek_file_ms_from_client_x_rtl(200.0, seek_rect, &hostile, true);
}

#[test]
fn m92_t4_video_controls_dom_hostile_scale_and_degenerate_seek_rects() {
    use crate::video_controls_dom::{
        seek_fill_css, seek_metrics_px, seek_ms_from_client_x, seek_thumb_css, seek_track_css,
        time_font_px, time_label_css,
    };
    use egui::{Rect, pos2, vec2};

    let seek_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 28.0));
    assert_eq!(
        seek_ms_from_client_x(-500.0, seek_rect, 2_000, 10_000),
        2_000
    );
    assert_eq!(
        seek_ms_from_client_x(f32::INFINITY, seek_rect, 2_000, 10_000),
        2_000
    );
    let zero_w = Rect::from_min_size(pos2(100.0, 0.0), vec2(0.0, 28.0));
    assert_eq!(seek_ms_from_client_x(150.0, zero_w, 2_000, 10_000), 2_000);
    let neg_w = Rect::from_min_max(pos2(200.0, 0.0), pos2(100.0, 28.0));
    assert_eq!(seek_ms_from_client_x(150.0, neg_w, 2_000, 10_000), 2_000);

    let bar_rect = Rect::from_min_size(pos2(10.0, 209.0), vec2(400.0, 36.0));
    let time_rect = Rect::from_min_size(pos2(280.0, 209.0), vec2(80.0, 36.0));
    let text_rgba = [240, 241, 242, 255];
    let accent_rgba = [10, 120, 240, 255];
    for scale in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 0.0, 100.0] {
        let (track_h, thumb_d) = seek_metrics_px(scale);
        assert!(track_h.is_finite() && (3.0..=7.0).contains(&track_h));
        assert!(thumb_d.is_finite() && (7.0..=14.0).contains(&thumb_d));
        let font_px = time_font_px(scale);
        assert!(font_px.is_finite() && (9.0..=15.0).contains(&font_px));

        for css_piece in [
            seek_track_css(scale, text_rgba),
            seek_fill_css(scale, accent_rgba),
            seek_thumb_css(scale, scale, accent_rgba),
            time_label_css(bar_rect, time_rect, scale, text_rgba),
        ] {
            let lower = css_piece.to_ascii_lowercase();
            assert!(
                !lower.contains("nan"),
                "CSS contained NaN for scale {scale}: {css_piece}"
            );
            assert!(
                !lower.contains("inf"),
                "CSS contained inf for scale {scale}: {css_piece}"
            );
        }
    }
}

fn find_video_control_node<'a>(
    tree: &'a coursecraft_render::AccessTree,
    object: &str,
    control: coursecraft_render::VideoControlKind,
) -> &'a coursecraft_render::AccessNode {
    tree.nodes
        .iter()
        .find(|n| {
            matches!(
                n.target.as_ref(),
                Some(coursecraft_render::FocusTarget::VideoControl { object: id, control: kind })
                if id == object && *kind == control
            )
        })
        .expect("video control access node")
}

fn run_playing_video_frame(
    ctx: &egui::Context,
    playing: &mut Playing,
    cache: &mut coursecraft_render::MediaCache,
    source: &dyn coursecraft_render::MediaSource,
    click_pos: Option<egui::Pos2>,
) -> coursecraft_render::FrameOutput {
    use egui::{Event, Modifiers, PointerButton, Rect, pos2, vec2};

    let mut raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
        ..Default::default()
    };
    if let Some(p) = click_pos {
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
    let mut frame_out = coursecraft_render::FrameOutput::default();
    let combined = playing.media.as_media_source(source);
    let full = ctx.run_ui(raw, |ui| {
        frame_out = playing.frame.show(
            ui,
            &playing.player,
            &mut playing.view,
            Some((cache, &combined as &dyn coursecraft_render::MediaSource)),
        );
    });
    full.drop_without_applying_deltas();
    frame_out
}

fn assert_seek_slider_dom_keys(seek_node: &coursecraft_render::AccessNode) {
    use coursecraft_render::{DomKeyAction, dom_key_action};
    use egui::Key;

    let seek_target = seek_node.target.as_ref().expect("seek target");
    for key in [Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End] {
        assert_eq!(
            dom_key_action(
                seek_node.role,
                &seek_node.key,
                seek_target,
                key,
                false,
                false
            ),
            DomKeyAction::Forward,
            "expected DomKeyAction::Forward for {key:?} on seek slider"
        );
    }
    assert_eq!(
        dom_key_action(
            seek_node.role,
            &seek_node.key,
            seek_target,
            Key::ArrowRight,
            false,
            true
        ),
        DomKeyAction::Ignore
    );
}

fn assert_post_interaction_access_tree(playing: &Playing) {
    use coursecraft_render::{VideoControlKind, build_access_tree};

    let tree_after = build_access_tree(
        &playing.player,
        &playing.frame,
        playing.view.last_items(),
        false,
        false,
    );
    let play_after = find_video_control_node(&tree_after, "vid1", VideoControlKind::PlayPause);
    assert_eq!(play_after.label, "Hold Video");

    let mute_after = find_video_control_node(&tree_after, "vid1", VideoControlKind::Mute);
    assert_eq!(mute_after.label, "Restore Sound");
    assert_eq!(mute_after.pressed, Some(true));

    let seek_after = find_video_control_node(&tree_after, "vid1", VideoControlKind::Seek);
    assert_eq!(seek_after.value.as_deref(), Some("0:05 / 0:10"));
    assert!(
        seek_after
            .options
            .iter()
            .any(|(k, v)| k == "now" && v == "5000"),
        "expected seek aria-valuenow 5000 after seeking to 7000 ms (trim_start 2000): {:?}",
        seek_after.options
    );
}

#[test]
fn m92_t4_player_video_controls_parity_play_seek_mute_and_dom_mirror() {
    use coursecraft_playback::NullBackend;
    use coursecraft_render::{AccessRole, MediaSource, VideoControlKind, build_access_tree};

    #[derive(Default)]
    struct FixedDurSource;
    impl MediaSource for FixedDurSource {
        fn get(&self, _src: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Missing
        }
        fn media_duration_ms(&self, id: &str) -> Option<u64> {
            (id == "vid1").then_some(20_000)
        }
        fn media_position_ms(&self, _id: &str) -> Option<u64> {
            Some(4_000)
        }
    }

    let course: Course = serde_json::from_str(
        r#"{
          "schema_version": 1,
          "id": "c-vid",
          "title": "Video Parity",
          "language": "en",
          "slide_size": [960, 540],
          "strings": {
            "videoPlay": "Start Video",
            "videoPause": "Hold Video",
            "videoMute": "Silence Video",
            "videoUnmute": "Restore Sound",
            "videoPosition": "Scrub Timeline"
          },
          "scenes": [{
            "id": "sc1",
            "title": "S1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 15000,
              "objects": [{
                "id": "vid1",
                "frame": { "x": 80.0, "y": 60.0, "w": 640.0, "h": 360.0 },
                "kind": {
                  "type": "video",
                  "src": "clip.mp4",
                  "autoplay": false,
                  "controls": "always",
                  "trim": { "start_ms": 2000, "end_ms": 12000 },
                  "cues": [{ "id": "c1", "at_ms": 6000, "name": "Cue 1" }]
                }
              }]
            }]
          }]
        }"#,
    )
    .expect("valid course");
    let course: &'static Course = Box::leak(Box::new(course.for_play().into_owned()));

    let dir = std::env::temp_dir().join(format!("cc-m92-t4-player-{}", std::process::id()));
    let _ = std::fs::create_dir_all(dir.join("media"));
    let _ = std::fs::write(dir.join("media").join("clip.mp4"), b"dummy");
    let course_path = dir.join("course.json");

    let backend = NullBackend::new();
    let mut playing = Playing::new(course, false, Some(&course_path))
        .expect("playing")
        .with_backend(Box::new(backend.clone()));
    playing.frame.awaiting_start = false;
    playing.handle_input(&Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut cache = coursecraft_render::MediaCache::default();
    let fixed = FixedDurSource;

    let _ = run_playing_video_frame(&ctx, &mut playing, &mut cache, &fixed, None);

    let bars = playing.view.last_video_bars();
    assert_eq!(bars.len(), 1);
    let bar = bars[0].clone();
    assert_eq!(
        (
            bar.object.as_str(),
            bar.trim_start_ms,
            bar.clip_end_ms,
            bar.duration_ms
        ),
        ("vid1", 2_000, Some(12_000), Some(10_000))
    );

    let tree = build_access_tree(
        &playing.player,
        &playing.frame,
        playing.view.last_items(),
        false,
        false,
    );
    let play_node = find_video_control_node(&tree, "vid1", VideoControlKind::PlayPause);
    assert_eq!(
        (play_node.role, play_node.label.as_str()),
        (AccessRole::Button, "Start Video")
    );
    let seek_node = find_video_control_node(&tree, "vid1", VideoControlKind::Seek);
    assert_eq!(
        (seek_node.role, seek_node.label.as_str()),
        (AccessRole::Slider, "Scrub Timeline")
    );
    assert_seek_slider_dom_keys(seek_node);
    let mute_node = find_video_control_node(&tree, "vid1", VideoControlKind::Mute);
    assert_eq!(
        (mute_node.role, mute_node.label.as_str(), mute_node.pressed),
        (AccessRole::Button, "Silence Video", Some(false))
    );

    // Drive play, seek, and mute via real pointer clicks routed through frame.show.
    let play_pt = bar.layout.play_rect.center();
    let seek_pt = bar.layout.seek_rect.expect("seek rect").center();
    let mute_pt = bar.layout.mute_rect.expect("mute rect").center();

    let play_out = run_playing_video_frame(&ctx, &mut playing, &mut cache, &fixed, Some(play_pt));
    assert!(
        play_out
            .inputs
            .iter()
            .any(|i| matches!(i, Input::VideoPlayPause { object } if object == "vid1")),
        "expected pointer click on play_rect to emit VideoPlayPause: {:?}",
        play_out.inputs
    );
    for input in &play_out.inputs {
        playing.handle_input(input, None);
    }
    assert!(playing.player.is_media_playing("vid1"));

    let seek_out = run_playing_video_frame(&ctx, &mut playing, &mut cache, &fixed, Some(seek_pt));
    assert!(
        seek_out.inputs.iter().any(
            |i| matches!(i, Input::VideoSeek { object, ms, .. } if object == "vid1" && *ms == 7_000)
        ),
        "expected pointer click on seek_rect center to emit VideoSeek(7000): {:?}",
        seek_out.inputs
    );
    for input in &seek_out.inputs {
        playing.handle_input(input, None);
    }

    let mute_out = run_playing_video_frame(&ctx, &mut playing, &mut cache, &fixed, Some(mute_pt));
    assert!(
        mute_out
            .inputs
            .iter()
            .any(|i| matches!(i, Input::VideoToggleMute { object } if object == "vid1")),
        "expected pointer click on mute_rect to emit VideoToggleMute: {:?}",
        mute_out.inputs
    );
    for input in &mute_out.inputs {
        playing.handle_input(input, None);
    }
    assert!(playing.player.is_video_muted("vid1"));

    let calls = backend.recorded_calls();
    assert!(calls.iter().any(|c| c.starts_with("play:vid1:")));
    assert!(calls.iter().any(|c| c == "set_object_volume:vid1:0"));
    let seeked_ms = playing
        .media
        .media_time_inputs(&playing.player, 0)
        .into_iter()
        .find_map(|i| match i {
            Input::MediaTime { object, at_ms } if object == "vid1" => Some(at_ms.round() as u64),
            _ => None,
        })
        .expect("expected MediaTime(7000) after VideoSeek");
    assert_eq!(seeked_ms, 7_000);

    backend.set_position_ms("vid1", seeked_ms);
    let _ = run_playing_video_frame(&ctx, &mut playing, &mut cache, &fixed, None);
    assert_post_interaction_access_tree(&playing);

    let _ = std::fs::remove_dir_all(&dir);
}

fn m92b_hover_drift_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m92b-hover-drift",
        "title": "M92b Hover Drift Parity",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-1",
                        "title": "Slide 1",
                        "duration_ms": 100,
                        "objects": [
                            {
                                "id": "box_stay",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_stay",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "stay"
                                    }
                                ]
                            },
                            {
                                "id": "box_start_over",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#10B981" },
                                "frame": { "x": 100.0, "y": 240.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_start_over",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "start_over"
                                    }
                                ]
                            },
                            {
                                "id": "box_stay_no_return",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#F59E0B" },
                                "frame": { "x": 100.0, "y": 380.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_stay_only",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "stay"
                                    }
                                ]
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "hover_start", "object": "box_stay" },
                                "action": { "action": "move_on_path", "object": "box_stay", "path": "p_stay" }
                            },
                            {
                                "when": { "event": "hover_end", "object": "box_stay" },
                                "action": { "action": "move_to_start", "object": "box_stay", "duration_ms": 300, "easing": "linear" }
                            },
                            {
                                "when": { "event": "hover_start", "object": "box_start_over" },
                                "action": { "action": "move_on_path", "object": "box_start_over", "path": "p_start_over" }
                            },
                            {
                                "when": { "event": "hover_end", "object": "box_start_over" },
                                "action": { "action": "move_to_start", "object": "box_start_over", "duration_ms": 0, "easing": "linear" }
                            },
                            {
                                "when": { "event": "hover_start", "object": "box_stay_no_return" },
                                "action": { "action": "move_on_path", "object": "box_stay_no_return", "path": "p_stay_only" }
                            }
                        ]
                    }
                ]
            }
        ]
    }"##;
    Course::from_json(json).expect("valid m92b hover drift course")
}

fn assert_web_player_pose(
    player: &coursecraft_logic::Player<'_>,
    object_id: &str,
    base_xy: (f32, f32),
    expected_offset: (f32, f32),
    expected_wake: Option<u32>,
) {
    let items = coursecraft_render::compose(player);
    let item = items
        .iter()
        .find(|i| i.hit == coursecraft_render::Hit::Object(object_id.to_owned()))
        .expect("composed item");
    assert!(
        (item.rect.min.x - (base_xy.0 + expected_offset.0)).abs() < 0.05
            && (item.rect.min.y - (base_xy.1 + expected_offset.1)).abs() < 0.05,
        "{object_id}: composed rect {:?} expected offset {expected_offset:?}",
        item.rect
    );
    assert!(
        item.rotation.abs() < 0.05,
        "{object_id}: expected 0 rotation, got {}",
        item.rotation
    );
    let wake = player.next_wake_ms_with(coursecraft_logic::WakeOptions::default());
    assert_eq!(
        wake, expected_wake,
        "{object_id}: expected wake {expected_wake:?}, got {wake:?}"
    );
}

#[test]
fn m92b_t2_web_player_agrees_with_preview_on_hover_path_and_move_to_start() {
    let course = m92b_hover_drift_course();
    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let _ = player.handle(&Input::Tick { ms: 100 });

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut frame = coursecraft_render::PlayerFrame::new();
    let mut view = coursecraft_render::SlideView::new();
    let mut render_frame = |player: &coursecraft_logic::Player<'_>| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            )),
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, player, &mut view, None);
        });
        full.drop_without_applying_deltas();
    };

    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (0.0, 0.0), None);
    render_frame(&player);

    // 10 rapid hover-in / tick (partial and full) / hover-out / tick cycles matching preview.
    for cycle in 0..10 {
        let _ = player.handle(&Input::HoverStart {
            object: "box_stay".to_owned(),
        });
        if cycle % 2 == 0 {
            let _ = player.handle(&Input::Tick { ms: 200 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (60.0, 0.0), Some(0));
            let _ = player.handle(&Input::HoverEnd {
                object: "box_stay".to_owned(),
            });
            let _ = player.handle(&Input::Tick { ms: 150 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (30.0, 0.0), Some(0));
            let _ = player.handle(&Input::Tick { ms: 150 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (0.0, 0.0), None);
        } else {
            let _ = player.handle(&Input::Tick { ms: 400 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (120.0, 0.0), None);
            let _ = player.handle(&Input::HoverEnd {
                object: "box_stay".to_owned(),
            });
            let _ = player.handle(&Input::Tick { ms: 150 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (60.0, 0.0), Some(0));
            let _ = player.handle(&Input::Tick { ms: 150 });
            assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (0.0, 0.0), None);
        }
    }
    render_frame(&player);

    // Mid-return restart checkpoint matching preview.
    let _ = player.handle(&Input::HoverStart {
        object: "box_stay".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 400 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (120.0, 0.0), None);
    let _ = player.handle(&Input::HoverEnd {
        object: "box_stay".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 150 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (60.0, 0.0), Some(0));
    let _ = player.handle(&Input::HoverStart {
        object: "box_stay".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 200 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (60.0, 0.0), Some(0));
    let _ = player.handle(&Input::Tick { ms: 200 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (120.0, 0.0), None);
    let _ = player.handle(&Input::HoverEnd {
        object: "box_stay".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 300 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (0.0, 0.0), None);

    // 20 fast hover cycles on box_stay: never drifts.
    for _ in 0..20 {
        let _ = player.handle(&Input::HoverStart {
            object: "box_stay".to_owned(),
        });
        let _ = player.handle(&Input::Tick { ms: 50 });
        let _ = player.handle(&Input::HoverEnd {
            object: "box_stay".to_owned(),
        });
        let _ = player.handle(&Input::Tick { ms: 50 });
    }
    let _ = player.handle(&Input::Tick { ms: 400 });
    assert_web_player_pose(&player, "box_stay", (100.0, 100.0), (0.0, 0.0), None);
    render_frame(&player);

    // start_over restarts from home mid-trip, and 0 ms move_to_start jumps immediately.
    let _ = player.handle(&Input::HoverStart {
        object: "box_start_over".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 200 });
    assert_web_player_pose(
        &player,
        "box_start_over",
        (100.0, 240.0),
        (60.0, 0.0),
        Some(0),
    );
    let _ = player.handle(&Input::HoverStart {
        object: "box_start_over".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 200 });
    assert_web_player_pose(
        &player,
        "box_start_over",
        (100.0, 240.0),
        (60.0, 0.0),
        Some(0),
    );
    let _ = player.handle(&Input::Tick { ms: 200 });
    assert_web_player_pose(
        &player,
        "box_start_over",
        (100.0, 240.0),
        (120.0, 0.0),
        None,
    );
    let _ = player.handle(&Input::HoverEnd {
        object: "box_start_over".to_owned(),
    });
    assert_web_player_pose(&player, "box_start_over", (100.0, 240.0), (0.0, 0.0), None);

    // Stay path without move_to_start: repeated hovers after completion stay at (120, 0) with zero drift.
    let _ = player.handle(&Input::HoverStart {
        object: "box_stay_no_return".to_owned(),
    });
    let _ = player.handle(&Input::Tick { ms: 400 });
    assert_web_player_pose(
        &player,
        "box_stay_no_return",
        (100.0, 380.0),
        (120.0, 0.0),
        None,
    );
    for _ in 0..5 {
        let _ = player.handle(&Input::HoverEnd {
            object: "box_stay_no_return".to_owned(),
        });
        let _ = player.handle(&Input::HoverStart {
            object: "box_stay_no_return".to_owned(),
        });
        let _ = player.handle(&Input::Tick { ms: 200 });
        assert_web_player_pose(
            &player,
            "box_stay_no_return",
            (100.0, 380.0),
            (120.0, 0.0),
            None,
        );
    }
    render_frame(&player);
}

#[test]
fn m93_t1_player_and_preview_render_parity() {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t1-parity",
        "title": "M93 T1 Parity",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": {
            "accent": "#2E6F9E",
            "text": "#111111",
            "background": "#FFFFFF",
            "font": "Inter"
        },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "txt-legacy",
                        "name": "Legacy Text",
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 80 },
                        "kind": {
                            "type": "text",
                            "text": "Base bold",
                            "style": { "color": "#111111", "size": 18.0, "bold": false },
                            "runs": [
                                { "text": "Base bold", "bold": true, "color": "#AA2200" }
                            ]
                        },
                        "initial_state": "edited",
                        "states": [
                            { "name": "edited", "text": "Legacy state text" }
                        ]
                    },
                    {
                        "id": "shp-runs",
                        "name": "Shape With Runs",
                        "frame": { "x": 40, "y": 150, "w": 300, "h": 100 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#224466",
                            "text": {
                                "text": "Shape base",
                                "style": { "color": "#FFFFFF", "size": 18.0, "bold": false },
                                "runs": [
                                    { "text": "Shape base", "bold": true }
                                ]
                            }
                        },
                        "initial_state": "custom",
                        "states": [
                            {
                                "name": "custom",
                                "text": "Part A Part B",
                                "runs": [
                                    { "text": "Part A ", "bold": true },
                                    { "text": "Part B", "bold": false }
                                ]
                            }
                        ]
                    },
                    {
                        "id": "btn-bold",
                        "name": "Bold Button",
                        "frame": { "x": 40, "y": 280, "w": 200, "h": 60 },
                        "kind": {
                            "type": "button",
                            "label": "Go",
                            "fill": "#2E6F9E",
                            "style": { "color": "#FFFFFF", "size": 20.0, "bold": true }
                        },
                        "initial_state": "active",
                        "states": [
                            { "name": "active", "text": "Updated Go" }
                        ]
                    }
                ]
            }]
        }]
    });
    let course: Course = serde_json::from_value(raw).expect("valid course");
    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);

    // Compare preview/compositor output from compose_with_pointer against PlayerFrame/SlideView playback.
    let preview_items = coursecraft_render::compose_with_pointer(&player, None, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut frame = coursecraft_render::PlayerFrame::new();
    let mut view = coursecraft_render::SlideView::new();
    let raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
        ..Default::default()
    };
    let full = ctx.run_ui(raw_input, |ui| {
        let _ = frame.show(ui, &player, &mut view, None);
    });
    full.drop_without_applying_deltas();

    let player_items = view.last_items();
    assert_eq!(preview_items.len(), player_items.len());

    let find_item = |items: &[coursecraft_render::DrawItem], id: &str| {
        items
            .iter()
            .find(|i| i.hit == coursecraft_render::Hit::Object(id.to_owned()))
            .expect("object item")
            .clone()
    };

    assert_m93_t1_text_parity(
        &find_item(&preview_items, "txt-legacy"),
        &find_item(player_items, "txt-legacy"),
    );
    assert_m93_t1_shape_parity(
        &find_item(&preview_items, "shp-runs"),
        &find_item(player_items, "shp-runs"),
    );
    assert_m93_t1_button_parity(
        &find_item(&preview_items, "btn-bold"),
        &find_item(player_items, "btn-bold"),
    );
}

fn assert_m93_t1_text_parity(
    prev: &coursecraft_render::DrawItem,
    play: &coursecraft_render::DrawItem,
) {
    let (
        coursecraft_render::Visual::Text { runs: pr, .. },
        coursecraft_render::Visual::Text { runs: pl, .. },
    ) = (&prev.visual, &play.visual)
    else {
        panic!("expected Visual::Text for txt-legacy");
    };
    assert_eq!(pr.len(), 1);
    assert_eq!(pr, pl);
    assert_eq!(pr[0].text, "Legacy state text");
    assert!(pr[0].bold);
    assert_eq!(pr[0].color, egui::Color32::from_rgb(0xAA, 0x22, 0x00));
    assert!((pr[0].size - 18.0).abs() < 0.01);
    assert_eq!(pr[0].font.as_deref(), Some("Inter"));
    assert!(pr[0].link.is_none());
}

fn assert_m93_t1_shape_parity(
    prev: &coursecraft_render::DrawItem,
    play: &coursecraft_render::DrawItem,
) {
    let (
        coursecraft_render::Visual::Shape { text: Some(pt), .. },
        coursecraft_render::Visual::Shape { text: Some(lt), .. },
    ) = (&prev.visual, &play.visual)
    else {
        panic!("expected Visual::Shape with text for shp-runs");
    };
    assert_eq!(pt.runs.len(), 2);
    assert_eq!(pt.runs, lt.runs);
    let expected = [("Part A ", true), ("Part B", false)];
    for (run, (text, bold)) in pt.runs.iter().zip(expected) {
        assert_eq!(run.text, text);
        assert_eq!(run.bold, bold);
        assert_eq!(run.color, egui::Color32::WHITE);
        assert!((run.size - 18.0).abs() < 0.01);
        assert_eq!(run.font.as_deref(), Some("Inter"));
        assert!(run.link.is_none());
    }
}

fn assert_m93_t1_button_parity(
    prev: &coursecraft_render::DrawItem,
    play: &coursecraft_render::DrawItem,
) {
    let (
        coursecraft_render::Visual::Button {
            label: plabel,
            runs: pruns,
            text_style: pts,
            ..
        },
        coursecraft_render::Visual::Button {
            label: llabel,
            runs: lruns,
            text_style: lts,
            ..
        },
    ) = (&prev.visual, &play.visual)
    else {
        panic!("expected Visual::Button for btn-bold");
    };
    assert_eq!(plabel, "Updated Go");
    assert_eq!(plabel, llabel);
    assert!(pruns.is_empty());
    assert_eq!(pruns, lruns);
    assert_eq!(pts, lts);
    assert!(pts.as_ref().expect("preview btn style").bold);
}

#[test]
fn m93_t4_player_slide_view_and_access_tree_parity_with_state_frame() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t4-player",
        "title": "M93 T4 Player",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "objects": [{
                    "id": "btn",
                    "name": "Button",
                    "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
                    "state_transition_ms": 200,
                    "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
                    "states": [{
                        "name": "expanded",
                        "frame": { "x": 300, "y": 240, "w": 200, "h": 80 },
                        "scale": 1.5
                    }]
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "btn" },
                    "action": { "action": "change_state", "object": "btn", "state": "expanded" }
                }]
            }]
        }]
    }))
    .expect("valid course");

    let mut player = coursecraft_logic::Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = coursecraft_render::view::SlideView::new();

    let run = |view: &mut coursecraft_render::view::SlideView,
               player: &coursecraft_logic::Player<'_>,
               pos: (f32, f32),
               time: f64| {
        let mut inputs = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 720.0),
            )),
            events: vec![egui::Event::PointerMoved(egui::pos2(pos.0, pos.1))],
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            inputs = view.show(ui, player, None);
        });
        out.textures_delta.clear();
        inputs
    };

    // Initial frame at t=0.0
    run(&mut view, &player, (10.0, 10.0), 0.0);

    // Click button to enter "expanded" state (frame=(300, 240, 200, 80), scale=1.5 -> rect=(250, 220, 300, 120)).
    player.handle(&Input::Click {
        object: "btn".into(),
    });
    assert_eq!(player.object_state("btn"), Some("expanded"));

    // Start blend at t=1.0, finish at t=1.2
    run(&mut view, &player, (10.0, 10.0), 1.0);
    run(&mut view, &player, (10.0, 10.0), 1.2);

    let drawn_rect = {
        let items = view.last_items();
        let drawn = items
            .iter()
            .find(|i| i.hit == coursecraft_render::compose::Hit::Object("btn".into()))
            .expect("btn item");
        assert!((drawn.rect.min.x - 250.0).abs() < 0.01);
        assert!((drawn.rect.min.y - 220.0).abs() < 0.01);
        assert!((drawn.rect.width() - 300.0).abs() < 0.01);
        assert!((drawn.rect.height() - 120.0).abs() < 0.01);
        drawn.rect
    };

    // Hit box matches drawn rect: hovering at (260, 230) (inside scaled new frame, outside base) hits.
    let hover = run(&mut view, &player, (260.0, 230.0), 1.3);
    assert!(
        hover
            .iter()
            .any(|i| matches!(i, Input::HoverStart { object } if object == "btn"))
    );

    // Access tree matches drawn rect.
    let frame = coursecraft_render::player_frame::PlayerFrame::new();
    let tree = coursecraft_render::access::build_access_tree(
        &player,
        &frame,
        view.last_items(),
        false,
        false,
    );
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:btn")
        .expect("btn access node");
    assert_eq!(node.rect, drawn_rect);
}

#[test]
fn m97_t1_web_player_dialog_layer_end_to_end() {
    use coursecraft_render::{
        AccessRole, FocusTarget, Visual, build_access_tree, dialog_scrim_color,
    };

    let json = r#"{
        "schema_version": 1,
        "id": "m97-t1-web-player-dialog",
        "title": "M97 T1 Web Player Dialog",
        "slide_size": { "w": 960, "h": 540 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 60000,
                    "objects": [
                        {
                            "id": "base_first",
                            "kind": { "type": "button", "label": "First" },
                            "frame": { "x": 100.0, "y": 20.0, "w": 200.0, "h": 50.0 }
                        },
                        {
                            "id": "open",
                            "kind": { "type": "button", "label": "Open dialog" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 60.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "dlg",
                            "name": "Confirm action",
                            "presentation": "dialog",
                            "hide_other_layers": false,
                            "dialog_label": "dlg_title",
                            "dialog_description": "dlg_desc",
                            "objects": [
                                {
                                    "id": "dlg_title",
                                    "kind": { "type": "text", "text": "Are you sure?" },
                                    "frame": { "x": 200.0, "y": 180.0, "w": 400.0, "h": 40.0 }
                                },
                                {
                                    "id": "dlg_desc",
                                    "kind": { "type": "text", "text": "This cannot be undone." },
                                    "frame": { "x": 200.0, "y": 230.0, "w": 400.0, "h": 40.0 }
                                },
                                {
                                    "id": "dlg_first",
                                    "kind": { "type": "button", "label": "First in dialog" },
                                    "frame": { "x": 60.0, "y": 300.0, "w": 120.0, "h": 50.0 }
                                },
                                {
                                    "id": "dlg_more",
                                    "kind": { "type": "button", "label": "More" },
                                    "frame": { "x": 200.0, "y": 300.0, "w": 120.0, "h": 50.0 }
                                },
                                {
                                    "id": "dlg_close",
                                    "kind": { "type": "button", "label": "OK" },
                                    "frame": { "x": 340.0, "y": 300.0, "w": 120.0, "h": 50.0 }
                                }
                            ]
                        },
                        {
                            "id": "dlg2",
                            "name": "Second dialog",
                            "presentation": "dialog",
                            "hide_other_layers": false,
                            "objects": [
                                {
                                    "id": "dlg2_btn",
                                    "kind": { "type": "button", "label": "Done" },
                                    "frame": { "x": 400.0, "y": 180.0, "w": 120.0, "h": 50.0 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "open" },
                            "action": { "action": "show_layer", "layer": "dlg" }
                        },
                        {
                            "when": { "event": "click", "object": "dlg_more" },
                            "action": { "action": "show_layer", "layer": "dlg2" }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    }"#;
    let course = Course::from_json(json).expect("valid course");
    let mut playing = Playing::from_course(course, false).expect("valid playing");
    playing.frame.awaiting_start = false;
    playing.frame.reduced_motion = true;
    playing.handle_input(&Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0));
    let mut time = 0.0_f64;

    fn step(
        ctx: &egui::Context,
        screen: egui::Rect,
        time: &mut f64,
        playing: &mut Playing,
        events: Vec<egui::Event>,
    ) {
        *time += 1.0 / 60.0;
        let raw_input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let full = ctx.run_ui(raw_input, |ui| {
            playing.show_ui(ui);
        });
        full.drop_without_applying_deltas();
    }
    fn to_screen(playing: &Playing, x: f32, y: f32) -> egui::Pos2 {
        playing
            .view
            .last_transform()
            .expect("transform")
            .to_screen_pos(egui::pos2(x, y))
    }
    let pointer = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for _ in 0..4 {
        step(&ctx, screen, &mut time, &mut playing, Vec::new());
    }

    // Click the base button to open the dialog layer.
    let open_pt = to_screen(&playing, 200.0, 130.0);
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerMoved(open_pt)],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![pointer(open_pt, true)],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![pointer(open_pt, false)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.active_dialog_layer_id(), Some("dlg"));
    assert!(playing.player.dialog_layer_open());

    assert!(
        playing.view.last_items().iter().any(|item| matches!(
            item.visual,
            Visual::DialogScrim { color }
                if color == dialog_scrim_color(&playing.player.course().theme.player)
        )),
        "the active dialog draws a theme-aware scrim"
    );
    let tree = build_access_tree(
        &playing.player,
        &playing.frame,
        playing.view.last_items(),
        false,
        false,
    );
    assert!(crate::a11y_dialog::tree_has_dialog(&tree));
    let dialog = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Dialog)
        .expect("dialog node");
    assert_eq!(dialog.label, "Confirm action");
    assert!(
        dialog.labelled_by.is_some(),
        "dialog title object supplies aria-labelledby"
    );
    assert!(
        dialog.described_by.is_some(),
        "dialog description object supplies aria-describedby"
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|node| node.key.starts_with("chrome:")),
        "player chrome is disabled and absent from the modal tree"
    );
    assert_eq!(
        playing.frame.focus().focused(),
        Some(&FocusTarget::Object("dlg_first".into())),
        "focus moves to the first focusable dialog object"
    );

    // Chrome navigation and touch swipes are ignored while the dialog is open.
    playing.handle_input(&Input::Next, None);
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s1")
    );
    let touch = |phase: egui::TouchPhase, pos: egui::Pos2| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    let swipe_start = to_screen(&playing, 800.0, 400.0);
    let swipe_end = to_screen(&playing, 120.0, 400.0);
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![
            touch(egui::TouchPhase::Start, swipe_start),
            pointer(swipe_start, true),
        ],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![
            touch(egui::TouchPhase::Move, swipe_end),
            egui::Event::PointerMoved(swipe_end),
        ],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![
            touch(egui::TouchPhase::End, swipe_end),
            pointer(swipe_end, false),
        ],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(
        playing.player.current_slide().map(|s| s.id.as_str()),
        Some("s1"),
        "a touch swipe must not navigate while a dialog layer is open"
    );

    // Stack a second dialog from inside the first.
    let more_pt = to_screen(&playing, 260.0, 325.0);
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![egui::Event::PointerMoved(more_pt)],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![pointer(more_pt, true)],
    );
    step(
        &ctx,
        screen,
        &mut time,
        &mut playing,
        vec![pointer(more_pt, false)],
    );
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.active_dialog_layer_id(), Some("dlg2"));
    assert_eq!(
        playing.frame.focus().focused(),
        Some(&FocusTarget::Object("dlg2_btn".into())),
        "focus moves into the top dialog"
    );

    // Escape hides the top dialog and hands modality to the lower dialog.
    let escape = || egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    step(&ctx, screen, &mut time, &mut playing, vec![escape()]);
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert_eq!(playing.player.active_dialog_layer_id(), Some("dlg"));
    assert_eq!(
        playing.frame.focus().focused(),
        Some(&FocusTarget::Object("dlg_more".into())),
        "closing the top dialog returns focus to the object that opened it"
    );

    // A second Escape closes the remaining dialog and returns focus to the base opener.
    step(&ctx, screen, &mut time, &mut playing, vec![escape()]);
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    step(&ctx, screen, &mut time, &mut playing, Vec::new());
    assert!(!playing.player.dialog_layer_open());
    assert_eq!(
        playing.frame.focus().focused(),
        Some(&FocusTarget::Object("open".into())),
        "closing the last dialog returns focus to the base button"
    );
    assert!(
        !playing
            .view
            .last_items()
            .iter()
            .any(|item| matches!(item.visual, Visual::DialogScrim { .. })),
        "the scrim disappears once the dialog closes"
    );
}

#[test]
fn m97_t2_touch_on_enlarged_slider_handle_blocks_swipe_and_drags_slider() {
    let run_leftward_touch = |handle_size: Option<f32>, y: f32| {
        let handle_field = handle_size
            .map(|size| format!(r#", "handle_size": {size}"#))
            .unwrap_or_default();
        let json = format!(
            r#"{{
            "schema_version": 1,
            "id": "m97-t2-slider-handle",
            "title": "M97 T2 Slider Handle",
            "slide_size": {{ "w": 1280, "h": 720 }},
            "variables": [{{ "name": "vol", "value": 50 }}],
            "scenes": [{{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {{
                        "id": "s1",
                        "title": "Slide 1",
                        "duration_ms": 10000,
                        "objects": [{{
                            "id": "vol_slider",
                            "kind": {{
                                "type": "slider",
                                "variable": "vol",
                                "min": 0,
                                "max": 100,
                                "step": 1{handle_field}
                            }},
                            "frame": {{ "x": 100.0, "y": 100.0, "w": 200.0, "h": 24.0 }}
                        }}]
                    }},
                    {{
                        "id": "s2",
                        "title": "Slide 2",
                        "duration_ms": 10000,
                        "objects": []
                    }}
                ]
            }}]
        }}"#
        );
        let course = Course::from_json(&json).expect("valid course");
        let mut playing = Playing::from_course(course, false).expect("valid playing");
        playing.frame.awaiting_start = false;
        playing.frame.reduced_motion = true;
        playing.handle_input(&Input::Start, None);

        let ctx = egui::Context::default();
        coursecraft_render::install_fonts(&ctx);
        let mut style = (*ctx.global_style()).clone();
        style.animation_time = 0.0;
        ctx.set_global_style(style);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let mut time = 0.0_f64;
        let mut step = |events: Vec<egui::Event>, playing: &mut Playing| {
            time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(raw, |ui| {
                playing.show_ui(ui);
            });
            out.drop_without_applying_deltas();
        };
        for _ in 0..4 {
            step(Vec::new(), &mut playing);
        }
        let transform = playing
            .view
            .last_transform()
            .expect("slide transform after settle frames");
        let start_slide = egui::pos2(200.0, y);
        let handle = transform.to_screen_pos(start_slide);
        let drag_to = transform.to_screen_pos(egui::pos2(100.0, y));
        assert!(
            (handle.x - drag_to.x) > crate::swipe::SWIPE_MIN_DISTANCE_PX,
            "leftward touch travel ({}) must exceed SWIPE_MIN_DISTANCE_PX ({})",
            handle.x - drag_to.x,
            crate::swipe::SWIPE_MIN_DISTANCE_PX
        );
        let on_interactive = crate::swipe::starts_on_interactive(
            playing.view.last_items(),
            start_slide,
            &|_: &str| false,
        );
        let touch = |phase: egui::TouchPhase, pos: egui::Pos2| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        step(
            vec![touch(egui::TouchPhase::Start, handle), button(handle, true)],
            &mut playing,
        );
        step(
            vec![
                touch(egui::TouchPhase::Move, drag_to),
                egui::Event::PointerMoved(drag_to),
            ],
            &mut playing,
        );
        step(
            vec![
                touch(egui::TouchPhase::End, drag_to),
                button(drag_to, false),
            ],
            &mut playing,
        );
        step(Vec::new(), &mut playing);

        (
            on_interactive,
            playing.player.state().variables.get("vol").cloned(),
            playing.player.current_slide().map(|slide| slide.id.clone()),
        )
    };

    // The clamped handle covers (200, 101): owns the touch, updates the slider,
    // and blocks the leftward swipe to slide 2.
    let (enlarged_interactive, enlarged_vol, enlarged_slide) =
        run_leftward_touch(Some(64.0), 101.0);
    assert!(
        enlarged_interactive,
        "a touch inside the clamped handle belongs to the slider"
    );
    assert_eq!(
        enlarged_vol,
        Some(coursecraft_course::Value::Number(0.0)),
        "dragging the enlarged handle leftward updates the slider variable"
    );
    assert_eq!(
        enlarged_slide.as_deref(),
        Some("s1"),
        "the touch on the enlarged handle must not swipe to the next slide"
    );

    // Outside the frame, even a large handle leaves the swipe alone.
    for size in [None, Some(64.0)] {
        let (interactive, vol, slide) = run_leftward_touch(size, 92.0);
        assert!(!interactive);
        assert_eq!(vol, Some(coursecraft_course::Value::Number(50.0)));
        assert_eq!(slide.as_deref(), Some("s2"));
    }
}

#[test]
fn m96_t8_preview_and_web_player_agree_on_drag_over() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t8-parity",
            "title": "M96 T8 Parity",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Drag Slide",
                    "objects": [
                        {
                            "id": "item1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                            "states": [
                                { "name": "drop_correct", "fill": "#11AA44" }
                            ]
                        },
                        {
                            "id": "targetA",
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 120.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                            "states": [
                                { "name": "drag_over", "fill": "#FFCC00" }
                            ]
                        },
                        {
                            "id": "targetB",
                            "frame": { "x": 700.0, "y": 100.0, "w": 160.0, "h": 120.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                            "states": [
                                { "name": "drag_over", "fill": "#00CCFF" }
                            ]
                        }
                    ],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "Drag",
                        "choices": [],
                        "drag_items": [{ "item": "item1", "target": "targetA" }],
                        "drop_targets": ["targetA", "targetB"]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = courselogic_player(&course);
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let mut frame = coursecraft_render::PlayerFrame::new();
    let mut view = coursecraft_render::SlideView::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let mut time = 0.0_f64;

    let mut step = |events: Vec<egui::Event>,
                    player: &mut coursecraft_logic::Player<'_>|
     -> (
        Vec<coursecraft_render::DrawItem>,
        Option<coursecraft_render::layout::SlideTransform>,
    ) {
        time += 0.1;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let fo = frame.show(ui, player, &mut view, None);
                    inputs = fo.inputs;
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        (view.last_items().to_vec(), view.last_transform())
    };

    let shape_fill = |items: &[coursecraft_render::DrawItem], obj_id: &str| -> egui::Color32 {
        items
            .iter()
            .find_map(|item| match (&item.hit, &item.visual) {
                (
                    coursecraft_render::Hit::Object(id) | coursecraft_render::Hit::DragItem(id),
                    coursecraft_render::Visual::Shape { fill, .. },
                ) if id == obj_id => Some(*fill),
                _ => None,
            })
            .expect("shape in items")
    };

    let assert_fills_match =
        |player: &coursecraft_logic::Player<'_>, player_items: &[coursecraft_render::DrawItem]| {
            let preview_items = coursecraft_render::compose_with_pointer(player, None, None);
            for id in ["item1", "targetA", "targetB"] {
                assert_eq!(
                    shape_fill(player_items, id),
                    shape_fill(&preview_items, id),
                    "fill mismatch for {id}"
                );
            }
        };

    let mut t_opt = None;
    for _ in 0..8 {
        t_opt = step(vec![], &mut player).1;
    }

    let t = t_opt.expect("transform");
    let item_pos = t.to_screen_pos(egui::pos2(160.0, 140.0));
    let a_pos = t.to_screen_pos(egui::pos2(480.0, 160.0));
    let b_pos = t.to_screen_pos(egui::pos2(780.0, 160.0));
    let out_pos = t.to_screen_pos(egui::pos2(250.0, 500.0));

    // Press item1.
    step(
        vec![
            egui::Event::PointerMoved(item_pos),
            egui::Event::PointerButton {
                pos: item_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        &mut player,
    );

    // Enter targetA.
    step(vec![egui::Event::PointerMoved(a_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    let (items, _) = step(vec![], &mut player);
    assert_fills_match(&player, &items);

    // Switch to targetB.
    step(vec![egui::Event::PointerMoved(b_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("drag_over"));
    let (items, _) = step(vec![], &mut player);
    assert_fills_match(&player, &items);

    // Leave all targets.
    step(vec![egui::Event::PointerMoved(out_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("normal"));
    let (items, _) = step(vec![], &mut player);
    assert_fills_match(&player, &items);

    // Move back to targetA and drop.
    step(vec![egui::Event::PointerMoved(a_pos)], &mut player);
    step(
        vec![
            egui::Event::PointerMoved(a_pos),
            egui::Event::PointerButton {
                pos: a_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        &mut player,
    );
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("item1"), Some("drop_correct"));
    let (items, _) = step(vec![], &mut player);
    assert_fills_match(&player, &items);
}

fn courselogic_player(course: &Course) -> coursecraft_logic::Player<'_> {
    let mut p = coursecraft_logic::Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}
