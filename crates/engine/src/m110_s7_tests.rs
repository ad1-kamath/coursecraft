//! M110 s7: applying a theme pack, and slides bringing their layout with them.

use serde_json::{Value, json};

use crate::commands::{pack_preview_plan, pack_work, reset_pack_work};
use crate::{Session, prepare_pack_media};
use coursecraft_course::{Course, ObjectKind, Slide};

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn frame(x: f32, y: f32, w: f32, h: f32) -> Value {
    json!({ "x": x, "y": y, "w": w, "h": h })
}

fn place(id: &str, kind: &str, y: f32) -> Value {
    json!({
        "id": id, "placeholder": kind,
        "kind": { "type": "text", "text": "", "style": { "color": "#000000", "size": 24 } },
        "frame": frame(60.0, y, 800.0, 100.0)
    })
}

fn decoration(id: &str, color: &str) -> Value {
    json!({
        "id": id,
        "kind": { "type": "text", "text": "Deco", "style": { "color": color } },
        "frame": frame(0.0, 0.0, 100.0, 40.0)
    })
}

fn master(id: &str, title: &str) -> Value {
    json!({ "id": id, "title": title })
}

fn layout(id: &str, parent: &str, title: &str, objects: Vec<Value>) -> Value {
    json!({ "id": id, "title": title, "master": parent, "objects": objects })
}

/// A pack with a slide master and the design "Two Up" (a title and a text place).
fn pack(accent: &str, decoration_color: &str) -> Value {
    json!({
        "description": {
            "format_version": 1, "id": "pack-made-up", "name": "Made up",
            "variants": [{ "name": "Night", "colors": {
                "accent": "#FFCC00", "background": "#101010", "text": "#F0F0F0" } }]
        },
        "course": {
            "schema_version": 1, "id": "pack", "title": "Pack", "scenes": [],
            "theme": { "accent": accent },
            "masters": [
                master("master1", "Base"),
                layout("layout1", "master1", "Two Up", vec![
                    place("heading", "title", 400.0),
                    place("body", "text", 520.0),
                    decoration("shape1", decoration_color),
                ]),
            ]
        }
    })
}

fn plain_pack() -> Value {
    pack("#7A1F5C", "#000000")
}

/// A course with its own "Two Up" layout under `master1`, and a filled slide on it.
fn course() -> (Session, String) {
    let mut s = Session::blank("Course");
    let mut course = serde_json::to_value(&s.course).expect("json");
    course["masters"] = json!([
        master("master1", "Mine"),
        layout(
            "layout1",
            "master1",
            "two up ",
            vec![place("t", "title", 20.0), place("b", "text", 140.0)]
        ),
    ]);
    course["scenes"][0]["slides"] = json!([{
        "id": "slide1", "title": "One", "master": "layout1",
        "objects": [
            { "id": "t", "frame": frame(60.0, 20.0, 800.0, 100.0),
              "kind": { "type": "text", "text": "Heading", "style": { "color": "#000000", "size": 24 } } },
            { "id": "b", "frame": frame(60.0, 140.0, 800.0, 100.0),
              "kind": { "type": "text", "text": "Some words", "style": { "color": "#000000", "size": 24 },
                        "runs": [{ "text": "Some " }, { "text": "words", "bold": true }] } },
            { "id": "shape1", "frame": frame(5.0, 5.0, 50.0, 50.0),
              "kind": { "type": "text", "text": "Mine", "style": { "color": "#000000" } } }
        ]
    }]);
    s = Session::new(Course::from_json(&course.to_string()).expect("course"));
    (s, "slide1".to_owned())
}

fn slide<'a>(s: &'a Session, id: &str) -> &'a Slide {
    s.course.play_slide(id).expect("slide")
}

fn master_of<'a>(s: &'a Session, id: &str) -> &'a Slide {
    let id = slide(s, id).master.as_deref().expect("master");
    s.course.master(id).expect("master")
}

/// The author changes a design.
fn edit_design(s: &mut Session, design: &str) {
    run(
        s,
        "object.add",
        json!({ "slide": design, "id": "added", "kind": { "type": "text", "text": "Mine" },
                "frame": frame(1.0, 1.0, 100.0, 40.0) }),
    );
}

fn list(report: &Value, key: &str) -> Vec<Value> {
    report[key].as_array().expect("list").clone()
}

fn apply(s: &mut Session, pack: &Value) -> Value {
    run(s, "theme.apply_pack", pack.clone())
}

#[test]
fn m110_s7_a_slide_moves_to_the_design_of_the_same_name_keeping_its_content() {
    let (mut s, sid) = course();
    let before = s.course.clone();
    let report = apply(&mut s, &plain_pack());
    let design = master_of(&s, &sid);
    assert_eq!(design.title, "Two Up");
    assert!(design.pack.starts_with("pack-made-up|layout1|"));
    let moved = slide(&s, &sid);
    let ids: Vec<&str> = moved.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["t", "b", "shape1"]);
    assert_eq!(moved.objects[0].frame.y, 400.0);
    let ObjectKind::Text { runs, .. } = &moved.objects[1].kind else {
        panic!("text")
    };
    assert_eq!(runs[1].bold, Some(true));
    assert_eq!(list(&report, "slides_moved").len(), 1);
    assert_eq!(s.course.theme.accent.0, "#7A1F5C");
    // The unedited course layout is the author's own, so it stays.
    assert_eq!(list(&report, "designs_removed"), [""; 0]);
    assert_eq!(s.course.first_error(), None);
    s.undo().expect("one step");
    assert_eq!(s.course, before);
}

#[test]
fn m110_s7_pack_ids_never_take_the_course_ids() {
    let (mut s, sid) = course();
    apply(&mut s, &plain_pack());
    let ids: Vec<&str> = s.course.masters.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["master1-2", "layout1-2", "master1", "layout1"]);
    assert_eq!(slide(&s, &sid).master.as_deref(), Some("layout1-2"));
    let design = master_of(&s, &sid);
    // The decoration does not share the id of the slide's own box.
    let deco = design
        .objects
        .iter()
        .find(|o| !o.is_placeholder())
        .expect("deco");
    assert!(deco.id.ends_with("-shape1") && deco.id != "shape1");
}

#[test]
fn m110_s7_applying_again_after_saving_changes_nothing_and_adds_no_undo_step() {
    let (mut s, _) = course();
    apply(&mut s, &plain_pack());
    let text = s.course.to_json().expect("json");
    let mut again = Session::new(Course::from_json(&text).expect("course"));
    let report = apply(&mut again, &plain_pack());
    assert_eq!(report["changed"], json!(false), "{report}");
    assert_eq!(list(&report, "designs_added"), [""; 0]);
    assert!(again.undo().is_err(), "nothing to undo");
    assert_eq!(again.course.to_json().expect("json"), text);
}

