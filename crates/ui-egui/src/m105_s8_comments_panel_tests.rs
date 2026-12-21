//! M105 s8: the Comments panel — grouped by slide with replies in thread
//! order and deleted slides last, status/reviewer/round/search filters,
//! click-to-jump to slide, layer and timeline time, status, reply and
//! delete through the engine, and Export CSV.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::comments_panel::{
    CommentsPanelState, distinct_reviewers, distinct_rounds, grouped_comments, iso8601_utc,
    text_is_rtl,
};
use crate::dock::Panel;
use crate::panels;
use crate::test_harness::TestHarness;
use coursecraft_course::{Comment, CommentStatus, Course};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn comment(id: &str, slide_id: &str, text: &str) -> Comment {
    Comment {
        id: id.to_owned(),
        reply_to: None,
        slide_id: slide_id.to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: "2026-12-21T10:00:00Z".to_owned(),
        text: text.to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: "hello-course".to_owned(),
        source_course_version: "1".to_owned(),
    }
}

fn course_with(comments: Vec<Comment>) -> Course {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.comments = comments;
    // A slide duration past the pinned times, so the timeline does not clamp
    // the playhead a jump just moved.
    if let Some(slide) = course.slide_mut("s-tabs") {
        slide.duration_ms = 8000;
        for layer in &mut slide.layers {
            layer.duration_ms = 8000;
        }
    }
    course
}

fn harness_with(comments: Vec<Comment>) -> TestHarness {
    let mut h = TestHarness::new_with_size(course_with(comments), (1600.0, 1400.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn open_panel(h: &mut TestHarness) {
    panels::open_at(&mut h.editor, Panel::Comments, None);
    h.idle_frame();
    h.idle_frame();
    h.idle_frame();
}

#[test]
fn m105_s8_panel_groups_by_slide_with_threads_and_deleted_last() {
    let mut reply = comment("a1", "s-tabs", "reply to the hazard one");
    reply.reply_to = Some("a".to_owned());
    reply.reviewer = "Dana".to_owned();
    let mut hazard = comment("a", "s-tabs", "check the hazard labels");
    hazard.layer_id = Some("l2".to_owned());
    hazard.time_ms = Some(1500);
    hazard.round = 2;
    hazard.status = CommentStatus::Fixed;
    let course = course_with(vec![
        reply.clone(),
        comment("b", "s-intro", "welcome typo"),
        hazard,
        comment("c", "s-tabs", "second hazard note"),
        comment("gone", "no-such-slide", "orphan note"),
    ]);
    let groups = grouped_comments(&course, &CommentsPanelState::default());
    let labels: Vec<&str> = groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Slide 1: Welcome",
            "Slide 2: Three hazards",
            "Slide deleted"
        ],
        "course order, deleted slide last: {labels:?}"
    );
    // Indices: reply=0, b=1, hazard=2, c=3, gone=4.
    assert_eq!(groups[0].rows, [1]);
    assert_eq!(groups[1].rows, [2, 0, 3], "a reply follows its parent");
    assert_eq!(groups[2].rows, [4]);
    assert_eq!(groups[1].rows.len(), 3, "the group count includes replies");
    assert_eq!(reply.text, "reply to the hazard one");
    // The deleted group is the one with no slide.
    assert_eq!(groups[2].slide_id, None);
    assert_eq!(distinct_reviewers(&course), ["Dana", "Sam"]);
    assert_eq!(distinct_rounds(&course), [1, 2]);
}

#[test]
fn m105_s8_filters_by_status_reviewer_round_and_search() {
    let mut fixed = comment("a", "s-intro", "Fix the title");
    fixed.status = CommentStatus::Fixed;
    fixed.round = 2;
    let mut by_dana = comment("b", "s-intro", "title case matters");
    by_dana.reviewer = "Dana".to_owned();
    let course = course_with(vec![fixed, by_dana, comment("c", "s-tabs", "unrelated")]);

    let by_status = CommentsPanelState {
        status_filter: Some(CommentStatus::Fixed),
        ..CommentsPanelState::default()
    };
    let groups = grouped_comments(&course, &by_status);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].rows, [0], "only the fixed comment passes");

    let by_reviewer = CommentsPanelState {
        reviewer_filter: "Dana".to_owned(),
        ..CommentsPanelState::default()
    };
    let groups = grouped_comments(&course, &by_reviewer);
    assert_eq!(groups[0].rows, [1]);

    let by_round = CommentsPanelState {
        round_filter: Some(2),
        ..CommentsPanelState::default()
    };
    assert_eq!(grouped_comments(&course, &by_round)[0].rows, [0]);

    let by_search = CommentsPanelState {
        search: "TITLE".to_owned(),
        ..CommentsPanelState::default()
    };
    let groups = grouped_comments(&course, &by_search);
    assert_eq!(
        groups[0].rows,
        [0, 1],
        "search matches text case-insensitively"
    );

    let by_author = CommentsPanelState {
        search: "dana".to_owned(),
        ..CommentsPanelState::default()
    };
    assert_eq!(grouped_comments(&course, &by_author)[0].rows, [1]);
}

