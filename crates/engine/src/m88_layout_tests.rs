//! M88 T1: slide layouts inside masters: the engine commands.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::Session;
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn id_of(v: &Json) -> String {
    v["id"].as_str().expect("id").to_owned()
}

/// A session with master `parent`, and a layout under it.
fn setup() -> (Session, String, String) {
    let mut s = Session::blank("M88 layouts");
    let parent = id_of(&ok(&mut s, "master.add", json!({ "title": "Parent" })));
    let layout = id_of(&ok(
        &mut s,
        "master.add_layout",
        json!({ "master": parent, "title": "Title only" }),
    ));
    (s, parent, layout)
}

fn add_text(s: &mut Session, master: &str, id: &str, x: u32) {
    ok(
        s,
        "object.add",
        json!({ "slide": master, "id": id,
            "kind": { "type": "text", "text": id },
            "frame": { "x": x, "y": 10, "w": 100, "h": 40 } }),
    );
}

#[test]
fn add_layout_links_to_the_parent_inherits_nothing_and_undoes() {
    let mut s = Session::blank("M88");
    let parent = id_of(&ok(&mut s, "master.add", json!({})));
    add_text(&mut s, &parent, "title_p", 0);
    let before = s.course.clone();
    let layout = id_of(&ok(
        &mut s,
        "master.add_layout",
        json!({ "master": parent, "title": "Two columns" }),
    ));
    let l = s.course.master(&layout).expect("layout");
    assert_eq!(l.master.as_deref(), Some(parent.as_str()));
    assert_eq!(l.title, "Two columns");
    assert!(l.objects.is_empty() && l.triggers.is_empty());
    assert!(s.course.is_layout(&layout));
    // Layouts sit right after their parent.
    let order: Vec<&str> = s.course.masters.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(order, [parent.as_str(), layout.as_str()]);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn add_layout_takes_a_chosen_id_and_default_titles() {
    let (mut s, parent, _) = setup();
    let second = ok(
        &mut s,
        "master.add_layout",
        json!({ "master": parent, "id": "my_layout" }),
    );
    assert_eq!(second["id"], json!("my_layout"));
    assert_eq!(s.course.master("my_layout").expect("m").title, "Layout 2");
    assert!(
        s.execute(
            "master.add_layout",
            &json!({ "master": parent, "id": "my_layout" })
        )
        .is_err(),
        "id already taken"
    );
    assert!(
        s.execute(
            "master.add_layout",
            &json!({ "master": parent, "id": "bad id!" })
        )
        .is_err()
    );
}

#[test]
fn add_layout_refuses_a_missing_parent_and_a_layout_as_parent() {
    let (mut s, _, layout) = setup();
    assert!(
        s.execute("master.add_layout", &json!({ "master": "nope" }))
            .is_err()
    );
    assert!(
        s.execute("master.add_layout", &json!({ "master": layout }))
            .is_err(),
        "one level only"
    );
}

#[test]
fn slides_can_use_a_layout() {
    let (mut s, parent, layout) = setup();
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": layout }),
    );
    assert_eq!(
        s.course.scenes[0].slides[0].master.as_deref(),
        Some(layout.as_str())
    );
    let chain: Vec<&str> = s
        .course
        .master_chain(&layout)
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(chain, [parent.as_str(), layout.as_str()]);
    assert!(
        s.course
            .validate()
            .iter()
            .all(|i| i.path != "/scenes/0/slides/0/master")
    );
}

#[test]
fn deleting_a_master_deletes_its_layouts_and_undo_restores_everything() {
    let (mut s, parent, layout) = setup();
    let other = id_of(&ok(&mut s, "master.add", json!({ "title": "Other" })));
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": layout }),
    );
    let before = s.course.clone();
    ok(&mut s, "master.delete", json!({ "master": parent }));
    let left: Vec<&str> = s.course.masters.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(left, [other.as_str()]);
    assert_eq!(s.course.scenes[0].slides[0].master, None);
    assert!(!s.course.scenes[0].slides[0].hide_master_graphics);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    assert_eq!(
        s.course.scenes[0].slides[0].master.as_deref(),
        Some(layout.as_str())
    );
}

#[test]
fn deleting_one_layout_keeps_the_parent_and_unlinks_its_slides() {
    let (mut s, parent, layout) = setup();
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": layout }),
    );
    ok(&mut s, "master.delete", json!({ "master": layout }));
    assert!(s.course.master(&parent).is_some());
    assert!(s.course.master(&layout).is_none());
    assert_eq!(s.course.scenes[0].slides[0].master, None);
}

