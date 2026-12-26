//! M110 s6: `validate` on a theme pack.

use std::process::ExitCode;

use coursecraft_course::{Course, PackDescription};
use coursecraft_engine::Session;
use serde_json::{Value, json};

use crate::{load, run_validate, run_validate_json};

/// A pack file holding the master and every built-in design.
fn builtin_pack() -> coursecraft_format::ThemePack {
    let mut session = Session::blank("Pack");
    for key in coursecraft_course::BUILTIN_DESIGN_KEYS {
        session
            .execute(
                "slide.set_design",
                &json!({ "slides": ["slide1"], "design": format!("builtin:{key}") }),
            )
            .expect("design");
    }
    let mut value = serde_json::to_value(&session.course).expect("value");
    if let Some(map) = value.as_object_mut() {
        map.insert("scenes".to_owned(), json!([]));
        map.remove("editor");
    }
    let description: PackDescription =
        serde_json::from_value(json!({ "format_version": 1, "id": "pack-1", "name": "Built in" }))
            .expect("description");
    coursecraft_format::ThemePack {
        description,
        course: Course::from_json(&value.to_string()).expect("course"),
        media: Vec::new(),
    }
}

fn pack_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m110-s6-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("look.cctheme");
    let bytes = coursecraft_format::write_theme_pack(&builtin_pack()).expect("write");
    std::fs::write(&path, bytes).expect("save");
    path
}

#[test]
fn m110_s6_a_pack_of_the_built_in_designs_has_no_errors() {
    let path = pack_file("text");
    let mut out = Vec::new();
    let code = run_validate(&path, &mut out).expect("validate");
    let out = String::from_utf8(out).expect("utf8");
    assert_eq!(code, ExitCode::SUCCESS, "{out}");
    assert!(out.contains("0 error(s)"), "{out}");
}

#[test]
fn m110_s6_validate_prints_pack_problems_as_json() {
    let path = pack_file("json");
    let mut out = Vec::new();
    assert_eq!(
        run_validate_json(&path, &mut out).expect("validate"),
        std::process::ExitCode::SUCCESS
    );
    let report: Value = serde_json::from_slice(&out).expect("json");
    assert_eq!(report["errors"], 0, "{report}");
    assert!(report["issues"].is_array());
}

#[test]
fn m110_s6_a_pack_is_not_loaded_as_a_course() {
    let error = load(&pack_file("load")).expect_err("refused");
    assert!(error.contains("theme pack"), "{error}");
}
