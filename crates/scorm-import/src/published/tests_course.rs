//! The course skeleton of a published package: detection, scenes, slides, layers, backgrounds,
//! variables, the pass mark, transitions, the report and the fallback. Every package here is
//! built by the test code; nothing comes from a sample.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use crate::tests::{assert_valid, manifest_with, zip};
use crate::{ImportKind, Imported, Limits, import_scorm, import_scorm_with_limits};

/// A data file as the publisher writes it: JSON in a single-quoted JavaScript string.
pub(super) fn encode(kind: &str, value: &Value) -> Vec<u8> {
    let text = value.to_string();
    let escaped = text.replace('\\', "\\\\").replace('\'', "\\'");
    format!("window.globalProvideData('{kind}', '{escaped}');").into_bytes()
}

pub(super) fn png() -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend_from_slice(&[0, 0, 0, 13]);
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&[0u8; 32]);
    v
}

/// The files of a published package: the wrapper, `data.js` when given, the slide files and
/// `extra`.
pub(super) fn package(
    data: Option<Vec<u8>>,
    slides: &[Value],
    extra: &[(&str, Vec<u8>)],
) -> Vec<u8> {
    let manifest = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>Published</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="story.html"/>"#,
    );
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("imsmanifest.xml".into(), manifest.into_bytes()),
        ("story.html".into(), b"<html></html>".to_vec()),
        (
            "html5/lib/scripts/bootstrapper.min.js".into(),
            b"var a=1;".to_vec(),
        ),
        ("story_content/thumbnail.jpg".into(), b"jpg".to_vec()),
    ];
    if let Some(d) = data {
        files.push(("html5/data/js/data.js".into(), d));
    }
    for s in slides {
        let id = s["id"].as_str().unwrap();
        files.push((format!("html5/data/js/{id}.js"), encode("slide", s)));
    }
    for (n, b) in extra {
        files.push(((*n).to_string(), b.clone()));
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    zip(&refs)
}

pub(super) fn rec(id: &str, title: &str) -> Value {
    json!({
        "kind": "slide", "id": id, "title": title, "width": 1280, "height": 720,
        "transition": "appear", "transDuration": 0,
        "html5url": format!("html5/data/js/{id}.js"),
    })
}

pub(super) fn base_layer(duration: u64) -> Value {
    json!({ "kind": "slidelayer", "isBaseLayer": true, "objects": [],
            "timeline": { "duration": duration, "events": [] } })
}

pub(super) fn solid(rgb: &str) -> Value {
    json!({ "type": "fill", "fill": { "type": "linear", "rotation": 90,
        "colors": [{ "kind": "color", "rgb": rgb, "alpha": 100, "stop": 0 }] } })
}

pub(super) fn file(id: &str) -> Value {
    json!({ "id": id, "width": 1280, "height": 720, "background": solid("0xFFFFFF"),
            "slideLayers": [base_layer(5000)] })
}

pub(super) fn scene(id: &str, lms: &str, slides: Vec<Value>) -> Value {
    json!({ "kind": "scene", "id": id, "lmsId": lms, "isMessageScene": false, "slides": slides })
}

fn message_scene() -> Value {
    json!({ "kind": "scene", "id": "msg", "lmsId": "", "isMessageScene": true,
            "slides": [{ "kind": "slide", "id": "m1", "title": "Resume?", "slideLayers": [] }] })
}

pub(super) fn data(scenes: Vec<Value>) -> Value {
    json!({ "scenes": scenes, "variables": [], "playervars": [], "assetLib": [], "quizzes": [] })
}

pub(super) fn import(data_v: &Value, slides: &[Value], extra: &[(&str, Vec<u8>)]) -> Imported {
    let bytes = package(Some(encode("data", data_v)), slides, extra);
    let imported = import_scorm(&bytes, "File").unwrap();
    assert_valid(&imported.course);
    imported
}