#[test]
fn duplicate_layout_copies_objects_under_the_same_parent() {
    let (mut s, parent, layout) = setup();
    add_text(&mut s, &layout, "headline", 20);
    let before = s.course.clone();
    let copy = id_of(&ok(
        &mut s,
        "master.duplicate_layout",
        json!({ "layout": layout }),
    ));
    assert_ne!(copy, layout);
    let c = s.course.master(&copy).expect("copy");
    assert_eq!(c.master.as_deref(), Some(parent.as_str()));
    assert_eq!(c.title, "Title only copy");
    assert_eq!(c.objects.len(), 1);
    assert!(s.course.is_layout(&copy));
    // The copy sits right after the original.
    let order: Vec<&str> = s.course.masters.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(order, [parent.as_str(), layout.as_str(), copy.as_str()]);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    // A plain master is not a layout.
    assert!(
        s.execute("master.duplicate_layout", &json!({ "layout": parent }))
            .is_err()
    );
}

#[test]
fn update_sets_the_layout_hide_flag_only_on_layouts() {
    let (mut s, parent, layout) = setup();
    let out = ok(
        &mut s,
        "master.update",
        json!({ "master": layout, "hide_master_graphics": true }),
    );
    assert_eq!(out["hide_master_graphics"], json!(true));
    assert!(s.course.master(&layout).expect("l").hide_master_graphics);
    assert!(
        s.execute(
            "master.update",
            &json!({ "master": parent, "hide_master_graphics": true })
        )
        .is_err()
    );
    // `preserve` stays required on its own.
    assert!(
        s.execute("master.update", &json!({ "master": layout }))
            .is_err()
    );
    ok(&mut s, "edit.undo", json!({}));
    assert!(!s.course.master(&layout).expect("l").hide_master_graphics);
}

#[test]
fn placeholders_fill_from_the_layout_then_the_parent_and_reset_through_the_chain() {
    let (mut s, parent, layout) = setup();
    ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": parent, "kind": "text", "id": "from_parent",
            "frame": { "x": 10, "y": 10, "w": 300, "h": 50 } }),
    );
    ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": layout, "kind": "text", "id": "from_layout",
            "frame": { "x": 50, "y": 200, "w": 400, "h": 60 } }),
    );
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": layout }),
    );
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "from_layout" }),
    );
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "from_parent" }),
    );
    let slide = &s.course.scenes[0].slides[0];
    assert_eq!(slide.object("from_layout").expect("l").0.frame.x, 50.0);
    assert_eq!(slide.object("from_parent").expect("p").0.frame.x, 10.0);
    // Move both, then reset against the layout first, then the parent.
    for id in ["from_layout", "from_parent"] {
        ok(
            &mut s,
            "object.set_frame",
            json!({ "slide": "slide1", "object": id,
                "frame": { "x": 700, "y": 400, "w": 100, "h": 40 } }),
        );
    }
    let out = ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    assert_eq!(out["reset"], json!(2));
    let slide = &s.course.scenes[0].slides[0];
    assert_eq!(slide.object("from_layout").expect("l").0.frame.x, 50.0);
    assert_eq!(slide.object("from_parent").expect("p").0.frame.x, 10.0);
}

#[test]
fn new_placeholder_ids_avoid_the_parent_and_layout_ids() {
    let (mut s, parent, layout) = setup();
    let a = id_of(&ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": parent, "kind": "text" }),
    ));
    let b = id_of(&ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": layout, "kind": "text" }),
    ));
    assert_ne!(a, b);
}

#[test]
fn add_with_layout_uses_the_layout_and_fills_its_title_in_one_undo_step() {
    let (mut s, parent, layout) = setup();
    // The parent has a title placeholder; the layout has none: the chain's title is filled.
    ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": parent, "enabled": true }),
    );
    let before = s.course.clone();
    let id = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": layout }),
    ));
    let slide = s.course.slide(&id).expect("slide");
    assert_eq!(slide.master.as_deref(), Some(layout.as_str()));
    assert_eq!(
        slide.objects.len(),
        1,
        "the title placeholder is filled with the slide title"
    );
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn add_with_layout_prefers_the_layout_title_and_works_with_a_plain_master() {
    let (mut s, parent, layout) = setup();
    ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": layout, "enabled": true }),
    );
    let id = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": layout }),
    ));
    let own = s.course.master(&layout).expect("layout").objects[0]
        .id
        .clone();
    assert!(s.course.slide(&id).expect("s").object(&own).is_some());
    // A master without any placeholder: just a slide that names it.
    let plain = id_of(&ok(&mut s, "master.add", json!({ "title": "Plain" })));
    let id = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": plain, "after": id }),
    ));
    let slide = s.course.slide(&id).expect("slide");
    assert_eq!(slide.master.as_deref(), Some(plain.as_str()));
    assert!(slide.objects.is_empty());
    let _ = parent;
}

