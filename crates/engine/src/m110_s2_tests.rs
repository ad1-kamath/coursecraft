//! M110 s2: `slide.set_design`, `slide.design_fit` and object places.

use coursecraft_course::{CropRect, Object, ObjectKind, Rect, Slide};
use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn frame(x: f32, y: f32, w: f32, h: f32) -> Value {
    json!({ "x": x, "y": y, "w": w, "h": h })
}

type Layout<'a> = (&'a str, &'a [(&'a str, &'a str, Value)]);

/// A master with a layout per entry: `(layout id, [(place id, kind, frame)])`.
fn session(layouts: &[Layout]) -> Session {
    let mut s = Session::blank("Course");
    run(&mut s, "master.add", json!({ "title": "Base" }));
    let parent = s.course.masters[0].id.clone();
    for (layout, places) in layouts {
        run(
            &mut s,
            "master.add_layout",
            json!({ "master": parent, "title": layout, "id": layout }),
        );
        // A new layout may start with placeholders of its own.
        if let Some(m) = s.course.masters.iter_mut().find(|m| m.id == *layout) {
            m.objects.clear();
        }
        for (id, kind, place) in *places {
            run(
                &mut s,
                "master.add_placeholder",
                json!({ "master": layout, "kind": kind, "frame": place, "id": id }),
            );
        }
    }
    s
}

fn two_designs() -> Session {
    session(&[
        (
            "a",
            &[
                ("a-title", "title", frame(80.0, 40.0, 1000.0, 100.0)),
                ("a-text", "text", frame(80.0, 180.0, 500.0, 400.0)),
                ("a-pic", "picture", frame(640.0, 180.0, 500.0, 400.0)),
            ],
        ),
        (
            "b",
            &[
                ("b-title", "title", frame(100.0, 500.0, 900.0, 120.0)),
                ("b-pic", "picture", frame(100.0, 40.0, 400.0, 400.0)),
                ("b-text", "text", frame(560.0, 40.0, 600.0, 400.0)),
            ],
        ),
        (
            "small",
            &[("s-text", "text", frame(80.0, 80.0, 600.0, 400.0))],
        ),
        (
            "bleed",
            &[
                ("e-title", "title", frame(700.0, 60.0, 500.0, 120.0)),
                ("e-pic", "picture", frame(0.0, 0.0, 640.0, 720.0)),
                ("e-text", "text", frame(700.0, 220.0, 500.0, 400.0)),
            ],
        ),
    ])
}

fn slide(s: &Session) -> &Slide {
    s.course.play_slide("slide1").expect("slide1")
}

fn object<'a>(s: &'a Session, id: &str) -> &'a Object {
    slide(s)
        .objects
        .iter()
        .find(|o| o.id == id)
        .unwrap_or_else(|| panic!("no object {id}"))
}

fn add(s: &mut Session, id: &str, kind: Value, at: Value) {
    run(
        s,
        "object.add",
        json!({ "slide": "slide1", "id": id, "kind": kind, "frame": at }),
    );
}

fn text(t: &str) -> Value {
    json!({ "type": "text", "text": t })
}

fn picture() -> Value {
    json!({ "type": "image", "src": "media/p.png", "alt": "A picture" })
}

/// slide1 on design `a` with its three places filled.
fn filled() -> Session {
    let mut s = two_designs();
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": "a" }),
    );
    for (place, kind) in [
        ("a-title", text("Heading")),
        ("a-text", text("Some body words")),
        ("a-pic", picture()),
    ] {
        run(
            &mut s,
            "slide.fill_placeholder",
            json!({ "slide": "slide1", "placeholder": place, "kind": kind }),
        );
    }
    s
}

fn set(s: &mut Session, design: &str, leftovers: &str) -> Value {
    run(
        s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": design, "leftovers": leftovers }),
    )
}

#[test]
fn m110_s2_content_moves_by_role_and_keeps_its_ids() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    assert_eq!(slide(&s).master.as_deref(), Some("b"));
    for (id, place, x, y) in [
        ("a-title", "b-title", 100.0, 500.0),
        ("a-text", "b-text", 560.0, 40.0),
        ("a-pic", "b-pic", 100.0, 40.0),
    ] {
        let o = object(&s, id);
        assert_eq!(o.place.as_deref(), Some(place), "{id}");
        assert_eq!((o.frame.x, o.frame.y), (x, y), "{id}");
    }
    assert!(s.course.is_playable(), "{:?}", s.course.validate());
}

#[test]
fn m110_s2_there_and_back_gives_the_same_frames_and_text() {
    let mut s = filled();
    let before = slide(&s).clone();
    set(&mut s, "b", "refuse");
    set(&mut s, "a", "refuse");
    assert_eq!(slide(&s).objects, before.objects);
}

