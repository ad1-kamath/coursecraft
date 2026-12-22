//! M105 s3: review comment commands.

use serde_json::{Value as Json, json};

use crate::Session;

fn session() -> Session {
    Session::blank("Review Course")
}

const HEADER: &str = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";

fn csv_row(fields: &[&str]) -> String {
    format!("{HEADER}\n{}\n", fields.join(","))
}

#[test]
fn m105_s3_comment_add_update_status_delete_and_undo() {
    let mut s = session();
    let added = s
        .execute(
            "comment.add",
            &json!({
                "id": "c1", "slide_id": "slide1", "x": 10, "y": 20, "time_ms": 300,
                "reviewer": "Sam", "date": "2026-12-21T10:00:00Z", "text": "Fix the typo",
            }),
        )
        .expect("add");
    assert_eq!(added["id"], "c1");
    assert_eq!(s.course.comments.len(), 1);
    let stored = &s.course.comments[0];
    assert_eq!(stored.slide_id, "slide1");
    assert_eq!(stored.x, Some(10.0));
    assert_eq!(stored.status.as_str(), "open");
    assert_eq!(stored.round, 1);
    assert_eq!(stored.source_course_id, "course");

    // One undo step per action.
    assert_eq!(s.undo_len(), 1);
    s.undo().expect("undo add");
    assert!(s.course.comments.is_empty());
    s.redo().expect("redo add");
    assert_eq!(s.course.comments.len(), 1);

    s.execute(
        "comment.update",
        &json!({ "id": "c1", "text": "Fix the typo here", "x": null, "reviewer": "Sam R" }),
    )
    .expect("update");
    let stored = &s.course.comments[0];
    assert_eq!(stored.text, "Fix the typo here");
    assert_eq!(stored.x, None);
    assert_eq!(stored.reviewer, "Sam R");

    let status = s
        .execute(
            "comment.set_status",
            &json!({ "id": "c1", "status": "won't fix" }),
        )
        .expect("set status");
    assert_eq!(status["changed"], Json::Bool(true));
    assert_eq!(s.course.comments[0].status.as_str(), "won't fix");
    let steps = s.undo_len();
    let again = s
        .execute(
            "comment.set_status",
            &json!({ "id": "c1", "status": "Wont Fix" }),
        )
        .expect("set same status");
    assert_eq!(again["changed"], Json::Bool(false));
    assert_eq!(s.undo_len(), steps, "no change, no undo step");

    s.execute("comment.delete", &json!({ "id": "c1" }))
        .expect("delete");
    assert!(s.course.comments.is_empty());
    s.undo().expect("undo delete");
    assert_eq!(s.course.comments.len(), 1);
}

#[test]
fn m105_s3_comment_add_rejects_bad_input() {
    let mut s = session();
    for params in [
        json!({ "slide_id": "no-such", "text": "hi" }),
        json!({ "slide_id": "slide1", "text": "  " }),
        json!({ "slide_id": "slide1", "text": "hi", "status": "done" }),
        json!({ "slide_id": "slide1", "text": "hi", "layer_id": "no-such-layer" }),
        json!({ "slide_id": "slide1", "text": "hi", "round": 0 }),
        json!({ "slide_id": "slide1" }),
    ] {
        assert!(
            s.execute("comment.add", &params).is_err(),
            "must reject {params}"
        );
    }
    assert!(s.course.comments.is_empty());
    assert_eq!(s.undo_len(), 0);

    s.execute(
        "comment.add",
        &json!({ "id": "c1", "slide_id": "slide1", "text": "hi" }),
    )
    .expect("add");
    assert!(
        s.execute(
            "comment.add",
            &json!({ "id": "c1", "slide_id": "slide1", "text": "again" })
        )
        .is_err(),
        "duplicate id"
    );
    assert_eq!(s.course.comments.len(), 1);
}

