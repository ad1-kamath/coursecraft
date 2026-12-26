//! M110: what the command line refuses to write or read.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use coursecraft_engine::Session;
use serde_json::json;

use crate::{load_project_any, main_with_args, write_course_output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m110-b2-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn cli(args: &[&str]) -> ExitCode {
    main_with_args(
        std::iter::once("coursecraft-cli")
            .chain(args.iter().copied())
            .map(std::ffi::OsString::from),
    )
}

fn text(path: &Path) -> &str {
    path.to_str().expect("utf8 path")
}

fn folder(dir: &Path) -> PathBuf {
    let course = Session::new_course("Plain").course;
    let out = dir.join("project");
    write_course_output(&out, &course, &Vec::<(String, Vec<u8>)>::new()).expect("write");
    out
}

#[test]
fn m110_b2_no_command_writes_a_course_over_a_theme_pack() {
    let dir = scratch("pack-name");
    let course = folder(&dir);
    let script = dir.join("script.json");
    std::fs::write(&script, "[]").expect("script");
    let pack = dir.join("look.cctheme");
    std::fs::write(&pack, b"keep me").expect("pack");
    for args in [
        vec!["run", text(&course), text(&script), "-o", text(&pack)],
        vec!["new", text(&pack), "--title", "T"],
        vec!["pack", text(&course), "-o", text(&pack)],
    ] {
        assert_ne!(cli(&args), ExitCode::SUCCESS, "{args:?}");
        assert_eq!(std::fs::read(&pack).expect("read"), b"keep me", "{args:?}");
    }
    assert!(!dir.join("media").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn m110_b2_apply_and_set_design_refuse_an_output_inside_the_input_folder() {
    let dir = scratch("inside");
    let course = folder(&dir);
    let out = course.join("sub.json");
    for args in [
        vec![
            "apply-pack",
            text(&course),
            "builtin:atlas",
            "-o",
            text(&out),
        ],
        vec![
            "set-design",
            text(&course),
            "--design",
            "builtin:cover-block",
            "--slide",
            "slide1",
            "-o",
            text(&out),
        ],
    ] {
        assert_ne!(cli(&args), ExitCode::SUCCESS, "{args:?}");
        assert!(!out.exists(), "{args:?}");
        assert!(!course.join("media/fonts").exists(), "{args:?}");
    }
    // Beside the folder is fine.
    let beside = dir.join("copy.json");
    assert_eq!(
        cli(&[
            "apply-pack",
            text(&course),
            "builtin:atlas",
            "-o",
            text(&beside)
        ]),
        ExitCode::SUCCESS
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn m110_b2_a_pack_given_as_the_course_is_named_as_one() {
    let dir = scratch("as-course");
    let pack = dir.join("look.cctheme");
    std::fs::write(&pack, [0x50, 0x4b, 0xff, 0xfe]).expect("pack");
    let error = load_project_any(&pack).err().expect("refused");
    assert!(error.contains("theme pack"), "{error}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn m110_b2_designs_lists_a_renamed_design_under_its_own_name() {
    let mut session = Session::new_course("Plain");
    session
        .execute(
            "slide.set_design",
            &json!({"slides": ["slide1"], "design": "builtin:cover-block"}),
        )
        .expect("design");
    let layout = session
        .course
        .slides()
        .next()
        .and_then(|s| s.master.clone())
        .expect("layout");
    for master in &mut session.course.masters {
        if master.id == layout {
            master.title = "My Custom Cover".to_owned();
        }
    }
    let dir = scratch("renamed");
    let path = dir.join("course.json");
    write_course_output(&path, &session.course, &Vec::<(String, Vec<u8>)>::new()).expect("write");
    let mut out = Vec::new();
    assert_eq!(
        crate::themes::run_designs(&path, &[], true, &mut out).expect("designs"),
        std::process::ExitCode::SUCCESS
    );
    let report = String::from_utf8(out).expect("utf8");
    assert!(report.contains("My Custom Cover"), "{report}");
    std::fs::remove_dir_all(&dir).ok();
}