#[test]
fn m110_s2_triggers_timing_states_and_ids_are_kept() {
    let mut s = filled();
    run(
        &mut s,
        "trigger.add",
        json!({ "slide": "slide1", "trigger": {
            "when": { "event": "click", "object": "a-pic" }, "action": { "action": "change_state", "object": "a-text", "state": "hidden" } } }),
    );
    run(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "a-text",
                "timing": { "start_ms": 500, "end_ms": 4000 } }),
    );
    let triggers = slide(&s).triggers.clone();
    let timing = object(&s, "a-text").timing;
    set(&mut s, "b", "refuse");
    assert_eq!(slide(&s).triggers, triggers);
    assert_eq!(object(&s, "a-text").timing, timing);
    assert_eq!(object(&s, "a-pic").id, "a-pic");
}

#[test]
fn m110_s2_refuse_changes_nothing_and_says_what_does_not_fit() {
    let mut s = filled();
    let before = s.course.clone();
    let revision = s.revision;
    let error = s
        .execute(
            "slide.set_design",
            &json!({ "slides": ["slide1"], "design": "small" }),
        )
        .expect_err("does not fit")
        .to_string();
    assert!(error.contains("slide1"), "{error}");
    assert!(
        error.contains("1 picture, this design has room for 0"),
        "{error}"
    );
    assert_eq!(s.course, before);
    assert_eq!(s.revision, revision);
}

#[test]
fn m110_s2_keep_leaves_what_does_not_fit_where_it_was() {
    let mut s = filled();
    let pic = object(&s, "a-pic").clone();
    let out = set(&mut s, "small", "keep");
    let mut waiting = pic.clone();
    waiting.place = Some(String::new());
    assert_eq!(object(&s, "a-pic"), &waiting);
    let stayed = out["slides"][0]["stayed"].as_array().expect("stayed");
    assert!(stayed.contains(&json!("a-pic")), "{out}");
    // And it takes its old place again on the way back.
    set(&mut s, "a", "keep");
    assert_eq!(object(&s, "a-pic"), &pic);
}

#[test]
fn m110_s2_fit_query_lists_every_design_and_changes_nothing() {
    let mut s = filled();
    let before = s.course.clone();
    let out = run(&mut s, "slide.design_fit", json!({ "slide": "slide1" }));
    let designs = out["designs"].as_array().expect("designs");
    assert_eq!(designs.len(), 4);
    let fits: Vec<bool> = designs.iter().map(|d| d["fits"] == true).collect();
    assert_eq!(fits, [true, true, false, true]);
    assert!(designs[2]["reason"].is_string());
    assert_eq!(s.course, before);
}

#[test]
fn m110_s2_free_content_goes_in_reading_order_and_title_by_name() {
    let mut s = two_designs();
    add(&mut s, "p", picture(), frame(700.0, 400.0, 200.0, 200.0));
    add(
        &mut s,
        "body",
        text("Words"),
        frame(40.0, 100.0, 200.0, 80.0),
    );
    add(
        &mut s,
        "head",
        text("Slide name"),
        frame(40.0, 300.0, 200.0, 80.0),
    );
    run(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "head", "name": "Title" }),
    );
    set(&mut s, "a", "refuse");
    assert_eq!(object(&s, "head").place.as_deref(), Some("a-title"));
    assert_eq!(object(&s, "body").place.as_deref(), Some("a-text"));
    assert_eq!(object(&s, "p").place.as_deref(), Some("a-pic"));
}

#[test]
fn m110_s2_locked_grouped_hidden_and_shapes_do_not_move() {
    let mut s = two_designs();
    add(&mut s, "locked", text("L"), frame(10.0, 10.0, 90.0, 40.0));
    add(&mut s, "g1", text("G"), frame(10.0, 60.0, 90.0, 40.0));
    add(&mut s, "g2", text("H"), frame(10.0, 110.0, 90.0, 40.0));
    add(&mut s, "hidden", text("I"), frame(10.0, 160.0, 90.0, 40.0));
    add(
        &mut s,
        "shape",
        json!({ "type": "shape", "shape": "rectangle", "fill": "#112233" }),
        frame(10.0, 210.0, 90.0, 40.0),
    );
    for o in &mut s.course.scenes[0].slides[0].objects {
        match o.id.as_str() {
            "locked" => o.locked = true,
            "hidden" => o.initial_state = "hidden".into(),
            _ => {}
        }
    }
    run(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["g1", "g2"] }),
    );
    let before = slide(&s).objects.clone();
    set(&mut s, "a", "refuse");
    assert_eq!(slide(&s).objects, before);
    assert_eq!(slide(&s).master.as_deref(), Some("a"));
}

