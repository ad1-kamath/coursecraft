//! M110 s3: the built-in slide designs.

use coursecraft_course::{Color, parse_color};
use coursecraft_course::{Object, ObjectKind, PlaceholderKind, Rect, Size, Slide, contrast_ratio};
use serde_json::{Value, json};

use crate::Session;

const KEYS: [&str; 20] = [
    "cover-block",
    "cover-band",
    "cover-type",
    "section-fill",
    "section-number",
    "margin-title",
    "text-panel",
    "two-cards",
    "three-cards",
    "two-columns",
    "compare",
    "picture-edge",
    "picture-top",
    "picture-full",
    "picture-pair",
    "quote",
    "big-number",
    "steps-three",
    "steps-four",
    "closing",
];

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn blank() -> Session {
    Session::blank("Course")
}

fn json_of(s: &Session) -> String {
    serde_json::to_string(&s.course).expect("json")
}

fn apply(s: &mut Session, key: &str) -> Value {
    run(
        s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": format!("builtin:{key}") }),
    )
}

fn layout<'a>(s: &'a Session, id: &str) -> &'a Slide {
    s.course
        .master(id)
        .unwrap_or_else(|| panic!("no layout {id}"))
}

fn layout_count(s: &Session) -> usize {
    s.course
        .masters
        .iter()
        .filter(|m| m.master.is_some())
        .count()
}

fn places(slide: &Slide) -> Vec<&Object> {
    slide
        .objects
        .iter()
        .filter(|o| o.is_placeholder())
        .collect()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w - 0.01
        && b.x < a.x + a.w - 0.01
        && a.y < b.y + b.h - 0.01
        && b.y < a.y + a.h - 0.01
}

fn contains(a: Rect, b: Rect) -> bool {
    a.x <= b.x + 0.01
        && a.y <= b.y + 0.01
        && a.x + a.w >= b.x + b.w - 0.01
        && a.y + a.h >= b.y + b.h - 0.01
}

/// A course with the given slide size and every design's layout, and the layout ids.
fn all_designs(w: u32, h: u32) -> (Session, Vec<String>) {
    let mut s = blank();
    s.course.slide_size = Size { w, h };
    let ids = KEYS
        .iter()
        .map(|key| {
            apply(&mut s, key);
            s.course
                .play_slide("slide1")
                .and_then(|sl| sl.master.clone())
                .expect("a layout")
        })
        .collect();
    (s, ids)
}

#[test]
fn m110_s3_using_a_design_adds_its_layout_in_one_undo_step() {
    let mut s = blank();
    let before = json_of(&s);
    let steps = s.undo_names().len();
    let out = apply(&mut s, "cover-block");
    assert_eq!(out["slides"][0]["design"], "design-cover-block");
    assert_eq!(layout(&s, "design-cover-block").title, "Cover block");
    assert!(s.course.is_layout("design-cover-block"));
    assert_eq!(s.undo_names().len(), steps + 1);
    s.undo().unwrap_or_else(|e| panic!("undo: {e}"));
    assert_eq!(json_of(&s), before);
}

#[test]
fn m110_s3_a_second_use_reuses_the_layout_as_the_author_left_it() {
    let mut s = blank();
    apply(&mut s, "two-cards");
    let edited = s
        .course
        .masters
        .iter_mut()
        .find(|m| m.id == "design-two-cards")
        .expect("layout");
    edited.title = "Mine".into();
    edited.objects.retain(|o| o.is_placeholder());
    let kept = layout(&s, "design-two-cards").clone();
    run(&mut s, "slide.add", json!({ "title": "Two" }));
    let last = s.course.slides().last().expect("slide").id.clone();
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": [last], "design": "builtin:two-cards" }),
    );
    assert_eq!(layout_count(&s), 1);
    assert_eq!(layout(&s, "design-two-cards"), &kept);
}

#[test]
fn m110_s3_asking_whether_a_design_fits_changes_nothing() {
    let mut s = blank();
    let before = json_of(&s);
    let steps = s.undo_names().len();
    let out = run(
        &mut s,
        "slide.design_fit",
        json!({ "slide": "slide1", "design": "builtin:margin-title" }),
    );
    assert_eq!(out["designs"][0]["design"], "builtin:margin-title");
    assert_eq!(out["designs"][0]["title"], "Side title");
    assert_eq!(out["designs"][0]["fits"], true);
    assert_eq!(json_of(&s), before);
    assert_eq!(s.undo_names().len(), steps);
}

