//! M105 s3: review comments in the course model.

use super::types::{Comment, CommentStatus};
use crate::{Course, Severity};

fn course_with(comments_json: &str) -> Course {
    let text = format!(
        r##"{{"schema_version":1,"id":"c1","title":"T","scenes":[{{"id":"sc1","title":"Scene 1","slides":[{{"id":"s1","title":"One","layers":[{{"id":"lay1","name":"Layer 1","objects":[]}}]}}]}}],"comments":{comments_json}}}"##
    );
    Course::from_json(&text).expect("course json")
}

fn comment(id: &str) -> Comment {
    Comment {
        id: id.to_owned(),
        reply_to: None,
        slide_id: "s1".to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: String::new(),
        date: String::new(),
        text: "hello".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: String::new(),
        source_course_version: String::new(),
    }
}

#[test]
fn m105_s3_comments_omitted_when_empty_so_old_files_stay_byte_identical() {
    let mut course = course_with("[]");
    assert!(course.comments.is_empty());
    let text = course.to_json().expect("json");
    assert!(!text.contains("\"comments\""), "{text}");
    course.comments.push(comment("c1"));
    let text = course.to_json().expect("json");
    assert!(text.contains("\"comments\""), "{text}");
}

#[test]
fn m105_s3_comment_json_round_trip_and_status_spellings() {
    let course = course_with(
        r#"[{"id":"c1","slide_id":"s1","layer_id":"lay1","x":12.5,"y":40,"time_ms":900,
            "reviewer":"Sam","date":"2026-12-21T10:30:00Z","text":"Fix this",
            "status":"won't fix","round":3,"course_id":"c1","course_version":"2"}]"#,
    );
    let stored = course.comment("c1").expect("comment");
    assert_eq!(stored.status, CommentStatus::WontFix);
    assert_eq!(stored.round, 3);
    assert_eq!(stored.source_course_id, "c1");
    assert_eq!(stored.source_course_version, "2");
    let text = course.to_json().expect("json");
    assert!(text.contains("\"won't fix\""), "{text}");
    assert!(text.contains("\"round\": 3"), "{text}");

    assert_eq!(CommentStatus::parse(""), Some(CommentStatus::Open));
    assert_eq!(CommentStatus::parse(" FIXED "), Some(CommentStatus::Fixed));
    assert_eq!(
        CommentStatus::parse("wont-fix"),
        Some(CommentStatus::WontFix)
    );
    assert_eq!(
        CommentStatus::parse("won\u{2019}t fix"),
        Some(CommentStatus::WontFix)
    );
    assert_eq!(CommentStatus::parse("done"), None);
}

#[test]
fn m105_s3_comment_unknown_field_is_rejected() {
    let text = r##"{"schema_version":1,"id":"c1","title":"T","scenes":[],"comments":[{"id":"c1","slide_id":"s1","text":"hi","bogus":1}]}"##;
    assert!(Course::from_json(text).is_err());
}

#[test]
fn m105_s3_validation_flags_deleted_slide_as_warning_not_error() {
    let mut course = course_with("[]");
    let mut gone = comment("gone");
    gone.slide_id = "deleted-slide".to_owned();
    course.comments.push(gone);
    assert!(course.is_playable(), "deleted-slide comment stays playable");
    let issues = course.validate();
    let warning = issues
        .iter()
        .find(|i| i.message.contains("slide deleted"))
        .expect("slide deleted warning");
    assert_eq!(warning.severity, Severity::Warning);
    assert_eq!(warning.path, "/comments/0/slide_id");
    assert!(course.comment_slide_deleted(course.comment("gone").expect("comment")));
}

#[test]
fn m105_s3_validation_rejects_bad_comments() {
    let mut course = course_with("[]");
    // Duplicate id, empty text, self-reply and round 0 are errors.
    let mut a = comment("dup");
    a.text = String::new();
    a.round = 0;
    a.reply_to = Some("dup".to_owned());
    course.comments.push(a);
    course.comments.push(comment("dup"));
    let messages: Vec<String> = course
        .validate()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message.clone())
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("duplicate comment id")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("text is empty")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("round must be at least 1")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("must not reply to itself")),
        "{messages:?}"
    );
    assert!(!course.is_playable());
}

#[test]
fn m105_s3_validation_rejects_reply_cycle_and_long_text_and_bad_position() {
    let mut course = course_with("[]");
    let mut a = comment("a");
    a.reply_to = Some("b".to_owned());
    let mut b = comment("b");
    b.reply_to = Some("a".to_owned());
    b.text = "x".repeat(crate::MAX_COMMENT_TEXT_BYTES + 1);
    b.x = Some(f64::NAN);
    course.comments.push(a);
    course.comments.push(b);
    let messages: Vec<String> = course
        .validate()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message.clone())
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("reply cycle")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("longer than")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("x must be a finite number")),
        "{messages:?}"
    );
}

#[test]
fn m105_s3_validation_rejects_too_many_comments() {
    let mut course = course_with("[]");
    for i in 0..=crate::MAX_COMMENTS {
        let mut c = comment(&format!("c{i}"));
        c.slide_id = "s1".to_owned();
        course.comments.push(c);
    }
    let messages: Vec<String> = course
        .validate()
        .iter()
        .map(|i| i.message.clone())
        .collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("at most 200000 comments")),
        "{messages:?}"
    );
}

#[test]
fn m105_s3_validation_warns_on_missing_layer_and_missing_reply_parent() {
    let mut course = course_with("[]");
    let mut c = comment("c1");
    c.layer_id = Some("no-such-layer".to_owned());
    c.reply_to = Some("no-such-parent".to_owned());
    course.comments.push(c);
    assert!(course.is_playable());
    let messages: Vec<String> = course
        .validate()
        .iter()
        .map(|i| i.message.clone())
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not on slide")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("which is not in the course")),
        "{messages:?}"
    );
}

#[test]
fn m105_b4_long_reply_chain_validation_is_not_quadratic() {
    // Chained replies, child before parent (the order a CSV round trip can
    // produce): cycle checking must stay near-linear. Growth, not a
    // wall-clock limit: four times the chain must not take more than about
    // eight times as long (best of 3). The smaller size already takes tens
    // of ms here, so a few ms of noise on a slow machine cannot move the
    // ratio near eight; the smaller time is floored at 25 ms for faster
    // machines still. Enlarging further would only slow the suite on slow
    // machines without widening the margin.
    let chain = |n: usize| {
        let mut course = course_with("[]");
        for i in 0..n {
            let mut c = comment(&format!("c{i}"));
            if i + 1 < n {
                c.reply_to = Some(format!("c{}", i + 1));
            }
            course.comments.push(c);
        }
        course
    };
    let measure = |course: &Course| {
        (0..3)
            .map(|_| {
                let started = std::time::Instant::now();
                let _ = course.validate();
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small_course = chain(25_000);
    let large_course = chain(100_000);
    let issues = large_course.validate();
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    let small = measure(&small_course).max(std::time::Duration::from_millis(25));
    let large = measure(&large_course).max(std::time::Duration::from_millis(25));
    eprintln!("validated 100000-comment reply chain in {large:?} (best of 3)");
    assert!(
        large <= small * 8,
        "validation grew faster than the chain: 25000 comments took {small:?}, 100000 took {large:?}"
    );
}