#[test]
fn m110_s2_runs_keep_parts_and_whole_box_formatting_gives_way() {
    let mut s = filled();
    for o in &mut s.course.scenes[0].slides[0].objects {
        if o.id == "a-text"
            && let ObjectKind::Text {
                text, runs, style, ..
            } = &mut o.kind
        {
            *text = "one two".into();
            style.size = 20.0;
            *runs = serde_json::from_value(json!([
                { "text": "one ", "color": "#ff0000", "font": "Lora", "bold": true, "size": 30 },
                { "text": "two", "color": "#ff0000" }
            ]))
            .expect("runs");
        }
    }
    let mut target = None;
    for m in &mut s.course.masters {
        for o in &mut m.objects {
            if o.id == "b-text"
                && let ObjectKind::Text { style, .. } = &mut o.kind
            {
                style.size = 40.0;
                target = Some(style.clone());
            }
        }
    }
    set(&mut s, "b", "refuse");
    let ObjectKind::Text { runs, style, .. } = &object(&s, "a-text").kind else {
        panic!("text")
    };
    assert_eq!(Some(style), target.as_ref());
    // Colour was on the whole text; font and size only on part of it.
    assert!(runs.iter().all(|r| r.color.is_none()));
    assert_eq!(runs[0].bold, Some(true));
    assert_eq!(runs[0].font.as_deref(), Some("Lora"));
    assert_eq!(runs[0].size, Some(60.0));
}

fn with_crop(s: &mut Session, id: &str, crop: Option<CropRect>, stretch: bool) {
    for o in &mut s.course.scenes[0].slides[0].objects {
        if o.id == id {
            o.stretch = stretch;
            if let ObjectKind::Image { crop: c, .. } = &mut o.kind {
                *c = crop;
            }
        }
    }
}

#[test]
fn m110_s2_a_stretched_picture_keeps_its_proportions() {
    let mut s = filled();
    with_crop(&mut s, "a-pic", None, true);
    set(&mut s, "b", "refuse");
    let f = object(&s, "a-pic").frame;
    // It showed 500 by 400; the new place is 400 by 400.
    assert!((f.w / f.h - 1.25).abs() < 0.001, "{f:?}");
    assert_eq!((f.x, f.w), (100.0, 400.0));
    assert!((f.y + f.h * 0.5 - 240.0).abs() < 0.001, "{f:?}");
}

#[test]
fn m110_s2_reset_to_layout_does_not_distort_a_stretched_picture() {
    let mut s = filled();
    with_crop(&mut s, "a-pic", None, true);
    run(
        &mut s,
        "object.set_frame",
        json!({ "slide": "slide1", "object": "a-pic", "frame": frame(10.0, 10.0, 200.0, 200.0) }),
    );
    run(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let f = object(&s, "a-pic").frame;
    assert!((f.w - f.h).abs() < 0.001, "{f:?}");
    assert_eq!((f.y, f.h), (180.0, 400.0));
}

#[test]
fn m110_s2_full_bleed_crops_from_the_centre_and_goes_back() {
    let mut s = filled();
    let original = object(&s, "a-pic").clone();
    let sizes = json!({ "media/p.png": [1600, 900] });
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "bleed", "sizes": sizes }),
    );
    let o = object(&s, "a-pic");
    assert_eq!(
        o.frame,
        Rect {
            x: 0.0,
            y: 0.0,
            w: 640.0,
            h: 720.0
        }
    );
    let ObjectKind::Image { crop: Some(c), .. } = &o.kind else {
        panic!("cropped")
    };
    // 16:9 shown at 8:9 is half the width, centred.
    assert!((c.w - 0.5).abs() < 1e-5 && (c.x - 0.25).abs() < 1e-5 && c.h == 1.0);
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "a", "sizes": sizes }),
    );
    assert_eq!(object(&s, "a-pic"), &original);
}

#[test]
fn m110_s2_full_bleed_without_a_size_fits_inside_and_says_so() {
    let mut s = filled();
    let out = set(&mut s, "bleed", "refuse");
    assert_eq!(out["slides"][0]["fitted_inside"], json!(["a-pic"]));
    assert!(matches!(
        &object(&s, "a-pic").kind,
        ObjectKind::Image { crop: None, .. }
    ));
}

#[test]
fn m110_s2_an_empty_box_without_room_is_removed_unless_something_refers_to_it() {
    let mut s = two_designs();
    add(
        &mut s,
        "words",
        text("Words"),
        frame(40.0, 100.0, 200.0, 80.0),
    );
    add(&mut s, "empty", text(""), frame(40.0, 300.0, 200.0, 80.0));
    add(&mut s, "named", text(""), frame(40.0, 400.0, 200.0, 80.0));
    run(
        &mut s,
        "trigger.add",
        json!({ "slide": "slide1", "trigger": {
            "when": { "event": "click", "object": "words" }, "action": { "action": "change_state", "object": "named", "state": "hidden" } } }),
    );
    set(&mut s, "small", "refuse");
    let ids: Vec<&str> = slide(&s).objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["words", "named"]);
}