#[test]
fn m110_s3_a_refused_change_leaves_no_layout_behind() {
    let mut s = blank();
    for (i, id) in ["p1", "p2"].into_iter().enumerate() {
        run(
            &mut s,
            "object.add",
            json!({ "slide": "slide1", "id": id,
                "kind": { "type": "image", "src": "media/p.png", "alt": "A" },
                "frame": { "x": 100.0 * i as f32, "y": 0.0, "w": 90.0, "h": 90.0 } }),
        );
    }
    let before = json_of(&s);
    let error = s
        .execute(
            "slide.set_design",
            &json!({ "slides": ["slide1"], "design": "builtin:margin-title" }),
        )
        .expect_err("two pictures do not fit one content place");
    assert!(error.to_string().contains("does not fit"), "{error}");
    assert_eq!(json_of(&s), before);
}

#[test]
fn m110_s3_an_id_already_in_use_gets_a_numbered_layout_that_is_found_again() {
    let mut s = blank();
    run(
        &mut s,
        "slide.add",
        json!({ "title": "x", "id": "design-two-cards" }),
    );
    apply(&mut s, "two-cards");
    assert!(s.course.is_layout("design-two-cards-2"));
    apply(&mut s, "two-cards");
    assert_eq!(layout_count(&s), 1);
}

#[test]
fn m110_s3_each_master_family_gets_its_own_layout() {
    let mut s = blank();
    run(&mut s, "master.add", json!({ "title": "One" }));
    run(&mut s, "master.add", json!({ "title": "Two" }));
    let second = s.course.masters[1].id.clone();
    run(&mut s, "slide.add", json!({ "title": "b", "id": "other" }));
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["other"], "master": second }),
    );
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1", "other"], "design": "builtin:two-cards" }),
    );
    let used: Vec<String> = ["slide1", "other"]
        .iter()
        .map(|id| {
            s.course
                .play_slide(id)
                .and_then(|sl| sl.master.clone())
                .expect("layout")
        })
        .collect();
    assert_ne!(used[0], used[1]);
    assert_eq!(
        layout(&s, &used[1]).master.as_deref(),
        Some(second.as_str())
    );
}

#[test]
fn m110_s3_a_course_without_a_master_gets_one_with_the_design() {
    let mut s = blank();
    s.course.masters.clear();
    apply(&mut s, "picture-edge");
    assert_eq!(s.course.masters.len(), 2);
    assert!(s.course.is_layout("design-picture-edge"));
}

#[test]
fn m110_s3_a_new_slide_can_start_on_a_design() {
    let mut s = blank();
    let steps = s.undo_names().len();
    let out = run(
        &mut s,
        "slide.add_with_layout",
        json!({ "layout": "builtin:cover-block", "after": "slide1" }),
    );
    let id = out["id"].as_str().expect("id");
    let slide = s.course.play_slide(id).expect("slide");
    assert_eq!(slide.master.as_deref(), Some("design-cover-block"));
    assert!(slide.place_is_filled("title"));
    assert_eq!(s.undo_names().len(), steps + 1);
}

#[test]
fn m110_s3_a_design_name_that_does_not_exist_is_refused() {
    let mut s = blank();
    let before = json_of(&s);
    let long = format!("builtin:{}", "x".repeat(100_000));
    for name in [
        "builtin:",
        "builtin:nope",
        "builtin:cover-block-2",
        "builtin:../cover-block",
        long.as_str(),
    ] {
        for (command, params) in [
            (
                "slide.set_design",
                json!({ "slides": ["slide1"], "design": name }),
            ),
            (
                "slide.design_fit",
                json!({ "slide": "slide1", "design": name }),
            ),
            ("slide.add_with_layout", json!({ "layout": name })),
        ] {
            assert!(s.execute(command, &params).is_err(), "{command} {name}");
        }
    }
    assert_eq!(json_of(&s), before);
}

const SIZES: [(u32, u32); 6] = [
    (1280, 720),
    (960, 720),
    (720, 1280),
    (1920, 1080),
    (1024, 1024),
    (640, 360),
];