#[test]
fn add_with_layout_refuses_an_unknown_layout() {
    let (mut s, _, _) = setup();
    assert!(
        s.execute("slide.add_with_layout", &json!({ "layout": "nope" }))
            .is_err()
    );
}

#[test]
fn add_with_layout_does_not_fill_a_title_the_layout_hides() {
    let (mut s, parent, layout) = setup();
    ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": parent, "enabled": true }),
    );
    ok(
        &mut s,
        "master.update",
        json!({ "master": layout, "hide_master_graphics": true }),
    );
    let id = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": layout }),
    ));
    assert!(s.course.slide(&id).expect("slide").objects.is_empty());
}

#[test]
fn fixa_duplicate_layout_and_slide_avoid_the_parent_master_ids() {
    let (mut s, parent, layout) = setup();
    add_text(&mut s, &parent, "text1", 0);
    add_text(&mut s, &layout, "text2", 0);
    let copy = id_of(&ok(
        &mut s,
        "master.duplicate_layout",
        json!({ "layout": layout }),
    ));
    let c = s.course.master(&copy).expect("copy");
    assert!(c.objects.iter().all(|o| o.id != "text1"), "{:?}", c.objects);
    let clashes = |s: &Session| {
        s.course
            .validate()
            .into_iter()
            .filter(|i| i.message.contains("both have"))
            .collect::<Vec<_>>()
    };
    assert!(clashes(&s).is_empty(), "{:?}", clashes(&s));

    // A slide on the layout, duplicated, also avoids the chain's ids.
    let slide = id_of(&ok(&mut s, "slide.add", json!({})));
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [slide], "master": layout }),
    );
    add_text(&mut s, &slide, "text3", 0);
    let dup = id_of(&ok(&mut s, "slide.duplicate", json!({ "slide": slide })));
    let d = s.course.slide(&dup).expect("dup");
    assert!(
        d.objects.iter().all(|o| o.id != "text1" && o.id != "text2"),
        "{:?}",
        d.objects
    );
    let clashes = |s: &Session| {
        s.course
            .validate()
            .into_iter()
            .filter(|i| i.message.contains("both have"))
            .collect::<Vec<_>>()
    };
    assert!(clashes(&s).is_empty(), "{:?}", clashes(&s));
}

#[test]
fn fixa_add_with_layout_after_a_slide_on_a_master_with_a_late_video_cue() {
    let mut s = Session::blank("M88");
    let video_master = id_of(&ok(&mut s, "master.add", json!({ "title": "Video" })));
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": video_master, "ms": 20000 }),
    );
    let video = id_of(&ok(
        &mut s,
        "object.add",
        json!({ "slide": video_master, "kind": { "type": "video", "src": "clip.mp4" },
            "frame": { "x": 0, "y": 0, "w": 160, "h": 90 } }),
    ));
    ok(
        &mut s,
        "video.add_cue",
        json!({ "slide": video_master, "object": video, "at_ms": 8000, "name": "C" }),
    );
    let clean = id_of(&ok(&mut s, "master.add", json!({ "title": "Clean" })));
    let first = s.course.slides().next().expect("slide").id.clone();
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": first, "ms": 10000 }),
    );
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [first], "master": video_master }),
    );
    let new = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": clean, "after": first }),
    ));
    assert_eq!(
        s.course.slide(&new).expect("new").master.as_deref(),
        Some(clean.as_str())
    );
}

fn push_object(s: &mut Session, master: &str, v: Json) {
    let object: coursecraft_course::Object = serde_json::from_value(v).expect("object");
    s.course
        .masters
        .iter_mut()
        .find(|m| m.id == master)
        .expect("master")
        .objects
        .push(object);
}

fn placeholder_json(id: &str) -> Json {
    json!({ "id": id, "placeholder": "text",
        "kind": { "type": "text", "text": "" },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } })
}

