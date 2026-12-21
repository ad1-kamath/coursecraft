//! M105 s5: reviewer comments on a review page.

use super::*;
use coursecraft_course::Course;
use coursecraft_format::review_csv::parse_review_csv;

fn course_with_baseline() -> Course {
    let text = r##"{
        "schema_version": 1,
        "id": "course-1",
        "title": "Demo",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [
                { "id": "s1", "title": "Intro", "duration_ms": 5000,
                  "layers": [{ "id": "lay1", "name": "Layer 1", "objects": [] }] },
                { "id": "s2", "title": "Next", "duration_ms": 3000 }
            ]
        }],
        "comments": [{
            "id": "round1", "slide_id": "s1", "layer_id": "lay1",
            "x": 100, "y": 200, "time_ms": 1000,
            "reviewer": "Sam", "date": "2026-12-01T09:00:00Z",
            "text": "earlier note", "status": "fixed", "round": 2
        }]
    }"##;
    Course::from_json(text).expect("course")
}

fn baseline_comment() -> Comment {
    course_with_baseline()
        .comments
        .into_iter()
        .next()
        .expect("baseline comment")
}

fn state() -> ReviewState {
    ReviewState::new(
        vec![baseline_comment()],
        SavedReview::default(),
        true,
        vec!["big.mp4".to_owned()],
        storage_key("course-1", "v1"),
    )
}

fn pin() -> PinDraft {
    PinDraft {
        slide_id: "s1".to_owned(),
        layer_id: None,
        x: Some(40.0),
        y: Some(50.0),
        time_ms: Some(1200),
    }
}

fn add_via_composer(state: &mut ReviewState, text: &str, pin: PinDraft) {
    state.begin_new(pin);
    if let Some(composer) = state.composer.as_mut() {
        composer.text = text.to_owned();
    }
    state
        .commit_composer("own-1", "2026-12-21T10:00:00Z")
        .expect("commit");
}

#[test]
fn m105_s5_page_detection_keys_off_review_meta_or_embedded_data() {
    assert!(meta_is_review(Some("review")));
    assert!(meta_is_review(Some(" Review ")));
    assert!(!meta_is_review(Some("web")));
    assert!(!meta_is_review(Some("scorm12")));
    assert!(!meta_is_review(None));
    assert!(is_review_page_with(Some("review"), false));
    assert!(is_review_page_with(Some("web"), true));
    assert!(!is_review_page_with(Some("web"), false));
    assert!(!is_review_page_with(None, false));
}

#[test]
fn m105_s5_storage_key_is_per_course_and_version() {
    assert_eq!(
        storage_key("course-1", "v1"),
        "coursecraft:review:course-1:v1"
    );
    assert_ne!(storage_key("course-1", "v1"), storage_key("course-1", "v2"));
    assert_ne!(storage_key("course-1", "v1"), storage_key("course-2", "v1"));
    let hostile = storage_key(&"x".repeat(10_000), "v1");
    assert!(hostile.len() < 600, "hostile id clamped: {}", hostile.len());
}

#[test]
fn m105_s5_saved_payload_round_trips_and_drops_hostile_rows() {
    let mut review = state();
    assert!(review.save_name("  Jo  "));
    add_via_composer(&mut review, "fix the title", pin());
    let text = review.payload_json().expect("payload");
    let parsed = parse_saved(&text).expect("parsed");
    assert_eq!(parsed.name, "Jo");
    assert_eq!(parsed.own.len(), 1);
    assert_eq!(parsed.own[0].text, "fix the title");

    // Oversized, malformed and hostile rows are dropped, never fatal.
    assert!(parse_saved(&"x".repeat(MAX_SAVED_BYTES + 1)).is_none());
    assert!(parse_saved("not json").is_none());
    let hostile = r#"{"name":"Jo","own":[
        {"id":"","slide_id":"s1","text":"hi"},
        {"id":"dup","slide_id":"s1","text":"one"},
        {"id":"dup","slide_id":"s1","text":"two"},
        {"id":"no-slide","slide_id":"","text":"hi"},
        {"id":"long","slide_id":"s1","text":"hi","round":0}
    ]}"#;
    let parsed = parse_saved(hostile).expect("hostile parses leniently");
    assert_eq!(parsed.own.len(), 2);
    assert_eq!(parsed.own[0].id, "dup");
    assert_eq!(parsed.own[1].id, "long");
}

#[test]
fn m105_s5_merge_keeps_baseline_read_only_and_own_editable() {
    let mut own = baseline_comment();
    own.id = "round1".to_owned(); // collides with the published round
    own.text = "stale saved copy".to_owned();
    let mut mine = baseline_comment();
    mine.id = "mine".to_owned();
    mine.reviewer = "Jo".to_owned();
    let review = ReviewState::new(
        vec![baseline_comment()],
        SavedReview {
            name: "Jo".to_owned(),
            own: vec![own, mine],
        },
        true,
        Vec::new(),
        storage_key("course-1", "v1"),
    );
    assert_eq!(review.comments.len(), 2, "colliding saved copy dropped");
    assert!(!review.is_own("round1"), "earlier round stays read-only");
    assert!(review.is_own("mine"));
    assert_eq!(
        review.comment("round1").expect("baseline").text,
        "earlier note"
    );
}