#[test]
fn m105_s3_comment_reply_inherits_parent_and_checks_layer() {
    let mut s = session();
    let layer = s
        .execute("layer.add", &json!({ "slide": "slide1", "name": "Notes" }))
        .expect("layer");
    let layer_id = layer["id"].as_str().expect("layer id").to_owned();
    s.execute(
        "comment.add",
        &json!({
            "id": "c1", "slide_id": "slide1", "layer_id": layer_id,
            "round": 2, "text": "parent",
        }),
    )
    .expect("parent");
    let reply = s
        .execute(
            "comment.reply",
            &json!({ "reply_to": "c1", "id": "c2", "text": "done after rereading" }),
        )
        .expect("reply");
    assert_eq!(reply["id"], "c2");
    let stored = s.course.comment("c2").expect("reply stored");
    assert_eq!(stored.reply_to.as_deref(), Some("c1"));
    assert_eq!(stored.slide_id, "slide1");
    assert_eq!(stored.layer_id.as_deref(), Some(layer_id.as_str()));
    assert_eq!(stored.round, 2, "reply inherits the parent round");

    assert!(
        s.execute(
            "comment.reply",
            &json!({ "reply_to": "missing", "text": "hi" })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "comment.reply",
            &json!({ "reply_to": "c1", "text": "hi", "slide_id": "no-such" })
        )
        .is_err()
    );
    assert_eq!(s.course.comments.len(), 2);
}

#[test]
fn m105_s3_import_csv_new_replies_and_duplicate_reimport() {
    let mut s = session();
    let csv = format!(
        "{HEADER}\nc1,,slide1,Slide 1: Slide 1,,10,20,300,Sam,2026-12-21T10:00:00Z,First,open,course,1\nc2,c1,slide1,Slide 1: Slide 1,,30,40,,Jo,2026-12-21T11:00:00Z,Reply text,open,course,1\n"
    );
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv.clone() }))
        .expect("import");
    assert_eq!(summary["new"], 2);
    assert_eq!(summary["replies"], 1);
    assert_eq!(summary["changed"], 0);
    assert_eq!(summary["slide_deleted"], 0);
    assert_eq!(s.course.comments.len(), 2);
    assert_eq!(s.undo_len(), 1, "the whole import is one undo step");

    // Re-importing the same file changes nothing and adds no undo step.
    let again = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("re-import");
    assert_eq!(again["new"], 0);
    assert_eq!(again["unchanged"], 2);
    assert_eq!(s.course.comments.len(), 2);
    assert_eq!(s.undo_len(), 1);

    s.undo().expect("undo import");
    assert!(s.course.comments.is_empty());
}

#[test]
fn m105_s3_import_keeps_newest_edit_only() {
    let mut s = session();
    let first = csv_row(&[
        "c1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T09:00:00Z",
        "version one",
        "open",
        "course",
        "1",
    ]);
    s.execute("comments.import_csv", &json!({ "csv": first }))
        .expect("import v1");
    // Same date, different text: the stored edit wins.
    let same_date = csv_row(&[
        "c1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T09:00:00Z",
        "other edit",
        "open",
        "course",
        "1",
    ]);
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": same_date }))
        .expect("import same date");
    assert_eq!(summary["changed"], 0);
    assert_eq!(summary["unchanged"], 1);
    assert_eq!(s.course.comments[0].text, "version one");
    // A strictly newer date applies (here also fixing the status).
    let newer = csv_row(&[
        "c1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-02T09:00:00Z",
        "version two",
        "fixed",
        "course",
        "1",
    ]);
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": newer }))
        .expect("import newer");
    assert_eq!(summary["changed"], 1);
    assert_eq!(s.course.comments[0].text, "version two");
    assert_eq!(s.course.comments[0].status.as_str(), "fixed");
    // And one undo step per import command.
    s.undo().expect("undo newer import");
    assert_eq!(s.course.comments[0].text, "version one");
}

#[test]
fn m105_s3_import_flags_slide_deleted_other_course_and_older_version() {
    let mut s = session();
    let csv = csv_row(&[
        "c1",
        "",
        "gone-slide",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T09:00:00Z",
        "orphan",
        "open",
        "other-course",
        "0",
    ]);
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import");
    assert_eq!(summary["new"], 1);
    assert_eq!(summary["slide_deleted"], 1);
    assert_eq!(summary["other_course"], 1);
    assert_eq!(summary["older_version"], 1);
    assert_eq!(s.course.comments.len(), 1, "the comment is kept");
    let issues = s.course.validate();
    assert!(
        issues.iter().any(|i| i.message.contains("slide deleted")),
        "{issues:?}"
    );
    assert!(s.course.is_playable());
}