#[test]
fn m110_s7_a_newer_pack_updates_an_unedited_design_even_after_a_theme_change() {
    let (mut s, sid) = course();
    apply(&mut s, &plain_pack());
    let design = slide(&s, &sid).master.clone().expect("design");
    run(
        &mut s,
        "theme.apply",
        json!({ "accent": "#004400", "background": "#202020", "text": "#EEEEEE" }),
    );
    let mut newer = plain_pack();
    newer["course"]["masters"][1]["objects"][0]["frame"] = frame(60.0, 300.0, 800.0, 100.0);
    let report = apply(&mut s, &newer);
    assert_eq!(
        list(&report, "designs_updated"),
        [json!(design)],
        "{report}"
    );
    assert_eq!(list(&report, "designs_added"), [""; 0]);
    // The slide follows the place that moved.
    assert_eq!(slide(&s, &sid).objects[0].frame.y, 300.0);
}

#[test]
fn m110_s7_a_design_the_author_edited_is_kept_and_listed() {
    let (mut s, sid) = course();
    apply(&mut s, &plain_pack());
    let design = slide(&s, &sid).master.clone().expect("design");
    edit_design(&mut s, &design);
    let mut newer = plain_pack();
    newer["course"]["masters"][1]["objects"][0]["frame"] = frame(60.0, 300.0, 800.0, 100.0);
    let report = apply(&mut s, &newer);
    assert_eq!(list(&report, "designs_kept_edited"), [json!(design)]);
    assert!(
        s.course
            .master(&design)
            .is_some_and(|m| m.objects.iter().any(|o| o.id == "added"))
    );
    assert_eq!(slide(&s, &sid).objects[0].frame.y, 400.0);
}

#[test]
fn m110_s7_resizing_the_course_does_not_count_as_editing_a_pack_design() {
    let (mut s, sid) = course();
    apply(&mut s, &plain_pack());
    run(
        &mut s,
        "course.set_slide_size",
        json!({ "w": 1920, "h": 1080, "mode": "scale" }),
    );
    let report = apply(&mut s, &plain_pack());
    assert_eq!(list(&report, "designs_kept_edited"), [""; 0], "{report}");
    assert_eq!(slide(&s, &sid).master, Some(master_of(&s, &sid).id.clone()));
}

#[test]
fn m110_s7_a_copied_pack_design_is_the_authors_own() {
    let (mut s, sid) = course();
    apply(&mut s, &plain_pack());
    let design = slide(&s, &sid).master.clone().expect("design");
    let id = run(
        &mut s,
        "master.duplicate_layout",
        json!({ "layout": design }),
    );
    let id = id["id"].as_str().expect("id");
    assert_eq!(s.course.master(id).expect("copy").pack, "");
}

#[test]
fn m110_s7_a_slide_with_no_matching_design_keeps_its_layout_and_is_listed() {
    let (mut s, sid) = course();
    let mut other = plain_pack();
    other["course"]["masters"][1]["title"] = json!("Something else");
    other["course"]["masters"][1]["objects"] = json!([place("heading", "title", 40.0)]);
    let report = apply(&mut s, &other);
    assert_eq!(slide(&s, &sid).master.as_deref(), Some("layout1"));
    let kept = list(&report, "slides_kept");
    assert_eq!(kept[0]["slide"], json!(sid));
    assert!(kept[0]["reason"].as_str().is_some_and(|r| !r.is_empty()));
}

#[test]
fn m110_s7_the_only_design_with_the_same_places_takes_the_slide() {
    let (mut s, sid) = course();
    let mut other = plain_pack();
    other["course"]["masters"][1]["title"] = json!("Another name");
    apply(&mut s, &other);
    assert_eq!(master_of(&s, &sid).title, "Another name");
}

#[test]
fn m110_s7_only_slides_of_the_main_master_take_the_packs_slide_master() {
    let (mut s, sid) = course();
    run(&mut s, "master.add", json!({ "title": "Second" }));
    let second = s.course.masters.last().expect("master").id.clone();
    run(&mut s, "slide.add", json!({ "title": "Main" }));
    run(&mut s, "slide.add", json!({ "title": "Second" }));
    run(&mut s, "slide.add", json!({ "title": "None" }));
    let ids: Vec<String> = s.course.slides().map(|x| x.id.clone()).collect();
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": [ids[1]], "master": "master1" }),
    );
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": [ids[2]], "master": second }),
    );
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": [ids[3]], "master": null }),
    );
    apply(&mut s, &plain_pack());
    assert_eq!(slide(&s, &ids[1]).master.as_deref(), Some("master1-2"));
    assert_eq!(slide(&s, &ids[2]).master, Some(second));
    assert_eq!(slide(&s, &ids[3]).master, None);
    assert_eq!(slide(&s, &sid).id, ids[0]);
}

#[test]
fn m110_s7_bank_slides_and_course_templates_move_too() {
    let (mut s, sid) = course();
    run(
        &mut s,
        "template.save",
        json!({ "slide": sid, "title": "Saved" }),
    );
    let mut value = serde_json::to_value(&s.course).expect("json");
    value["banks"] = json!([{ "id": "bank1", "title": "Bank", "slides": [
        { "id": "q1", "title": "Q", "master": "layout1" }] }]);
    let mut s = Session::new(Course::from_json(&value.to_string()).expect("course"));
    apply(&mut s, &plain_pack());
    assert_eq!(slide(&s, "q1").master.as_deref(), Some("layout1-2"));
    assert_eq!(s.course.templates.len(), 1);
    assert_eq!(s.course.templates[0].master.as_deref(), Some("layout1-2"));
    assert_eq!(s.course.scenes.len(), 1);
}

#[test]
fn m110_s7_another_packs_unused_designs_go_but_edited_and_preserved_ones_stay() {
    let (mut s, sid) = course();
    let mut first = plain_pack();
    first["course"]["masters"]
        .as_array_mut()
        .expect("masters")
        .extend([
            layout(
                "spare",
                "master1",
                "Spare",
                vec![place("heading", "title", 40.0)],
            ),
            layout(
                "mine",
                "master1",
                "Edited",
                vec![place("heading", "title", 40.0)],
            ),
        ]);
    apply(&mut s, &first);
    let edited = s
        .course
        .masters
        .iter()
        .find(|m| m.title == "Edited")
        .expect("design")
        .id
        .clone();
    edit_design(&mut s, &edited);
    let mut second = plain_pack();
    second["description"]["id"] = json!("pack-second");
    let report = apply(&mut s, &second);
    let titles: Vec<&str> = s.course.masters.iter().map(|m| m.title.as_str()).collect();
    assert!(!titles.contains(&"Spare"), "{titles:?}");
    assert!(titles.contains(&"Edited"));
    // Its slide master stays for the design that stays.
    assert_eq!(titles.iter().filter(|t| **t == "Base").count(), 2);
    assert!(master_of(&s, &sid).pack.starts_with("pack-second|"));
    assert_eq!(list(&report, "designs_removed").len(), 2, "{report}");
    assert_eq!(s.course.first_error(), None);
}

#[test]
fn m110_s7_an_unedited_built_in_design_left_unused_is_removed() {
    let mut s = Session::blank("Course");
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:cover-block" }),
    );
    let old = slide(&s, "slide1").master.clone().expect("design");
    // A pack whose design is the same built-in one.
    let (probe, ids) = crate::builtin_design_probe(&Session::blank("Pack").course, None);
    let id = ids
        .iter()
        .find(|(k, _)| *k == "cover-block")
        .expect("design")
        .1
        .clone();
    let design = probe.master(&id).expect("design").clone();
    let parent = probe
        .master(design.master.as_deref().expect("parent"))
        .expect("parent")
        .clone();
    let mut pack = plain_pack();
    pack["course"]["masters"] = serde_json::to_value([parent, design]).expect("json");
    let report = apply(&mut s, &pack);
    let new = slide(&s, "slide1").master.clone().expect("design");
    assert_eq!(new, "design-cover-block-2");
    assert_eq!(list(&report, "designs_removed"), [json!(old)]);
    assert_eq!(s.course.first_error(), None);
}

