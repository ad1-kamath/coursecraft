//! Break-it hunt M116 Area A: accessibility fixes, "This is fine", player labels.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{Course, accepted_check_for, serialize_accepted_checks};
use coursecraft_format::{
    FolderRecord, SaveHooks, open_project_folder, save_project_folder, save_project_folder_with,
};
use serde_json::json;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cc_m116_a_{name}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn hunt_m116_a_folder_save_failure_before_checks_keeps_old_checks() {
    let dir = scratch("failed_folder_save");
    let text = json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{
                "id": "img1",
                "kind": { "type": "image", "src": "a.png", "alt": "" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 100 }
            }]
        }] }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("course");
    let media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut record = FolderRecord::new();
    save_project_folder(&dir, &course, &media, &mut record).expect("initial save");

    let opened = open_project_folder(&dir).expect("open");
    let mut edited = opened.project.course;
    let finding = edited
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "alt-text" && f.object.as_deref() == Some("img1"))
        .expect("alt-text finding");
    edited
        .accepted_checks
        .push(accepted_check_for(&edited, &finding));
    assert!(serialize_accepted_checks(&edited).is_some());

    let fail = SaveHooks {
        before_course_json: &|| Err(std::io::Error::other("simulated crash")),
        ..SaveHooks::default()
    };
    let mut record = opened.record;
    let result = save_project_folder_with(&dir, &edited, &media, &mut record, &fail);
    assert!(result.is_err(), "the injected failure must fail the save");

    let reopened = open_project_folder(&dir).expect("reopen after failed save");
    assert!(
        reopened.project.course.accepted_checks.is_empty(),
        "a failed save must not persist the accepted finding without its course"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn hunt_m116_a_clearing_accepted_checks_removes_a_checks_symlink_inside_the_folder() {
    let dir = scratch("checks_symlink");
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One"
            }] }]
        })
        .to_string(),
    )
    .expect("course");
    let media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut record = FolderRecord::new();
    save_project_folder(&dir, &course, &media, &mut record).expect("initial save");

    let real = dir.join("real-checks.json");
    std::fs::write(
        &real,
        br#"{"schema_version":1,"accepted":[{"check":"slide-title","slide":"s1","fingerprint":"abcd"}]}"#,
    )
    .expect("real checks");
    std::os::unix::fs::symlink("real-checks.json", dir.join("checks.json")).expect("symlink");

    let opened = open_project_folder(&dir).expect("open");
    assert_eq!(opened.project.course.accepted_checks.len(), 1);
    let mut cleared = opened.project.course;
    cleared.accepted_checks.clear();
    let mut record = opened.record;
    save_project_folder(&dir, &cleared, &media, &mut record).expect("save cleared");

    let reopened = open_project_folder(&dir).expect("reopen");
    assert!(
        reopened.project.course.accepted_checks.is_empty(),
        "clearing accepted checks must not leave checks.json pointing at old entries"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_numbered_finding_is_still_translated() {
    let plain = "The video has no description.";
    crate::i18n::set_current(crate::i18n::Lang::EN);
    let mut h = crate::test_harness::TestHarness::new(
        Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap(),
    );
    h.editor.set_language("de");
    h.idle_frame();
    let translated = crate::i18n::t_msg(plain);
    let numbered = crate::i18n::t_msg(&format!("{plain} (2 of 3)"));
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert_ne!(translated, plain);
    assert!(numbered.starts_with(&translated), "{numbered}");
    assert!(numbered.contains("2/3"), "{numbered}");
}

#[test]
fn saving_answers_on_a_large_course_stays_fast() {
    let mut course =
        Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
    let slide = course.scenes[0].slides[1].clone();
    for i in 0..2_000 {
        let mut copy = slide.clone();
        copy.id = format!("x{i}");
        course.scenes[0].slides.push(copy);
    }
    course.scenes[0].slides[5].title.clear();
    let finding = course.audit().findings.into_iter().next().unwrap();
    course
        .accepted_checks
        .push(accepted_check_for(&course, &finding));
    let start = std::time::Instant::now();
    assert!(serialize_accepted_checks(&course).is_some());
    let took = start.elapsed();
    println!("took {took:?}");
    assert!(took.as_secs() < 8, "{took:?}");
}