#[test]
fn m105_s3_import_rejected_rows_and_files_do_not_stop_the_rest() {
    let mut s = session();
    let good = csv_row(&[
        "ok1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T09:00:00Z",
        "fine",
        "open",
        "course",
        "1",
    ]);
    let bad_status = csv_row(&[
        "bad1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T09:00:00Z",
        "nope",
        "done",
        "course",
        "1",
    ]);
    let long_text = "x".repeat(40 * 1024);
    let too_long = csv_row(&[
        "long1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "",
        "2026-01-01T09:00:00Z",
        &long_text,
        "open",
        "course",
        "1",
    ]);
    let summary = s
        .execute(
            "comments.import_csv",
            &json!({ "csvs": ["not a review csv", good, bad_status, too_long] }),
        )
        .expect("import batch");
    assert_eq!(summary["new"], 1);
    assert_eq!(s.course.comments.len(), 1);
    let rejected = summary["rejected"].as_array().expect("rejected rows");
    // File 0 is fatal (no header), the bad-status row is row 2 of file 2,
    // and the overlong comment of file 3 is rejected by the course limit.
    assert_eq!(rejected.len(), 3, "{rejected:?}");
    assert_eq!(rejected[0]["file"], 0);
    assert_eq!(rejected[1]["file"], 2);
    assert_eq!(rejected[1]["row"], 2);
    assert_eq!(rejected[2]["file"], 3);
    assert_eq!(
        rejected[2]["max_comment_bytes"],
        coursecraft_course::MAX_COMMENT_TEXT_BYTES
    );
    assert!(
        rejected[2]["message"]
            .as_str()
            .expect("message")
            .contains("32768"),
        "{rejected:?}"
    );
    assert_eq!(s.undo_len(), 1, "one undo step for the whole batch");
}

#[test]
fn m105_s3_import_reads_semicolon_excel_resave() {
    let mut s = session();
    let csv = "comment_id;reply_to;slide_id;slide;layer;x;y;time_ms;reviewer;date;comment;status;course_id;course_version\r\n\
               c1;;slide1;;;12,5;40;250;Sam;2026-01-01T09:00:00Z;Edited in Excel;open;course;1\r\n";
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import");
    assert_eq!(summary["new"], 1);
    let stored = &s.course.comments[0];
    assert_eq!(stored.x, Some(12.5));
    assert_eq!(stored.time_ms, Some(250));
}

#[test]
fn m105_s3_export_csv_round_trips_through_import() {
    let mut s = session();
    s.execute(
        "comment.add",
        &json!({
            "id": "c1", "slide_id": "slide1", "x": 5, "y": 6, "reviewer": "Sam",
            "date": "2026-01-01T09:00:00Z", "text": "=SUM(A1) needs a look, please",
            "status": "fixed",
        }),
    )
    .expect("add");
    let exported = s
        .execute("comments.export_csv", &json!({}))
        .expect("export");
    let csv = exported["csv"].as_str().expect("csv text").to_owned();
    assert!(csv.starts_with('\u{feff}'), "BOM first: {csv:?}");
    assert!(csv.contains("comment_id,reply_to,slide_id"), "{csv}");
    assert!(csv.contains("Slide 1: Slide 1"), "slide label: {csv}");
    assert!(csv.contains("'=SUM(A1)"), "formula escape: {csv}");
    assert_eq!(exported["count"], 1);

    let mut other = session();
    let summary = other
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import exported");
    assert_eq!(summary["new"], 1);
    let stored = &other.course.comments[0];
    assert_eq!(stored.text, "=SUM(A1) needs a look, please");
    assert_eq!(stored.status.as_str(), "fixed");
    assert_eq!(stored.x, Some(5.0));
}

