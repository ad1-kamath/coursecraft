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
    assert_eq!(iso8601_from_unix_secs(-5), "1969-12-31T23:59:55Z");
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

#[test]
fn m105_s6_placing_key_maps_arrows_steps_enter_and_escape() {
    assert_eq!(
        placing_key(egui::Key::ArrowRight, false),
        PlacingKey::Move {
            dx_px: PIN_STEP_PX,
            dy_px: 0.0
        }
    );
    assert_eq!(
        placing_key(egui::Key::ArrowLeft, true),
        PlacingKey::Move {
            dx_px: -PIN_STEP_LARGE_PX,
            dy_px: 0.0
        }
    );
    assert_eq!(
        placing_key(egui::Key::ArrowUp, false),
        PlacingKey::Move {
            dx_px: 0.0,
            dy_px: -PIN_STEP_PX
        }
    );
    assert_eq!(placing_key(egui::Key::Enter, false), PlacingKey::Place);
    assert_eq!(placing_key(egui::Key::Escape, false), PlacingKey::Cancel);
    assert_eq!(placing_key(egui::Key::Tab, false), PlacingKey::None);
    assert_eq!(placing_key(egui::Key::A, false), PlacingKey::None);
}

#[test]
fn m105_s6_keyboard_pin_starts_centred_moves_clamps_and_places() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    // Moving before placing does nothing.
    assert_eq!(review.move_pin_cursor(10.0, 0.0, 1280.0, 720.0), None);

    review.enter_placing(1280.0, 720.0);
    assert!(review.placing);
    assert_eq!(review.pin_cursor, Some((640.0, 360.0)));

    // One plain step right and down, then a large step left.
    assert_eq!(
        review.move_pin_cursor(PIN_STEP_PX, PIN_STEP_PX, 1280.0, 720.0),
        Some((650.0, 370.0))
    );
    assert_eq!(
        review.move_pin_cursor(-PIN_STEP_LARGE_PX, 0.0, 1280.0, 720.0),
        Some((600.0, 370.0))
    );
    // The pin stops at the slide edges, never past them.
    assert_eq!(
        review.move_pin_cursor(-10_000.0, -10_000.0, 1280.0, 720.0),
        Some((0.0, 0.0))
    );
    assert_eq!(
        review.move_pin_cursor(10_000.0, 10_000.0, 1280.0, 720.0),
        Some((1280.0, 720.0))
    );
    // Hostile deltas and sizes cannot move the pin off the slide.
    assert_eq!(
        review.move_pin_cursor(f64::NAN, f64::INFINITY, 1280.0, 720.0),
        Some((1280.0, 720.0))
    );

    assert!(review.place_pin_at_keyboard("s1", None, Some(1500)));
    assert!(!review.placing, "placing ends once the pin is placed");
    assert_eq!(review.pin_cursor, None);
    assert!(review.focus_field_pending, "the composer takes focus");
    let composer = review.composer.as_ref().expect("composer open");
    assert_eq!(composer.pin.x, Some(1280.0));
    assert_eq!(composer.pin.y, Some(720.0));
    assert_eq!(composer.pin.time_ms, Some(1500));
    // A second Enter with nothing placing places nothing.
    assert!(!review.place_pin_at_keyboard("s1", None, None));
}

#[test]
fn m105_s6_escape_cancels_placing_and_hostile_slide_sizes_pin_at_origin() {
    let mut review = state();
    review.enter_placing(0.0, -5.0);
    assert_eq!(review.pin_cursor, Some((0.0, 0.0)));
    review.enter_placing(f64::NAN, f64::INFINITY);
    assert_eq!(review.pin_cursor, Some((0.0, 0.0)));
    review.cancel_placing();
    assert!(!review.placing);
    assert_eq!(review.pin_cursor, None);
    assert!(!review.place_pin_at_keyboard("s1", None, None));
}

