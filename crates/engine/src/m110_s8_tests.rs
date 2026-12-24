//! M110 s8: a theme pack's slide templates join the course.

use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn pack(accent: &str) -> Value {
    json!({
        "description": { "format_version": 1, "id": "pack-made-up", "name": "Made up" },
        "course": {
            "schema_version": 1, "id": "pack", "title": "Pack", "scenes": [],
            "theme": { "accent": accent },
            "masters": [
                { "id": "master1", "title": "Base" },
                { "id": "layout1", "title": "Two Up", "master": "master1", "objects": [] }
            ],
            "templates": [{
                "id": "template1", "title": "Intro", "master": "layout1",
                "objects": [{ "id": "box", "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                    "kind": { "type": "text", "text": "Hi", "style": { "color": accent } } }]
            }]
        }
    })
}

fn apply(s: &mut Session, params: Value) -> Value {
    run(s, "theme.apply_pack", params)
}

fn count(report: &Value, key: &str) -> usize {
    report[key].as_array().expect("list").len()
}

#[test]
fn m110_s8_templates_join_on_the_brought_designs_in_one_undo_step() {
    let mut s = Session::blank("Course");
    let report = apply(&mut s, pack("#7A1F5C"));
    assert_eq!(count(&report, "templates_added"), 1);
    let template = &s.course.templates[0];
    let master = template.master.as_deref().expect("master");
    assert_eq!(s.course.master(master).expect("design").title, "Two Up");
    assert!(template.pack.starts_with("pack-made-up|template1|"));
    s.undo().expect("undo");
    assert!(s.course.templates.is_empty());
}

#[test]
fn m110_s8_applying_again_adds_no_copy_and_changes_nothing() {
    let mut s = Session::blank("Course");
    apply(&mut s, pack("#7A1F5C"));
    let report = apply(&mut s, pack("#7A1F5C"));
    assert_eq!(report["changed"], false);
    assert_eq!(s.course.templates.len(), 1);
}

#[test]
fn m110_s8_a_template_the_author_edited_stays() {
    let mut s = Session::blank("Course");
    apply(&mut s, pack("#7A1F5C"));
    s.course.templates[0].title = "Mine now".to_owned();
    let mut newer = pack("#7A1F5C");
    newer["course"]["templates"][0]["title"] = json!("Intro 2");
    let report = apply(&mut s, newer);
    assert_eq!(count(&report, "templates_kept_edited"), 1);
    assert_eq!(s.course.templates[0].title, "Mine now");
    assert_eq!(s.course.templates.len(), 1);
}

#[test]
fn m110_s8_recolouring_the_course_does_not_count_as_editing_a_template() {
    let mut s = Session::blank("Course");
    apply(&mut s, pack("#7A1F5C"));
    run(&mut s, "theme.apply", json!({ "accent": "#0B6E4F" }));
    let mut newer = pack("#7A1F5C");
    newer["course"]["templates"][0]["title"] = json!("Intro 2");
    let report = apply(&mut s, newer);
    assert_eq!(count(&report, "templates_updated"), 1);
    assert_eq!(s.course.templates[0].title, "Intro 2");
}

#[test]
fn m110_s8_templates_off_or_designs_off_brings_none() {
    for key in ["templates", "designs"] {
        let mut s = Session::blank("Course");
        let mut params = pack("#7A1F5C");
        params[key] = json!(false);
        let report = apply(&mut s, params);
        assert_eq!(count(&report, "templates_added"), 0, "{key}");
        assert!(s.course.templates.is_empty(), "{key}");
    }
}

#[test]
fn m110_s8_a_template_takes_an_id_the_course_has_not_used() {
    let mut s = Session::blank("Course");
    let mut mine = s.course.scenes[0].slides[0].clone();
    mine.id = "template1".to_owned();
    mine.uid.clear();
    mine.objects.clear();
    s.course.templates.push(mine);
    apply(&mut s, pack("#7A1F5C"));
    assert_eq!(s.course.templates.len(), 2);
    assert_ne!(s.course.templates[1].id, "template1");
}

fn choice(s: &Session) -> crate::PackChoice {
    let mut choice = crate::PackChoice {
        masters: s.course.masters.iter().map(|m| m.id.clone()).collect(),
        templates: s.course.templates.iter().map(|m| m.id.clone()).collect(),
        ..Default::default()
    };
    choice.description.format_version = 1;
    choice.description.id = "made-up-1".to_owned();
    choice.description.name = "Made up".to_owned();
    choice
}

fn errors(built: &crate::BuiltPack) -> Vec<String> {
    coursecraft_format::check_theme_pack(&built.pack)
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .map(|i| format!("{} {}", i.path, i.message))
        .collect()
}

#[test]
fn m110_s8_a_course_without_a_master_still_makes_a_pack_and_is_not_changed() {
    let s = Session::blank("Course");
    let before = s.course.clone();
    let built = crate::build_theme_pack(&s.course, [], &choice(&s)).expect("pack");
    assert_eq!(errors(&built), Vec::<String>::new());
    assert!(built.standard_designs);
    assert_eq!(s.course, before);
}

#[test]
fn m110_s8_what_a_pack_may_not_hold_is_left_out_and_listed() {
    let mut s = Session::blank("Course");
    apply(&mut s, pack("#7A1F5C"));
    let trigger = json!({ "when": { "event": "click", "object": "box" },
        "action": { "action": "open_url", "url": "https://example.com" } });
    let mut value = serde_json::to_value(&s.course).expect("json");
    value["templates"][0]["triggers"] = json!([trigger]);
    value["masters"][1]["objects"] = json!([{ "id": "page",
        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } } }]);
    let course: coursecraft_course::Course = serde_json::from_value(value).expect("course");
    let s = Session::new(course);
    let built =
        crate::build_theme_pack(&s.course, [("extra.png", &b"x"[..])], &choice(&s)).expect("pack");
    assert_eq!(errors(&built), Vec::<String>::new());
    assert!(built.pack.media.is_empty());
    assert!(built.pack.course.templates[0].triggers.is_empty());
    assert!(built.pack.course.masters.iter().all(|m| m.pack.is_empty()));
    let left = format!("{:?}", built.left_out);
    for what in ["TemplateTriggers", "WebObjects", "UnusedFiles(1)"] {
        assert!(left.contains(what), "{what}: {left}");
    }
}

#[test]
fn m110_s8_a_chosen_template_brings_its_design_and_slide_master() {
    let mut s = Session::blank("Course");
    apply(&mut s, pack("#7A1F5C"));
    let mut wanted = choice(&s);
    wanted.masters.clear();
    let built = crate::build_theme_pack(&s.course, [], &wanted).expect("pack");
    assert_eq!(built.pack.course.masters.len(), 2);
    assert_eq!(errors(&built), Vec::<String>::new());
}