#[test]
fn import_instants_and_build_versions() {
    let a = format!("{HEADER}\nc,,slide1,,,,,,,2026-12-21T10:00:00Z,old,open,,2.9");
    let b = format!("{HEADER}\nc,,slide1,,,,,,,2026-12-21T09:00:00.500-01:00,new,open,,2.10");
    for files in [[&a, &b], [&b, &a]] {
        let mut s = session();
        s.course.build_id = Some("2.10".into());
        s.execute("comments.import_csv", &json!({"csvs":files}))
            .expect("import");
        assert_eq!(s.course.comments[0].text, "new");
        for (version, expected) in [("2.9", 1), ("2.10", 0), ("2.11", 0), ("abc", 0)] {
            let csv = format!("{HEADER}\n{version},,slide1,,,,,,,,text,open,,{version}");
            assert_eq!(
                s.execute("comments.import_csv", &json!({"csv":csv}))
                    .expect("import")["older_version"],
                expected
            );
        }
        s.execute("comment.add", &json!({"slide_id":"slide1","text":"local"}))
            .expect("add");
        assert!(
            s.execute("comments.export_csv", &json!({}))
                .expect("export")["csv"]
                .as_str()
                .expect("csv")
                .contains("local,open,course,2.10")
        );
    }
}

#[test]
fn mixed_import_has_record_numbers_and_bounded_diagnostics() {
    let mut s = session();
    let csv = format!(
        "{HEADER}\ng,,slide1,,,,,,,,good,open\n\nx,x,slide1,,,,,,,,self,open\ny,,slide1,,,,,,,,long,open,{}\na,b,slide1,,,,,,,,first,open\nb,a,slide1,,,,,,,,cycle,open",
        "z".repeat(1024)
    );
    let out = s
        .execute("comments.import_csv", &json!({"csv":csv}))
        .expect("mixed");
    assert_eq!(out["new"], 2);
    assert_eq!(out["rejected_count"], 3);
    for (i, n) in [4, 5, 7].into_iter().enumerate() {
        assert_eq!(out["rejected"][i]["row"], n);
    }
    s.undo().expect("one step");
    assert!(s.course.comments.is_empty());
    assert!(
        s.execute("comments.import_csv", &json!({"csvs":vec!["";101]}))
            .is_err()
    );
    let out = s
        .execute(
            "comments.import_csv",
            &json!({"csv":format!("{HEADER}\n{}", "x\n".repeat(5000))}),
        )
        .expect("bad rows");
    assert_eq!(out["rejected_count"], 5000);
    assert_eq!(out["rejected"].as_array().expect("array").len(), 1000);
}

#[test]
fn orphan_and_comment_history_budget() {
    let mut s = session();
    let add = json!({"slide_id":"slide1","text":"x".repeat(30000)});
    let old = s.execute("comment.add", &add).expect("add")["id"].clone();
    s.execute("comment.reply", &json!({"reply_to":old,"text":"reply"}))
        .expect("reply");
    s.execute("comment.delete", &json!({"id":old}))
        .expect("delete");
    let new = s.execute("comment.add", &add).expect("add")["id"].clone();
    assert_ne!(old, new);
    assert_eq!(s.course.comments[0].reply_to.as_deref(), old.as_str());
    for status in ["fixed", "open", "fixed"] {
        s.execute("comment.set_status", &json!({"id":new,"status":status}))
            .expect("status");
    }
    assert!(s.undo_estimated_bytes() >= 90000);
    s.trim_comment_history(45000);
    assert_eq!(s.undo_len(), 1);
    s.undo().expect("undo");
    assert_eq!(s.course.comments[1].status.as_str(), "open");
}