#[test]
fn m105_s6_saved_deleted_and_export_events_queue_for_announcement() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    assert!(review.take_events().is_empty(), "nothing happened yet");
    add_via_composer(&mut review, "a note", pin());
    assert_eq!(review.take_events(), vec![ReviewEvent::CommentSaved]);
    assert!(
        review.take_events().is_empty(),
        "drained events stay drained"
    );

    assert!(review.delete("own-1"));
    review.note_export_result(true);
    review.note_export_result(false);
    assert_eq!(
        review.take_events(),
        vec![
            ReviewEvent::CommentDeleted,
            ReviewEvent::CommentsExported,
            ReviewEvent::ExportFailed
        ]
    );

    // A refused save announces nothing.
    review.begin_new(pin());
    review.composer.as_mut().expect("composer").text = "   ".to_owned();
    assert!(
        review
            .commit_composer("own-2", "2026-12-21T10:00:00Z")
            .is_err()
    );
    assert!(review.take_events().is_empty());

    // The queue is bounded even if a host never drains it.
    let mut review = state();
    for _ in 0..(MAX_PENDING_EVENTS + 4) {
        review.note_export_result(true);
    }
    assert_eq!(review.take_events().len(), MAX_PENDING_EVENTS);
}

#[test]
fn m105_s6_pin_labels_name_the_comment_and_group_counts_cluster() {
    let course = course_with_baseline();
    let mut comment = baseline_comment();
    comment.reviewer = "Dana".to_owned();
    comment.text = "the dotted line is wrong".to_owned();
    assert_eq!(
        pin_label(&course, 3, &comment),
        "Comment 3 by Dana: the dotted line is wrong"
    );
    assert_eq!(group_pin_label(&course, 4), "4 comments");

    // Overridden player strings win, placeholders and all.
    let mut custom = course_with_baseline();
    custom.strings.insert(
        "commentPinLabel".into(),
        "Note {n} ({reviewer}): {text}".into(),
    );
    custom
        .strings
        .insert("commentGroupLabel".into(), "{n} notes here".into());
    assert_eq!(
        pin_label(&custom, 3, &comment),
        "Note 3 (Dana): the dotted line is wrong"
    );
    assert_eq!(group_pin_label(&custom, 4), "4 notes here");

    // No reviewer still labels the pin by its text alone.
    comment.reviewer = String::new();
    assert_eq!(pin_label(&course, 1, &comment), "the dotted line is wrong");
}

#[test]
fn m105_s6_pin_label_text_is_capped_without_splitting_characters() {
    let course = course_with_baseline();
    let mut comment = baseline_comment();
    comment.reviewer = "Dana".to_owned();
    comment.text = "語".repeat(PIN_LABEL_MAX_CHARS + 50);
    let label = pin_label(&course, 2, &comment);
    assert!(label.ends_with('…'), "{label}");
    assert!(
        label.chars().count() <= PIN_LABEL_MAX_CHARS + "Comment 2 by Dana: ".chars().count() + 1,
        "label stays bounded: {} chars",
        label.chars().count()
    );
    assert_eq!(truncate_label_text("short", 10), "short");
    assert_eq!(truncate_label_text("abcdef", 0), "…");
    assert_eq!(truncate_label_text("", 0), "");
}

#[test]
fn m105_s6_drawer_side_mirrors_and_narrow_screens_get_the_bottom_sheet() {
    assert_eq!(drawer_side(false), DrawerSide::Left);
    assert_eq!(drawer_side(true), DrawerSide::Right);
    assert_eq!(drawer_placement(1280.0), DrawerPlacement::Side);
    assert_eq!(
        drawer_placement(DRAWER_BOTTOM_MAX_WIDTH + 1.0),
        DrawerPlacement::Side
    );
    assert_eq!(
        drawer_placement(DRAWER_BOTTOM_MAX_WIDTH),
        DrawerPlacement::Bottom
    );
    assert_eq!(drawer_placement(390.0), DrawerPlacement::Bottom);
    assert_eq!(drawer_placement(0.0), DrawerPlacement::Bottom);
    assert_eq!(drawer_placement(f32::NAN), DrawerPlacement::Bottom);
    const { assert!(PIN_TAP_SIZE >= 44.0, "pins stay tappable at any zoom") }
}

fn many_comments(count: usize) -> SavedReview {
    let own = (0..count)
        .map(|index| Comment {
            id: format!("c{index}"),
            reply_to: None,
            slide_id: "s1".to_owned(),
            layer_id: None,
            x: Some(((index % 25) * 40) as f64),
            y: Some(((index / 25) * 40) as f64),
            time_ms: None,
            reviewer: "Jo".to_owned(),
            date: "2026-12-21T10:00:00Z".to_owned(),
            text: format!("note {index}"),
            status: CommentStatus::Open,
            round: 1,
            source_course_id: String::new(),
            source_course_version: String::new(),
        })
        .collect();
    SavedReview {
        name: "Jo".to_owned(),
        own,
    }
}