#[test]
fn m110_s7_a_variant_replaces_the_colours_and_an_unknown_one_changes_nothing() {
    let (mut s, _) = course();
    let mut asked = plain_pack();
    asked["variant"] = json!("Night");
    apply(&mut s, &asked);
    assert_eq!(s.course.theme.background.0, "#101010");
    let (mut s, _) = course();
    let before = s.course.clone();
    asked["variant"] = json!("Dawn");
    assert!(s.execute("theme.apply_pack", &asked).is_err());
    assert_eq!(s.course, before);
}

#[test]
fn m110_s7_without_designs_only_colours_and_fonts_change() {
    let (mut s, sid) = course();
    let mut asked = plain_pack();
    asked["designs"] = json!(false);
    apply(&mut s, &asked);
    assert_eq!(s.course.theme.accent.0, "#7A1F5C");
    assert_eq!(s.course.masters.len(), 2);
    assert_eq!(slide(&s, &sid).master.as_deref(), Some("layout1"));
}

#[test]
fn m110_s7_the_preview_gives_the_same_report_and_changes_nothing() {
    let (mut s, _) = course();
    let before = s.course.clone();
    let preview = run(&mut s, "theme.pack_preview", plain_pack());
    assert_eq!(s.course, before);
    assert!(s.undo().is_err());
    let report = apply(&mut s, &plain_pack());
    assert_eq!(preview, report);
}

#[test]
fn m110_s7_a_pack_for_another_size_is_scaled_to_the_course() {
    let (mut s, sid) = course();
    let mut small = plain_pack();
    small["course"]["slide_size"] = json!({ "w": 640, "h": 360 });
    small["course"]["masters"][1]["objects"][0]["frame"] = frame(10.0, 200.0, 400.0, 50.0);
    apply(&mut s, &small);
    let w = s.course.slide_size.w as f32 / 640.0;
    assert_eq!(slide(&s, &sid).objects[0].frame.w, 400.0 * w);
}

#[test]
fn m110_s7_fonts_are_added_once_and_missing_ones_listed() {
    let (mut s, _) = course();
    let mut asked = plain_pack();
    asked["course"]["fonts"] =
        json!([{ "family": "Made Up Sans", "style": "regular", "src": "fonts/made/up.ttf" }]);
    asked["course"]["theme"]["font"] = json!("Made Up Sans");
    asked["course"]["theme"]["heading_font"] = json!("Not Carried Serif");
    let report = apply(&mut s, &asked);
    assert_eq!(list(&report, "fonts_added"), [json!("Made Up Sans")]);
    assert_eq!(list(&report, "fonts_missing"), [json!("Not Carried Serif")]);
    let report = apply(&mut s, &asked);
    assert_eq!(list(&report, "fonts_added"), [""; 0]);
    assert_eq!(s.course.fonts.len(), 1);
}

#[test]
fn m110_s7_a_clashing_text_style_is_added_under_a_new_id_once() {
    let (mut s, sid) = course();
    run(
        &mut s,
        "text_style.create",
        json!({ "name": "Mine", "style": { "size": 11.0 } }),
    );
    let taken = s.course.text_styles[0].id.clone();
    let mut asked = plain_pack();
    asked["course"]["text_styles"] =
        json!([{ "id": taken, "name": "Theirs", "style": { "size": 30.0 } }]);
    asked["course"]["masters"][1]["objects"][0]["kind"]["text_style"] = json!(taken);
    apply(&mut s, &asked);
    let report = apply(&mut s, &asked);
    assert_eq!(report["changed"], json!(false), "{report}");
    assert_eq!(s.course.text_styles.len(), 2);
    let added = s.course.text_styles[1].id.clone();
    assert_ne!(added, taken);
    let ObjectKind::Text { text_style, .. } = &slide(&s, &sid).objects[0].kind else {
        panic!("text")
    };
    assert_eq!(text_style.as_ref(), Some(&added));
}

#[test]
fn m110_s7_hostile_packs_are_refused_and_change_nothing() {
    let (mut s, _) = course();
    let before = s.course.clone();
    let mut nowhere = plain_pack();
    nowhere["course"]["templates"] = json!([{ "id": "t1", "title": "T", "triggers": [
        { "id": "tr1", "when": { "event": "click", "object": "gone" },
          "do": { "action": "jump_to_slide", "slide": "gone" } }] }]);
    let mut twice = plain_pack();
    twice["course"]["masters"][1]["id"] = json!("master1");
    let mut many = plain_pack();
    many["course"]["masters"] = json!(
        (0..101)
            .map(|n| master(&format!("m{n}"), "M"))
            .collect::<Vec<_>>()
    );
    let mut id = plain_pack();
    id["description"]["id"] = json!("a|b");
    for bad in [
        nowhere,
        twice,
        many,
        id,
        json!({ "description": [], "course": {} }),
    ] {
        assert!(s.execute("theme.apply_pack", &bad).is_err(), "{bad}");
        assert_eq!(s.course, before);
    }
}

#[test]
fn m110_s7_masters_that_name_each_other_are_left_out() {
    let (mut s, _) = course();
    let before = s.course.clone();
    let mut asked = plain_pack();
    asked["course"]["masters"]
        .as_array_mut()
        .expect("masters")
        .extend([
            layout("loop-a", "loop-b", "A", Vec::new()),
            layout("loop-b", "loop-a", "B", Vec::new()),
        ]);
    assert!(s.execute("theme.apply_pack", &asked).is_err());
    assert_eq!(s.course, before);
}

#[test]
fn m110_s7_a_hundred_designs_and_two_thousand_slides_cost_one_match_per_layout() {
    let (s, _) = course();
    let mut value = serde_json::to_value(&s.course).expect("json");
    let one = value["scenes"][0]["slides"][0].clone();
    value["scenes"][0]["slides"] = (0..2000)
        .map(|n| {
            let mut slide = one.clone();
            slide["id"] = json!(format!("s{n}"));
            slide
        })
        .collect();
    let mut s = Session::new(Course::from_json(&value.to_string()).expect("course"));
    let mut asked = plain_pack();
    asked["course"]["masters"]
        .as_array_mut()
        .expect("masters")
        .extend((0..98).map(|n| {
            layout(
                &format!("x{n}"),
                "master1",
                &format!("Extra {n}"),
                Vec::new(),
            )
        }));
    reset_pack_work();
    let report = apply(&mut s, &asked);
    assert_eq!(list(&report, "slides_moved").len(), 2000);
    let work = pack_work();
    assert_eq!(work.layouts_matched, 1);
    assert_eq!(work.fits, 2000);
}