pub(super) fn course_json(i: &Imported) -> Value {
    serde_json::to_value(&i.course).unwrap()
}

pub(super) fn notes(i: &Imported) -> Vec<String> {
    i.report.notes.iter().map(|n| n.to_string()).collect()
}

/// A one-slide package whose slide file is `f`.
pub(super) fn one(f: Value) -> Imported {
    let id = f["id"].as_str().unwrap().to_string();
    let d = data(vec![scene("s1", "Scene1", vec![rec(&id, "T")])]);
    import(&d, &[f], &[])
}

#[test]
fn scenes_keep_their_order_and_message_scenes_are_skipped() {
    let d = data(vec![
        message_scene(),
        scene("s1", "Scene1", vec![rec("a1", "One"), rec("a2", "Two")]),
        scene("s2", "Intro part", vec![rec("b1", "Three")]),
    ]);
    let i = import(&d, &[file("a1"), file("a2"), file("b1")], &[]);
    let c = course_json(&i);
    let scenes = c["scenes"].as_array().unwrap();
    assert_eq!(scenes.len(), 2);
    assert_eq!(scenes[0]["title"], "Scene 1");
    assert_eq!(scenes[1]["title"], "Intro part");
    let titles: Vec<&str> = scenes
        .iter()
        .flat_map(|s| s["slides"].as_array().unwrap())
        .map(|s| s["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["One", "Two", "Three"]);
    assert_eq!(i.report.kind, ImportKind::Converted);
    assert_eq!((i.report.slides, i.report.scenes), (3, 2));
}

#[test]
fn the_first_note_says_what_was_rebuilt() {
    let d = data(vec![scene("s1", "Scene1", vec![rec("a1", "One")])]);
    let i = import(&d, &[file("a1")], &[]);
    assert_eq!(
        i.report.notes[0].detail,
        "Rebuilt from a package published from Storyline: 1 slides in 1 scenes. Check the course: \
         the player, its menus and anything listed below were not rebuilt."
    );
    assert!(notes(&i).iter().all(|n| !n.contains(".story")));
}

#[test]
fn slide_titles_are_plain_text_from_html() {
    let long = "x".repeat(300);
    let d = data(vec![scene(
        "s1",
        "Scene1",
        vec![
            rec("a1", "<p><b>Safety</b> &amp; <i>health</i></p>"),
            rec("a2", &long),
            rec("a3", "  "),
        ],
    )]);
    let i = import(&d, &[file("a1"), file("a2"), file("a3")], &[]);
    let c = course_json(&i);
    let slides = c["scenes"][0]["slides"].as_array().unwrap();
    assert_eq!(slides[0]["title"], "Safety & health");
    assert_eq!(slides[1]["title"].as_str().unwrap().chars().count(), 200);
    assert_eq!(slides[2]["title"], "Slide 3");
}

#[test]
fn slide_size_comes_from_the_first_slide_and_a_mismatch_is_noted() {
    let mut r2 = rec("a2", "Two");
    r2["width"] = json!(800);
    r2["height"] = json!(600);
    let mut r1 = rec("a1", "One");
    r1["width"] = json!(1920);
    r1["height"] = json!(1080);
    let d = data(vec![scene("s1", "Scene1", vec![r1, r2, rec("a3", "3")])]);
    let i = import(&d, &[file("a1"), file("a2"), file("a3")], &[]);
    let c = course_json(&i);
    assert_eq!(c["slide_size"], json!({ "w": 1920, "h": 1080 }));
    let size_notes: Vec<_> = notes(&i)
        .into_iter()
        .filter(|n| n.contains("1920×1080"))
        .collect();
    assert_eq!(size_notes.len(), 1, "{:?}", notes(&i));
    assert!(size_notes[0].contains("2 slides"), "{size_notes:?}");
}

#[test]
fn layers_are_named_in_order_and_keep_modal_pause_and_resume() {
    let mut f = file("a1");
    f["slideLayers"] = json!([
        base_layer(7000),
        { "kind": "slidelayer", "id": "6LayerAbcde", "modal": true, "pauseParent": true,
          "resume": true, "objects": [], "timeline": { "duration": 3000 } },
        { "kind": "slidelayer", "id": "bad id!", "modal": false, "pauseParent": false,
          "resume": false, "objects": [] },
    ]);
    let i = one(f);
    let c = course_json(&i);
    let s = &c["scenes"][0]["slides"][0];
    assert_eq!(s["duration_ms"], 7000);
    let layers = s["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0]["name"], "Layer 1");
    assert_eq!(layers[0]["id"], "6LayerAbcde");
    assert_eq!(layers[0]["prevent_base_clicks"], true);
    assert_eq!(layers[0]["pause_base_timeline"], true);
    assert_eq!(layers[0]["revisit"], "resume");
    assert_eq!(layers[0]["duration_ms"], 3000);
    assert_eq!(layers[1]["name"], "Layer 2");
    assert_eq!(layers[1]["id"], "layer-2");
    assert_eq!(layers[1]["prevent_base_clicks"], false);
    assert_eq!(layers[1]["pause_base_timeline"], false);
    assert_eq!(layers[1]["revisit"], "reset");
    assert_eq!(layers[1]["duration_ms"], 5000);
}

#[test]
fn a_one_stop_background_is_a_solid_colour() {
    let mut f = file("a1");
    f["background"] = solid("0x1B3A5C");
    let c = course_json(&one(f));
    let s = &c["scenes"][0]["slides"][0];
    assert_eq!(s["background"], "#1B3A5C");
    assert!(s.get("background_fill").is_none());
}

#[test]
fn a_linear_background_becomes_a_gradient_fill() {
    let mut f = file("a1");
    f["background"] = json!({ "type": "fill", "fill": { "type": "linear", "rotation": 45,
        "colors": [
            { "kind": "color", "rgb": "0x000000", "alpha": 100, "stop": 0 },
            { "kind": "color", "rgb": "0xFF8000", "alpha": 50, "stop": 100 },
        ] } });
    let c = course_json(&one(f));
    let fill = &c["scenes"][0]["slides"][0]["background_fill"];
    assert_eq!(fill["type"], "linear");
    assert_eq!(fill["angle"], 45.0);
    assert_eq!(fill["stops"][0]["color"], "#000000");
    assert_eq!(fill["stops"][1]["color"], "#FF800080");
    assert_eq!(fill["stops"][1]["position"], 1.0);
}

#[test]
fn a_picture_background_keeps_its_asset() {
    let mut f = file("a1");
    f["background"] = json!({ "type": "swf",
        "imagedata": { "assetId": 3, "url": "", "width": 0, "height": 0 } });
    let mut d = data(vec![scene("s1", "Scene1", vec![rec("a1", "T")])]);
    d["assetLib"] = json!([
        { "kind": "asset", "id": 2, "url": "mobile/other.png" },
        { "kind": "asset", "id": 3, "url": "mobile/bg.png" },
    ]);
    let i = import(&d, &[f], &[("mobile/bg.png", png())]);
    let c = course_json(&i);
    let fill = &c["scenes"][0]["slides"][0]["background_fill"];
    assert_eq!(fill["type"], "picture");
    assert_eq!(fill["src"], "mobile/bg.png");
    let keys: Vec<&str> = i.media.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["mobile/bg.png"]);
}

#[test]
fn a_missing_picture_background_is_noted() {
    let mut f = file("a1");
    f["background"] = json!({ "type": "swf", "imagedata": { "assetId": 9 } });
    let i = one(f);
    let c = course_json(&i);
    assert!(c["scenes"][0]["slides"][0].get("background_fill").is_none());
    assert!(
        notes(&i)
            .iter()
            .any(|n| n.starts_with("Slide 1:") && n.contains("background picture")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn variables_keep_their_types_and_skip_generated_and_player_names() {
    let mut d = data(vec![scene("s1", "Scene1", vec![rec("a1", "T")])]);
    d["playervars"] = json!([{ "name": "PlayerVolume", "value": 1 }]);
    d["variables"] = json!([
        { "name": "Done", "type": "boolean", "value": true },
        { "name": "Score", "type": "number", "value": 4.5 },
        { "name": "Name", "type": "string", "value": "Ann" },
        { "name": "Flag", "type": "boolean", "value": "false" },
        { "name": "Odd name", "type": "string", "value": "" },
        { "name": "_private", "type": "boolean", "value": false },
        { "name": "#hidden", "type": "boolean", "value": false },
        { "name": "PlayerVolume", "type": "number", "value": 1 },
        { "name": "TimelineCompleted_6Abcdefghij", "type": "boolean", "value": false },
        { "name": "6Abcdefghij_RetryModeInteractionIncompleteOnLoad", "type": "boolean", "value": false },
        { "name": "ReviewMode_6Abcdefghij", "type": "boolean", "value": false },
        { "name": "RetryMode_6Abcdefghij", "type": "boolean", "value": false },
        { "name": "CurrentQuiz_6Abcdefghij", "type": "string", "value": "" },
        { "name": "LastSlideViewed_6Abcdefghij", "type": "string", "value": "" },
        { "name": "QuizAdvanceModeWarningShown", "type": "boolean", "value": false },
        { "name": "Big", "type": "number", "value": "NaN" },
    ]);
    let c = course_json(&import(&d, &[file("a1")], &[]));
    assert_eq!(
        c["variables"],
        json!([
            { "name": "Done", "value": true },
            { "name": "Score", "value": 4.5 },
            { "name": "Name", "value": "Ann" },
            { "name": "Flag", "value": false },
            { "name": "Odd_name", "value": "" },
            { "name": "Big", "value": 0.0 },
        ])
    );
}

#[test]
fn the_pass_mark_comes_from_the_quiz() {
    // The pass mark needs a question (M83 Task 7).
    let mut r = rec("a1", "T");
    r["interactions"] = json!([{ "kind": "interaction", "id": "i1", "type": "multiplechoice",
        "choices": [{ "kind": "choice", "id": "choice_x", "lmstext": "X" },
                    { "kind": "choice", "id": "choice_y", "lmstext": "Y" }],
        "answers": [{ "kind": "answer", "status": "correct",
            "evaluate": { "statements": [{ "kind": "equals", "choiceid": "choices.choice_x" }] } }] }]);
    let mut d = data(vec![scene("s1", "Scene1", vec![r])]);
    d["quizzes"] = json!([{ "kind": "quiz", "id": "q", "passPercent": 70,
        "sliderefs": [{ "kind": "slideref", "id": "_player.s1.a1" }] }]);
    let c = course_json(&import(&d, &[file("a1")], &[]));
    assert_eq!(c["quiz"]["passing_percent"], 70);
}

#[test]
fn transitions_map_by_name_and_unknown_ones_are_noted() {
    let mut r1 = rec("a1", "1");
    r1["transition"] = json!("fade");
    r1["transDuration"] = json!(300);
    let mut r2 = rec("a2", "2");
    r2["transition"] = json!("push");
    let mut r3 = rec("a3", "3");
    r3["transition"] = json!("wobble");
    let d = data(vec![scene(
        "s1",
        "Scene1",
        vec![r1, r2, r3, rec("a4", "4")],
    )]);
    let i = import(&d, &[file("a1"), file("a2"), file("a3"), file("a4")], &[]);
    let c = course_json(&i);
    let s = c["scenes"][0]["slides"].as_array().unwrap();
    assert_eq!(
        s[0]["transition"],
        json!({ "type": "fade", "duration_ms": 300 })
    );
    assert_eq!(s[1]["transition"]["type"], "push");
    assert_eq!(s[1]["transition"]["duration_ms"], 500);
    assert!(s[2].get("transition").is_none());
    assert!(s[3].get("transition").is_none());
    assert!(
        notes(&i).iter().any(|n| n.contains("wobble")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn a_missing_slide_file_gives_an_empty_slide_and_a_note() {
    let d = data(vec![scene(
        "s1",
        "Scene1",
        vec![rec("a1", "One"), rec("a2", "Two")],
    )]);
    let i = import(&d, &[file("a1")], &[]);
    assert_eq!(i.course.slides().count(), 2);
    assert!(
        notes(&i)
            .iter()
            .any(|n| n.starts_with("Slide 2:") && n.contains("slide file")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn slides_past_the_limit_are_left_out_with_a_note() {
    let d = data(vec![
        scene("s1", "Scene1", vec![rec("a1", "1"), rec("a2", "2")]),
        scene("s2", "Scene2", vec![rec("a3", "3")]),
    ]);
    let bytes = package(
        Some(encode("data", &d)),
        &[file("a1"), file("a2"), file("a3")],
        &[],
    );
    let limits = Limits {
        max_slides: 2,
        ..Limits::default()
    };
    let i = import_scorm_with_limits(&bytes, "File", limits).unwrap();
    assert_valid(&i.course);
    assert_eq!(i.course.slides().count(), 2);
    assert_eq!(i.course.scenes.len(), 1);
    assert!(notes(&i).iter().any(|n| n.contains("first 2 slides")));
}

#[test]
fn without_data_the_storyline_notice_slide_is_kept() {
    let bytes = package(None, &[], &[]);
    let i = import_scorm(&bytes, "File").unwrap();
    assert_valid(&i.course);
    assert_eq!(i.course.slides().count(), 1);
    assert!(notes(&i).iter().any(|n| n.contains(".story")));
    assert!(notes(&i).iter().all(|n| !n.starts_with("Rebuilt")));
}

#[test]
fn garbled_data_falls_back_with_a_note_that_says_why() {
    let bytes = package(
        Some(b"window.globalProvideData('data', '{\"scenes\":[');".to_vec()),
        &[],
        &[],
    );
    let i = import_scorm(&bytes, "File").unwrap();
    assert_valid(&i.course);
    assert_eq!(i.course.slides().count(), 1);
    let n = notes(&i);
    assert!(
        n.iter()
            .any(|n| n.contains("data.js") && n.contains("not rebuilt")),
        "{n:?}"
    );
    assert!(n.iter().any(|n| n.contains(".story")), "{n:?}");
}

#[test]
fn data_with_only_message_scenes_falls_back() {
    let d = data(vec![message_scene()]);
    let bytes = package(Some(encode("data", &d)), &[], &[]);
    let i = import_scorm(&bytes, "File").unwrap();
    assert_valid(&i.course);
    let n = notes(&i);
    assert!(
        n.iter()
            .any(|n| n.contains("no slides") && n.contains("not rebuilt")),
        "{n:?}"
    );
    assert!(n.iter().any(|n| n.contains(".story")), "{n:?}");
}

#[test]
fn hostile_values_do_not_break_the_course() {
    let mut r1 = rec("a1", "1");
    r1["width"] = json!(-5);
    r1["height"] = json!("big");
    r1["transDuration"] = json!(1e300);
    r1["transition"] = json!("fade");
    let mut f = file("a1");
    f["slideLayers"] = json!([{ "isBaseLayer": true, "timeline": { "duration": -1 } }, 7, "x"]);
    f["background"] = json!({ "type": "fill", "fill": { "type": "linear", "rotation": "NaN",
        "colors": [{ "rgb": "0xZZZZZZ" }, { "rgb": 5 }] } });
    let d = json!({ "scenes": [scene("s1", "Scene1", vec![r1, json!(3), json!({})])],
                    "variables": "nope", "quizzes": [{ "passPercent": 900 }] });
    let i = import(&d, &[f], &[]);
    let c = course_json(&i);
    // No question was built, so the (clamped) pass mark is not used.
    assert!(c.get("quiz").is_none());
    assert!(notes(&i).iter().any(|n| n.contains("pass mark of 100%")));
    assert_eq!(c["scenes"][0]["slides"][0]["duration_ms"], 5000);
}

#[test]
fn generated_variable_ids_must_be_eleven_characters() {
    let mut d = data(vec![scene("s1", "Scene1", vec![rec("a1", "T")])]);
    d["variables"] = json!([
        { "name": "ReviewMode_Quiz1", "type": "boolean", "value": false },
        { "name": "ReviewMode_6Abcdefghij", "type": "boolean", "value": false },
        { "name": "TimelineCompleted_6Abcdefghijk", "type": "boolean", "value": false },
    ]);
    let c = course_json(&import(&d, &[file("a1")], &[]));
    assert_eq!(
        c["variables"],
        json!([
            { "name": "ReviewMode_Quiz1", "value": false },
            { "name": "TimelineCompleted_6Abcdefghijk", "value": false },
        ])
    );
}

#[test]
fn unknown_transitions_are_all_counted_past_the_named_ones() {
    let records: Vec<Value> = (0..12)
        .map(|i| {
            let mut r = rec(&format!("a{i}"), "T");
            r["transition"] = json!(format!("odd{i}"));
            r
        })
        .collect();
    let files: Vec<Value> = (0..12).map(|i| file(&format!("a{i}"))).collect();
    let i = import(&data(vec![scene("s1", "Scene1", records)]), &files, &[]);
    assert!(
        notes(&i)
            .iter()
            .any(|n| n.starts_with("12 slides use a transition")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn layers_past_the_limit_are_left_out_with_a_note() {
    let max = super::limits::MAX_LAYERS_PER_SLIDE;
    let mut layers = vec![base_layer(5000)];
    layers.extend((0..max + 3).map(|_| json!({ "kind": "slidelayer", "objects": [] })));
    let mut f = file("a1");
    f["slideLayers"] = Value::Array(layers);
    let i = one(f);
    let c = course_json(&i);
    assert_eq!(
        c["scenes"][0]["slides"][0]["layers"]
            .as_array()
            .unwrap()
            .len(),
        max
    );
    assert!(
        notes(&i)
            .iter()
            .any(|n| n.starts_with("Slide 1: Left out: 3 layers past the limit")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn variables_and_quiz_slides_are_ready_before_slides_are_built() {
    use super::course::Build;
    use crate::build::Ctx;
    use crate::package::Package;

    let mut d = data(vec![scene("s1", "Scene1", vec![rec("a1", "T")])]);
    d["variables"] = json!([{ "name": "Done", "type": "boolean", "value": true }]);
    d["quizzes"] = json!([{ "passPercent": 70,
        "sliderefs": [{ "kind": "slideref", "id": "_player.s1.a1" }] }]);
    let bytes = package(Some(encode("data", &d)), &[file("a1")], &[]);
    let limits = Limits::default();
    let pkg = Package::open(&bytes, &limits).unwrap();
    let manifest = crate::manifest::read(&pkg, &limits).unwrap();
    let mut notes = Vec::new();
    let published = super::read(&pkg, &mut notes).unwrap();
    let mut cx = Ctx::new(&pkg, &manifest, &limits, notes);
    let mut b = Build::new(&mut cx, &published, coursecraft_course::Size::default());
    assert!(b.vars.is_empty() && b.quiz_slides.is_empty());
    let (variables, quiz) = b.prepare(None);
    assert_eq!(variables.len(), 1);
    assert_eq!(quiz.unwrap()["passing_percent"], 70);
    assert_eq!(b.vars["Done"].name, "Done");
    assert_eq!(b.quiz_slides, ["a1"]);
}
