//! M105 s7: File › Import feedback… — merge review CSVs in the editor, warn
//! before importing another course's comments, and report the merge.

use crate::EditorRequest;
use crate::feedback_import::{decode_csv_text, looks_like_review_csv};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");
const HEADER: &str = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn csv(rows: &[&str]) -> String {
    format!("{HEADER}\n{}\n", rows.join("\n"))
}

fn row(id: &str, reply_to: &str, slide_id: &str, course_id: &str) -> String {
    format!(
        "{id},{reply_to},{slide_id},Slide 1: Intro,,10,20,,Sam,2026-12-21T10:00:00Z,Please fix this,open,{course_id},1"
    )
}

#[test]
fn m105_s7_import_feedback_merges_and_reports() {
    let mut h = harness();
    let text = csv(&[
        &row("fb1", "", "s-intro", "hello-course"),
        &row("fb2", "fb1", "s-intro", "hello-course"),
        &row("fb3", "", "gone-slide", "hello-course"),
    ]);
    h.editor.import_feedback_csvs(vec![text]);
    assert_eq!(h.editor.session.course.comments.len(), 3);
    let report = h
        .editor
        .ui
        .feedback_report
        .clone()
        .expect("a merge summary");
    assert_eq!(report.new_count, 3);
    assert_eq!(report.replies, 1);
    assert_eq!(report.slide_deleted, 1);
    assert_eq!(report.other_course, 0);
    assert_eq!(report.rejected_count, 0);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Feedback imported").is_some(), "summary dialog");
    assert!(h.find_text("New comments: 3").is_some(), "new count shown");
    assert!(h.find_text("Replies: 1").is_some(), "reply count shown");
    // The whole batch is one undo step.
    h.editor.session.undo().expect("undo the import");
    assert!(h.editor.session.course.comments.is_empty());
}

#[test]
fn m105_s7_other_course_warns_before_import() {
    let mut h = harness();
    let text = csv(&[&row("fb1", "", "s-intro", "another-course")]);
    h.editor.import_feedback_csvs(vec![text.clone()]);
    assert!(
        h.editor.ui.pending_feedback_import.is_some(),
        "the batch waits behind the warning"
    );
    assert!(
        h.editor.session.course.comments.is_empty(),
        "nothing imported yet"
    );
    assert!(h.editor.ui.feedback_report.is_none());
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Comments from another course").is_some(),
        "warning dialog"
    );
    // Cancelling keeps the course untouched.
    h.editor.cancel_pending_feedback_import();
    assert!(h.editor.ui.pending_feedback_import.is_none());
    assert!(h.editor.session.course.comments.is_empty());
    // Staging again and confirming through the dialog imports the batch.
    h.editor.import_feedback_csvs(vec![text]);
    h.idle_frame();
    h.idle_frame();
    let import_anyway = h.find_text("Import anyway").expect("Import anyway button");
    h.click_at(import_anyway);
    h.idle_frame();
    assert!(h.editor.ui.pending_feedback_import.is_none());
    assert_eq!(h.editor.session.course.comments.len(), 1);
    let report = h.editor.ui.feedback_report.clone().expect("summary");
    assert_eq!(report.other_course, 1);
}

#[test]
fn m105_s7_rejected_rows_are_reported_with_reasons() {
    let mut h = harness();
    let bad = "fbad,,s-intro,Slide 1: Intro,,10,20,,Sam,2026-12-21T10:00:00Z,Broken,pending,hello-course,1";
    let text = csv(&[&row("fb1", "", "s-intro", "hello-course"), bad]);
    h.editor.import_feedback_csvs(vec![text]);
    assert_eq!(
        h.editor.session.course.comments.len(),
        1,
        "the good row imports"
    );
    let report = h.editor.ui.feedback_report.clone().expect("summary");
    assert_eq!(report.rejected_count, 1);
    assert_eq!(report.rejected.len(), 1);
    assert!(
        report.rejected[0].contains("row 3"),
        "the rejected line names its row: {:?}",
        report.rejected
    );
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Rejected rows: 1").is_some());
}