#[test]
fn m110_s2_several_slides_are_one_undo_step_and_refuse_is_all_or_nothing() {
    let mut s = filled();
    run(&mut s, "slide.add", json!({ "id": "s2" }));
    run(
        &mut s,
        "object.add",
        json!({ "slide": "s2", "kind": text("Other"), "frame": frame(1.0, 1.0, 50.0, 50.0) }),
    );
    let before = s.course.clone();
    assert!(
        s.execute(
            "slide.set_design",
            &json!({ "slides": ["s2", "slide1"], "design": "small" })
        )
        .is_err()
    );
    assert_eq!(s.course, before);
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["s2", "slide1", "s2"], "design": "b" }),
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn m110_s2_bank_slides_move_and_layers_are_untouched() {
    let mut s = filled();
    run(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Note" }),
    );
    let layer = slide(&s).layers[0].id.clone();
    run(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "layer": layer, "kind": text("On a layer"),
                "frame": frame(5.0, 5.0, 50.0, 50.0) }),
    );
    let layers = slide(&s).layers.clone();
    set(&mut s, "b", "refuse");
    assert_eq!(slide(&s).layers, layers);

    let bank = run(&mut s, "bank.create", json!({ "title": "Bank" }))["id"]
        .as_str()
        .expect("bank id")
        .to_owned();
    let banked = run(&mut s, "bank.add_question", json!({ "bank": bank }))["id"]
        .as_str()
        .expect("bank slide id")
        .to_owned();
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": [banked], "design": "a" }),
    );
    let banked = s.course.play_slide(&banked).expect("bank slide");
    assert_eq!(banked.master.as_deref(), Some("a"));
}

#[test]
fn m110_s2_a_bank_question_keeps_ids_and_takes_no_place_for_prompt_or_choices() {
    let mut s = two_designs();
    let bank = run(&mut s, "bank.create", json!({ "title": "Bank" }))["id"]
        .as_str()
        .expect("bank id")
        .to_owned();
    let id = run(&mut s, "bank.add_question", json!({ "bank": bank }))["id"]
        .as_str()
        .expect("bank slide id")
        .to_owned();
    let ids = |s: &Session| -> Vec<String> {
        let slide = s.course.play_slide(&id).expect("bank slide");
        slide.objects.iter().map(|o| o.id.clone()).collect()
    };
    let before = ids(&s);
    let question = s.course.play_slide(&id).and_then(|b| b.question.clone());
    let used = serde_json::to_string(&question).expect("json");
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": [id], "design": "a", "leftovers": "keep" }),
    );
    assert_eq!(ids(&s), before);
    let banked = s.course.play_slide(&id).expect("bank slide");
    for o in &banked.objects {
        if used.contains(&format!("\"{}\"", o.id)) {
            assert_eq!(o.place, None, "{}", o.id);
        }
    }
}

#[test]
fn m110_s2_bad_input_is_an_error_and_changes_nothing() {
    let mut s = filled();
    let parent = s.course.masters[0].id.clone();
    let before = s.course.clone();
    for bad in [
        json!({ "slides": [], "design": "b" }),
        json!({ "slides": ["nope"], "design": "b" }),
        json!({ "slides": ["slide1"], "design": "nope" }),
        json!({ "slides": ["slide1"], "design": parent }),
        json!({ "slides": ["slide1"], "design": "b", "leftovers": "drop" }),
        json!({ "slides": ["slide1"], "design": "b", "sizes": { "media/p.png": [0, 9] } }),
        json!({ "slides": "slide1", "design": "b" }),
    ] {
        assert!(s.execute("slide.set_design", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.course, before);
    assert!(
        s.execute(
            "slide.design_fit",
            &json!({ "slide": "slide1", "design": parent })
        )
        .is_err()
    );
}

#[test]
fn m110_s2_five_hundred_objects_and_a_tiny_slide_do_not_break() {
    let mut s = two_designs();
    s.course.slide_size = coursecraft_course::Size { w: 1, h: 1 };
    add(&mut s, "seed", text("x"), frame(0.0, 0.0, 1.0, 1.0));
    let seed = object(&s, "seed").clone();
    for i in 0..500 {
        let mut o = seed.clone();
        o.id = format!("o{i}");
        s.course.scenes[0].slides[0].objects.push(o);
    }
    let out = set(&mut s, "a", "keep");
    assert!(
        out["slides"][0]["stayed"]
            .as_array()
            .is_some_and(|a| a.len() >= 499)
    );
    for o in &slide(&s).objects {
        assert!(o.frame.w.is_finite() && o.frame.w > 0.0);
    }
}

#[test]
fn m110_s2_a_course_without_places_saves_without_the_field() {
    let mut s = filled();
    let saved = serde_json::to_string(&s.course).expect("json");
    assert!(!saved.contains("\"place\":"));
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": "a" }),
    );
    assert_eq!(serde_json::to_string(&s.course).expect("json"), saved);
}

#[test]
fn m110_s2_set_master_follows_places() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    run(
        &mut s,
        "object.set_frame",
        json!({ "slide": "slide1", "object": "a-pic", "frame": frame(1.0, 1.0, 20.0, 20.0) }),
    );
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": "b" }),
    );
    assert_eq!(object(&s, "a-pic").frame.w, 400.0);
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": null }),
    );
    assert!(slide(&s).objects.iter().all(|o| o.place.is_none()));
}