#[test]
fn m110_s7_pack_files_share_equal_content_and_rename_around_other_content() {
    let mut asked = plain_pack();
    asked["course"]["masters"][1]["objects"] = json!([
        { "id": "a", "frame": frame(0.0, 0.0, 10.0, 10.0),
          "kind": { "type": "image", "src": "images/a.png", "alt": "a" } },
        { "id": "b", "frame": frame(0.0, 0.0, 10.0, 10.0),
          "kind": { "type": "image", "src": "images/b.png", "alt": "b" } },
        { "id": "v", "frame": frame(0.0, 0.0, 10.0, 10.0),
          "kind": { "type": "video", "src": "videos/v.mp4", "poster": "images/p.png",
                    "captions": "videos/v.vtt" } },
        { "id": "f", "frame": frame(0.0, 0.0, 10.0, 10.0),
          "kind": { "type": "shape", "shape": "rectangle", "fill": "#000000",
                    "fill_style": { "type": "picture", "src": "images/f.png" } } }
    ]);
    asked["course"]["fonts"] =
        json!([{ "family": "Made Up", "style": "regular", "src": "fonts/made/up.ttf" }]);
    let mut pack = Course::from_json(&asked["course"].to_string()).expect("pack");
    let files = vec![
        ("images/a.png".to_owned(), vec![1]),
        ("images/b.png".to_owned(), vec![2]),
        ("fonts/made/up.ttf".to_owned(), vec![3]),
        ("fonts/made/OFL.txt".to_owned(), vec![4]),
        ("unused.bin".to_owned(), vec![5]),
        ("videos/v.mp4".to_owned(), vec![11]),
        ("videos/v.vtt".to_owned(), vec![12]),
        ("images/p.png".to_owned(), vec![13]),
        ("images/f.png".to_owned(), vec![14]),
    ];
    let mut held: Vec<(String, Vec<u8>)> = vec![
        // The content of `b` under another name, and other content under `a`'s.
        ("images/kept.png".to_owned(), vec![2]),
        ("images/A.png".to_owned(), vec![9]),
        ("fonts/made/OFL.txt".to_owned(), vec![8]),
        ("videos/v.mp4".to_owned(), vec![21]),
        ("videos/v.vtt".to_owned(), vec![22]),
        ("images/p.png".to_owned(), vec![23]),
        ("images/f.png".to_owned(), vec![24]),
    ];
    let media = |held: &Vec<(String, Vec<u8>)>, pack: &mut Course| {
        prepare_pack_media(
            held.iter().map(|(n, b)| (n.as_str(), b.as_slice())),
            pack,
            files.clone(),
        )
        .expect("media")
    };
    let mut first = pack.clone();
    let added = media(&held, &mut first);
    let names: Vec<&str> = added.iter().map(|(n, _)| n.as_str()).collect();
    for name in [
        "fonts/made-2/up.ttf",
        "fonts/made-2/OFL.txt",
        "images/a-2.png",
        "images/p-2.png",
        "images/f-2.png",
        "videos/v-2.mp4",
        "videos/v-2.vtt",
    ] {
        assert!(names.contains(&name), "{name} {names:?}");
    }
    // Everything the pack now names is a file the course has or is given.
    for key in coursecraft_course::theme_pack_media_keys(&first) {
        let found = held.iter().chain(&added).any(|(name, _)| *name == key);
        assert!(found || key.ends_with(".json"), "{key}");
    }
    let text = first.to_json().expect("json");
    assert!(text.contains("images/a-2.png") && text.contains("images/kept.png"));
    assert!(text.contains("fonts/made-2/up.ttf"));
    // The same pack again brings nothing and points at the same files.
    held.extend(added);
    assert!(media(&held, &mut pack).is_empty());
    assert_eq!(pack, first);
}

#[test]
fn m110_s7_references_inside_a_pack_design_follow_the_renamed_objects() {
    let (mut s, sid) = course();
    let mut asked = plain_pack();
    let objects = asked["course"]["masters"][1]["objects"]
        .as_array_mut()
        .expect("objects");
    let mut grouped = decoration("g1", "#000000");
    grouped["group"] = json!("set");
    objects.push(grouped);
    let mut second = decoration("g2", "#000000");
    second["group"] = json!("set");
    objects.push(second);
    objects.push(
        json!({ "id": "box", "frame": frame(0.0, 200.0, 300.0, 100.0),
        "kind": { "type": "scroll_panel", "content_height": 900 } }),
    );
    let mut inside = decoration("inside", "#000000");
    inside["panel"] = json!("box");
    objects.push(inside);
    let mut dragged = decoration("dragged", "#000000");
    dragged["drag"] = json!({ "targets": ["body", "g1"] });
    objects.push(dragged);
    objects.push(
        json!({ "id": "line", "frame": frame(0.0, 0.0, 100.0, 100.0),
        "kind": { "type": "path",
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
            "outline": { "color": "#000000", "width": 2.0 },
            "start_glue": { "object": "heading", "site": 0 },
            "end_glue": { "object": "g1", "site": 0 } } }),
    );
    asked["course"]["masters"][1]["groups"] = json!([{ "id": "set", "name": "Set" }]);
    let before = s.course.validate().len();
    apply(&mut s, &asked);
    assert_eq!(
        s.course.validate().len(),
        before,
        "{:?}",
        s.course.validate()
    );
    let design = master_of(&s, &sid);
    let find = |end: &str| {
        design
            .objects
            .iter()
            .find(|o| o.id.ends_with(end))
            .unwrap_or_else(|| panic!("no {end}"))
    };
    let (panel, g1) = (find("-box").id.clone(), find("-g1").id.clone());
    assert_eq!(find("-inside").panel.as_ref(), Some(&panel));
    assert_eq!(
        find("-dragged").drag.as_ref().expect("drag").targets,
        ["body".to_owned(), g1.clone()]
    );
    let path = serde_json::to_value(&find("-line").kind).expect("json");
    assert_eq!(path["start_glue"]["object"], json!("heading"));
    assert_eq!(path["end_glue"]["object"], json!(g1));
    let report = apply(&mut s, &asked);
    assert_eq!(report["changed"], json!(false), "{report}");
}

#[test]
fn m110_s7_a_question_slide_moves_and_stays_playable() {
    let (mut s, _) = course();
    run(
        &mut s,
        "slide.add_from_layout",
        json!({ "layout": "question" }),
    );
    let qid = s.course.slides().last().expect("slide").id.clone();
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": [qid], "master": "layout1" }),
    );
    let question = slide(&s, &qid).question.clone();
    assert!(question.is_some());
    let errors = |s: &Session| {
        s.course
            .validate()
            .iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Error)
            .count()
    };
    let before = errors(&s);
    let report = apply(&mut s, &plain_pack());
    assert_eq!(errors(&s), before, "{:?}", s.course.validate());
    assert_eq!(
        slide(&s, &qid).question.as_ref().map(|q| &q.choices),
        question.as_ref().map(|q| &q.choices)
    );
    let named = |key: &str| list(&report, key).iter().any(|v| v["slide"] == json!(qid));
    assert!(named("slides_moved") || named("slides_kept"), "{report}");
}