#[test]
fn m105_s7_duplicate_reimport_skips_without_another_undo() {
    let mut h = harness();
    let text = csv(&[&row("fb1", "", "s-intro", "hello-course")]);
    h.editor.import_feedback_csvs(vec![text.clone()]);
    assert_eq!(h.editor.session.course.comments.len(), 1);
    let undo_len = h.editor.session.undo_len();
    h.editor.import_feedback_csvs(vec![text]);
    assert_eq!(h.editor.session.course.comments.len(), 1, "no duplicate");
    let report = h.editor.ui.feedback_report.clone().expect("summary");
    assert_eq!(report.new_count, 0);
    assert_eq!(report.unchanged, 1, "the duplicate is counted as skipped");
    assert_eq!(
        h.editor.session.undo_len(),
        undo_len,
        "a no-change import adds no undo step"
    );
}

#[test]
fn m105_s7_file_page_import_section_offers_import_feedback() {
    let mut h = harness();
    let file = h.find_text("File").expect("File tab");
    h.click_at(file);
    h.idle_frame();
    let import = h.find_text("Import").expect("Import entry");
    h.click_at(import);
    h.idle_frame();
    let choice = h
        .find_text("Import feedback…")
        .expect("Import feedback choice");
    let requests = h.click_at_requests(choice);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::ImportFeedbackCsv)),
        "Import feedback… must ask for the feedback picker: {requests:?}"
    );
}

#[test]
fn m105_s7_decode_csv_text_handles_utf16_and_rejects_garbage() {
    let text = csv(&[&row("fb1", "", "s-intro", "hello-course")]);
    // Excel's UTF-16LE-with-BOM re-save decodes back to the same text.
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    assert_eq!(decode_csv_text(&bytes).as_deref(), Some(text.as_str()));
    // Plain UTF-8 and garbage.
    assert_eq!(
        decode_csv_text(text.as_bytes()).as_deref(),
        Some(text.as_str())
    );
    assert_eq!(decode_csv_text(&[0xFF, 0x00, 0x61]), None);
    assert!(looks_like_review_csv(&text));
    assert!(!looks_like_review_csv(
        "type,question,choice1,correct\nmultiple_choice,Why?,A,1\n"
    ));
}

#[test]
fn mixed_feedback_keeps_named_errors_in_localized_copy_and_one_undo() {
    let mut h = harness();
    h.editor.set_language("pseudo");
    crate::i18n::set_current(crate::i18n::Lang::PSEUDO);
    let valid = row("good", "", "s-intro", "hello-course");
    let invalid = row("bad", "", "s-intro", "hello-course").replace("Please fix this", "");
    let text = csv(&[&valid, &invalid]);
    h.editor
        .import_feedback_files(
            [
                ("ok.csv".into(), Ok(text.as_bytes())),
                ("header.csv".into(), Ok(&b"wrong"[..])),
                ("bytes.csv".into(), Ok(&[255][..])),
                (
                    "missing.csv".into(),
                    Err(std::io::ErrorKind::NotFound.into()),
                ),
            ]
            .into_iter(),
        )
        .unwrap();
    let report = h.editor.ui.feedback_report.as_ref().unwrap();
    assert_eq!((report.new_count, report.rejected_count), (1, 4));
    let copy = report.text();
    for expected in [
        "ok.csv, row 3",
        "⟦the comment cell is empty⟧",
        "header.csv",
        "bytes.csv",
        "missing.csv",
        "⟦Could not read the file⟧",
    ] {
        assert!(copy.contains(expected), "{copy}");
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
    h.editor.session.undo().unwrap();
    assert!(h.editor.session.course.comments.is_empty());
}

#[test]
fn feedback_batch_stops_before_opening_extra_files_or_dispatching() {
    let mut h = harness();
    let mut opened = 0;
    let text = csv(&[&row("valid", "", "s-intro", "hello-course")]);
    let mut large = text.clone();
    large.push_str(&"\n".repeat(coursecraft_format::review_csv::MAX_REVIEW_CSV_BYTES / 2));
    for (count, expected) in [(101, 0), (3, 2)] {
        let files = (0..count).map(|_| {
            opened += 1;
            ("large.csv".into(), Ok(large.as_bytes()))
        });
        assert!(h.editor.import_feedback_files(files).is_err());
        assert_eq!(opened, expected);
        assert!(h.editor.session.course.comments.is_empty());
        assert!(h.editor.ui.feedback_report.is_none());
    }
}
