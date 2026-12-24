//! M110 s1: the `theme.apply` command.

use serde_json::{Value, json};

use crate::Session;

fn session() -> Session {
    let mut s = Session::blank("Course");
    let slide = s
        .course
        .slides()
        .next()
        .map(|s| s.id.clone())
        .unwrap_or_default();
    s.execute(
        "object.add",
        &json!({ "slide": slide, "kind": { "type": "button", "label": "Go" },
                "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } }),
    )
    .unwrap_or_else(|e| panic!("add: {e}"));
    s
}

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

#[test]
fn m110_s1_apply_is_one_undo_step_and_reports_counts() {
    let mut s = session();
    let before = s.course.clone();
    let report = run(
        &mut s,
        "theme.apply",
        json!({ "accent": "#005500", "font": "Lora" }),
    );
    assert!(report["changed"].as_u64().unwrap_or(0) >= 1, "{report}");
    assert!(report["contrast_fixes"].is_u64() && report["fonts"].is_u64());
    assert_eq!(s.course.theme.accent.0, "#005500");
    assert!(
        !serde_json::to_string(&s.course)
            .unwrap_or_default()
            .contains("#2F6FEB")
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn m110_s1_apply_the_current_theme_records_nothing() {
    let mut s = session();
    let revision = s.revision;
    let accent = s.course.theme.accent.0.to_lowercase();
    let font = s.course.theme.font.clone();
    let report = run(
        &mut s,
        "theme.apply",
        json!({ "accent": accent, "font": font, "heading_font": null }),
    );
    assert_eq!(
        report,
        json!({ "changed": 0, "fonts": 0, "contrast_fixes": 0 })
    );
    assert_eq!(s.revision, revision);
}

#[test]
fn m110_s1_apply_refuses_bad_values_and_changes_nothing() {
    let mut s = session();
    let before = s.course.clone();
    for bad in [
        json!({ "accent": "red" }),
        json!({ "text_2": 5 }),
        json!({ "font_weight": 5000 }),
        json!({ "font_weight": 700, "link": "#zzzzzz" }),
        json!([1]),
    ] {
        assert!(s.execute("theme.apply", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.course, before);
}

#[test]
fn m110_s1_set_theme_still_leaves_objects_alone() {
    let mut s = session();
    let objects = serde_json::to_value(&s.course.scenes).unwrap_or_default();
    run(&mut s, "course.set_theme", json!({ "accent": "#005500" }));
    assert_eq!(
        serde_json::to_value(&s.course.scenes).unwrap_or_default(),
        objects
    );
}