#[test]
fn m105_s8_clicking_a_comment_jumps_to_its_slide_layer_and_time() {
    let mut hazard = comment("a", "s-tabs", "check the hazard labels");
    hazard.layer_id = Some("l2".to_owned());
    hazard.time_ms = Some(1500);
    let mut h = harness_with(vec![hazard]);
    h.editor.selection.slide = "s-intro".to_owned();
    open_panel(&mut h);
    assert!(panels::is_shown(&h.editor, Panel::Comments), "panel open");
    assert!(
        h.find_text("check the hazard labels").is_some(),
        "comment shown"
    );
    let at = h
        .find_text("check the hazard labels")
        .expect("comment text");
    h.click_at(at);
    h.idle_frame();
    assert_eq!(h.editor.selection.slide, "s-tabs");
    assert_eq!(h.editor.selection.layer.as_deref(), Some("l2"));
    assert_eq!(h.editor.ui.timeline.playhead_ms, 1500);
    assert_eq!(
        h.editor.ui.comments_panel.highlighted_comment_id.as_deref(),
        Some("a"),
        "the pin is marked highlighted for s9"
    );
}

#[test]
fn m105_s8_jump_to_deleted_slide_comment_keeps_selection() {
    let gone = comment("gone", "no-such-slide", "orphan note");
    let mut h = harness_with(vec![gone.clone()]);
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.jump_to_comment(&gone);
    assert_eq!(h.editor.selection.slide, "s-intro", "no slide to select");
    assert_eq!(
        h.editor.ui.comments_panel.highlighted_comment_id.as_deref(),
        Some("gone")
    );
    let (message, _) = h.editor.ui.status_message.clone().expect("a note");
    assert!(message.contains("deleted slide"), "note shown: {message}");
}

#[test]
fn m105_s8_status_reply_and_delete_are_engine_commands_with_undo() {
    let mut h = harness_with(vec![comment("a", "s-intro", "please fix this")]);
    h.editor.set_author_name("Alex Author");
    open_panel(&mut h);

    // Status: open the comment's status combo and pick Fixed.
    let combo = h.find_text("Open").expect("status combo");
    h.click_at(combo);
    h.idle_frame();
    h.idle_frame();
    let fixed = h.find_text("Fixed").expect("Fixed choice");
    h.click_at(fixed);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor
            .session
            .course
            .comment("a")
            .expect("comment")
            .status,
        CommentStatus::Fixed,
        "status set through the panel"
    );

    // Reply: the draft is prefilled with the name from the settings.
    let reply = h.find_text_last("Reply").expect("Reply button");
    h.click_at(reply);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.comments_panel.reply_name, "Alex Author",
        "author name from the settings"
    );
    h.editor.ui.comments_panel.reply_draft = "Fixed now, thanks".to_owned();
    h.idle_frame();
    // The Send button can start below the panel's scroll fold: scroll to it.
    if let Some(at) = h.find_text("Your name") {
        h.scroll_over(at, -500.0);
        h.idle_frame();
    }
    let send = h.find_text("Send reply").expect("Send reply button");
    h.click_at(send);
    h.idle_frame();
    h.idle_frame();
    let stored = &h.editor.session.course.comments;
    assert_eq!(stored.len(), 2, "the reply was added: {stored:?}");
    let reply = stored.iter().find(|c| c.id != "a").expect("the reply");
    assert_eq!(reply.reply_to.as_deref(), Some("a"));
    assert_eq!(reply.reviewer, "Alex Author");
    assert_eq!(reply.text, "Fixed now, thanks");
    assert!(
        reply.date.starts_with("20") && reply.date.ends_with('Z'),
        "the reply carries an ISO date: {}",
        reply.date
    );
    // The reply is one undo step.
    h.editor.session.undo().expect("undo the reply");
    assert_eq!(stored_len(&h), 1, "reply undone");
}