#[test]
fn m110_s7_recolouring_the_course_does_not_count_as_editing_a_pack_design() {
    let (mut s, _) = course();
    apply(&mut s, &pack("#7A1F5C", "#7A1F5C"));
    run(
        &mut s,
        "theme.set_color_slot",
        json!({ "slot": "accent", "color": "#005500" }),
    );
    run(
        &mut s,
        "course.recolor",
        json!({ "from": "#005500", "to": "#550000" }),
    );
    let report = apply(&mut s, &pack("#7A1F5C", "#7A1F5C"));
    assert_eq!(list(&report, "designs_kept_edited"), [""; 0], "{report}");
}

#[test]
fn m110_s7_a_built_in_design_the_author_changed_is_not_removed() {
    let mut s = Session::blank("Course");
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:cover-block" }),
    );
    let old = slide(&s, "slide1").master.clone().expect("design");
    let hidden = s.course.master(&old).expect("design").hide_master_graphics;
    run(
        &mut s,
        "master.update",
        json!({ "master": old, "hide_master_graphics": !hidden }),
    );
    let mut pack = plain_pack();
    pack["course"]["masters"][1]["title"] = json!(s.course.master(&old).expect("design").title);
    pack["course"]["masters"][1]["objects"] =
        serde_json::to_value(&s.course.master(&old).expect("design").objects).expect("json");
    for object in pack["course"]["masters"][1]["objects"]
        .as_array_mut()
        .expect("objects")
    {
        object.as_object_mut().expect("object").remove("panel");
    }
    let report = apply(&mut s, &pack);
    assert!(s.course.master(&old).is_some(), "{report}");
}

#[test]
fn m110_s7_palette_and_player_bar_arrive_when_colours_do_not_change() {
    let (mut s, _) = course();
    let mut asked = plain_pack();
    asked["course"]["theme"] = serde_json::to_value(&s.course.theme).expect("json");
    asked["course"]["theme"]["palette"] =
        json!([{ "id": "p1", "name": "Plum", "color": "#7A1F5C" }]);
    asked["course"]["theme"]["player"] = json!({ "bar": "#101010" });
    apply(&mut s, &asked);
    assert_eq!(s.course.theme.palette.len(), 1);
    assert_ne!(
        s.course.theme.player,
        coursecraft_course::PlayerTheme::default()
    );
}

/// A pack holding the built-in "cover-block" design as a course of `language` draws it.
fn built_in_pack(language: Option<&str>) -> (Value, Slide) {
    let mut from = Session::blank("Pack").course;
    from.language = language.map(str::to_owned);
    let (probe, ids) = crate::builtin_design_probe(&from, None);
    let id = &ids
        .iter()
        .find(|(k, _)| *k == "cover-block")
        .expect("design")
        .1;
    let design = probe.master(id).expect("design").clone();
    let parent = probe
        .master(design.master.as_deref().expect("parent"))
        .expect("parent");
    let mut pack = plain_pack();
    pack["course"]["theme"] = serde_json::to_value(&from.theme).expect("json");
    pack["course"]["masters"] = serde_json::to_value([parent, &design]).expect("json");
    (pack, design)
}

fn frames(slide: &Slide) -> Vec<coursecraft_course::Rect> {
    slide.objects.iter().map(|o| o.frame).collect()
}

#[test]
fn m110_s7_a_built_in_design_from_a_pack_stays_built_in() {
    let mut s = Session::blank("Course");
    let (pack, _) = built_in_pack(None);
    apply(&mut s, &pack);
    let id = s
        .course
        .masters
        .iter()
        .find(|m| m.id.starts_with("design-"))
        .expect("design")
        .id
        .clone();
    run(&mut s, "theme.apply", json!({ "accent": "#004400" }));
    let design = s.course.master(&id).expect("design");
    assert!(!design.pack.is_empty());
    assert!(
        serde_json::to_string(design)
            .expect("json")
            .contains("#004400")
    );
    run(
        &mut s,
        "course.set_slide_size",
        json!({ "w": 1920, "h": 1080, "mode": "scale" }),
    );
    let masters = s.course.masters.len();
    let report = apply(&mut s, &pack);
    assert_eq!(s.course.masters.len(), masters, "{report}");
    assert_eq!(list(&report, "designs_kept_edited"), [""; 0], "{report}");
}

#[test]
fn m110_s7_a_built_in_design_reads_the_courses_way() {
    let mut s = Session::blank("Course");
    s.course.language = Some("ar".to_owned());
    let (pack, left_to_right) = built_in_pack(None);
    let (_, right_to_left) = built_in_pack(Some("ar"));
    assert_ne!(frames(&left_to_right), frames(&right_to_left));
    apply(&mut s, &pack);
    let design = s
        .course
        .masters
        .iter()
        .find(|m| m.id.starts_with("design-"))
        .expect("design");
    assert_eq!(frames(design), frames(&right_to_left));
}

// ---------------------------------------------------------------- slides bring their layout

/// The slide of [`course`] and the masters it uses, as another course is given them.
fn copied() -> (Value, Value) {
    let (s, sid) = course();
    let layouts = serde_json::to_value(s.course.master_chain("layout1")).expect("json");
    (
        serde_json::to_value(slide(&s, &sid)).expect("json"),
        layouts,
    )
}

fn paste(s: &mut Session, slide: &Value, layouts: &Value) -> String {
    let out = run(
        s,
        "slide.paste",
        json!({ "slide": slide, "layouts": layouts }),
    );
    out["id"].as_str().expect("id").to_owned()
}

#[test]
fn m110_s7_a_pasted_slide_brings_its_layout_once() {
    let (copy, layouts) = copied();
    let mut s = Session::blank("Other");
    let first = paste(&mut s, &copy, &layouts);
    let second = paste(&mut s, &copy, &layouts);
    assert_eq!(s.course.masters.len(), 2);
    assert_eq!(slide(&s, &first).master, slide(&s, &second).master);
    assert_eq!(master_of(&s, &first).title, "two up ");
    assert_eq!(s.course.first_error(), None);
}

#[test]
fn m110_s7_another_layout_under_the_same_id_is_not_taken_for_it() {
    let (copy, layouts) = copied();
    let (mut s, _) = course();
    let mut other = layouts.clone();
    other[1]["objects"][0]["frame"] = frame(1.0, 1.0, 50.0, 50.0);
    let id = paste(&mut s, &copy, &other);
    assert_eq!(slide(&s, &id).master.as_deref(), Some("layout1-2"));
    // The unchanged slide master is shared.
    assert_eq!(master_of(&s, &id).master.as_deref(), Some("master1"));
    let same = paste(&mut s, &copy, &layouts);
    assert_eq!(slide(&s, &same).master.as_deref(), Some("layout1"));
}

#[test]
fn m110_s7_a_style_link_never_points_at_another_courses_style() {
    let (copy, mut layouts) = copied();
    layouts[1]["objects"][0]["kind"]["text_style"] = json!("style1");
    let mut s = Session::blank("Other");
    run(
        &mut s,
        "text_style.create",
        json!({ "name": "Unrelated", "style": { "size": 99.0 } }),
    );
    assert_eq!(s.course.text_styles[0].id, "style1");
    let first = paste(&mut s, &copy, &layouts);
    let ObjectKind::Text { text_style, .. } = &master_of(&s, &first).objects[0].kind else {
        panic!("text")
    };
    assert_eq!(text_style, &None);
    paste(&mut s, &copy, &layouts);
    assert_eq!(s.course.masters.len(), 2);
}