fn slide_on(s: &mut Session, layout: &str) -> String {
    let slide = id_of(&ok(s, "slide.add", json!({})));
    ok(
        s,
        "slide.set_master",
        json!({ "slides": [slide], "master": layout }),
    );
    slide
}

#[test]
fn fixa_fill_and_reset_ignore_a_parent_hidden_by_its_layout() {
    let (mut s, parent, layout) = setup();
    push_object(&mut s, &parent, placeholder_json("hidden_ph"));
    s.course
        .masters
        .iter_mut()
        .find(|m| m.id == layout)
        .expect("layout")
        .hide_master_graphics = true;
    let slide = slide_on(&mut s, &layout);
    assert!(
        s.execute(
            "slide.fill_placeholder",
            &json!({ "slide": slide, "placeholder": "hidden_ph" })
        )
        .is_err(),
        "the hidden parent's placeholder is not offered"
    );
    // Reset does not touch a slide object that only matches the hidden parent's object.
    push_object(
        &mut s,
        &parent,
        json!({ "id": "bar", "kind": { "type": "text", "text": "Parent" },
            "frame": { "x": 0, "y": 100, "w": 100, "h": 40 } }),
    );
    add_text(&mut s, &slide, "bar", 50);
    let before = s.course.slide(&slide).expect("slide").objects.clone();
    let out = ok(&mut s, "slide.reset_to_master", json!({ "slide": slide }));
    assert_eq!(out["reset"], json!(0));
    assert_eq!(s.course.slide(&slide).expect("slide").objects, before);
}

#[test]
fn fixa_a_layout_object_sharing_a_parent_placeholder_id_does_not_block_filling_it() {
    let (mut s, parent, layout) = setup();
    push_object(&mut s, &parent, placeholder_json("p"));
    push_object(
        &mut s,
        &layout,
        json!({ "id": "p", "kind": { "type": "text", "text": "Layout" },
            "frame": { "x": 0, "y": 200, "w": 100, "h": 40 } }),
    );
    let slide = slide_on(&mut s, &layout);
    let shown: Vec<String> = s
        .course
        .slide_placeholders(s.course.slide(&slide).expect("slide"))
        .iter()
        .map(|o| o.id.clone())
        .collect();
    assert_eq!(shown, ["p"], "the canvas offers the parent's placeholder");
    ok(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": slide, "placeholder": "p" }),
    );
}

#[test]
fn m90b_4_new_course_has_default_master_and_nine_standard_layouts() {
    use coursecraft_course::PlaceholderKind;

    let s = Session::new_course("Demo");
    let c = &s.course;
    let tops: Vec<_> = c.masters.iter().filter(|m| m.master.is_none()).collect();
    assert_eq!(tops.len(), 1);
    let master = tops[0];
    assert_eq!(master.id, "master1");
    assert_eq!(master.title, "Master 1");

    let layouts: Vec<_> = c.layouts_of(&master.id).collect();
    let expected_names = [
        "Title Slide",
        "Title and Content",
        "Section Header",
        "Two Content",
        "Comparison",
        "Title Only",
        "Blank",
        "Content with Caption",
        "Picture with Caption",
    ];
    let names: Vec<&str> = layouts.iter().map(|l| l.title.as_str()).collect();
    assert_eq!(names, expected_names);

    let slide1 = &c.scenes[0].slides[0];
    assert_eq!(slide1.master.as_deref(), Some(layouts[0].id.as_str()));

    let sw = c.slide_size.w as f32;
    let sh = c.slide_size.h as f32;
    for layout in &layouts {
        for obj in &layout.objects {
            assert!(
                obj.placeholder.is_some(),
                "layout {:?} object {:?} should be a placeholder",
                layout.title,
                obj.id
            );
            assert!(obj.frame.x >= 0.0 && obj.frame.y >= 0.0);
            assert!(obj.frame.x + obj.frame.w <= sw + 0.01);
            assert!(obj.frame.y + obj.frame.h <= sh + 0.01);
            match obj.placeholder {
                Some(PlaceholderKind::Title | PlaceholderKind::Text | PlaceholderKind::Content) => {
                    assert!(matches!(
                        obj.kind,
                        coursecraft_course::ObjectKind::Text { .. }
                    ));
                }
                Some(PlaceholderKind::Picture) => {
                    assert!(matches!(
                        obj.kind,
                        coursecraft_course::ObjectKind::Image { .. }
                    ));
                }
                _ => {}
            }
        }
    }
    assert!(layouts[6].objects.is_empty(), "Blank layout has no objects");

    let report = c.validate();
    assert!(
        !report
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error),
        "new_course should validate cleanly: {report:?}"
    );
}

