//! M110 s6: unused masters left out, and the theme pack checker.

use serde_json::{Value, json};

use crate::{Course, PackDescription, Severity, theme_pack_course_issues};

fn layout(id: &str, parent: Option<&str>, title: &str) -> Value {
    let mut out = json!({ "id": id, "title": title, "objects": [{
        "id": "title", "placeholder": "title",
        "kind": { "type": "text", "text": "", "style": { "color": "#000000" } },
        "frame": { "x": 10, "y": 10, "w": 300, "h": 40 }
    }]});
    if let (Some(parent), Some(map)) = (parent, out.as_object_mut()) {
        map.insert("master".to_owned(), json!(parent));
    }
    out
}

fn pack_value() -> Value {
    json!({
        "schema_version": 1, "id": "pack", "title": "Pack",
        "scenes": [],
        "masters": [layout("m1", None, "Master"), layout("l1", Some("m1"), "Title")]
    })
}

fn course(value: &Value) -> Course {
    Course::from_json(&value.to_string()).expect("course")
}

fn played(masters: Value, slide_master: &str, bank_master: &str) -> Course {
    course(&json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            { "id": "s1", "title": "One", "master": slide_master }] }],
        "banks": [{ "id": "b", "title": "B", "slides": [
            { "id": "q1", "title": "Q", "master": bank_master }] }],
        "templates": [{ "id": "t", "title": "T", "master": "only-template" }],
        "masters": masters
    }))
}

fn kept(course: &Course, extra: &[&str]) -> Vec<String> {
    course
        .without_unused_masters(extra)
        .masters
        .iter()
        .map(|m| m.id.clone())
        .collect()
}

/// The messages of the errors (or warnings) the checker gives for `value`.
fn found(value: &Value, media: &[&str], severity: Severity) -> Vec<String> {
    theme_pack_course_issues(&course(value), media, &|family| family == "Lato")
        .into_iter()
        .filter(|i| i.severity == severity)
        .map(|i| format!("{} {}", i.path, i.message))
        .collect()
}

fn has(list: &[String], part: &str) -> bool {
    list.iter().any(|m| m.contains(part))
}

#[test]
fn m110_s6_used_layouts_keep_their_parent_and_the_rest_go() {
    let c = played(
        json!([
            layout("m1", None, "Master"),
            layout("l1", Some("m1"), "A"),
            layout("m2", None, "Other"),
            layout("l2", Some("m2"), "B"),
            layout("l3", Some("m2"), "C"),
            layout("only-template", None, "T"),
            { "id": "kept", "title": "Preserved", "preserve": true }
        ]),
        "l1",
        "l2",
    );
    assert_eq!(kept(&c, &[]), ["m1", "l1", "m2", "l2"]);
    assert_eq!(kept(&c, &["l3"]), ["m1", "l1", "m2", "l2", "l3"]);
    assert_eq!(c.masters.len(), 7, "the authoring course is untouched");
}