#[test]
fn m105_s8_delete_asks_first_then_removes_as_one_undo_step() {
    let mut h = harness_with(vec![comment("a", "s-intro", "please fix this")]);
    open_panel(&mut h);
    let del = h.find_text("Delete").expect("Delete button");
    h.click_at(del);
    h.idle_frame();
    assert_eq!(stored_len(&h), 1, "nothing deleted before confirming");
    assert!(
        h.find_text("Delete this comment?").is_some(),
        "confirmation shown"
    );
    let confirm = h.find_text("Delete").expect("confirm Delete");
    h.click_at(confirm);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(stored_len(&h), 0, "the comment is deleted");
    h.editor.session.undo().expect("undo the delete");
    assert_eq!(stored_len(&h), 1, "delete undoes in one step");
}

fn stored_len(h: &TestHarness) -> usize {
    h.editor.session.course.comments.len()
}

#[test]
fn m105_s8_export_csv_button_saves_a_round_trip_file() {
    let mut mine = comment("a", "s-intro", "please fix this");
    mine.x = Some(10.0);
    mine.y = Some(20.0);
    let mut h = harness_with(vec![mine]);
    open_panel(&mut h);
    let export = h.find_text("Export comments (CSV)").expect("Export button");
    let requests = h.click_at_requests(export);
    h.idle_frame();
    let csv = requests.iter().find_map(|r| match r {
        crate::EditorRequest::SaveText { text, file_name }
            if file_name == "course-comments.csv" =>
        {
            Some(text.clone())
        }
        _ => None,
    });
    let csv = csv.expect("a SaveText request with the CSV");
    let parsed =
        coursecraft_format::review_csv::parse_review_csv(csv.as_bytes()).expect("the CSV parses");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].id, "a");
    assert_eq!(parsed.rows[0].comment, "please fix this");
    assert_eq!(parsed.rows[0].x, Some(10.0));
    // And the exported file imports cleanly into an empty course copy.
    h.editor.session.course.comments.clear();
    h.editor.import_feedback_csvs(vec![csv]);
    assert_eq!(h.editor.session.course.comments.len(), 1, "round trip");
    assert_eq!(h.editor.session.course.comments[0].text, "please fix this");
}

#[test]
fn m105_s8_view_tab_comments_button_opens_the_panel() {
    let mut h = harness_with(vec![comment("a", "s-intro", "panel me")]);
    let view = h.find_text("View").expect("View tab");
    h.click_at(view);
    h.idle_frame();
    h.idle_frame();
    let comments = h.find_text("Comments").expect("Comments ribbon button");
    h.click_at(comments);
    h.idle_frame();
    h.idle_frame();
    h.idle_frame();
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "View › Comments shows the panel"
    );
    assert!(h.find_text("panel me").is_some(), "the comment is listed");
}

#[test]
fn m105_s8_rtl_comment_text_is_detected() {
    assert!(text_is_rtl("مرحبا بالعالم"));
    assert!(text_is_rtl("123 مرحبا"));
    assert!(!text_is_rtl("hello world"));
    assert!(!text_is_rtl("123, hello"));
    assert!(!text_is_rtl(""));
}

#[test]
fn m105_s8_rtl_comment_shows_in_the_panel() {
    let arabic = comment("ar", "s-intro", "مرحبا بالعالم هذا تعليق");
    let mut h = harness_with(vec![arabic]);
    open_panel(&mut h);
    assert!(
        h.find_text("Slide 1: Welcome (1)").is_some(),
        "group heading with count"
    );
}

#[test]
fn m105_s8_iso8601_utc_formats_known_instants() {
    assert_eq!(iso8601_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso8601_utc(1_797_847_200), "2026-12-21T10:00:00Z");
    assert_eq!(iso8601_utc(951_782_400), "2000-02-29T00:00:00Z");
}