#[test]
fn m90b_4_new_course_with_size_scales_standard_layouts() {
    use coursecraft_course::Size;

    let wide = Session::new_course_with_size("Wide", Size { w: 1280, h: 720 });
    let square = Session::new_course_with_size("Square", Size { w: 1080, h: 1080 });
    let wide_title_slide = wide
        .course
        .layouts_of("master1")
        .next()
        .expect("title slide");
    let sq_title_slide = square
        .course
        .layouts_of("master1")
        .next()
        .expect("title slide");

    let wide_title = &wide_title_slide.objects[0];
    let sq_title = &sq_title_slide.objects[0];
    assert!((wide_title.frame.w - 1280.0 * 0.84).abs() < 1.0);
    assert!((sq_title.frame.w - 1080.0 * 0.84).abs() < 1.0);
    assert!((wide_title.frame.h - 720.0 * 0.22).abs() < 1.0);
    assert!((sq_title.frame.h - 1080.0 * 0.22).abs() < 1.0);
}

#[test]
fn m90b_4_add_standard_layouts_adds_nine_layouts_in_one_undo_step() {
    let mut s = Session::blank("M90b");
    let master = id_of(&ok(&mut s, "master.add", json!({ "title": "Main" })));
    let before = s.course.clone();

    let out = ok(
        &mut s,
        "master.add_standard_layouts",
        json!({ "master": master }),
    );
    let ids = out["ids"].as_array().expect("ids array");
    assert_eq!(ids.len(), 9);
    assert_eq!(s.course.layouts_of(&master).count(), 9);
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error)
    );

    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);

    ok(&mut s, "edit.redo", json!({}));
    assert_eq!(s.course.layouts_of(&master).count(), 9);
}

#[test]
fn m90b_4_add_standard_layouts_refuses_layout_missing_master_and_non_empty_master() {
    let (mut s, parent, layout) = setup();
    let before = s.course.clone();
    assert!(
        s.execute("master.add_standard_layouts", &json!({ "master": "nope" }))
            .is_err()
    );
    assert!(
        s.execute("master.add_standard_layouts", &json!({ "master": layout }))
            .is_err()
    );
    assert!(
        s.execute("master.add_standard_layouts", &json!({ "master": parent }))
            .is_err(),
        "parent already has a layout"
    );
    assert_eq!(s.course, before);
}

#[test]
fn m90b_4_existing_course_json_without_masters_unchanged_on_open() {
    let s = Session::blank("Legacy");
    let json = serde_json::to_string(&s.course).expect("serialize");
    let reopened: coursecraft_course::Course = serde_json::from_str(&json).expect("deserialize");
    assert!(reopened.masters.is_empty());
    assert!(reopened.scenes[0].slides[0].master.is_none());
}