#[test]
fn m110_s6_a_course_using_every_master_is_borrowed() {
    let c = played(
        json!([layout("m1", None, "Master"), layout("l1", Some("m1"), "A")]),
        "l1",
        "m1",
    );
    assert!(matches!(
        c.without_unused_masters(&[]),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn m110_s6_cyclic_and_very_long_parent_chains_end() {
    let mut masters: Vec<Value> = (0..3000)
        .map(|n| layout(&format!("x{n}"), Some(&format!("x{}", (n + 1) % 3000)), "L"))
        .collect();
    masters.push(layout("lone", None, "Lone"));
    let c = played(Value::Array(masters), "x0", "x1");
    assert_eq!(kept(&c, &[]).len(), 3000);
}

#[test]
fn m110_s6_a_look_only_pack_has_no_errors_or_warnings() {
    assert_eq!(found(&pack_value(), &[], Severity::Error), [""; 0]);
    assert_eq!(found(&pack_value(), &[], Severity::Warning), [""; 0]);
}

#[test]
fn m110_s6_course_content_is_an_error_in_a_pack() {
    let mut value = pack_value();
    value["scenes"] =
        json!([{ "id": "sc", "title": "S", "slides": [{ "id": "s", "title": "S" }] }]);
    value["variables"] = json!([{ "name": "V", "value": 1 }]);
    value["comments"] = json!([{ "id": "c1", "slide_id": "s", "reviewer": "r", "text": "t" }]);
    let errors = found(&value, &[], Severity::Error);
    for field in ["scenes", "variables", "comments"] {
        assert!(has(&errors, &format!("cannot hold {field}")), "{errors:?}");
    }
}

#[test]
fn m110_s6_a_master_with_a_trigger_is_an_error() {
    let mut value = pack_value();
    value["masters"][1]["triggers"] = json!([{
        "when": { "event": "timeline_starts" },
        "action": { "action": "pause_timeline" }
    }]);
    let errors = found(&value, &[], Severity::Error);
    assert!(has(&errors, "cannot have triggers"), "{errors:?}");
}

#[test]
fn m110_s6_scripts_and_web_addresses_are_errors_but_slide_triggers_are_not() {
    let mut value = pack_value();
    value["templates"] = json!([{
        "id": "t", "title": "T",
        "objects": [{ "id": "b", "kind": { "type": "button", "label": "Go" },
            "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } }],
        "triggers": [{ "when": { "event": "click", "object": "b" },
            "action": { "action": "pause_timeline" } }]
    }]);
    assert_eq!(found(&value, &[], Severity::Error), [""; 0]);
    value["templates"][0]["triggers"][0]["action"] =
        json!({ "action": "run_javascript", "code": "1" });
    let errors = found(&value, &[], Severity::Error);
    assert!(has(&errors, "cannot run scripts"), "{errors:?}");
    value["templates"][0]["triggers"][0]["action"] =
        json!({ "action": "open_url", "url": "https://example.com" });
    let errors = found(&value, &[], Severity::Error);
    assert!(has(&errors, "cannot open web addresses"), "{errors:?}");
}

#[test]
fn m110_s6_links_web_objects_and_remote_media_are_errors() {
    let mut value = pack_value();
    value["masters"][0]["objects"] = json!([
        { "id": "a", "kind": { "type": "text", "text": "go", "runs": [
            { "text": "go", "link": { "type": "url", "url": "https://example.com" } }] },
          "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } },
        { "id": "w", "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
          "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } },
        { "id": "p", "kind": { "type": "image", "src": "https://example.com/a.png", "alt": "" },
          "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } }
    ]);
    let errors = found(&value, &[], Severity::Error);
    for part in [
        "links to web addresses",
        "web objects",
        "an outside address",
    ] {
        assert!(has(&errors, part), "{part}: {errors:?}");
    }
}

#[test]
fn m110_s6_missing_media_is_an_error_and_unused_media_a_warning() {
    let mut value = pack_value();
    value["masters"][0]["objects"] = json!([{ "id": "p",
        "kind": { "type": "image", "src": "a.png", "alt": "A" },
        "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } }]);
    let errors = found(&value, &["b.png"], Severity::Error);
    assert!(has(&errors, "/media/a.png"), "{errors:?}");
    let warnings = found(&value, &["a.png", "b.png"], Severity::Warning);
    assert!(has(&warnings, "/media/b.png"), "{warnings:?}");
    assert!(!has(&warnings, "/media/a.png"), "{warnings:?}");
}

#[test]
fn m110_s6_two_designs_of_one_master_with_one_name_are_an_error() {
    let mut value = pack_value();
    value["masters"] = json!([
        layout("m1", None, "Master"),
        layout("l1", Some("m1"), "Title"),
        layout("l2", Some("m1"), " title ")
    ]);
    let errors = found(&value, &[], Severity::Error);
    assert!(has(&errors, "are named"), "{errors:?}");
}

#[test]
fn m110_s6_a_design_without_a_title_place_is_a_warning() {
    let mut value = pack_value();
    value["masters"][0]["objects"] = json!([]);
    value["masters"][1]["objects"] = json!([]);
    let warnings = found(&value, &[], Severity::Warning);
    assert!(has(&warnings, "no title place"), "{warnings:?}");
}

#[test]
fn m110_s6_unreadable_theme_text_is_a_warning() {
    let mut value = pack_value();
    value["theme"] = json!({ "background": "#FFFFFF", "text": "#EEEEEE" });
    let warnings = found(&value, &[], Severity::Warning);
    assert!(has(&warnings, "hard to read"), "{warnings:?}");
}

#[test]
fn m110_s6_a_font_neither_embedded_nor_bundled_is_warned_once() {
    let mut value = pack_value();
    value["theme"] = json!({ "font": "Made Up Sans" });
    let warnings = found(&value, &[], Severity::Warning);
    assert_eq!(
        warnings
            .iter()
            .filter(|w| w.contains("Made Up Sans"))
            .count(),
        1,
        "{warnings:?}"
    );
    value["theme"] = json!({ "font": "Lato" });
    assert_eq!(found(&value, &[], Severity::Warning), [""; 0]);
}

#[test]
fn m110_s6_a_pack_without_a_master_or_with_thousands_is_an_error() {
    let mut value = pack_value();
    value["masters"] = json!([]);
    assert!(has(
        &found(&value, &[], Severity::Error),
        "needs a slide master"
    ));
    value["masters"] = Value::Array(
        (0..4000)
            .map(|n| layout(&format!("m{n}"), None, "M"))
            .collect(),
    );
    let errors = found(&value, &[], Severity::Error);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(has(&errors, "at most 100"));
}

fn description() -> PackDescription {
    serde_json::from_value(json!({ "format_version": 1, "id": "p-1", "name": "Plain" }))
        .expect("description")
}

#[test]
fn m110_s6_description_texts_are_cleaned_of_hidden_characters() {
    let mut d = description();
    d.name = "Pl\u{202e}ain\u{7}".to_owned();
    d.description = "one\ntwo\u{2066}".to_owned();
    assert!(!d.problems().is_empty());
    d.clean();
    assert_eq!(d.name, "Plain");
    assert_eq!(d.description, "one\ntwo");
    assert!(d.problems().is_empty());
}

#[test]
fn m110_s6_description_limits_are_enforced() {
    let color = json!({ "accent": "#000000", "background": "#FFFFFF", "text": "#000000" });
    let base = description();
    let mut long = base.clone();
    long.name = "n".repeat(81);
    let mut id = base.clone();
    id.id = "../x".to_owned();
    let mut many = base.clone();
    many.variants = (0..7)
        .map(|n| {
            serde_json::from_value(json!({ "name": format!("v{n}"), "colors": color }))
                .expect("variant")
        })
        .collect();
    let mut bad_color = base.clone();
    bad_color.variants = vec![
        serde_json::from_value(json!({ "name": "v", "colors": {
            "accent": "red", "background": "#FFFFFF", "text": "#000000" } }))
        .expect("variant"),
    ];
    for d in [long, id, many, bad_color] {
        assert!(!d.problems().is_empty(), "{d:?}");
    }
}

#[test]
fn m110_s6_an_unreadable_variant_is_a_warning() {
    let mut d = description();
    d.variants = vec![
        serde_json::from_value(json!({ "name": "faint", "colors": {
            "accent": "#000000", "background": "#FFFFFF", "text": "#EEEEEE" } }))
        .expect("variant"),
    ];
    assert_eq!(crate::pack_variant_issues(&d).len(), 1);
}

#[test]
fn m110_s6_a_remote_picture_under_any_key_is_an_error() {
    let mut value = pack_value();
    value["templates"] = json!([{ "id": "t", "title": "T",
        "background_fill": { "type": "picture", "src": "https://example.com/bg.png" } }]);
    let errors = found(&value, &[], Severity::Error);
    assert!(has(&errors, "outside address: "), "{errors:?}");
}