#[test]
fn m110_s2_filling_a_place_named_like_a_moved_object_makes_a_new_id() {
    let mut s = two_designs();
    add(
        &mut s,
        "a-text",
        text("Came from elsewhere"),
        frame(1.0, 1.0, 50.0, 50.0),
    );
    s.course.scenes[0].slides[0].objects[0].place = Some("a-title".into());
    s.course.scenes[0].slides[0].master = Some("a".into());
    let out = run(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "a-text" }),
    );
    let id = out["id"].as_str().expect("id").to_owned();
    assert_ne!(id, "a-text");
    assert_eq!(object(&s, &id).place.as_deref(), Some("a-text"));
}

#[test]
fn m110_s2_duplicate_slide_keeps_places_and_duplicate_object_drops_it() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    let out = run(&mut s, "slide.duplicate", json!({ "slide": "slide1" }));
    let copy = out["id"].as_str().expect("id").to_owned();
    let mut places: Vec<String> = s
        .course
        .play_slide(&copy)
        .expect("copy")
        .objects
        .iter()
        .filter_map(|o| o.place.clone())
        .collect();
    places.sort();
    assert_eq!(places, ["b-pic", "b-text", "b-title"]);
    run(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "object": "a-pic" }),
    );
    let extra = slide(&s).objects.last().expect("copy");
    assert_eq!(extra.place, None);
}

#[test]
fn m110_s2_a_place_off_a_slide_is_an_error_and_a_missing_or_doubled_one_warns() {
    let mut s = filled();
    for o in &mut s.course.scenes[0].slides[0].objects {
        o.place = Some("a-text".into());
    }
    let issues = s.course.validate();
    assert!(
        issues.iter().any(|i| i.message.contains("already fills")),
        "{issues:?}"
    );
    s.course.scenes[0].slides[0].objects[0].place = Some("gone".into());
    let issues = s.course.validate();
    assert!(
        issues.iter().any(|i| i.message.contains("unknown place")),
        "{issues:?}"
    );
    assert!(s.course.is_playable());
    s.course.masters[1].objects[0].place = Some("a-text".into());
    assert!(!s.course.is_playable());
}

#[test]
fn m110_s2_play_is_the_same_apart_from_frames() {
    let mut s = filled();
    run(
        &mut s,
        "trigger.add",
        json!({ "slide": "slide1", "trigger": {
            "when": { "event": "click", "object": "a-pic" }, "action": { "action": "change_state", "object": "a-text", "state": "hidden" } } }),
    );
    let play = |s: &Session| {
        let mut player = coursecraft_logic::Player::new(&s.course).expect("plays");
        player.handle(&coursecraft_logic::Input::Start);
        player.handle(&coursecraft_logic::Input::Click {
            object: "a-pic".into(),
        });
        format!("{:?}", player.state())
    };
    let before = play(&s);
    set(&mut s, "b", "refuse");
    assert_eq!(play(&s), before);
}

#[test]
fn m110_s2_objects_a_question_uses_are_not_content() {
    let mut s = two_designs();
    add(
        &mut s,
        "one",
        text("Paris"),
        frame(40.0, 300.0, 200.0, 60.0),
    );
    add(&mut s, "two", text("Rome"), frame(40.0, 400.0, 200.0, 60.0));
    add(
        &mut s,
        "extra",
        picture(),
        frame(700.0, 300.0, 200.0, 200.0),
    );
    run(
        &mut s,
        "question.convert_slide",
        json!({ "slide": "slide1", "type": "pick_one", "answers": ["one", "two"], "correct": ["one"] }),
    );
    let question = slide(&s).question.clone();
    let choices = [object(&s, "one").frame, object(&s, "two").frame];
    set(&mut s, "a", "keep");
    assert_eq!([object(&s, "one").frame, object(&s, "two").frame], choices);
    assert_eq!(object(&s, "extra").place.as_deref(), Some("a-pic"));
    assert_eq!(
        slide(&s).question.as_ref().map(|q| q.choices.clone()),
        question.map(|q| q.choices)
    );
}