#[test]
fn m90b_6_editing_layout_placeholder_updates_existing_slides_keeping_text_and_undoes() {
    let (mut s, parent, layout) = setup();
    // Parent also has a placeholder `ph_title` and `ph_parent_only`.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": parent,
            "id": "ph_title",
            "placeholder": "title",
            "kind": { "type": "text", "text": "Parent title", "style": { "size": 28, "color": "#111111" } },
            "frame": { "x": 40, "y": 40, "w": 800, "h": 80 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": parent,
            "id": "ph_parent_only",
            "placeholder": "text",
            "kind": { "type": "text", "text": "Parent body", "style": { "size": 18, "color": "#222222" } },
            "frame": { "x": 40, "y": 140, "w": 800, "h": 200 }
        }),
    );
    // Layout overrides `ph_title` with its own placeholder.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": layout,
            "id": "ph_title",
            "placeholder": "title",
            "kind": { "type": "text", "text": "Layout title", "style": { "size": 32, "color": "#333333" } },
            "frame": { "x": 60, "y": 50, "w": 900, "h": 90 }
        }),
    );

    let scene = s.course.scenes[0].id.clone();
    // Slide 1 uses `layout`, fills `ph_title` with custom text.
    let s1 = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "scene": scene, "layout": layout, "title": "Slide 1" }),
    ));
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s1,
            "object": "ph_title",
            "kind": { "type": "text", "text": "My Slide", "style": { "size": 32, "color": "#333333" } }
        }),
    );

    // Slide 2 uses `layout`, fills `ph_title`, and explicitly overrides `x` to 120.
    let s2 = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "scene": scene, "layout": layout, "title": "Slide 2" }),
    ));
    ok(
        &mut s,
        "object.set_frame",
        json!({
            "slide": s2,
            "object": "ph_title",
            "frame": { "x": 120, "y": 50, "w": 900, "h": 90 }
        }),
    );
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s2,
            "object": "ph_title",
            "kind": { "type": "text", "text": "Overridden Slide", "style": { "size": 32, "color": "#333333" } }
        }),
    );

    // Editing parent's `ph_title` must NOT overwrite slides using `layout` (which overrides `ph_title`).
    ok(
        &mut s,
        "object.set_frame",
        json!({
            "slide": parent,
            "object": "ph_title",
            "frame": { "x": 10, "y": 10, "w": 500, "h": 50 }
        }),
    );
    let s1_obj = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    assert_eq!(s1_obj.frame.x, 60.0);

    // Now move and restyle `layout`'s `ph_title` via `execute`.
    let before_frame_edit = s.course.clone();
    ok(
        &mut s,
        "object.set_frame",
        json!({
            "slide": layout,
            "object": "ph_title",
            "frame": { "x": 100, "y": 80, "w": 850, "h": 100 }
        }),
    );
    let before_style_edit = s.course.clone();
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": layout,
            "object": "ph_title",
            "kind": { "type": "text", "text": "Layout title", "style": { "size": 40, "color": "#FF0000" } }
        }),
    );

    let s1_obj = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    assert_eq!(s1_obj.frame.x, 100.0);
    assert_eq!(s1_obj.frame.y, 80.0);
    assert_eq!(s1_obj.frame.w, 850.0);
    assert_eq!(s1_obj.frame.h, 100.0);
    match &s1_obj.kind {
        coursecraft_course::ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "My Slide");
            assert_eq!(style.size, 40.0);
            assert_eq!(style.color.0, "#FF0000");
        }
        other => panic!("expected text, got {other:?}"),
    }

    // Slide 2 kept its explicit `x = 120`, while `y`, `w`, `h`, and style updated!
    let s2_obj = s
        .course
        .play_slide(&s2)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    assert_eq!(s2_obj.frame.x, 120.0);
    assert_eq!(s2_obj.frame.y, 80.0);
    match &s2_obj.kind {
        coursecraft_course::ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "Overridden Slide");
            assert_eq!(style.size, 40.0);
            assert_eq!(style.color.0, "#FF0000");
        }
        other => panic!("expected text, got {other:?}"),
    }

    // One undo restores both the layout and the slides for the style edit, then another for frame.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_style_edit);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_frame_edit);

    // Also test via `execute_batch` (e.g. canvas drag/resize in Master View).
    s.execute_batch(&[(
        "object.set_frame".to_owned(),
        json!({
            "slide": layout,
            "object": "ph_title",
            "frame": { "x": 150, "y": 95, "w": 820, "h": 110 }
        }),
    )])
    .expect("batch update");
    let s1_obj = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    assert_eq!(s1_obj.frame.x, 150.0);
    assert_eq!(s1_obj.frame.y, 95.0);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_frame_edit);
}

#[test]
fn m90b_6_reapplying_layout_refreshes_filled_placeholders_keeping_text() {
    let (mut s, _parent, layout) = setup();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": layout,
            "id": "ph_title",
            "placeholder": "title",
            "kind": { "type": "text", "text": "Title", "style": { "size": 36, "color": "#112233" } },
            "frame": { "x": 50, "y": 40, "w": 900, "h": 80 }
        }),
    );

    let scene = s.course.scenes[0].id.clone();
    let s1 = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "scene": scene, "layout": layout, "title": "My Custom Title" }),
    ));

    // Manually move and restyle the filled placeholder on the slide.
    ok(
        &mut s,
        "object.set_frame",
        json!({
            "slide": s1,
            "object": "ph_title",
            "frame": { "x": 200, "y": 200, "w": 400, "h": 60 }
        }),
    );
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s1,
            "object": "ph_title",
            "kind": { "type": "text", "text": "My Custom Title", "style": { "size": 14, "color": "#ABCDEF" } }
        }),
    );

    let before_reapply = s.course.clone();
    // Re-apply the same layout via `slide.set_master`.
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [s1], "master": layout }),
    );

    let obj = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    assert_eq!(obj.frame.x, 50.0);
    assert_eq!(obj.frame.y, 40.0);
    assert_eq!(obj.frame.w, 900.0);
    assert_eq!(obj.frame.h, 80.0);
    match &obj.kind {
        coursecraft_course::ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "My Custom Title");
            assert_eq!(style.size, 36.0);
            assert_eq!(style.color.0, "#112233");
        }
        other => panic!("expected text, got {other:?}"),
    }

    // One undo restores the manual slide edits.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_reapply);
}