#[test]
fn m105_s6_five_hundred_pins_on_one_slide_cluster_without_loss() {
    let mut review = ReviewState::new(
        Vec::new(),
        many_comments(500),
        true,
        Vec::new(),
        storage_key("course-1", "v1"),
    );
    // The drawer lists every one of them for this slide.
    assert_eq!(review.drawer_comments(Some("s1")).len(), 500);
    assert_eq!(review.drawer_comments(Some("s2")).len(), 0);
    review.all_slides = true;
    assert_eq!(review.drawer_comments(Some("s2")).len(), 500);

    let last = review.comments.last().unwrap().id.clone();
    review.select_group(vec![last.clone(), review.comments[0].id.clone()]);
    assert!(review.show_drawer);
    assert_eq!(review.selected_group.len(), 2);
    assert!(review.take_reveal(&last));
    assert!(!review.take_reveal(&last));
    assert_eq!(review.drawer_comments(Some("s1")).len(), 500);
    let saved = review.comments.clone();
    review.note_export_result(false);
    assert!(review.export_failed);
    assert_eq!(review.take_events(), [ReviewEvent::ExportFailed]);
    assert_eq!(review.comments, saved);

    // Screen points at tap-target spacing cluster into far fewer pins,
    // with no pin dropped from its cluster.
    let points: Vec<(f32, f32)> = (0..500_u32)
        .map(|index| (((index % 25) * 40) as f32, ((index / 25) * 40) as f32))
        .collect();
    let groups = group_pins(&points, PIN_TAP_SIZE);
    assert!(groups.len() < 500, "{} clusters for 500 pins", groups.len());
    let mut covered: Vec<usize> = groups.into_iter().flatten().collect();
    covered.sort_unstable();
    assert_eq!(covered, (0..500).collect::<Vec<_>>());

    // All 500 on the very same spot are one cluster with a count.
    let same = vec![(100.0, 100.0); 500];
    let groups = group_pins(&same, PIN_TAP_SIZE);
    assert_eq!(groups, vec![(0..500).collect::<Vec<_>>()]);
}

