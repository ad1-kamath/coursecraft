//! M105 s10: `comments list`, `comments export` and `import-feedback`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser as _;
use coursecraft_course::Course;

use crate::{
    Cli, comments_list_text, parse_comment_status_filter, run_comments_export, run_comments_list,
    run_import_feedback_inner,
};

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// A course with one open comment on slide `s1` and one fixed comment whose
/// slide was deleted.
fn write_course(path: &Path) {
    let text = r##"{"schema_version":1,"id":"course-1","title":"T","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"s1","title":"Welcome","layers":[{"id":"lay1","name":"Layer 1","objects":[]}]}]}],"comments":[{"id":"c1","slide_id":"s1","x":10,"y":20,"time_ms":3000,"reviewer":"Ana","date":"2026-12-21T10:00:00Z","text":"Fix the typo"},{"id":"c2","slide_id":"gone","text":"Old note","status":"fixed"}]}"##;
    std::fs::write(path, format!("{text}\n")).expect("write course");
}

fn load_course(path: &Path) -> Course {
    let text = std::fs::read_to_string(path).expect("read course");
    Course::from_json(&text).expect("parse course")
}

const CSV_HEADER: &str = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";

#[test]
fn m105_s10_comments_list_plain_json_and_status_filter() {
    let dir = scratch_dir("m105-s10-list");
    let course_path = dir.join("course.json");
    write_course(&course_path);
    let course = load_course(&course_path);

    let text = comments_list_text(&course, None);
    assert!(text.contains("c1 [open] Slide 1: Welcome"), "{text}");
    assert!(text.contains("Ana: Fix the typo"), "{text}");
    assert!(text.contains("c2 [fixed] Slide deleted"), "{text}");

    let open = comments_list_text(
        &course,
        Some(parse_comment_status_filter("open").expect("open status")),
    );
    assert!(open.contains("c1"), "{open}");
    assert!(!open.contains("c2"), "{open}");

    // The JSON form carries every field, the slide label and the deleted flag.
    let code = run_comments_list(course_path.clone(), Some("fixed".into()), true)
        .expect("list fixed as json");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        parse_comment_status_filter(" FIXED ").expect("fixed status"),
        coursecraft_course::CommentStatus::Fixed
    );
    assert!(parse_comment_status_filter("").is_err());
    assert!(parse_comment_status_filter("done").is_err());
    assert!(run_comments_list(course_path, Some("done".into()), false).is_err());
}

#[test]
fn m105_s10_comments_export_writes_review_csv() {
    let dir = scratch_dir("m105-s10-export");
    let course_path = dir.join("course.json");
    write_course(&course_path);
    let out = dir.join("nested").join("comments.csv");

    let code = run_comments_export(course_path, out.clone()).expect("export comments");
    assert_eq!(code, ExitCode::SUCCESS);

    let bytes = std::fs::read(&out).expect("read exported csv");
    assert!(bytes.starts_with(b"\xef\xbb\xbf"), "export carries a BOM");
    let text = String::from_utf8(bytes).expect("exported csv is utf8");
    assert!(text.contains(CSV_HEADER), "{text}");
    assert!(text.contains("c1"), "{text}");
    assert!(text.contains("Fix the typo"), "{text}");
    assert!(text.contains("gone"), "{text}");
}

#[test]
fn m105_s10_import_feedback_merges_and_reports_in_place() {
    let dir = scratch_dir("m105-s10-import");
    let course_path = dir.join("course.json");
    write_course(&course_path);
    let csv_path = dir.join("ana.csv");
    std::fs::write(
        &csv_path,
        format!(
            "{CSV_HEADER}\r\n\
             c-new,,s1,Slide 1: Welcome,,12,24,1500,Ana,2026-12-21T11:00:00Z,Please fix this,open,course-1,1\r\n\
             c1,,s1,Slide 1: Welcome,,10,20,3000,Ana,2026-12-21T10:00:00Z,Fix the typo,open,course-1,1\r\n"
        ),
    )
    .expect("write feedback csv");

    let (code, summary) =
        run_import_feedback_inner(course_path.clone(), &[csv_path], None).expect("import feedback");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(summary.contains("New comments: 1"), "{summary}");
    assert!(summary.contains("Duplicates skipped: 1"), "{summary}");
    assert!(summary.contains("Rejected rows: 0"), "{summary}");

    let course = load_course(&course_path);
    assert_eq!(course.comments.len(), 3);
    assert!(course.comments.iter().any(|c| c.id == "c-new"));
}