#[test]
fn m110_s2_a_right_to_left_course_fills_places_from_the_right() {
    let mut s = session(&[(
        "two",
        &[
            ("left", "text", frame(40.0, 100.0, 500.0, 400.0)),
            ("right", "text", frame(640.0, 100.0, 500.0, 400.0)),
        ],
    )]);
    add(
        &mut s,
        "first",
        text("first"),
        frame(700.0, 100.0, 100.0, 50.0),
    );
    add(
        &mut s,
        "second",
        text("second"),
        frame(100.0, 110.0, 100.0, 50.0),
    );
    s.course.language = Some("ar".into());
    set(&mut s, "two", "refuse");
    assert_eq!(object(&s, "first").place.as_deref(), Some("right"));
    assert_eq!(object(&s, "second").place.as_deref(), Some("left"));
}

#[test]
fn m110_s2_a_pasted_object_loses_a_filled_or_missing_place() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    let mut taken = object(&s, "a-pic").clone();
    taken.id = "pasted".into();
    let mut missing = taken.clone();
    missing.place = Some("nowhere".into());
    let out = run(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": [taken, missing] }),
    );
    for id in out["ids"].as_array().expect("ids") {
        assert_eq!(object(&s, id.as_str().expect("id")).place, None);
    }
}

#[test]
fn m110_s2_a_template_keeps_places() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    run(
        &mut s,
        "template.save",
        json!({ "slide": "slide1", "title": "Saved" }),
    );
    assert!(
        s.course.templates[0]
            .objects
            .iter()
            .any(|o| o.place.is_some())
    );
    assert!(s.course.is_playable(), "{:?}", s.course.validate());
}

#[test]
fn m110_s2_master_graphics_hidden_content_still_moves() {
    let mut s = filled();
    s.course.scenes[0].slides[0].hide_master_graphics = true;
    let before = slide(&s).objects.clone();
    set(&mut s, "b", "refuse");
    assert_eq!(object(&s, "a-pic").place.as_deref(), Some("b-pic"));
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.message.contains("unknown place"))
    );
    set(&mut s, "a", "refuse");
    assert_eq!(slide(&s).objects, before);
    assert!(slide(&s).hide_master_graphics);
}

#[test]
fn m110_s2_title_fill_and_layout_edits_follow_the_moved_object() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    run(
        &mut s,
        "text.set",
        json!({ "slide": "slide1", "object": "a-title", "text": "New name" }),
    );
    assert_eq!(slide(&s).title, "New name");
    assert!(
        s.execute(
            "slide.hide_placeholder",
            &json!({ "slide": "slide1", "placeholder": "b-text" })
        )
        .is_err()
    );
    run(
        &mut s,
        "object.set_frame",
        json!({ "slide": "b", "object": "b-text", "frame": frame(500.0, 60.0, 600.0, 400.0) }),
    );
    assert_eq!(object(&s, "a-text").frame.x, 500.0);
    run(
        &mut s,
        "object.set_frame",
        json!({ "slide": "slide1", "object": "a-text", "frame": frame(1.0, 1.0, 20.0, 20.0) }),
    );
    run(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let f = object(&s, "a-text").frame;
    assert_eq!((f.x, f.y, f.w), (500.0, 60.0, 600.0));
}

#[test]
fn m110_s2_reset_after_a_full_bleed_place_still_fills_it() {
    let mut s = filled();
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "bleed", "sizes": { "media/p.png": [1600, 900] } }),
    );
    let placed = object(&s, "a-pic").clone();
    run(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    assert_eq!(object(&s, "a-pic"), &placed);
}

#[test]
fn m110_s2_partial_colour_links_and_highlights_are_kept() {
    let mut s = filled();
    for o in &mut s.course.scenes[0].slides[0].objects {
        if o.id == "a-text"
            && let ObjectKind::Text { text, runs, .. } = &mut o.kind
        {
            *text = "one two".into();
            *runs = serde_json::from_value(json!([
                { "text": "one ", "color": "#ff0000", "highlight": "#ffff00" },
                { "text": "two", "link": { "type": "url", "url": "https://example.com/" }, "underline": true }
            ]))
            .expect("runs");
        }
    }
    let ObjectKind::Text { runs: before, .. } = object(&s, "a-text").kind.clone() else {
        panic!("text")
    };
    set(&mut s, "b", "refuse");
    let ObjectKind::Text { runs, .. } = &object(&s, "a-text").kind else {
        panic!("text")
    };
    assert_eq!(runs, &before);
}