#[test]
fn m105_s6_five_thousand_comments_export_completely_and_fast() {
    let course = course_with_baseline();
    let review_for = |count: usize| {
        ReviewState::new(
            Vec::new(),
            many_comments(count),
            true,
            Vec::new(),
            storage_key("course-1", "v1"),
        )
    };
    let bytes = review_for(5_000).export_csv(&course).expect("export 5000");
    let parsed = parse_review_csv(&bytes).expect("parse exported csv");
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.rows.len(), 5_000);
    assert_eq!(parsed.rows[0].id, "c0");
    assert_eq!(parsed.rows[4_999].id, "c4999");

    // Growth, not a wall-clock limit: four times the comments must not take
    // more than about eight times as long (best of 3). The smaller size is
    // large enough to take tens of ms here, so a few ms of noise on a slow
    // machine cannot move the ratio near eight; the smaller time is floored
    // at 25 ms for faster machines still.
    let measure = |count: usize| {
        let review = review_for(count);
        (0..3)
            .map(|_| {
                let started = std::time::Instant::now();
                let _ = review.export_csv(&course).expect("export");
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small = measure(5_000).max(std::time::Duration::from_millis(25));
    let large = measure(20_000).max(std::time::Duration::from_millis(25));
    assert!(
        large <= small * 8,
        "export grew faster than the comments: 5000 took {small:?}, 20000 took {large:?}"
    );
}

#[test]
fn hunt0190_c_second_composer_silently_discards_the_open_draft() {
    // app.rs keeps the toolbar Add comment button live while a composer is
    // open; pressing it starts placing and the next click calls begin_new,
    // which replaces the open composer and its typed text.
    let mut review = state();
    assert!(review.save_name("Jo"));
    review.begin_new(pin());
    review.composer.as_mut().expect("composer").text = "typed but not saved".to_owned();
    review.enter_placing(1280.0, 720.0);
    let mut pinned = pin();
    pinned.x = Some(600.0);
    review.begin_new(pinned);
    assert_eq!(
        review.composer.as_ref().expect("composer").text,
        "typed but not saved",
        "reopening the composer must not silently discard the open draft"
    );
}

#[test]
fn m105_b2_pin_gesture_inputs_never_reach_the_course() {
    // H4: a click (or Enter/Space) that places or picks a pin belongs to
    // the review layer alone. Every course input that gesture can produce
    // in the same frame is dropped, quiz choices and hotspots included;
    // only timing, media and focus bookkeeping pass through.
    use coursecraft_course::{Link, Value};
    use coursecraft_logic::Input;
    let taken: Vec<Input> = vec![
        Input::Click { object: "o".into() },
        Input::DoubleClick { object: "o".into() },
        Input::SlideBackgroundClick,
        Input::SelectChoice { choice: "a".into() },
        Input::HotspotClicked { x: 10.0, y: 20.0 },
        Input::HotspotMarkerRemoved { index: 0 },
        Input::SetInputValue {
            object: "slider".into(),
            value: Value::Number(3.0),
        },
        Input::TextEntered { text: "hi".into() },
        Input::LinkClicked {
            object: "t".into(),
            link: Link::Url {
                url: "https://example.test".into(),
            },
        },
        Input::SequenceMoved {
            choice: "a".into(),
            to: 1,
        },
        Input::MatchSelected {
            left: "l".into(),
            right: None,
        },
        Input::WordBankPlaced {
            blank: 0,
            word: Some(1),
        },
        Input::MarkerToggled { object: "m".into() },
        Input::MarkersClosed,
        Input::DragDropped {
            item: "i".into(),
            target: None,
            x: 0.0,
            y: 0.0,
        },
        Input::DragOver {
            item: "i".into(),
            target: None,
        },
        Input::ObjectDropped {
            object: "i".into(),
            x: 0.0,
            y: 0.0,
        },
        Input::PanelScrolled {
            object: "p".into(),
            offset: 5.0,
        },
        Input::Submit,
        Input::KeyPressed {
            key: "Enter".into(),
        },
        Input::Key { key: " ".into() },
        Input::HoverStart { object: "o".into() },
        Input::HoverEnd { object: "o".into() },
    ];
    for input in &taken {
        assert!(
            review_takes_course_input(input),
            "review must take {input:?}"
        );
    }
    let kept: Vec<Input> = vec![
        Input::Tick { ms: 16 },
        Input::MediaEnded { object: "v".into() },
        Input::FocusChanged { object: None },
        Input::Next,
    ];
    for input in &kept {
        assert!(!review_takes_course_input(input), "course keeps {input:?}");
    }

    // With no pin gesture in the frame, every input flows as published.
    let mut all = taken.clone();
    filter_review_consumed(&mut all, false);
    assert_eq!(all, taken);
    // With one, only the untouched kinds remain.
    let mut mixed = taken.clone();
    mixed.extend(kept.clone());
    filter_review_consumed(&mut mixed, true);
    assert_eq!(mixed, kept);
}

#[test]
fn m105_b2_new_reply_and_edit_over_a_draft_ask_first() {
    // H6: starting a new pin, reply or edit while a comment box holds
    // unsaved text parks the request and asks; keeping leaves the draft
    // untouched, discarding carries the parked change out.
    let mut review = state();
    assert!(review.save_name("Jo"));
    review.begin_new(pin());
    review.composer.as_mut().expect("composer").text = "typed but not saved".to_owned();

    assert!(
        !review.begin_reply("round1"),
        "reply waits behind the draft"
    );
    assert!(review.pending_composer.is_some());
    assert_eq!(
        review.composer.as_ref().expect("composer").text,
        "typed but not saved"
    );
    review.cancel_pending();
    assert!(review.pending_composer.is_none());
    assert_eq!(
        review.composer.as_ref().expect("composer").text,
        "typed but not saved",
        "keeping the draft changes nothing"
    );

    assert!(!review.begin_new(pin()), "a new pin also waits");
    assert!(review.confirm_pending(), "discarding carries it out");
    let composer = review.composer.as_ref().expect("composer");
    assert_eq!(composer.kind, ComposerKind::New);
    assert!(composer.text.is_empty());

    // Closing (Cancel or Escape) asks the same way over a draft.
    review.composer.as_mut().expect("composer").text = "again unsaved".to_owned();
    review.request_close_composer();
    assert!(
        review.composer.is_some(),
        "draft survives the close request"
    );
    assert_eq!(
        review.pending_composer,
        Some(PendingComposer::Close),
        "the close waits for an answer"
    );
    assert!(review.confirm_pending());
    assert!(review.composer.is_none());
}

#[test]
fn m105_b2_close_without_a_draft_needs_no_ask() {
    // L5/H6: Escape on an empty box (or an untouched edit) closes at once;
    // only changed text earns the question.
    let mut review = state();
    assert!(review.save_name("Jo"));
    review.begin_new(pin());
    review.request_close_composer();
    assert!(review.composer.is_none());
    assert!(review.pending_composer.is_none());

    add_via_composer(&mut review, "saved words", pin());
    assert!(review.begin_edit("own-1"));
    review.request_close_composer();
    assert!(review.composer.is_none(), "unedited edit closes at once");
    assert!(review.pending_composer.is_none());

    assert!(review.begin_edit("own-1"));
    review.composer.as_mut().expect("composer").text = "changed words".to_owned();
    review.request_close_composer();
    assert!(review.composer.is_some(), "a changed edit asks first");
    review.cancel_pending();
    assert_eq!(
        review.composer.as_ref().expect("composer").text,
        "changed words"
    );
}

#[test]
fn m105_b2_name_prompt_pending_focus_and_checked_state() {
    // M5/L6 (state half): a reviewer who owes a name starts with the
    // prompt pending focus so the host lands focus in the field on the
    // first frame it is enabled, and the checked state the DOM layer
    // announces for Whole slide / This slide / All slides is exact.
    let review = state();
    assert!(review.needs_name_prompt());
    assert!(review.focus_field_pending, "the name field is owed focus");
    let mut named = state();
    assert!(named.save_name("Jo"));
    assert!(!named.needs_name_prompt());
    assert_eq!(checked_attr(true), "true");
    assert_eq!(checked_attr(false), "false");
}

#[test]
fn rel0190_f2_open_review_windows_block_dom_overlays_and_pins_get_cutouts() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    assert!(!review.blocks_dom_overlays());
    review.begin_new(pin());
    assert!(
        !review.blocks_dom_overlays(),
        "the composer cuts its window out of the overlays instead of hiding them"
    );
    assert!(review.composer_box_open());
    review.composer = None;
    assert!(!review.blocks_dom_overlays());
    assert!(!review.composer_box_open());
    review.pending_composer = Some(super::PendingComposer::Close);
    assert!(
        !review.blocks_dom_overlays(),
        "the discard-draft question also cuts out instead of hiding"
    );
    assert!(review.composer_box_open());
    review.pending_composer = None;
    let unnamed = state();
    assert!(
        unnamed.blocks_dom_overlays(),
        "the name prompt is a modal window"
    );

    let cutouts = pin_cutout_rects(&[(100.0, 200.0), (f32::NAN, 0.0), (300.0, 400.0)]);
    assert_eq!(cutouts.len(), 2, "non-finite pin points make no cutout");
    let half = PIN_TAP_SIZE / 2.0;
    assert_eq!(
        cutouts[0],
        [100.0 - half, 200.0 - half, PIN_TAP_SIZE, PIN_TAP_SIZE]
    );
}

#[test]
fn rel0190_f8_window_cutout_expands_by_shadow_margin() {
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(200.0, 80.0));
    let margin = egui::epaint::MarginF32 {
        left: 10.0,
        right: 20.0,
        top: 5.0,
        bottom: 40.0,
    };
    assert_eq!(
        super::window_cutout_rect(rect, margin),
        Some([90.0, 45.0, 230.0, 125.0]),
        "the cutout covers the window plus its shadow on every side"
    );
    let bad_margin = egui::epaint::MarginF32 {
        left: f32::NAN,
        right: -3.0,
        top: 5.0,
        bottom: 40.0,
    };
    assert_eq!(
        super::window_cutout_rect(rect, bad_margin),
        Some([100.0, 45.0, 200.0, 125.0]),
        "non-finite and negative shadow parts count as no margin"
    );
    let infinite =
        egui::Rect::from_min_size(egui::pos2(f32::INFINITY, 0.0), egui::vec2(10.0, 10.0));
    assert_eq!(super::window_cutout_rect(infinite, margin), None);
}