#[test]
fn m110_s7_hostile_layout_lists_leave_the_paste_as_before() {
    let (copy, layouts) = copied();
    for list in [
        json!([]),
        // The layout without its slide master, and masters naming each other.
        json!([layouts[1]]),
        json!([
            layout("layout1", "x", "A", Vec::new()),
            layout("x", "layout1", "B", Vec::new())
        ]),
    ] {
        let mut s = Session::blank("Other");
        let id = paste(&mut s, &copy, &list);
        assert_eq!(slide(&s, &id).master, None, "{list}");
        assert!(s.course.masters.is_empty());
    }
    let mut s = Session::blank("Other");
    assert!(
        s.execute("slide.paste", &json!({ "slide": copy, "layouts": 3 }))
            .is_err()
    );
}

fn assert_preview_matches_apply(s: &mut Session, params: &Value, label: &str) -> Value {
    let before = s.course.clone();
    let preview_report = run(s, "theme.pack_preview", params.clone());
    assert_eq!(s.course, before, "{label}: pack_preview mutated course");
    let (planned_course, planned_report) =
        pack_preview_plan(s, params).unwrap_or_else(|e| panic!("{label} preview plan: {e}"));
    assert_eq!(
        preview_report, planned_report,
        "{label}: preview report mismatch"
    );
    let applied_report = apply(s, params);
    assert_eq!(
        preview_report, applied_report,
        "{label}: preview vs apply report diverged"
    );
    assert_eq!(
        planned_course, s.course,
        "{label}: preview vs apply whole course diverged"
    );
    applied_report
}

fn text_color_of(slide: &Slide, obj_id: &str) -> String {
    let obj = slide.objects.iter().find(|o| o.id == obj_id).expect("obj");
    let ObjectKind::Text { style, .. } = &obj.kind else {
        panic!("expected text object {obj_id}")
    };
    style.color.0.clone()
}

#[test]
fn m110_s7_apply_pack_does_not_clobber_contrast_fixes_on_kept_layouts() {
    // Dark course whose slide s1 has an author dark background (#1A1A2E) and white title text.
    let dark_course = json!({
        "schema_version": 1, "id": "p1", "title": "Dark",
        "theme": { "accent": "#4488FF", "background": "#111111", "text": "#FFFFFF" },
        "masters": [
            { "id": "m1", "title": "Master" },
            { "id": "l1", "title": "CustomOnly", "master": "m1", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "", "style": { "color": "#FFFFFF", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "Dark Slide", "master": "l1", "background": "#1A1A2E",
              "objects": [
                { "id": "t1", "place": "title",
                  "kind": { "type": "text", "text": "Hello",
                            "style": { "color": "#FFFFFF", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
              ] }
        ] }]
    });
    let light_pack = json!({
        "description": {
            "format_version": 1, "id": "pack-light", "name": "Light Pack",
            "variants": [{ "name": "Night", "colors": {
                "accent": "#4488FF", "background": "#111111", "text": "#FFFFFF" } }]
        },
        "course": {
            "schema_version": 1, "id": "pack-light", "title": "Light Pack",
            "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
            "scenes": [],
            "masters": [
                { "id": "pm1", "title": "Pack Master" },
                { "id": "pl1", "title": "Other Layout", "master": "pm1", "objects": [
                    { "id": "title", "placeholder": "title",
                      "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 32 } },
                      "frame": frame(60.0, 40.0, 800.0, 60.0) },
                    { "id": "body", "placeholder": "text",
                      "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 18 } },
                      "frame": frame(60.0, 120.0, 800.0, 300.0) }
                ] }
            ]
        }
    });

    // Case 1: designs: false keeps layout l1 and preserves apply_theme's contrast fix (#FFFFFF).
    let mut s = Session::new(Course::from_json(&dark_course.to_string()).expect("course"));
    let mut no_designs = light_pack.clone();
    no_designs["designs"] = json!(false);
    let report = assert_preview_matches_apply(&mut s, &no_designs, "designs:false dark slide");
    assert_eq!(report["contrast_fixes"], json!(1), "{report}");
    assert_eq!(text_color_of(slide(&s, "s1"), "t1"), "#FFFFFF");

    // Case 2: designs: true with unmatched layout also keeps contrast fix & matches preview.
    let mut s = Session::new(Course::from_json(&dark_course.to_string()).expect("course"));
    let report = assert_preview_matches_apply(&mut s, &light_pack, "designs:true unmatched layout");
    assert_eq!(report["contrast_fixes"], json!(1), "{report}");
    assert_eq!(text_color_of(slide(&s, "s1"), "t1"), "#FFFFFF");

    // Case 3: switching Night variant -> default Light variant on a dark-bg slide.
    let mut night = light_pack.clone();
    night["variant"] = json!("Night");
    let _ = assert_preview_matches_apply(&mut s, &night, "night variant");
    let report = assert_preview_matches_apply(&mut s, &light_pack, "night -> light variant");
    assert_eq!(report["contrast_fixes"], json!(1), "{report}");
    assert_eq!(text_color_of(slide(&s, "s1"), "t1"), "#FFFFFF");

    // Case 4: preview == apply across variants, designs on/off, updated pack, and edited design.
    let (mut s, _) = course();
    let _ = assert_preview_matches_apply(&mut s, &plain_pack(), "initial apply");
    let mut night_plain = plain_pack();
    night_plain["variant"] = json!("Night");
    let _ = assert_preview_matches_apply(&mut s, &night_plain, "plain night variant");
    let mut no_designs_plain = plain_pack();
    no_designs_plain["designs"] = json!(false);
    let _ = assert_preview_matches_apply(&mut s, &no_designs_plain, "plain designs:false");

    // Updated pack v2 moving a placeholder and darkening layout background.
    let mut v2 = plain_pack();
    v2["course"]["masters"][1]["background"] = json!("#111111");
    v2["course"]["masters"][1]["objects"][0]["frame"] = frame(80.0, 220.0, 760.0, 90.0);
    let _ = assert_preview_matches_apply(&mut s, &v2, "updated pack v2");

    // Edited design kept as-is in v3.
    let design_id = master_of(&s, "slide1").id.clone();
    edit_design(&mut s, &design_id);
    let mut v3 = v2;
    v3["course"]["masters"][1]["objects"][0]["frame"] = frame(120.0, 300.0, 700.0, 90.0);
    let report = assert_preview_matches_apply(&mut s, &v3, "edited design v3");
    assert_eq!(list(&report, "designs_kept_edited"), [json!(design_id)]);
}

#[test]
fn m110_s7_top_level_master_move_fixes_contrast_and_title_from_slide() {
    let c = json!({
        "schema_version": 1, "id": "p2", "title": "Probe 2",
        "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
        "masters": [
            { "id": "m1", "title": "Main Master", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "Intro", "master": "m1", "title_from_slide": true, "objects": [
                { "id": "t1", "place": "title",
                  "kind": { "type": "text", "text": "Intro",
                            "style": { "color": "#111111", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] }
        ] }]
    });
    let dark_master_pack = json!({
        "description": { "format_version": 1, "id": "pack-dark-master", "name": "Dark Master Pack" },
        "course": {
            "schema_version": 1, "id": "pack-dark-master", "title": "Dark Master Pack",
            "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
            "scenes": [],
            "masters": [
                { "id": "pm1", "title": "Pack Master", "background": "#111111" }
            ]
        }
    });
    let mut s = Session::new(Course::from_json(&c.to_string()).expect("course"));
    let report = assert_preview_matches_apply(&mut s, &dark_master_pack, "top-level dark master");
    let moved = slide(&s, "s1");
    assert_eq!(moved.master.as_deref(), Some("pm1"));
    assert_eq!(moved.title_from_slide, None);
    assert_eq!(moved.objects[0].place, None);
    assert_eq!(text_color_of(moved, "t1"), "#FFFFFF");
    assert_eq!(report["contrast_fixes"], json!(1), "{report}");
    assert_eq!(s.course.first_error(), None);
}

#[test]
fn m110_s7_paste_and_template_strip_dangling_master_triggers_and_links() {
    // Destination course has slide "s1", Number variable "flag" (same name, DIFFERENT type
    // than source master's Bool toggle), and Bool variable "shared" (same name, SAME type
    // by accident).
    let dest = json!({
        "schema_version": 1, "id": "dest", "title": "Dest",
        "variables": [
            { "name": "flag", "value": 42 },
            { "name": "shared", "value": false }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "Dest Intro" }
        ] }]
    });
    let source_layouts = json!([
        {
            "id": "m1", "title": "Source Master",
            "objects": [
                { "id": "help_btn", "kind": { "type": "button", "label": "Help" },
                  "frame": frame(10.0, 10.0, 80.0, 36.0) },
                { "id": "local_btn", "kind": { "type": "button", "label": "Next" },
                  "frame": frame(100.0, 10.0, 80.0, 36.0) },
                { "id": "nav", "kind": { "type": "text", "text": "Menu / Home", "runs": [
                    { "text": "Menu", "link": { "type": "slide", "slide": "source_menu" } },
                    { "text": " / " },
                    { "text": "Home", "link": { "type": "slide", "slide": "s1" } }
                ] }, "frame": frame(200.0, 10.0, 140.0, 36.0) }
            ],
            "triggers": [
                // Missing slide lightbox
                { "when": { "event": "click", "object": "help_btn" },
                  "action": { "action": "lightbox_slide", "slide": "source_help_slide" } },
                // Accidental slide-id collision with dest's "s1"
                { "when": { "event": "click", "object": "help_btn" },
                  "action": { "action": "lightbox_slide", "slide": "s1" } },
                // Missing variable
                { "when": { "event": "click", "object": "help_btn" },
                  "action": { "action": "set_variable", "variable": "src_var", "op": "toggle" } },
                // Same variable id with ANOTHER type (dest "flag" is Number, toggle needs Bool)
                { "when": { "event": "click", "object": "help_btn" },
                  "action": { "action": "set_variable", "variable": "flag", "op": "toggle" } },
                // Same variable id with SAME type by accident (must not silently retarget)
                { "when": { "event": "click", "object": "help_btn" },
                  "action": { "action": "set_variable", "variable": "shared", "op": "toggle" } },
                // Condition comparing wrong-type variable on an otherwise valid action
                { "when": { "event": "click", "object": "local_btn" },
                  "action": { "action": "jump_to_slide", "target": "next" },
                  "condition": { "compare": { "variable": "flag", "op": "eq", "value": true } } },
                // Self-contained master trigger: must be kept!
                { "when": { "event": "click", "object": "local_btn" },
                  "action": { "action": "jump_to_slide", "target": "next" } }
            ]
        },
        { "id": "l1", "title": "Source Layout", "master": "m1" }
    ]);
    // Pasted slide itself keeps its present rules (its own trigger targeting dest's "shared" stays).
    let source_slide = json!({
        "id": "src_s1", "title": "Template Slide", "master": "l1",
        "objects": [
            { "id": "own_btn", "kind": { "type": "button", "label": "Go" },
              "frame": frame(40.0, 120.0, 100.0, 40.0) }
        ],
        "triggers": [
            { "when": { "event": "click", "object": "own_btn" },
              "action": { "action": "set_variable", "variable": "shared", "op": "toggle" } }
        ]
    });

    let mut s = Session::new(Course::from_json(&dest.to_string()).expect("course"));
    let first = paste(&mut s, &source_slide, &source_layouts);
    assert_eq!(s.course.first_error(), None);
    let brought_layout = master_of(&s, &first);
    let brought_parent = s
        .course
        .master(brought_layout.master.as_deref().expect("parent"))
        .expect("parent");
    // Only the self-contained master trigger survived.
    assert_eq!(
        brought_parent.triggers.len(),
        1,
        "{:?}",
        brought_parent.triggers
    );
    // Both Slide links on the master (missing and accidental-id) were cleared.
    let ObjectKind::Text { runs, .. } = &brought_parent.objects[2].kind else {
        panic!("nav text");
    };
    assert!(runs.iter().all(|r| r.link.is_none()), "{runs:?}");
    // Pasted slide itself kept its own valid trigger.
    assert_eq!(slide(&s, &first).triggers.len(), 1);

    // Pasting a second time reuses the sanitized layout without duplicating masters.
    let masters_after_first = s.course.masters.len();
    let second = paste(&mut s, &source_slide, &source_layouts);
    assert_eq!(s.course.masters.len(), masters_after_first);
    assert_eq!(slide(&s, &first).master, slide(&s, &second).master);
    assert_eq!(s.course.first_error(), None);
}