#[test]
fn m105_s5_own_comments_edit_and_delete_baseline_refuses() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    add_via_composer(&mut review, "first draft", pin());

    assert!(review.begin_edit("own-1"));
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "second draft".to_owned();
    }
    review
        .commit_composer("unused-id", "2026-12-21T11:00:00Z")
        .expect("edit commit");
    let edited = review.comment("own-1").expect("own comment");
    assert_eq!(edited.text, "second draft");
    assert_eq!(edited.date, "2026-12-21T11:00:00Z");
    assert_eq!(edited.x, Some(40.0), "edit keeps the pin");

    assert!(!review.begin_edit("round1"), "baseline cannot be edited");
    assert!(!review.delete("round1"), "baseline cannot be deleted");
    assert!(review.delete("own-1"));
    assert!(review.comment("own-1").is_none());
    assert_eq!(review.comments.len(), 1, "only the baseline remains");
}

#[test]
fn m105_s5_reply_copies_the_parent_pin_and_baseline_stays_put() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    assert!(review.begin_reply("round1"));
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "still broken".to_owned();
    }
    review
        .commit_composer("reply-1", "2026-12-21T10:00:00Z")
        .expect("reply commit");
    let reply = review.comment("reply-1").expect("reply");
    assert_eq!(reply.reply_to.as_deref(), Some("round1"));
    assert_eq!(reply.slide_id, "s1");
    assert_eq!(reply.layer_id.as_deref(), Some("lay1"));
    assert_eq!(reply.x, Some(100.0));
    assert_eq!(reply.time_ms, Some(1000));
    assert_eq!(reply.round, 2, "reply joins the parent round");
    assert!(review.is_own("reply-1"));
    assert!(!review.begin_reply("no-such-comment"));
}

#[test]
fn m105_s5_commit_refuses_no_name_empty_text_and_duplicate_id() {
    let mut review = state();
    review.begin_new(pin());
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "hello".to_owned();
    }
    assert_eq!(
        review.commit_composer("own-1", "2026-12-21T10:00:00Z"),
        Err(CommitError::NameRequired)
    );
    assert!(review.save_name("Jo"));
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "   ".to_owned();
    }
    assert_eq!(
        review.commit_composer("own-1", "2026-12-21T10:00:00Z"),
        Err(CommitError::TextEmpty)
    );
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "x".repeat(MAX_COMMENT_TEXT_BYTES + 1);
    }
    assert_eq!(
        review.commit_composer("own-1", "2026-12-21T10:00:00Z"),
        Err(CommitError::TextTooLong)
    );
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "fine".to_owned();
    }
    assert_eq!(
        review.commit_composer("round1", "2026-12-21T10:00:00Z"),
        Err(CommitError::DuplicateId)
    );
}

#[test]
fn m105_s5_whole_slide_comment_has_no_position() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    let mut whole = pin();
    whole.x = None;
    whole.y = None;
    add_via_composer(&mut review, "whole slide note", whole);
    let comment = review.comment("own-1").expect("own comment");
    assert_eq!(comment.x, None);
    assert_eq!(comment.y, None);
    assert_eq!(comment.time_ms, Some(1200));
}

#[test]
fn m105_s5_visible_pins_follow_slide_layer_and_time() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    add_via_composer(&mut review, "base note", pin());

    let at = |ms: u64| move |_: &Comment| ms;
    // On s1 with no layer showing at 500 ms: neither pin (layer pin needs
    // its layer, the 1200 ms pin has not been reached).
    let shown = review.visible_pins("s1", &[], at(500));
    assert!(shown.is_empty(), "{shown:?}");
    // Layer showing at 1500 ms: both pins.
    let shown = review.visible_pins("s1", &["lay1".to_owned()], at(1500));
    assert_eq!(shown.len(), 2, "{shown:?}");
    // Another slide shows neither.
    let shown = review.visible_pins("s2", &["lay1".to_owned()], at(1500));
    assert!(shown.is_empty());
}

#[test]
fn m105_s5_overlapping_pins_group_with_a_count() {
    let points = [(10.0, 10.0), (16.0, 12.0), (200.0, 200.0), (12.0, 26.0)];
    let groups = group_pins(&points, 20.0);
    assert_eq!(groups, vec![vec![0, 1, 3], vec![2]]);
    assert_eq!(group_pins(&points, 0.0).len(), 4);
}