#[test]
fn hunt0190_c_save_draft_formats_a_pre_epoch_clock_as_utc() {
    let mut review = state();
    assert!(review.save_name("Jo"));
    review.begin_new(pin());
    if let Some(composer) = review.composer.as_mut() {
        composer.text = "clock skew note".to_owned();
    }
    assert!(review.save_draft(Some("own-neg".to_owned()), -1));
    assert_eq!(
        review.comment("own-neg").expect("comment").date,
        "1969-12-31T23:59:59.999Z"
    );
}

#[test]
fn m105_b3_pins_paint_below_review_windows_but_above_the_slide() {
    // M3: canvas pins used to paint in the foreground layer, over the
    // comment box and name prompt that overlap the slide. Pins now sit
    // above the slide's background layer and below every review window.
    assert!(PIN_LAYER_ORDER > egui::Order::Background);
    assert!(PIN_LAYER_ORDER < REVIEW_WINDOW_ORDER);
}

#[test]
fn m105_b3_toolbar_wraps_at_320px_and_cancel_is_touch_sized() {
    // M4: at 320 px wide the placing toolbar ran off the right edge, and
    // the only way out was Escape (which a touch screen has not got).
    // Lay the same buttons out in the production wrapping layout and
    // check every one of them lands inside the screen.
    let ctx = egui::Context::default();
    let mut button_rects: Vec<egui::Rect> = Vec::new();
    let mut cancel_rect = egui::Rect::NOTHING;
    for _ in 0..2 {
        button_rects.clear();
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                ui.with_layout(toolbar_layout(false), |ui| {
                    button_rects.push(ui.button("Comments").rect);
                    button_rects.push(ui.button("Add comment").rect);
                    let cancel =
                        ui.add(egui::Button::new("Cancel").min_size(PLACING_CANCEL_MIN_SIZE));
                    cancel_rect = cancel.rect;
                    button_rects.push(cancel.rect);
                    button_rects.push(ui.button("Add comment on whole slide").rect);
                    button_rects.push(ui.button("Export comments (CSV)").rect);
                    button_rects.push(ui.button("Choose the course folder").rect);
                });
            },
        );
        out.drop_without_applying_deltas();
    }
    for rect in &button_rects {
        assert!(
            rect.min.x >= 0.0 && rect.max.x <= 320.0,
            "toolbar button {rect:?} runs off a 320 px screen"
        );
    }
    assert_eq!(button_rects.len(), 6);
    assert!(
        cancel_rect.width() >= PIN_TAP_SIZE && cancel_rect.height() >= PIN_TAP_SIZE,
        "placing Cancel is {cancel_rect:?}, smaller than a tap target"
    );
    // Escape still cancels placing for keyboard reviewers.
    assert_eq!(placing_key(egui::Key::Escape, false), PlacingKey::Cancel);
    assert_eq!(placing_key(egui::Key::Escape, true), PlacingKey::Cancel);
}