#[test]
fn m110_s7_updating_a_pack_refits_and_contrast_fixes_existing_slides() {
    let base_course = json!({
        "schema_version": 1, "id": "p5", "title": "Probe 5",
        "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
        "masters": [
            { "id": "m1", "title": "M" },
            { "id": "l1", "title": "Title", "master": "m1", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "Follower", "master": "l1", "objects": [
                { "id": "t1", "place": "title",
                  "kind": { "type": "text", "text": "Follows layout",
                            "style": { "color": "#111111", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] },
            { "id": "s2", "title": "Author Edited", "master": "l1", "objects": [
                { "id": "t2", "place": "title",
                  "kind": { "type": "text", "text": "Moved by hand",
                            "style": { "color": "#111111", "size": 32 } },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) },
                { "id": "note",
                  "kind": { "type": "text", "text": "Unplaced theme note",
                            "style": { "color": "#111111", "size": 18 } },
                  "frame": frame(60.0, 320.0, 500.0, 40.0) }
            ] },
            { "id": "s3", "title": "On Main Master", "master": "m1", "title_from_slide": true,
              "objects": [
                { "id": "t3",
                  "kind": { "type": "text", "text": "Main text",
                            "style": { "color": "#111111", "size": 24 } },
                  "frame": frame(60.0, 40.0, 500.0, 50.0) }
              ] }
        ] }]
    });
    let v1 = json!({
        "description": { "format_version": 1, "id": "pack-upd", "name": "Updatable" },
        "course": {
            "schema_version": 1, "id": "pack-upd", "title": "Updatable",
            "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
            "scenes": [],
            "masters": [
                { "id": "pm1", "title": "Master", "objects": [
                    { "id": "m_title", "placeholder": "title",
                      "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 28 } },
                      "frame": frame(60.0, 40.0, 800.0, 60.0) }
                ] },
                { "id": "pl1", "title": "Title", "master": "pm1", "objects": [
                    { "id": "ph_a", "placeholder": "title",
                      "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 32 } },
                      "frame": frame(60.0, 40.0, 800.0, 60.0) }
                ] }
            ]
        }
    });
    let v2 = json!({
        "description": { "format_version": 1, "id": "pack-upd", "name": "Updatable" },
        "course": {
            "schema_version": 1, "id": "pack-upd", "title": "Updatable",
            "theme": { "accent": "#0055AA", "background": "#FFFFFF", "text": "#111111" },
            "scenes": [],
            "masters": [
                { "id": "pm1", "title": "Master", "background": "#111111" },
                { "id": "pl1", "title": "Title", "master": "pm1", "background": "#111111",
                  "objects": [
                    { "id": "ph_b", "placeholder": "title",
                      "kind": { "type": "text", "text": "", "style": { "color": "#FFFFFF", "size": 36 } },
                      "frame": frame(100.0, 200.0, 700.0, 80.0) }
                  ] }
            ]
        }
    });

    let mut s = Session::new(Course::from_json(&base_course.to_string()).expect("course"));
    apply(&mut s, &v1);
    // Author moves and restyles t2 on s2 by hand before v2 arrives.
    run(
        &mut s,
        "object.set_frame",
        json!({ "slide": "s2", "object": "t2", "frame": frame(20.0, 15.0, 500.0, 50.0) }),
    );
    if let Some(sl) = s.course.play_slide_mut("s2")
        && let ObjectKind::Text { style, .. } = &mut sl.objects[0].kind
    {
        style.size = 48.0;
        style.color = coursecraft_course::Color("#FFAA00".to_owned());
    }
    // Also mark s3's place/hidden_placeholders stale for top-level master update test.
    if let Some(sl) = s.course.play_slide_mut("s3") {
        sl.hidden_placeholders.push("m_title".to_owned());
        sl.title_from_slide = Some(true);
    }

    let report = assert_preview_matches_apply(&mut s, &v2, "update pack v1 -> v2");
    assert_eq!(
        list(&report, "designs_updated"),
        [json!("pm1"), json!("pl1")]
    );

    // s1 followed ph_a -> moves to ph_b's frame, style, and new place id.
    assert_text_box(
        slide(&s, "s1"),
        0,
        Some("ph_b"),
        (100.0, 200.0, 700.0, 80.0),
        ("#FFFFFF", 36.0),
    );

    // s2's t2 was moved & restyled by hand -> keeps its custom frame, size, and color,
    // while re-linking place from stale ph_a to ph_b; unplaced theme text "note" is fixed.
    assert_text_box(
        slide(&s, "s2"),
        0,
        Some("ph_b"),
        (20.0, 15.0, 500.0, 50.0),
        ("#FFAA00", 48.0),
    );
    assert_eq!(text_color_of(slide(&s, "s2"), "note"), "#FFFFFF");

    // s3 on updated top-level master pm1 gets contrast-fixed and clears stale hidden/title.
    let s3 = slide(&s, "s3");
    assert_eq!(text_color_of(s3, "t3"), "#FFFFFF");
    assert!(s3.hidden_placeholders.is_empty());
    assert_eq!(s3.title_from_slide, None);

    // v3 moves ph_b keeping the SAME id: s1 moves, s2 keeps its author-moved frame.
    let mut v3 = v2;
    v3["course"]["masters"][1]["objects"][0]["frame"] = frame(140.0, 260.0, 640.0, 90.0);
    assert_preview_matches_apply(&mut s, &v3, "update pack v2 -> v3 same ph id");
    assert_eq!(slide(&s, "s1").objects[0].frame.x, 140.0);
    assert_eq!(slide(&s, "s1").objects[0].frame.y, 260.0);
    assert_eq!(slide(&s, "s2").objects[0].frame.x, 20.0);
    assert_eq!(slide(&s, "s2").objects[0].frame.y, 15.0);
    assert_eq!(s.course.first_error(), None);
}

