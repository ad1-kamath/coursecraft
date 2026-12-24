//! M110 s6: unused masters and designs are left out of a published course.

use super::*;
use coursecraft_logic::{Input, Player, decode_suspend_report, encode_suspend};
use serde_json::{Value, json};

fn picture(src: &str) -> Value {
    json!({ "id": "p", "kind": { "type": "image", "src": src, "alt": "A" },
        "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } })
}

fn words(font: &str) -> Value {
    json!({ "id": "w", "kind": { "type": "text", "text": "Words", "style": { "font": font } },
        "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } })
}

fn course_value() -> Value {
    json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            { "id": "s1", "title": "One", "master": "l1" },
            { "id": "s2", "title": "Two" }] }],
        "banks": [{ "id": "b", "title": "B", "slides": [
            { "id": "q1", "title": "Q", "master": "banked" }] }],
        "masters": [
            { "id": "m1", "title": "Master", "objects": [picture("parent.png")] },
            { "id": "l1", "title": "Used", "master": "m1" },
            { "id": "l2", "title": "Unused", "master": "m1", "objects": [picture("unused.png")] },
            { "id": "banked", "title": "Bank", "objects": [picture("bank.png")] }
        ]
    })
}

fn course(value: &Value) -> Course {
    Course::from_json(&value.to_string()).expect("course")
}