#[test]
fn hunt0190_a_long_reply_chain_import_is_not_quadratic() {
    // Growth, not a wall-clock limit: four times the rows must not take more
    // than about eight times as long (best of 3). The smaller size already
    // takes tens of ms here, so a few ms of noise on a slow machine cannot
    // move the ratio near eight; the smaller time is floored at 25 ms for
    // faster machines still. Enlarging further would only slow the suite on
    // slow machines without widening the margin.
    let chain_csv = |n: usize| {
        let mut csv = String::from(HEADER);
        csv.push('\n');
        for i in 0..n {
            let parent = if i + 1 < n {
                format!("c{}", i + 1)
            } else {
                String::new()
            };
            csv.push_str(&format!(
                "c{i},{parent},slide1,,,,,,,2026-01-01T00:00:00Z,note {i},open,,\n"
            ));
        }
        csv
    };
    let measure = |n: usize| {
        let csv = chain_csv(n);
        (0..3)
            .map(|_| {
                let mut s = session();
                let started = std::time::Instant::now();
                let out = s
                    .execute("comments.import_csv", &json!({"csv": csv}))
                    .expect("import chain");
                assert_eq!(out["new"], n as u64);
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small = measure(5_000).max(std::time::Duration::from_millis(25));
    let large = measure(20_000).max(std::time::Duration::from_millis(25));
    eprintln!("imported 20000 comments in {large:?} (best of 3)");
    assert!(
        large <= small * 8,
        "import grew faster than the rows: 5000 took {small:?}, 20000 took {large:?} (quadratic validation)"
    );
}

#[test]
fn hunt0190_a_export_reimport_preserves_comment_fields() {
    let mut s = session();
    s.execute(
        "comment.add",
        &json!({
            "id": "c1", "slide_id": "slide1",
            "reviewer": "Sam", "date": " 2026-01-01T00:00:00Z ",
            "text": "hello", "course_id": "course-a", "course_version": " 1.2 ",
        }),
    )
    .expect("add");
    let before = s.course.comments.clone();
    let csv = s
        .execute("comments.export_csv", &json!({}))
        .expect("export")["csv"]
        .as_str()
        .expect("csv")
        .to_owned();
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import");
    assert_eq!(summary["changed"], 0, "{summary}");
    assert_eq!(s.course.comments, before);
}

#[test]
fn hunt0190_a_noncharacter_comment_cannot_be_exported() {
    let mut s = session();
    s.execute(
        "comment.add",
        &json!({ "id": "c1", "slide_id": "slide1", "text": "pasted\u{fffe}text" }),
    )
    .expect("comment.add accepted the noncharacter");
    let exported = s.execute("comments.export_csv", &json!({}));
    assert!(exported.is_ok(), "export failed: {exported:?}");
}

#[test]
fn hunt0190_a_update_comment_on_deleted_layer_still_edits_text() {
    let mut s = session();
    let layer = s
        .execute("layer.add", &json!({ "slide": "slide1", "name": "Notes" }))
        .expect("layer")["id"]
        .as_str()
        .expect("layer id")
        .to_owned();
    s.execute(
        "comment.add",
        &json!({ "id": "c1", "slide_id": "slide1", "layer_id": layer, "text": "first" }),
    )
    .expect("add");
    s.execute(
        "layer.delete",
        &json!({ "slide": "slide1", "layer": layer }),
    )
    .expect("delete layer");
    assert!(
        s.course.is_playable(),
        "comment on a deleted layer is a warning only"
    );
    let out = s.execute("comment.update", &json!({ "id": "c1", "text": "second" }));
    assert!(out.is_ok(), "editing text failed: {out:?}");
    assert_eq!(s.course.comment("c1").expect("comment").text, "second");
}

#[test]
fn hunt0190_a_set_status_rejects_empty_status() {
    let mut s = session();
    s.execute(
        "comment.add",
        &json!({"id": "c1", "slide_id": "slide1", "text": "hi", "status": "fixed"}),
    )
    .expect("add");
    let out = s.execute("comment.set_status", &json!({"id": "c1", "status": "  "}));
    assert!(
        out.is_err(),
        "empty status is not one of open/fixed/won't fix: {out:?}"
    );
}

#[test]
fn m105_b4_export_reimport_of_padded_stored_comment_is_noop() {
    use coursecraft_course::{Comment, CommentStatus};
    let mut s = session();
    // A comment loaded from JSON (not through comment.add) may carry
    // padded date and source fields; export trims what the reader trims
    // and the import must still find nothing to change.
    s.course.comments.push(Comment {
        id: "c1".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: " 2026-01-01T00:00:00Z ".to_owned(),
        text: "hello".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: " course ".to_owned(),
        source_course_version: " 1.2 ".to_owned(),
    });
    let before = s.course.comments.clone();
    let csv = s
        .execute("comments.export_csv", &json!({}))
        .expect("export")["csv"]
        .as_str()
        .expect("csv")
        .to_owned();
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import");
    assert_eq!(summary["changed"], 0, "{summary}");
    assert_eq!(summary["other_course"], 0, "{summary}");
    assert_eq!(s.course.comments, before);
}

#[test]
fn m105_b4_empty_status_refused_by_add_update_and_set_status() {
    let mut s = session();
    assert!(
        s.execute(
            "comment.add",
            &json!({"id": "c1", "slide_id": "slide1", "text": "hi", "status": "  "})
        )
        .is_err()
    );
    s.execute(
        "comment.add",
        &json!({"id": "c1", "slide_id": "slide1", "text": "hi", "status": "fixed"}),
    )
    .expect("add");
    assert!(
        s.execute("comment.update", &json!({"id": "c1", "status": ""}))
            .is_err()
    );
    assert!(
        s.execute("comment.set_status", &json!({"id": "c1", "status": "done"}))
            .is_err()
    );
    assert_eq!(
        s.course.comment("c1").expect("comment").status.as_str(),
        "fixed"
    );
}

#[test]
fn m105_b4_comment_on_deleted_layer_stays_editable_and_replyable() {
    let mut s = session();
    let layer = s
        .execute("layer.add", &json!({ "slide": "slide1", "name": "Notes" }))
        .expect("layer")["id"]
        .as_str()
        .expect("layer id")
        .to_owned();
    s.execute(
        "comment.add",
        &json!({ "id": "c1", "slide_id": "slide1", "layer_id": layer, "text": "first" }),
    )
    .expect("add");
    s.execute(
        "layer.delete",
        &json!({ "slide": "slide1", "layer": layer }),
    )
    .expect("delete layer");
    // Status and replies never re-validate the old anchor.
    s.execute(
        "comment.set_status",
        &json!({"id": "c1", "status": "fixed"}),
    )
    .expect("set status on deleted layer");
    let reply = s
        .execute(
            "comment.reply",
            &json!({"id": "c2", "reply_to": "c1", "text": "reply"}),
        )
        .expect("reply on deleted layer");
    assert_eq!(reply["comment"]["layer_id"], json!(layer));
    // Moving the anchor to a layer that is not there still fails.
    assert!(
        s.execute(
            "comment.update",
            &json!({"id": "c1", "layer_id": "no-such-layer"})
        )
        .is_err()
    );
    assert!(
        s.execute(
            "comment.update",
            &json!({"id": "c1", "slide_id": "no-such-slide"})
        )
        .is_err()
    );
}

#[test]
fn m105_b4_noncharacter_round_trips_and_c1_is_refused() {
    let mut s = session();
    let fffe = csv_row(&[
        "c1",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T00:00:00Z",
        "pasted\u{fffe}text",
        "open",
        "",
        "",
    ]);
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": fffe }))
        .expect("import noncharacter");
    assert_eq!(summary["new"], 1, "{summary}");
    let csv = s
        .execute("comments.export_csv", &json!({}))
        .expect("export")["csv"]
        .as_str()
        .expect("csv")
        .to_owned();
    assert!(csv.contains('\u{fffe}'), "{csv}");
    assert!(
        s.execute(
            "comment.add",
            &json!({ "id": "c3", "slide_id": "slide1", "text": "has\u{85}control" })
        )
        .is_err(),
        "C1 control is refused on add"
    );
    let c1_row = csv_row(&[
        "c2",
        "",
        "slide1",
        "",
        "",
        "",
        "",
        "",
        "Sam",
        "2026-01-01T00:00:00Z",
        "has\u{85}control",
        "open",
        "",
        "",
    ]);
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": c1_row }))
        .expect("import c1 row");
    assert_eq!(summary["new"], 0, "{summary}");
    assert_eq!(summary["rejected_count"], 1, "{summary}");
}

#[test]
fn m105_b4_add_and_reply_reject_bad_course_fields_and_corrupt_row_does_not_block_export() {
    use coursecraft_course::{Comment, CommentStatus};
    let mut s = session();
    // comment.add rejects C0/C1 controls and oversized course_id / course_version.
    let bad_fields = [
        ("course_id", "bad\u{0085}id".to_owned()),
        ("course_id", "bad\u{0000}id".to_owned()),
        (
            "course_id",
            "x".repeat(coursecraft_course::MAX_COMMENT_ID_CHARS + 1),
        ),
        ("course_version", "1\u{0085}".to_owned()),
        ("course_version", "1\u{0000}".to_owned()),
        (
            "course_version",
            "v".repeat(coursecraft_course::MAX_COMMENT_REVIEWER_BYTES + 1),
        ),
    ];
    for (field, value) in &bad_fields {
        let mut params = json!({ "slide_id": "slide1", "text": "hello" });
        params[*field] = json!(value);
        assert!(
            s.execute("comment.add", &params).is_err(),
            "comment.add must reject invalid {field} ({value:?})"
        );
    }

    // Add a valid parent, then test comment.reply rejects the same invalid fields.
    s.execute(
        "comment.add",
        &json!({ "id": "p1", "slide_id": "slide1", "text": "valid parent" }),
    )
    .expect("valid parent");
    for (field, value) in &bad_fields {
        let mut params = json!({ "reply_to": "p1", "text": "reply" });
        params[*field] = json!(value);
        assert!(
            s.execute("comment.reply", &params).is_err(),
            "comment.reply must reject invalid {field} ({value:?})"
        );
    }

    // A hand-edited corrupt comment in course.comments must not block
    // exporting the valid comments beside it.
    s.course.comments.push(Comment {
        id: "bad-row".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: "2026-01-01T00:00:00Z".to_owned(),
        text: "corrupt\u{0085}text".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: String::new(),
        source_course_version: String::new(),
    });
    let exported = s
        .execute("comments.export_csv", &json!({}))
        .expect("export valid comments despite one corrupt row");
    assert_eq!(exported["count"], 1, "{exported}");
    assert_eq!(exported["skipped_count"], 1, "{exported}");
    assert_eq!(exported["skipped"][0]["id"], json!("bad-row"), "{exported}");
    let csv = exported["csv"].as_str().expect("csv");
    assert!(csv.contains("valid parent"), "{csv}");
    assert!(!csv.contains("bad-row"), "{csv}");
}

#[test]
fn m105_b4_export_reimport_with_padded_date_empty_source_and_padded_id_is_noop() {
    use coursecraft_course::{Comment, CommentStatus};
    let mut s = session();
    s.course.comments.push(Comment {
        id: "c-empty-src".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: " 2026-01-01T00:00:00Z ".to_owned(),
        text: "padded date and omitted source fields".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: String::new(),
        source_course_version: String::new(),
    });
    s.course.comments.push(Comment {
        id: " c1 ".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: None,
        y: None,
        time_ms: None,
        reviewer: "Alex".to_owned(),
        date: " 2026-01-02T00:00:00Z ".to_owned(),
        text: "padded id".to_owned(),
        status: CommentStatus::Fixed,
        round: 1,
        source_course_id: String::new(),
        source_course_version: String::new(),
    });
    let before = s.course.comments.clone();
    let csv = s
        .execute("comments.export_csv", &json!({}))
        .expect("export")["csv"]
        .as_str()
        .expect("csv")
        .to_owned();
    let summary = s
        .execute("comments.import_csv", &json!({ "csv": csv }))
        .expect("import");
    assert_eq!(summary["new"], 0, "{summary}");
    assert_eq!(summary["changed"], 0, "{summary}");
    assert_eq!(summary["other_course"], 0, "{summary}");
    assert_eq!(summary["unchanged"], 2, "{summary}");
    assert_eq!(s.course.comments, before);
}