#[test]
fn m110_s2_video_fits_inside_and_text_never_takes_a_picture_place() {
    let mut s = session(&[(
        "mix",
        &[
            ("m-pic", "picture", frame(0.0, 0.0, 300.0, 300.0)),
            ("m-video", "media", frame(400.0, 100.0, 400.0, 400.0)),
            ("m-any", "content", frame(850.0, 100.0, 300.0, 300.0)),
        ],
    )]);
    add(
        &mut s,
        "clip",
        json!({ "type": "video", "src": "media/v.mp4" }),
        frame(10.0, 10.0, 160.0, 90.0),
    );
    // No title place: the box named "Title" is ordinary text.
    add(
        &mut s,
        "head",
        text("Heading"),
        frame(10.0, 200.0, 200.0, 60.0),
    );
    add(
        &mut s,
        "more",
        text("Words"),
        frame(10.0, 300.0, 200.0, 60.0),
    );
    run(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "head", "name": "Title" }),
    );
    for o in &mut s.course.scenes[0].slides[0].objects {
        if o.id == "clip" {
            o.stretch = true;
        }
    }
    let out = set(&mut s, "mix", "keep");
    let f = object(&s, "clip").frame;
    assert!((f.w / f.h - 16.0 / 9.0).abs() < 0.001, "{f:?}");
    assert_eq!((f.x, f.w), (400.0, 400.0));
    assert_eq!(object(&s, "head").place.as_deref(), Some("m-any"));
    assert_eq!(out["slides"][0]["stayed"], json!(["more"]));
}

#[test]
fn m110_s2_only_removals_the_design_has_are_kept() {
    let mut s = two_designs();
    let first = &mut s.course.scenes[0].slides[0];
    first.master = Some("a".into());
    first.hidden_placeholders = vec!["a-pic".into(), "b-pic".into()];
    set(&mut s, "b", "keep");
    assert_eq!(slide(&s).hidden_placeholders.clone(), ["b-pic"]);
}

#[test]
fn m110_s2_the_assigned_title_wins_over_a_lower_box_with_the_places_id() {
    let mut s = session(&[("only", &[("head", "title", frame(80.0, 40.0, 900.0, 90.0))])]);
    add(
        &mut s,
        "head",
        text("An old box"),
        frame(10.0, 400.0, 200.0, 60.0),
    );
    add(
        &mut s,
        "real",
        text("The name"),
        frame(10.0, 100.0, 200.0, 60.0),
    );
    run(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "real", "name": "Title" }),
    );
    set(&mut s, "only", "keep");
    let filler = s
        .course
        .slide_title_object(slide(&s))
        .map(|o| o.id.as_str());
    assert_eq!(filler, Some("real"));
}

#[test]
fn m110_s2_leftovers_keep_clears_stale_place_and_stays_valid_on_next_switch() {
    let mut s = filled();
    set(&mut s, "b", "refuse");
    assert_eq!(object(&s, "a-pic").place.as_deref(), Some("b-pic"));

    // Switch b -> small (keep): small has no title or picture place.
    set(&mut s, "small", "keep");
    assert_eq!(object(&s, "a-title").place.as_deref(), Some(""));
    assert_eq!(object(&s, "a-pic").place.as_deref(), Some(""));
    let issues = s.course.validate();
    assert!(
        !issues.iter().any(|i| i.message.contains("unknown place")),
        "unexpected unknown-place warning: {issues:?}"
    );

    // An extra picture added by hand on a slide with linked content must stay out.
    let hand_frame = frame(900.0, 500.0, 120.0, 120.0);
    add(&mut s, "hand_pic", picture(), hand_frame);
    let hand_before = object(&s, "hand_pic").frame;

    // Switch small -> bleed (keep): waiting leftovers enter the fitting free places;
    // the hand-added picture is not pulled in.
    set(&mut s, "bleed", "keep");
    assert_eq!(object(&s, "a-title").place.as_deref(), Some("e-title"));
    assert_eq!(object(&s, "a-text").place.as_deref(), Some("e-text"));
    assert_eq!(object(&s, "a-pic").place.as_deref(), Some("e-pic"));
    assert_eq!(object(&s, "hand_pic").place, None);
    assert_eq!(object(&s, "hand_pic").frame, hand_before);
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.message.contains("unknown place"))
    );

    // Same when the leftover came from an id-matched layout (a -> small -> bleed).
    let mut s2 = filled();
    set(&mut s2, "small", "keep");
    assert_eq!(object(&s2, "a-pic").place.as_deref(), Some(""));
    set(&mut s2, "bleed", "keep");
    assert_eq!(object(&s2, "a-pic").place.as_deref(), Some("e-pic"));
}