fn assert_text_box(
    slide: &Slide,
    idx: usize,
    place: Option<&str>,
    rect: (f32, f32, f32, f32),
    look: (&str, f32),
) {
    let obj = &slide.objects[idx];
    assert_eq!(obj.place.as_deref(), place);
    assert_eq!((obj.frame.x, obj.frame.y, obj.frame.w, obj.frame.h), rect);
    let ObjectKind::Text { style, .. } = &obj.kind else {
        panic!("text")
    };
    assert_eq!((style.color.0.as_str(), style.size), look);
}

#[test]
fn m110_s7_prefix_objects_prefixes_groups_and_avoids_id_collisions() {
    let base_course = json!({
        "schema_version": 1, "id": "p6", "title": "Probe 6",
        "masters": [
            { "id": "m1", "title": "M" },
            { "id": "l1", "title": "Title", "master": "m1", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "" },
                  "frame": frame(60.0, 40.0, 800.0, 60.0) }
            ] }
        ],
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "Slide 1", "master": "l1", "objects": [
                { "id": "set", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                  "frame": frame(10.0, 10.0, 50.0, 50.0) }
            ] }
        ] }]
    });
    let tag: String = coursecraft_course::stable_uid(&[b"pack", b"pack-grp"])
        .chars()
        .take(8)
        .collect();
    let colliding_placeholder = format!("p{tag}-b1");
    let grp_pack = json!({
        "description": { "format_version": 1, "id": "pack-grp", "name": "Group Pack" },
        "course": {
            "schema_version": 1, "id": "pack-grp", "title": "Group Pack", "scenes": [],
            "masters": [
                { "id": "pm1", "title": "M" },
                { "id": "pl1", "title": "Title", "master": "pm1",
                  "groups": [{ "id": "set", "name": "Badge", "interactive": true }],
                  "objects": [
                    { "id": colliding_placeholder, "placeholder": "title",
                      "kind": { "type": "text", "text": "" },
                      "frame": frame(60.0, 40.0, 800.0, 60.0) },
                    { "id": "b1", "group": "set",
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#123456" },
                      "frame": frame(0.0, 0.0, 20.0, 20.0) },
                    { "id": "b2", "group": "set",
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#654321" },
                      "frame": frame(20.0, 0.0, 20.0, 20.0) }
                  ] }
            ]
        }
    });

    let mut s = Session::new(Course::from_json(&base_course.to_string()).expect("course"));
    assert_preview_matches_apply(&mut s, &grp_pack, "prefix groups and collision avoidance");
    assert_eq!(s.course.first_error(), None);
    let design = master_of(&s, "s1");
    // Group id was prefixed and no longer collides with slide object "set".
    assert_eq!(design.groups.len(), 1);
    let group_id = &design.groups[0].id;
    assert_ne!(group_id, "set");
    assert!(group_id.starts_with(&format!("p{tag}-set")), "{group_id}");
    // Group members point at the prefixed group id.
    let members: Vec<&str> = design
        .objects
        .iter()
        .filter(|o| o.group.as_deref() == Some(group_id.as_str()))
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(members.len(), 2);
    // Placeholder kept its id, and decoration "b1" suffixed around the collision.
    assert_eq!(design.objects[0].id, colliding_placeholder);
    assert_eq!(design.objects[1].id, format!("{colliding_placeholder}-2"));
}