#[test]
fn m110_s3_places_stay_on_the_slide_and_apart_at_every_size() {
    let hostile = [(1, 1), (4000, 10), (10, 4000), (100_000, 100_000)];
    for (w, h) in SIZES.into_iter().chain(hostile) {
        let (s, ids) = all_designs(w, h);
        let page = Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        };
        for id in &ids {
            let l = layout(&s, id);
            for o in &l.objects {
                let f = o.frame;
                assert!(
                    [f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite()) && contains(page, f),
                    "{w}x{h} {id} {}: {f:?}",
                    o.id
                );
            }
            if !SIZES.contains(&(w, h)) {
                continue;
            }
            let places = places(l);
            for (i, a) in places.iter().enumerate() {
                for b in places.iter().skip(i + 1) {
                    // The full-picture design puts its title and text over the picture.
                    let over_picture = id.ends_with("picture-full")
                        && [a, b]
                            .iter()
                            .any(|p| p.placeholder == Some(PlaceholderKind::Picture));
                    assert!(
                        over_picture || !overlaps(a.frame, b.frame),
                        "{w}x{h} {id} {} {}",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }
}

#[test]
fn m110_s3_no_decoration_edge_crosses_a_text_place() {
    for (w, h) in SIZES {
        let (s, ids) = all_designs(w, h);
        for id in &ids {
            let l = layout(&s, id);
            for place in places(l) {
                if place.placeholder == Some(PlaceholderKind::Picture) {
                    continue;
                }
                for deco in l.objects.iter().filter(|o| !o.is_placeholder()) {
                    assert!(
                        !overlaps(deco.frame, place.frame) || contains(deco.frame, place.frame),
                        "{w}x{h} {id}: {} crosses {}",
                        deco.id,
                        place.id
                    );
                }
            }
        }
    }
}

#[test]
fn m110_s3_decoration_is_locked_shapes_marked_decorative() {
    let (s, ids) = all_designs(1280, 720);
    for id in &ids {
        let decoration: Vec<&Object> = layout(&s, id)
            .objects
            .iter()
            .filter(|o| !o.is_placeholder())
            .collect();
        assert!(!decoration.is_empty(), "{id}");
        for o in decoration {
            assert!(
                o.locked && o.decorative && !o.name.is_empty(),
                "{id} {}",
                o.id
            );
            assert!(
                matches!(
                    o.kind,
                    ObjectKind::Shape {
                        fill_style: None,
                        ..
                    } | ObjectKind::Path { .. }
                ),
                "{id} {}",
                o.id
            );
        }
    }
}

#[test]
fn m110_s3_designs_add_no_validation_issue() {
    for (w, h) in SIZES {
        let clean = blank().course.validate().len();
        let (s, _) = all_designs(w, h);
        let issues = s.course.validate();
        assert_eq!(issues.len(), clean, "{w}x{h}: {issues:?}");
    }
}

#[test]
fn m110_s3_a_theme_with_unset_slots_still_gives_readable_text() {
    let (s, ids) = all_designs(1280, 720);
    assert!(s.course.theme.background_2.is_none());
    for id in &ids {
        let l = layout(&s, id);
        for place in places(l) {
            let ObjectKind::Text { style, .. } = &place.kind else {
                continue;
            };
            let own = match &place.kind {
                ObjectKind::Text { fill, .. } => fill.as_ref(),
                _ => None,
            };
            let under: Option<&Color> = own.or_else(|| {
                l.objects
                    .iter()
                    .filter(|o| contains(o.frame, place.frame))
                    .filter_map(|o| match &o.kind {
                        ObjectKind::Shape { fill, .. } => Some(fill),
                        _ => None,
                    })
                    .next_back()
            });
            let under = under.unwrap_or_else(|| s.course.slide_background(l));
            let ratio = contrast_ratio(
                parse_color(&style.color).expect("text"),
                parse_color(under).expect("fill"),
            );
            assert!(ratio >= 4.5, "{id} {}: {ratio}", place.id);
        }
    }
}

#[test]
fn m110_s3_the_list_counts_each_designs_places_and_changes_nothing() {
    let mut s = blank();
    let before = json_of(&s);
    let out = run(&mut s, "design.list", json!({}));
    let list = out["designs"].as_array().expect("designs");
    let keys: Vec<&str> = list.iter().filter_map(|d| d["key"].as_str()).collect();
    assert_eq!(keys, KEYS);
    assert_eq!(list[0]["group"], "Titles");
    assert_eq!(list[0]["places"]["picture"], 1);
    assert_eq!(list[7]["key"], "two-cards");
    assert_eq!(list[7]["places"]["content"], 2);
    assert_eq!(list[7]["places"]["title"], 1);
    assert_eq!(json_of(&s), before);
}

#[test]
fn m110_s3_audit_master_opaque_card_shapes_gradient_and_questions() {
    use coursecraft_course::{AuditSeverity, ContrastStatus, Course, check_selection_contrast};

    // Case A: opaque white card over a master background image resolves cleanly for both
    // readable text (no false alarm) and unreadable text (error caught).
    let card_over_image = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{
                "id": "m", "title": "Master", "duration_ms": 3000,
                "objects": [{
                    "id": "bg-pic", "decorative": true,
                    "frame": { "x": 0, "y": 0, "w": 1280, "h": 720 },
                    "kind": { "type": "image", "src": "media/bg.jpg", "alt": "" }
                }]
            }],
            "scenes": [{
                "id": "s1", "title": "Scene",
                "slides": [{
                    "id": "slide1", "title": "Slide", "duration_ms": 3000, "master": "m",
                    "objects": [
                        {
                            "id": "card", "decorative": true,
                            "frame": { "x": 100, "y": 100, "w": 600, "h": 400 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" }
                        },
                        {
                            "id": "good-text",
                            "frame": { "x": 120, "y": 120, "w": 400, "h": 60 },
                            "kind": { "type": "text", "text": "Readable", "style": { "color": "#111111", "size": 24 } }
                        },
                        {
                            "id": "bad-text",
                            "frame": { "x": 120, "y": 220, "w": 400, "h": 60 },
                            "kind": { "type": "text", "text": "Unreadable", "style": { "color": "#EEEEEE", "size": 24 } }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");
    let findings_a = card_over_image.audit().findings;
    assert!(
        !findings_a
            .iter()
            .any(|f| f.object.as_deref() == Some("good-text") && f.check.contains("contrast")),
        "readable text on opaque card over master image must have no contrast finding: {findings_a:?}"
    );
    assert!(
        findings_a.iter().any(|f| {
            f.object.as_deref() == Some("bad-text")
                && f.check == "contrast"
                && f.severity == AuditSeverity::Error
        }),
        "unreadable text on opaque card over master image must fail contrast: {findings_a:?}"
    );
    let sl_a = card_over_image.slide("slide1").expect("slide");
    assert_eq!(
        check_selection_contrast(&card_over_image, sl_a, "good-text").status,
        ContrastStatus::Pass
    );
    assert_eq!(
        check_selection_contrast(&card_over_image, sl_a, "bad-text").status,
        ContrastStatus::Fail
    );

    // Case B: master ellipse, rotated rectangle, and closed filled path are all treated as
    // unknown backdrops rather than opaque axis-aligned rectangles or ignored.
    let shapes_and_path = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{
                "id": "m", "title": "Master", "duration_ms": 3000,
                "objects": [
                    {
                        "id": "oval", "decorative": true,
                        "frame": { "x": 0, "y": 0, "w": 400, "h": 400 },
                        "kind": { "type": "shape", "shape": "ellipse", "fill": "#101010" }
                    },
                    {
                        "id": "rotated", "decorative": true, "rotation": 45.0,
                        "frame": { "x": 450, "y": 50, "w": 200, "h": 200 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#101010" }
                    },
                    {
                        "id": "dark-path", "decorative": true,
                        "frame": { "x": 750, "y": 0, "w": 400, "h": 400 },
                        "kind": {
                            "type": "path",
                            "points": [{"x":0,"y":0},{"x":1,"y":0},{"x":1,"y":1},{"x":0,"y":1}],
                            "closed": true, "fill": "#101010", "outline": {"color":"#101010","width":0}
                        }
                    }
                ]
            }],
            "scenes": [{
                "id": "s1", "title": "Scene",
                "slides": [{
                    "id": "slide1", "title": "Slide", "duration_ms": 3000, "master": "m",
                    "objects": [
                        {
                            "id": "on-oval-corner",
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
                            "kind": { "type": "text", "text": "Corner", "style": { "color": "#FFFFFF", "size": 20 } }
                        },
                        {
                            "id": "on-rotated",
                            "frame": { "x": 470, "y": 70, "w": 100, "h": 40 },
                            "kind": { "type": "text", "text": "Tilted", "style": { "color": "#FFFFFF", "size": 20 } }
                        },
                        {
                            "id": "on-dark-path",
                            "frame": { "x": 800, "y": 50, "w": 300, "h": 60 },
                            "kind": { "type": "text", "text": "Dark on dark", "style": { "color": "#111111", "size": 20 } }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");
    let findings_b = shapes_and_path.audit().findings;
    let sl_b = shapes_and_path.slide("slide1").expect("slide");
    for oid in ["on-oval-corner", "on-rotated", "on-dark-path"] {
        assert!(
            findings_b
                .iter()
                .any(|f| f.object.as_deref() == Some(oid) && f.check == "contrast-unknown"),
            "{oid} must report contrast-unknown: {findings_b:?}"
        );
        assert!(
            matches!(
                check_selection_contrast(&shapes_and_path, sl_b, oid).status,
                ContrastStatus::Unknown { .. }
            ),
            "{oid} selection check must be Unknown"
        );
    }

    // Case C: question slide on builtin:section-fill (white text on solid master panel) has no
    // false contrast error; unreadable prompt text on that same panel IS flagged.
    let mut s = blank();
    let qid = run(
        &mut s,
        "slide.add_from_layout",
        json!({ "layout": "question" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": [qid], "design": "builtin:section-fill", "leftovers": "keep" }),
    );
    let q_errors: Vec<_> = s
        .course
        .audit()
        .findings
        .into_iter()
        .filter(|f| f.slide.as_deref() == Some(qid.as_str()) && f.check.contains("contrast"))
        .collect();
    assert!(
        q_errors.is_empty(),
        "readable question on section-fill must have no contrast finding: {q_errors:?}"
    );
    let panel_color = s
        .course
        .master("design-section-fill")
        .expect("layout")
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Shape { fill, .. } if o.id == "deco-field" => Some(fill.clone()),
            _ => None,
        })
        .expect("deco-field");
    if let Some(q) = s
        .course
        .play_slide_mut(&qid)
        .and_then(|sl| sl.question.as_mut())
        && let Some(style) = q.prompt_style.as_mut()
    {
        style.color = panel_color;
    }
    assert!(
        s.course.audit().findings.iter().any(|f| {
            f.slide.as_deref() == Some(qid.as_str())
                && f.check == "contrast"
                && f.severity == AuditSeverity::Error
        }),
        "unreadable question prompt on section-fill panel must fail contrast"
    );

    // Case D: master background_fill gradient reports contrast-unknown in both audit and
    // selection check.
    let gradient_master = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{
                "id": "m", "title": "Master", "duration_ms": 3000,
                "background": "#FFFFFF",
                "background_fill": {
                    "type": "linear", "angle": 90.0,
                    "stops": [{"position": 0.0, "color": "#000000"}, {"position": 1.0, "color": "#111111"}]
                },
                "objects": []
            }],
            "scenes": [{
                "id": "s1", "title": "Scene",
                "slides": [{
                    "id": "slide1", "title": "Slide", "duration_ms": 3000, "master": "m",
                    "objects": [{
                        "id": "t1",
                        "frame": { "x": 100, "y": 100, "w": 400, "h": 60 },
                        "kind": { "type": "text", "text": "Dark on gradient", "style": { "color": "#111111", "size": 24 } }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");
    assert!(
        gradient_master
            .audit()
            .findings
            .iter()
            .any(|f| f.object.as_deref() == Some("t1") && f.check == "contrast-unknown"),
        "text over master gradient must report contrast-unknown"
    );
    assert!(matches!(
        check_selection_contrast(
            &gradient_master,
            gradient_master.slide("slide1").expect("slide"),
            "t1"
        )
        .status,
        ContrastStatus::Unknown { .. }
    ));
}
