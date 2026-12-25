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

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[test]
fn m110_s8_save_pack_strips_master_and_template_notes() {
    let mut s = Session::blank("PRIVATE_COURSE_TITLE");
    apply(&mut s, pack("#7A1F5C"));
    s.course.masters[0].notes = "PRIVATE_MASTER_NOTE".to_owned();
    s.course.masters[1].notes = "PRIVATE_LAYOUT_NOTE".to_owned();
    s.course.templates[0].notes = "PRIVATE_TEMPLATE_NOTE".to_owned();
    s.course.scenes[0].slides[0].notes = "PRIVATE_SLIDE_NOTE".to_owned();

    // Object names and alt text / descriptions should travel with the look.
    let mut master_img: coursecraft_course::Object = serde_json::from_value(json!({
        "id": "brand-mark",
        "name": "Brand Logo",
        "description": "Accessible brand mark",
        "frame": { "x": 20.0, "y": 20.0, "w": 60.0, "h": 60.0 },
        "kind": { "type": "image", "src": "images/mark.png", "alt": "Geometric wave emblem" }
    }))
    .expect("master image");
    master_img.decorative = false;
    s.course.masters[0].objects.push(master_img);
    s.course.templates[0].objects[0].name = "Intro Heading".to_owned();
    s.course.templates[0].objects[0].description = Some("Slide intro heading".to_owned());

    // Add review comments with private author data.
    let mut val = serde_json::to_value(&s.course).expect("json");
    val["comments"] = json!([{
        "id": "c1",
        "slide_id": s.course.scenes[0].slides[0].id,
        "reviewer": "PRIVATE_REVIEWER",
        "text": "PRIVATE_COMMENT_BODY",
        "date": "2026-01-01"
    }]);
    let course: coursecraft_course::Course = serde_json::from_value(val).expect("course");
    let before = course.clone();

    let s = Session::new(course);
    let built = crate::build_theme_pack(
        &s.course,
        [
            ("images/mark.png", TINY_PNG),
            ("images/unused.png", TINY_PNG),
        ],
        &choice(&s),
    )
    .expect("pack");

    assert_eq!(s.course, before, "source course must never be mutated");
    assert_eq!(errors(&built), Vec::<String>::new());
    let bytes = coursecraft_format::write_theme_pack(&built.pack).expect("write");
    let back = coursecraft_format::read_theme_pack(&bytes).expect("read");
    let json = serde_json::to_string(&back.course).expect("json");

    for secret in [
        "PRIVATE_COURSE_TITLE",
        "PRIVATE_MASTER_NOTE",
        "PRIVATE_LAYOUT_NOTE",
        "PRIVATE_TEMPLATE_NOTE",
        "PRIVATE_SLIDE_NOTE",
        "PRIVATE_REVIEWER",
        "PRIVATE_COMMENT_BODY",
        "unused.png",
    ] {
        assert!(!json.contains(secret), "pack leaked {secret}");
    }
    for kept in [
        "Brand Logo",
        "Accessible brand mark",
        "Geometric wave emblem",
        "Intro Heading",
        "Slide intro heading",
    ] {
        assert!(json.contains(kept), "pack dropped expected metadata {kept}");
    }
}