#[test]
fn m110_s2_title_from_slide_and_fresh_id_title_fill_follow_place() {
    // (a) Re-enabling title_from_slide after a design switch follows Object.place.
    let mut s = filled();
    set(&mut s, "b", "refuse");
    run(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "title": "Manual Name" }),
    );
    assert_eq!(slide(&s).title, "Manual Name");
    run(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "title_from_slide": true }),
    );
    assert_eq!(slide(&s).title, "Heading");

    // (b) Filling a title placeholder whose id is already taken by another object
    // creates a fresh id with `place` set and still syncs slide.title.
    let mut s2 = two_designs();
    add(
        &mut s2,
        "a-title",
        text("Body words"),
        frame(80.0, 180.0, 500.0, 400.0),
    );
    s2.course.scenes[0].slides[0].objects[0].place = Some("a-text".into());
    s2.course.scenes[0].slides[0].master = Some("a".into());
    s2.course.scenes[0].slides[0].title = "Slide 1".into();
    let out = run(
        &mut s2,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "a-title", "kind": text("Real Heading") }),
    );
    let new_id = out["id"].as_str().expect("id");
    assert_ne!(new_id, "a-title");
    assert_eq!(object(&s2, new_id).place.as_deref(), Some("a-title"));
    assert_eq!(slide(&s2).title, "Real Heading");
}

#[test]
fn m110_s2_partial_run_size_scaling_clamps_to_max_text_size() {
    let mut s = filled();
    for o in &mut s.course.scenes[0].slides[0].objects {
        if o.id == "a-text"
            && let ObjectKind::Text {
                text, runs, style, ..
            } = &mut o.kind
        {
            *text = "BIG small".into();
            style.size = 20.0;
            *runs = serde_json::from_value(json!([
                { "text": "BIG ", "size": 250.0 },
                { "text": "small" }
            ]))
            .expect("runs");
        }
    }
    for m in &mut s.course.masters {
        for o in &mut m.objects {
            if o.id == "b-text"
                && let ObjectKind::Text { style, .. } = &mut o.kind
            {
                style.size = 40.0;
            }
        }
    }
    set(&mut s, "b", "refuse");
    let ObjectKind::Text { runs, .. } = &object(&s, "a-text").kind else {
        panic!("text");
    };
    assert_eq!(runs[0].size, Some(coursecraft_course::MAX_TEXT_SIZE));
    assert!(s.course.is_playable(), "{:?}", s.course.validate());
}

#[test]
fn m110_s2_builtin_heading_style_wins_title_place() {
    let mut s = two_designs();
    add(
        &mut s,
        "eyebrow",
        text("Module 1"),
        frame(80.0, 40.0, 400.0, 40.0),
    );
    add(
        &mut s,
        "heading",
        text("Welcome"),
        frame(80.0, 160.0, 600.0, 80.0),
    );
    if let ObjectKind::Text { text_style, .. } = &mut s.course.scenes[0].slides[0].objects[1].kind {
        *text_style = Some("h1".into());
    }
    assert!(s.course.text_styles.is_empty());
    set(&mut s, "a", "refuse");
    assert_eq!(object(&s, "heading").place.as_deref(), Some("a-title"));
    assert_eq!(object(&s, "eyebrow").place.as_deref(), Some("a-text"));
}

#[test]
fn m110_s2_validate_warns_when_named_place_duplicates_id_match() {
    let mut s = filled();
    add(
        &mut s,
        "second_title",
        text("Other"),
        frame(80.0, 40.0, 500.0, 80.0),
    );
    s.course.scenes[0].slides[0]
        .objects
        .last_mut()
        .expect("o")
        .place = Some("a-title".into());
    let issues = s.course.validate();
    assert!(
        issues.iter().any(|i| i.message.contains("already fills")),
        "expected duplicate-place warning: {issues:?}"
    );
}

#[test]
fn m110_s2_pasted_object_with_mismatched_place_kind_drops_place() {
    let mut s = two_designs();
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": "a" }),
    );
    let pic: Object = serde_json::from_value(json!({
        "id": "p1",
        "kind": { "type": "image", "src": "media/p.png" },
        "frame": { "x": 10, "y": 10, "w": 100, "h": 100 },
        "place": "a-title"
    }))
    .expect("pic");
    let out = run(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": [pic] }),
    );
    let pasted_id = out["ids"][0].as_str().expect("id");
    assert_eq!(object(&s, pasted_id).place, None);
    assert!(!slide(&s).place_is_filled("a-title"));
    run(
        &mut s,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "a-title", "kind": text("Title") }),
    );
    assert!(slide(&s).place_is_filled("a-title"));
}