#[test]
fn m105_b3_pre_epoch_dates_use_floor_division() {
    assert_eq!(iso8601_from_unix_secs(-1), "1969-12-31T23:59:59Z");
    assert_eq!(iso8601_from_unix_secs(-86_400), "1969-12-31T00:00:00Z");
    assert_eq!(iso8601_from_unix_secs(-86_401), "1969-12-30T23:59:59Z");
    // Far outside years 1–9999 still reads as the epoch, never a panic.
    assert_eq!(iso8601_from_unix_secs(i64::MIN), "1970-01-01T00:00:00Z");
    assert_eq!(iso8601_from_unix_secs(i64::MAX), "1970-01-01T00:00:00Z");
}

#[test]
fn m105_b2_escape_in_name_input_maps_to_escape_and_enter_submits_name() {
    // L5: Escape inside the name input must not be swallowed by the
    // `data-review="name"` Enter branch; it must queue Escape so the prompt
    // closes just like any other review control.
    assert_eq!(
        review_control_keydown(Some(KEY_NAME_INPUT), "Escape"),
        ReviewControlKeyAction::Escape
    );
    assert_eq!(
        review_control_keydown(Some(KEY_NAME_INPUT), "Enter"),
        ReviewControlKeyAction::SubmitName
    );
    assert_eq!(
        review_control_keydown(Some(KEY_NAME_INPUT), "a"),
        ReviewControlKeyAction::None
    );
    assert_eq!(
        review_control_keydown(Some(KEY_COMPOSER_DRAFT), "Escape"),
        ReviewControlKeyAction::Escape
    );
    assert_eq!(
        review_control_keydown(Some(KEY_COMPOSER_DRAFT), "Enter"),
        ReviewControlKeyAction::None
    );
    assert_eq!(
        review_control_keydown(None, "Escape"),
        ReviewControlKeyAction::Escape
    );
}