#[test]
fn m110_s8_build_theme_pack_passes_checker_for_all_valid_course_shapes() {
    use coursecraft_course::{
        FillStyle, FontFace, FontStyle, Group, Layer, NextRequirement, Object, ObjectKind,
        Severity, SlideCursor, SlidePlayerOverrides, StateDef, TextRun, Trigger,
    };

    let mut s = Session::blank("Wild Course");
    apply(&mut s, pack("#0B5FA5"));
    let course = &mut s.course;

    // Variables for input controls and next_requires rules.
    course.variables.extend([
        serde_json::from_value(json!({ "name": "v_text", "value": "" })).expect("v_text"),
        serde_json::from_value(json!({ "name": "v_num", "value": 0.0 })).expect("v_num"),
        serde_json::from_value(json!({ "name": "v_bool", "value": false })).expect("v_bool"),
    ]);

    // Fonts: one with a real file and one missing its file.
    course.theme.font = "GoodFont".to_owned();
    course.theme.heading_font = Some("MissingFont".to_owned());
    course.fonts.push(FontFace {
        family: "GoodFont".to_owned(),
        style: FontStyle::Regular,
        weight: Some(400),
        src: "fonts/good.ttf".to_owned(),
        fallback: false,
    });
    course.fonts.push(FontFace {
        family: "MissingFont".to_owned(),
        style: FontStyle::Regular,
        weight: Some(700),
        src: "fonts/missing.ttf".to_owned(),
        fallback: false,
    });

    // Duplicate layout title to exercise renaming.
    let mut dup_layout = course.masters[1].clone();
    dup_layout.id = "layout2".to_owned();
    dup_layout.title = course.masters[1].title.clone();
    course.masters.push(dup_layout);

    // Master: pack it with every tricky valid shape the editor can produce.
    let master_id = course.masters[0].id.clone();
    let scene_slide_id = course.scenes[0].slides[0].id.clone();
    course.masters[0].notes = "Private master notes".to_owned();
    course.masters[0].background_fill = Some(
        serde_json::from_value::<FillStyle>(json!({
            "type": "picture",
            "src": "https://example.com/bg.png"
        }))
        .expect("bg_fill"),
    );
    course.masters[0].cursor = Some(SlideCursor::Picture {
        src: "https://example.com/cursor.png".to_owned(),
        hotspot_x: 0,
        hotspot_y: 0,
    });
    course.masters[0].player = Some(SlidePlayerOverrides {
        next_requires: Some(NextRequirement::Variable {
            name: "v_bool".to_owned(),
        }),
        ..Default::default()
    });
    course.masters[0].triggers.push(
        serde_json::from_value::<Trigger>(json!({
            "when": { "event": "timeline_starts" },
            "action": { "action": "jump_to_slide", "target": "next" }
        }))
        .expect("master trigger"),
    );

    // Group with a web object + valid shape.
    let mut web_obj: Object = serde_json::from_value(json!({
        "id": "m-web",
        "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } }
    }))
    .expect("web");
    web_obj.group = Some("grp-1".to_owned());
    let mut grouped_shape: Object = serde_json::from_value(json!({
        "id": "m-shape",
        "frame": { "x": 100.0, "y": 10.0, "w": 80.0, "h": 40.0 },
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#CCCCCC",
            "fill_style": { "type": "picture", "src": "https://example.com/tex.png" }
        }
    }))
    .expect("shape");
    grouped_shape.group = Some("grp-1".to_owned());
    course.masters[0]
        .groups
        .push(serde_json::from_value::<Group>(json!({ "id": "grp-1" })).expect("group"));
    course.masters[0].objects.push(web_obj);
    course.masters[0].objects.push(grouped_shape);

    // Self-slide link and URL link on master.
    course.masters[0].objects.push(
        serde_json::from_value(json!({
            "id": "m-links",
            "frame": { "x": 10.0, "y": 60.0, "w": 200.0, "h": 40.0 },
            "kind": {
                "type": "text",
                "text": "self and web",
                "runs": [
                    { "text": "self ", "link": { "type": "slide", "slide": master_id } },
                    { "text": "web", "link": { "type": "url", "url": "https://example.com" } }
                ]
            }
        }))
        .expect("m-links"),
    );

    // All six variable-bound input controls on the master.
    for obj_json in [
        json!({
            "id": "in-text",
            "frame": { "x": 10.0, "y": 110.0, "w": 120.0, "h": 36.0 },
            "kind": { "type": "text_entry", "variable": "v_text" }
        }),
        json!({
            "id": "in-slider",
            "frame": { "x": 10.0, "y": 150.0, "w": 120.0, "h": 36.0 },
            "kind": { "type": "slider", "variable": "v_num", "min": 0.0, "max": 10.0, "step": 1.0 }
        }),
        json!({
            "id": "in-dial",
            "frame": { "x": 10.0, "y": 190.0, "w": 60.0, "h": 60.0 },
            "kind": { "type": "dial", "variable": "v_num", "min": 0.0, "max": 10.0, "step": 1.0 }
        }),
        json!({
            "id": "in-check",
            "frame": { "x": 80.0, "y": 190.0, "w": 120.0, "h": 36.0 },
            "kind": { "type": "checkbox", "variable": "v_bool", "label": "Agree" }
        }),
        json!({
            "id": "in-radio",
            "frame": { "x": 80.0, "y": 230.0, "w": 120.0, "h": 60.0 },
            "kind": {
                "type": "radio_group",
                "variable": "v_text",
                "options": [
                    { "label": "A", "value": "a" },
                    { "label": "B", "value": "b" }
                ]
            }
        }),
        json!({
            "id": "in-meter",
            "frame": { "x": 220.0, "y": 190.0, "w": 120.0, "h": 24.0 },
            "kind": { "type": "progress_meter", "variable": "v_num", "min": 0.0, "max": 10.0 }
        }),
    ] {
        course.masters[0]
            .objects
            .push(serde_json::from_value(obj_json).expect("input"));
    }

    // Valid image with outside StateDef.src, safe SVG, scripted SVG, external SVG, missing image,
    // and local video with outside poster.
    let mut ok_img: Object = serde_json::from_value(json!({
        "id": "m-img-ok",
        "frame": { "x": 220.0, "y": 10.0, "w": 40.0, "h": 40.0 },
        "kind": { "type": "image", "src": "images/ok.png", "alt": "Ok" }
    }))
    .expect("ok_img");
    ok_img.states.push(StateDef {
        name: "hover".to_owned(),
        src: Some("https://example.com/hover.png".to_owned()),
        ..Default::default()
    });
    course.masters[0].objects.push(ok_img);
    for (id, src) in [
        ("m-svg-good", "images/good.svg"),
        ("m-svg-script", "images/bad.svg"),
        ("m-svg-ext", "images/ext.svg"),
        ("m-img-missing", "images/missing.png"),
    ] {
        course.masters[0].objects.push(
            serde_json::from_value(json!({
                "id": id,
                "frame": { "x": 270.0, "y": 10.0, "w": 40.0, "h": 40.0 },
                "kind": { "type": "image", "src": src, "alt": "" }
            }))
            .expect(id),
        );
    }
    course.masters[0].objects.push(
        serde_json::from_value(json!({
            "id": "m-vid",
            "frame": { "x": 320.0, "y": 10.0, "w": 160.0, "h": 90.0 },
            "kind": {
                "type": "video",
                "src": "videos/clip.mp4",
                "poster": "https://example.com/poster.jpg"
            }
        }))
        .expect("video"),
    );

    // Template: self-slide link, course-ending/quiz triggers, layer trigger jumping to a scene
    // slide, AND one valid in-slide trigger (show_layer) that should survive.
    let tpl_id = course.templates[0].id.clone();
    if let ObjectKind::Text { runs, .. } = &mut course.templates[0].objects[0].kind {
        runs.push(
            serde_json::from_value::<TextRun>(json!({
                "text": "self",
                "link": { "type": "slide", "slide": tpl_id }
            }))
            .expect("run"),
        );
    }
    course.templates[0].layers.push(
        serde_json::from_value::<Layer>(json!({
            "id": "lay1",
            "name": "Detail",
            "objects": [{
                "id": "ltxt",
                "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 40.0 },
                "kind": { "type": "text", "text": "Layer text" }
            }],
            "triggers": [{
                "when": { "event": "click", "object": "ltxt" },
                "action": { "action": "jump_to_slide", "target": { "id": scene_slide_id } }
            }]
        }))
        .expect("layer"),
    );
    for action_json in [
        json!({ "action": "show_layer", "layer": "lay1" }),
        json!({ "action": "complete_course", "status": "passed" }),
        json!({ "action": "exit_course" }),
        json!({ "action": "restart_course" }),
        json!({ "action": "submit_results" }),
        json!({ "action": "retry_quiz" }),
        json!({ "action": "review_quiz" }),
        json!({ "action": "exit_review" }),
    ] {
        course.templates[0].triggers.push(
            serde_json::from_value::<Trigger>(json!({
                "when": { "event": "click", "object": "box" },
                "action": action_json
            }))
            .expect("trigger"),
        );
    }

    let before = course.clone();
    let good_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;
    let bad_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect width="10" height="10"/></svg>"#;
    let ext_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/p.png" width="10" height="10"/></svg>"#;
    let media: Vec<(&str, &[u8])> = vec![
        ("images/ok.png", TINY_PNG),
        ("images/good.svg", good_svg.as_slice()),
        ("images/bad.svg", bad_svg.as_slice()),
        ("images/ext.svg", ext_svg.as_slice()),
        ("videos/clip.mp4", b"mp4bytes"),
        ("fonts/good.ttf", b"ttfbytes"),
        ("images/unused.png", TINY_PNG),
    ];

    let choice = choice(&s);
    let built = crate::build_theme_pack(&s.course, media, &choice).expect("build");

    assert_eq!(
        s.course, before,
        "build_theme_pack must never mutate the course"
    );

    // build -> check -> write -> read -> check must have zero errors!
    let check_errs: Vec<_> = coursecraft_format::check_theme_pack(&built.pack)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(check_errs.is_empty(), "check errors: {check_errs:?}");

    let zip_bytes = coursecraft_format::write_theme_pack(&built.pack).expect("write");
    let roundtrip = coursecraft_format::read_theme_pack(&zip_bytes).expect("read");
    let rt_errs: Vec<_> = coursecraft_format::check_theme_pack(&roundtrip)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(rt_errs.is_empty(), "roundtrip check errors: {rt_errs:?}");

    // Valid content survived; variable-bound inputs on masters were removed and listed.
    assert_eq!(roundtrip.course.templates.len(), 1);
    assert_eq!(roundtrip.course.templates[0].triggers.len(), 1);
    assert!(roundtrip.course.templates[0].layers[0].triggers.is_empty());
    let kept_media: Vec<&str> = roundtrip.media.iter().map(|(k, _)| k.as_str()).collect();
    for expected in [
        "images/ok.png",
        "images/good.svg",
        "videos/clip.mp4",
        "fonts/good.ttf",
    ] {
        assert!(
            kept_media.contains(&expected),
            "missing kept media {expected}: {kept_media:?}"
        );
    }

    let left = format!("{:?}", built.left_out);
    for kind in [
        "MasterTriggers",
        "MasterInputs",
        "NextRules",
        "WebObjects",
        "Links",
        "MissingMedia",
        "UnsafeMedia",
        "MissingFont",
        "TemplateTriggers",
        "Renamed",
        "UnusedFiles(1)",
    ] {
        assert!(left.contains(kind), "missing {kind} in {left}");
    }
}