#[test]
fn m90b_6_master_weight_edit_preserves_inheriting_runs_and_updates_matching_runs() {
    let (mut s, _parent, layout) = setup();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": layout,
            "id": "ph_title",
            "placeholder": "title",
            "kind": { "type": "text", "text": "Title", "style": { "size": 32, "color": "#333333" } },
            "frame": { "x": 60, "y": 50, "w": 900, "h": 90 }
        }),
    );

    let scene = s.course.scenes[0].id.clone();
    // Slide 1 overrides `style.weight = Some(500)` and has an italic run with `weight: None`
    // that inherits `style.weight`.
    let s1 = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "scene": scene, "layout": layout, "title": "Slide 1" }),
    ));
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s1,
            "object": "ph_title",
            "kind": {
                "type": "text",
                "text": "My Title",
                "style": { "size": 32, "color": "#333333", "weight": 500 },
                "runs": [{ "text": "My Title", "italic": true }]
            }
        }),
    );

    // Changing the layout placeholder's weight from `None` to `Some(700)` must preserve
    // slide 1's explicit `style.weight = Some(500)` and leave the inheriting run's `weight` as `None`.
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": layout,
            "object": "ph_title",
            "kind": { "type": "text", "text": "Title", "style": { "size": 32, "color": "#333333", "weight": 700 } }
        }),
    );
    let s1_obj = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    match &s1_obj.kind {
        coursecraft_course::ObjectKind::Text { style, runs, .. } => {
            assert_eq!(style.weight, Some(500));
            assert_eq!(runs.len(), 1);
            assert_eq!(
                runs[0].weight, None,
                "inheriting run.weight == None must not be clobbered by master weight edit"
            );
        }
        other => panic!("expected text, got {other:?}"),
    }

    // Slide 2 has one run explicitly matching the layout's current `Some(700)` weight and one
    // run pinned to `Some(400)`.
    let s2 = id_of(&ok(
        &mut s,
        "slide.add_with_layout",
        json!({ "scene": scene, "layout": layout, "title": "Slide 2" }),
    ));
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s2,
            "object": "ph_title",
            "kind": {
                "type": "text",
                "text": "Hello World",
                "style": { "size": 32, "color": "#333333", "weight": 700 },
                "runs": [
                    { "text": "Hello ", "weight": 700 },
                    { "text": "World", "weight": 400 }
                ]
            }
        }),
    );

    // Updating the layout placeholder from `Some(700)` to `Some(800)` updates only the matching run.
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": layout,
            "object": "ph_title",
            "kind": { "type": "text", "text": "Title", "style": { "size": 32, "color": "#333333", "weight": 800 } }
        }),
    );
    let s2_obj = s
        .course
        .play_slide(&s2)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    match &s2_obj.kind {
        coursecraft_course::ObjectKind::Text { style, runs, .. } => {
            assert_eq!(style.weight, Some(800));
            assert_eq!(runs[0].weight, Some(800));
            assert_eq!(runs[1].weight, Some(400));
        }
        other => panic!("expected text, got {other:?}"),
    }

    // Clearing the layout placeholder's weight from `Some(800)` back to `None` clears the matching run.
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": layout,
            "object": "ph_title",
            "kind": { "type": "text", "text": "Title", "style": { "size": 32, "color": "#333333" } }
        }),
    );
    let s2_obj = s
        .course
        .play_slide(&s2)
        .unwrap()
        .object("ph_title")
        .unwrap()
        .0;
    match &s2_obj.kind {
        coursecraft_course::ObjectKind::Text { style, runs, .. } => {
            assert_eq!(style.weight, None);
            assert_eq!(runs[0].weight, None);
            assert_eq!(runs[1].weight, Some(400));
        }
        other => panic!("expected text, got {other:?}"),
    }
}