#[test]
fn m105_b2_name_prompt_and_composer_use_distinct_accessible_keys_and_textbox_in_dialog() {
    // M2: name prompt, composer, placing cancel, and discard confirmation must
    // never share accessible node keys when open together.
    let all_keys = [
        KEY_NAME_INPUT,
        KEY_NAME_SAVE,
        KEY_NAME_CANCEL,
        KEY_COMPOSER_DRAFT,
        KEY_COMPOSER_SAVE,
        KEY_COMPOSER_CANCEL,
        KEY_COMPOSER_WHOLE_SLIDE,
        KEY_PLACING_CANCEL,
        KEY_DRAFT_KEEP,
        KEY_DRAFT_DISCARD,
    ];
    let unique: std::collections::HashSet<&str> = all_keys.iter().copied().collect();
    assert_eq!(
        unique.len(),
        all_keys.len(),
        "duplicate review accessible key in {all_keys:?}"
    );

    // M5: the name prompt's `<input>` lives inside the modal dialog container
    // (`in_dialog == true`) with no `role="dialog"` override on the `<input>`
    // itself, preserving its native `textbox` semantics alongside its buttons.
    let name_input = review_control_spec(KEY_NAME_INPUT, true, None, true);
    assert_eq!(name_input.tag, "input");
    assert_eq!(name_input.role, None);
    assert!(name_input.in_dialog);

    let name_save = review_control_spec(KEY_NAME_SAVE, false, None, true);
    assert_eq!(name_save.tag, "button");
    assert_eq!(name_save.role, None);
    assert!(name_save.in_dialog);

    let name_cancel = review_control_spec(KEY_NAME_CANCEL, false, None, true);
    assert_eq!(name_cancel.tag, "button");
    assert_eq!(name_cancel.role, None);
    assert!(name_cancel.in_dialog);

    let draft = review_control_spec(KEY_COMPOSER_DRAFT, true, None, false);
    assert_eq!(draft.tag, "textarea");
    assert!(!draft.in_dialog);
}

#[test]
fn m105_b2_focus_retry_waits_for_enabled_frame() {
    // M1: a disabled sizing-pass frame must not consume `focus_field_pending`;
    // only the first enabled frame takes focus and clears the flag.
    let mut pending = true;
    assert!(!take_focus_when_enabled(&mut pending, false));
    assert!(pending, "disabled pass must keep focus pending");
    assert!(take_focus_when_enabled(&mut pending, true));
    assert!(!pending, "first enabled frame clears focus_field_pending");
    assert!(!take_focus_when_enabled(&mut pending, true));
}

#[test]
fn m105_b5_extreme_pin_coordinates_clamp_to_slide_edge() {
    // M10 editor/player parity: finite extreme coordinates (1e300) clamp in
    // f64 before casting to f32 and land on the slide edge instead of
    // overflowing to infinity and dropping the pin.
    let size = coursecraft_course::Size { w: 1280, h: 720 };
    let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(640.0, 360.0));
    let transform = coursecraft_render::SlideTransform::fit(rect, size).expect("transform");
    let slide_rect = transform.slide_rect();

    let (sx, sy) = pin_screen_pos(Some(1e300), Some(20.0), 1280.0, 720.0, &transform)
        .expect("extreme positive x must produce a finite clamped pin");
    assert!(sx.is_finite() && sy.is_finite());
    assert!(
        (sx - slide_rect.max.x).abs() < 0.01,
        "sx={sx}, max={}",
        slide_rect.max.x
    );
    assert!(sy >= slide_rect.min.y && sy <= slide_rect.max.y);

    let (nx, ny) = pin_screen_pos(Some(-1e300), Some(-1e300), 1280.0, 720.0, &transform)
        .expect("extreme negative coords must clamp to top-left");
    assert!((nx - slide_rect.min.x).abs() < 0.01);
    assert!((ny - slide_rect.min.y).abs() < 0.01);

    assert!(pin_screen_pos(Some(f64::NAN), Some(20.0), 1280.0, 720.0, &transform).is_none());
    assert!(pin_screen_pos(Some(f64::INFINITY), Some(20.0), 1280.0, 720.0, &transform).is_none());
    assert!(pin_screen_pos(None, Some(20.0), 1280.0, 720.0, &transform).is_none());
}