#[test]
fn m105_s10_import_feedback_rejected_rows_exit_1_and_name_the_file() {
    let dir = scratch_dir("m105-s10-import-rejected");
    let course_path = dir.join("course.json");
    write_course(&course_path);
    let csv_path = dir.join("mixed.csv");
    std::fs::write(
        &csv_path,
        format!(
            "{CSV_HEADER}\r\n\
             c-good,,s1,Slide 1: Welcome,,,,,Ben,2026-12-21T11:00:00Z,Good row,open,course-1,1\r\n\
             c-bad,,s1,Slide 1: Welcome,,,,,Ben,2026-12-21T11:00:00Z,Bad status row,done,course-1,1\r\n"
        ),
    )
    .expect("write feedback csv");
    let out = dir.join("out.json");

    let (code, summary) = run_import_feedback_inner(
        course_path,
        std::slice::from_ref(&csv_path),
        Some(out.clone()),
    )
    .expect("import feedback");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(summary.contains("New comments: 1"), "{summary}");
    assert!(summary.contains("Rejected rows: 1"), "{summary}");
    assert!(
        summary.contains(&format!("{}, row 3:", csv_path.display())),
        "{summary}"
    );

    // The good row landed in the output copy; the input is untouched.
    let course = load_course(&out);
    assert!(course.comments.iter().any(|c| c.id == "c-good"));
    assert!(!course.comments.iter().any(|c| c.id == "c-bad"));
}

#[test]
fn m105_s11_sample_review_round_merges() {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/review-round");
    let dir = scratch_dir("m105-s11-review-round");
    let course_path = dir.join("course.json");
    std::fs::copy(examples.join("course.json"), &course_path).expect("copy sample course");
    let expected = std::fs::read_to_string(examples.join("expected-summary.txt"))
        .expect("read expected summary")
        // Git may check text files out with CRLF on Windows.
        .replace("\r\n", "\n");
    let csvs = [examples.join("ana.csv"), examples.join("ben.csv")];

    let (code, summary) =
        run_import_feedback_inner(course_path.clone(), &csvs, None).expect("import feedback");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(summary, expected.trim_end(), "{summary}");

    let course = load_course(&course_path);
    assert_eq!(course.comments.len(), 6, "{:?}", course.comments);
    let ana = course
        .comments
        .iter()
        .find(|c| c.id == "c-ana-1")
        .expect("Ana's edited comment");
    assert!(
        ana.text.contains("room name"),
        "the newer edit replaced the stored text: {}",
        ana.text
    );
    let reply = course
        .comments
        .iter()
        .find(|c| c.id == "c-ben-2")
        .expect("Ben's reply");
    assert_eq!(reply.reply_to.as_deref(), Some("c-ana-1"));
    let orphan = course
        .comments
        .iter()
        .find(|c| c.id == "c-ben-3")
        .expect("comment on the deleted slide");
    assert!(course.slide(&orphan.slide_id).is_none());
    let other = course
        .comments
        .iter()
        .find(|c| c.id == "c-ben-4")
        .expect("comment from another course");
    assert_eq!(other.source_course_id, "other-course");

    // Importing the same files again changes nothing.
    let (code, summary) =
        run_import_feedback_inner(course_path.clone(), &csvs, None).expect("re-import");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(summary.contains("New comments: 0"), "{summary}");
    assert!(summary.contains("Duplicates skipped: 6"), "{summary}");
    assert_eq!(load_course(&course_path).comments.len(), 6);
}

#[test]
fn m105_s10_cli_parses_comments_subcommands_and_import_feedback() {
    for args in [
        vec![
            "coursecraft-cli",
            "comments",
            "list",
            "course.json",
            "--status",
            "open",
            "--json",
        ],
        vec![
            "coursecraft-cli",
            "comments",
            "export",
            "course.json",
            "-o",
            "out.csv",
        ],
        vec![
            "coursecraft-cli",
            "import-feedback",
            "course.json",
            "a.csv",
            "b.csv",
            "-o",
            "out.json",
        ],
        vec!["coursecraft-cli", "import-feedback", "course.json", "a.csv"],
    ] {
        assert!(Cli::try_parse_from(&args).is_ok(), "args: {args:?}");
    }
}

#[test]
fn hunt0190_a_comments_export_refuses_hardlink_to_course() {
    let dir = scratch_dir("hunt0190-hardlink");
    let course_path = dir.join("course.json");
    let bytes = include_bytes!("../../../examples/hello-course/course.json");
    std::fs::write(&course_path, bytes).expect("write course");
    let link = dir.join("comments.csv");
    std::fs::hard_link(&course_path, &link).expect("hard link");
    let result = run_comments_export(course_path.clone(), link);
    assert!(
        result.is_err(),
        "export must refuse writing the input course"
    );
    assert_eq!(
        std::fs::read(&course_path).expect("read course"),
        bytes.to_vec(),
        "the course file must not be overwritten through a hard link"
    );
}