fn publish(course: &Course, standard: PackageStandard) -> Vec<PackageFile> {
    let player = [PackageFile {
        path: "index.html".to_owned(),
        bytes: Arc::from(b"<html></html>".as_slice()),
    }];
    let json = course.to_json_compact().expect("json");
    let media = |src: &str| -> Option<Arc<[u8]>> { Some(Arc::from(src.as_bytes())) };
    build_package_standard(
        &PackageInput {
            course,
            course_json: &json,
            player_files: &player,
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        standard,
    )
    .expect("publish")
}

fn published_json(files: &[PackageFile]) -> String {
    let file = files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json");
    String::from_utf8(file.bytes.to_vec()).expect("utf8")
}

fn paths(files: &[PackageFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

#[test]
fn m110_s6_publishing_leaves_out_unused_designs_and_their_media() {
    let course = course(&course_value());
    for standard in [
        PackageStandard::Web,
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Scorm(Standard::Scorm2004),
        PackageStandard::Xapi(Flavor::Xapi),
    ] {
        let files = publish(&course, standard);
        let published = Course::from_json(&published_json(&files)).expect("parses");
        let ids: Vec<&str> = published.masters.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["m1", "l1", "banked"]);
        let paths = paths(&files);
        assert!(paths.contains(&"media/parent.png"), "{paths:?}");
        assert!(paths.contains(&"media/bank.png"), "{paths:?}");
        assert!(!paths.contains(&"media/unused.png"), "{paths:?}");
    }
    assert_eq!(course.masters.len(), 4, "the authoring course is untouched");
}

#[test]
fn m110_s6_a_course_using_every_design_publishes_the_same_course_json() {
    let mut value = course_value();
    value["scenes"][0]["slides"][1]["master"] = json!("l2");
    let course = course(&value);
    let files = publish(&course, PackageStandard::Web);
    assert_eq!(
        published_json(&files),
        course.to_json_compact().expect("json")
    );
}

#[test]
fn m110_s6_font_faces_only_an_unused_design_needs_are_left_out() {
    let mut value = course_value();
    value["fonts"] = json!([
        { "family": "Only Unused", "style": "regular", "src": "fonts/a.ttf" },
        { "family": "Played Face", "style": "regular", "src": "fonts/b.ttf" },
        { "family": "Nobody Face", "style": "regular", "src": "fonts/c.ttf" }
    ]);
    value["masters"][2]["objects"] = json!([words("Only Unused")]);
    value["scenes"][0]["slides"][1]["objects"] = json!([words("Played Face")]);
    let files = publish(&course(&value), PackageStandard::Web);
    let json = published_json(&files);
    assert!(!json.contains("Only Unused"), "{json}");
    let paths = paths(&files);
    assert!(!paths.contains(&"media/fonts/a.ttf"), "{paths:?}");
    assert!(paths.contains(&"media/fonts/b.ttf"), "{paths:?}");
    // A face nothing used before still ships as it did.
    assert!(paths.contains(&"media/fonts/c.ttf"), "{paths:?}");
}

#[test]
fn m110_s6_auto_embed_does_not_ask_for_fonts_of_unused_designs() {
    let mut value = course_value();
    value["masters"][2]["objects"] = json!([words("Only Unused")]);
    let course = course(&value);
    let result = auto_embed_fonts(&course, None);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.course, course, "the whole course comes back");
}

#[test]
fn m110_s6_progress_saved_before_resumes_the_same_on_the_smaller_course() {
    let mut value = course_value();
    value["banks"] = json!([]);
    value["variables"] = json!([{ "name": "V", "value": 0 }]);
    value["player"] = json!({ "show_bar": true, "show_submit": true });
    // A button on the used master plays on the slide; the learner changes its state.
    value["masters"][0]["objects"] = json!([
        { "id": "go", "kind": { "type": "button", "label": "Go" },
          "frame": { "x": 0, "y": 0, "w": 80, "h": 30 },
          "states": [{ "name": "done" }] }]);
    value["masters"][0]["triggers"] = json!([
        { "when": { "event": "click", "object": "go" },
          "action": { "action": "change_state", "object": "go", "state": "done" } },
        { "when": { "event": "click", "object": "go" },
          "action": { "action": "set_variable", "variable": "V", "value": 7 } }]);
    value["scenes"][0]["slides"] = json!([
        { "id": "s1", "title": "One", "master": "l1" },
        { "id": "s2", "title": "Two", "question": {
            "kind": "true_false", "prompt": "Yes?",
            "choices": [{ "id": "t", "text": "True", "correct": true },
                        { "id": "f", "text": "False" }] } }]);
    let authored = course(&value);
    let smaller = published_json(&publish(&authored, PackageStandard::Web));
    let mut old = authored.clone();
    old.build_id = Some(Course::derive_build_id(
        &authored.to_json_compact().expect("json"),
        "",
    ));
    let mut new = Course::from_json(&smaller).expect("parses");
    new.build_id = Some(Course::derive_build_id(&smaller, ""));
    assert_ne!(old.build_id, new.build_id);
    assert!(
        new.masters.len() < old.masters.len(),
        "something was pruned"
    );
    let (old, new) = (old.for_play(), new.for_play());

    let mut player = Player::new(&old).expect("player");
    for input in [
        Input::Start,
        Input::Click {
            object: "go".to_owned(),
        },
        Input::Next,
        Input::SelectChoice {
            choice: "t".to_owned(),
        },
        Input::Submit,
    ] {
        player.handle(&input);
    }
    let state = player.state().clone();
    assert!(!state.answers.is_empty(), "{state:?}");
    let saved = encode_suspend(&old, &state);
    let (on_old, _) = decode_suspend_report(&old, &saved).expect("same build");
    let (on_new, report) = decode_suspend_report(&new, &saved).expect("new build");
    assert_eq!(on_new, on_old);
    assert_eq!(on_new.slide, state.slide);
    assert_eq!(on_new.answers, state.answers);
    assert_eq!(on_new.variables, state.variables);
    assert!(
        on_new
            .object_states
            .get("s1")
            .is_some_and(|o| o.get("go").is_some_and(|s| s == "done")),
        "{on_new:?}"
    );
    let report = report.expect("imported");
    assert_eq!(
        (
            report.slides_dropped,
            report.object_slides_reset,
            report.answers_dropped,
            report.variables_dropped,
        ),
        (0, 0, 0, 0)
    );
}

#[test]
fn m110_s6_a_review_copy_keeps_a_design_with_a_comment_on_it() {
    let mut value = course_value();
    value["comments"] = json!([{ "id": "c1", "slide_id": "l2", "reviewer": "R", "text": "Look" }]);
    let course = course(&value);
    let media = |_: &str| -> Option<Arc<[u8]>> { None };
    assert_eq!(published_view(&course, true, &media).masters.len(), 4);
    assert_eq!(published_view(&course, false, &media).masters.len(), 3);
}