#[test]
fn m105_s5_picked_files_match_external_media_relative_to_root() {
    let external = vec!["big.mp4".to_owned(), "audio/track 1.mp3".to_owned()];
    assert_eq!(
        match_picked_file("Review/media/big.mp4", &external).as_deref(),
        Some("big.mp4")
    );
    assert_eq!(
        match_picked_file("media/audio/track 1.mp3", &external).as_deref(),
        Some("audio/track 1.mp3")
    );
    assert_eq!(
        match_picked_file("big.mp4", &external).as_deref(),
        Some("big.mp4")
    );
    assert_eq!(match_picked_file("Review/other.txt", &external), None);
    assert_eq!(match_picked_file("", &external), None);
}

#[test]
fn m105_s5_export_round_trips_through_the_csv_reader() {
    let course = course_with_baseline();
    let mut review = ReviewState::new(
        course.comments.clone(),
        SavedReview::default(),
        true,
        Vec::new(),
        storage_key("course-1", "v1"),
    );
    assert!(review.save_name("Jo =Smith"));
    add_via_composer(&mut review, "=SUM(A1) needs a look", pin());

    let bytes = review.export_csv(&course).expect("export");
    let parsed = parse_review_csv(&bytes).expect("parse exported csv");
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.rows.len(), 2);
    let baseline = parsed
        .rows
        .iter()
        .find(|row| row.id == "round1")
        .expect("baseline row");
    assert_eq!(baseline.slide, "Slide 1: Intro");
    assert_eq!(baseline.status, ReviewStatus::Fixed);
    assert_eq!(baseline.course_id, "course-1");
    let own = parsed
        .rows
        .iter()
        .find(|row| row.id == "own-1")
        .expect("own row");
    assert_eq!(
        own.comment, "=SUM(A1) needs a look",
        "formula escape undone"
    );
    assert_eq!(own.reviewer, "Jo =Smith");
    assert_eq!(own.x, Some(40.0));
    assert_eq!(own.time_ms, Some(1200));
    assert_eq!(own.status, ReviewStatus::Open);
}

#[test]
fn m105_s5_iso8601_from_unix_secs_formats_utc() {
    assert_eq!(iso8601_from_unix_secs(0), "1970-01-01T00:00:00Z");
    assert_eq!(
        iso8601_from_unix_secs(1_766_000_000),
        "2025-12-17T19:33:20Z"
    );
    assert_eq!(iso8601_from_unix_secs(-5), "1970-01-01T00:00:00Z");
}

#[test]
fn m105_s5_course_version_prefers_the_build_id() {
    let mut course = course_with_baseline();
    assert_eq!(course_version_of(&course), "1");
    course.build_id = Some("build-42".to_owned());
    assert_eq!(course_version_of(&course), "build-42");
}

#[test]
fn partial_folder_pick_keeps_missing_files() {
    let mut review = state();
    review.external_media.push("second.mp4".into());
    assert_eq!(
        match_picked_file("course/other/big.mp4", &review.external_media),
        None
    );
    review.picked(&["big.mp4".into()]);
    assert_eq!(review.external_media, ["second.mp4"]);
    review.picked(&["second.mp4".into()]);
    assert!(review.external_media.is_empty());
}

#[test]
fn failed_draft_preserves_text_and_wall_time_survives_reload_at_quota() {
    let mut course = course_with_baseline();
    course.strings.insert("slide".into(), "Page".into());
    course
        .strings
        .insert("commentTooLong".into(), "Shorter".into());
    assert_eq!(ui_slide_label(&course, "s1"), "Page 1: Intro");
    let mut review = state();
    review.save_name("Rita");
    review.begin_new(pin());
    review.composer.as_mut().expect("draft").text = "語".repeat(12000);
    assert!(!review.save_draft(Some("own".into()), 0));
    assert_eq!(review.save_error, Some(CommitError::TextTooLong));
    assert_eq!(course.chrome_string("commentTooLong"), "Shorter");
    review.composer.as_mut().expect("draft").text = "edited".into();
    assert!(!review.save_draft(None, 0));
    assert!(review.save_draft(Some("own".into()), 1_767_225_600_123));
    course.comments.clear();
    let saved = review.payload_json();
    let mut restored = ReviewState::restore(&course, "k".into(), vec![], false, |_| saved);
    restored.persist_with(|_, _| false);
    assert_eq!(restored.name, "Rita");
    assert!(!restored.storage_ok);
    add_via_composer(&mut restored, "another", pin());
    restored.persist_with(|_, text| parse_saved(text).is_some_and(|r| r.own.len() == 2));
    assert!(restored.storage_ok);
    let rows = parse_review_csv(&restored.export_csv(&course).expect("csv"))
        .expect("read")
        .rows;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].date, "2026-01-01T00:00:00.123Z");
    assert_eq!(rows[0].slide, "Slide 1: Intro");
}
