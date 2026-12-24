//! M110 s4: the full set of built-in designs, theme redraws, filling places and
//! right-to-left courses.

use coursecraft_course::{Object, ObjectKind, PlaceholderKind, Rect, Size, Slide, Theme};
use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn blank() -> Session {
    Session::blank("Course")
}

fn keys(s: &mut Session) -> Vec<String> {
    run(s, "design.list", json!({}))["designs"]
        .as_array()
        .expect("designs")
        .iter()
        .filter_map(|d| d["key"].as_str().map(str::to_owned))
        .collect()
}

/// Add a slide on `key`; returns the slide id and its layout.
fn add(s: &mut Session, key: &str) -> (String, Slide) {
    let out = run(
        s,
        "slide.add_with_layout",
        json!({ "layout": format!("builtin:{key}") }),
    );
    let id = out["id"].as_str().expect("id").to_owned();
    let master = s
        .course
        .slide(&id)
        .and_then(|sl| sl.master.clone())
        .expect("layout");
    let layout = s.course.master(&master).expect("layout").clone();
    (id, layout)
}

fn place<'a>(layout: &'a Slide, id: &str) -> &'a Object {
    layout
        .objects
        .iter()
        .find(|o| o.id == id)
        .unwrap_or_else(|| panic!("no place {id}"))
}

fn fill(s: &mut Session, slide: &str, place: &str, text: &str) {
    run(
        s,
        "slide.fill_placeholder",
        json!({ "slide": slide, "placeholder": place,
                "kind": { "type": "text", "text": text } }),
    );
}

fn frame_of(s: &Session, slide: &str, place: &str) -> Rect {
    let slide = s.course.slide(slide).expect("slide");
    slide
        .place_claimants(place)
        .next()
        .unwrap_or_else(|| panic!("nothing in {place}"))
        .frame
}

fn image(s: &Session, slide: &str) -> (Rect, bool) {
    let slide = s.course.slide(slide).expect("slide");
    slide
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Image { crop, .. } => Some((o.frame, crop.is_some())),
            _ => None,
        })
        .expect("image")
}

fn picture(size: Option<[f32; 2]>) -> Value {
    let mut params = json!({ "placeholder": "picture",
        "kind": { "type": "image", "src": "media/p.png", "alt": "A" } });
    if let Some(size) = size {
        params["size"] = json!(size);
    }
    params
}

#[test]
fn m110_s4_filling_a_full_bleed_place_with_a_known_size_crops_to_fill_it() {
    let mut s = blank();
    let (id, layout) = add(&mut s, "cover-block");
    let mut params = picture(Some([4000.0, 1000.0]));
    params["slide"] = json!(id);
    run(&mut s, "slide.fill_placeholder", params);
    let (frame, cropped) = image(&s, &id);
    assert!(cropped);
    assert_eq!(frame, place(&layout, "picture").frame);
}

#[test]
fn m110_s4_filling_without_a_size_leaves_the_picture_uncropped() {
    let mut s = blank();
    let (id, _) = add(&mut s, "cover-block");
    let mut params = picture(None);
    params["slide"] = json!(id);
    run(&mut s, "slide.fill_placeholder", params);
    assert!(!image(&s, &id).1);
}

#[test]
fn m110_s4_a_hostile_picture_size_is_refused() {
    let mut s = blank();
    let (id, _) = add(&mut s, "cover-block");
    let before = serde_json::to_string(&s.course).expect("json");
    for size in [
        json!([0, 100]),
        json!([-5, 100]),
        json!([1e39, 100]),
        json!([100]),
        json!("big"),
        json!([100, 100, 100]),
    ] {
        let mut params = picture(None);
        params["slide"] = json!(id);
        params["size"] = size.clone();
        assert!(
            s.execute("slide.fill_placeholder", &params).is_err(),
            "{size}"
        );
    }
    assert_eq!(serde_json::to_string(&s.course).expect("json"), before);
}

fn dark() -> Theme {
    serde_json::from_value(json!({
        "background": "#101010", "background_2": "#303038", "text": "#f0f0f0",
        "accent": "#ffc040", "accent_2": "#40c0ff"
    }))
    .expect("theme")
}

#[test]
fn m110_s4_a_new_theme_redraws_an_untouched_design_as_if_built_in_it() {
    let mut s = blank();
    let (id, _) = add(&mut s, "margin-title");
    fill(&mut s, &id, "content", "Check it first.");
    let mut saved = s.course.clone();
    saved = serde_json::from_str(&serde_json::to_string(&saved).expect("json")).expect("load");
    let preview = crate::apply_theme(&saved, &dark()).expect("recolour").0;
    run(
        &mut s,
        "theme.apply",
        serde_json::to_value(dark()).expect("theme"),
    );
    let mut fresh = blank();
    fresh.course.theme = dark();
    let (_, built) = add(&mut fresh, "margin-title");
    assert_eq!(
        s.course.slide(&id).expect("slide").objects,
        preview.slide(&id).expect("slide").objects
    );
    let now = s.course.master("design-margin-title").expect("layout");
    assert_eq!(now.objects, built.objects);
    assert_eq!(
        now.objects,
        preview
            .master("design-margin-title")
            .expect("layout")
            .objects
    );
}

#[test]
fn m110_s4_a_design_the_author_edited_keeps_its_shapes_when_the_theme_changes() {
    let mut s = blank();
    add(&mut s, "margin-title");
    let layout = s
        .course
        .masters
        .iter_mut()
        .find(|m| m.id == "design-margin-title")
        .expect("layout");
    for o in &mut layout.objects {
        if o.id == "deco-band" {
            o.frame.w = 100.0;
        }
    }
    run(
        &mut s,
        "theme.apply",
        serde_json::to_value(dark()).expect("theme"),
    );
    let band = s
        .course
        .master("design-margin-title")
        .expect("layout")
        .objects
        .iter()
        .find(|o| o.id == "deco-band")
        .expect("band");
    assert_eq!(band.frame.w, 100.0);
}

#[test]
fn m110_s4_every_design_hides_the_parent_masters_objects() {
    let mut s = blank();
    for key in keys(&mut s) {
        let (_, layout) = add(&mut s, &key);
        assert!(layout.hide_master_graphics, "{key}");
    }
}

#[test]
fn m110_s4_the_twenty_designs_have_their_own_keys_titles_and_places() {
    let mut s = blank();
    let keys = keys(&mut s);
    assert_eq!(keys.len(), 20);
    let mut titles = Vec::new();
    for key in &keys {
        let (_, layout) = add(&mut s, key);
        titles.push(layout.title.clone());
        let mut ids: Vec<&str> = layout.objects.iter().map(|o| o.id.as_str()).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "{key} has two objects of one id");
        for o in layout.objects.iter().filter(|o| o.is_placeholder()) {
            assert!(!o.name.is_empty(), "{key} {}", o.id);
        }
    }
    titles.sort_unstable();
    titles.dedup();
    assert_eq!(titles.len(), 20);
}

#[test]
fn m110_s4_every_design_is_valid_and_on_the_slide_at_extreme_sizes() {
    for (w, h) in [(1, 1), (1280, 720), (10_000, 10), (10, 10_000), (8192, 1)] {
        for language in [None, Some("he".to_owned())] {
            let mut s = blank();
            s.course.slide_size = Size { w, h };
            s.course.language = language;
            let clean = s.course.validate().len();
            for key in keys(&mut s) {
                let (_, layout) = add(&mut s, &key);
                // Places do not overlap, but for the full picture's title and text over it.
                let short = w.min(h) as f32 * 1e-4;
                let places: Vec<&Object> = layout
                    .objects
                    .iter()
                    .filter(|o| o.is_placeholder())
                    .collect();
                for (i, a) in places.iter().enumerate() {
                    for b in places.iter().skip(i + 1) {
                        let (p, q) = (a.frame, b.frame);
                        let apart = p.x + p.w <= q.x + short
                            || q.x + q.w <= p.x + short
                            || p.y + p.h <= q.y + short
                            || q.y + q.h <= p.y + short;
                        let over_picture = key == "picture-full"
                            && [a, b]
                                .iter()
                                .any(|p| p.placeholder == Some(PlaceholderKind::Picture));
                        assert!(apart || over_picture, "{w}x{h} {key} {} {}", a.id, b.id);
                    }
                }
                for o in &layout.objects {
                    let f = o.frame;
                    assert!(
                        [f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite())
                            && f.x >= 0.0
                            && f.y >= 0.0
                            && f.w > 0.0
                            && f.h > 0.0
                            && f.x + f.w <= w as f32 * 1.000_01
                            && f.y + f.h <= h as f32 * 1.000_01,
                        "{w}x{h} {key} {}: {f:?}",
                        o.id
                    );
                }
            }
            let issues = s.course.validate();
            assert_eq!(
                issues.len(),
                clean,
                "{w}x{h}: {:?}",
                &issues[..issues.len().min(6)]
            );
        }
    }
}

#[test]
fn m110_s4_a_right_to_left_course_gets_the_mirror_image() {
    let mut ltr = blank();
    let mut rtl = blank();
    rtl.course.language = Some("ar".into());
    let width = ltr.course.slide_size.w as f32;
    for key in keys(&mut ltr) {
        let (_, a) = add(&mut ltr, &key);
        let (_, b) = add(&mut rtl, &key);
        assert_eq!(a.objects.len(), b.objects.len(), "{key}");
        for (a, b) in a.objects.iter().zip(&b.objects) {
            assert_eq!(a.id, b.id, "{key}");
            assert!(
                (width - a.frame.x - a.frame.w - b.frame.x).abs() < 0.5,
                "{key} {}: {:?} {:?}",
                a.id,
                a.frame,
                b.frame
            );
        }
    }
}

#[test]
fn m110_s4_body_text_goes_to_the_main_place_not_a_side_place() {
    for (key, main) in [
        ("closing", "content"),
        ("big-number", "content"),
        ("section-number", "content"),
        ("quote", "quote"),
        ("steps-three", "content"),
    ] {
        let mut s = blank();
        // The quote design has no title place: a lone text is the quotation.
        if key != "quote" {
            run(
                &mut s,
                "object.add",
                json!({ "slide": "slide1", "id": "heading-text",
                    "kind": { "type": "text", "text": "Ladders", "style": { "size": 48.0 } },
                    "frame": { "x": 60.0, "y": 20.0, "w": 900.0, "h": 90.0 } }),
            );
        }
        run(
            &mut s,
            "object.add",
            json!({ "slide": "slide1", "id": "body",
                    "kind": { "type": "text", "text": "Check the ladder before you climb." },
                    "frame": { "x": 100.0, "y": 300.0, "w": 900.0, "h": 200.0 } }),
        );
        run(
            &mut s,
            "slide.set_design",
            json!({ "slides": ["slide1"], "design": format!("builtin:{key}") }),
        );
        let body = s
            .course
            .slide("slide1")
            .and_then(|sl| sl.objects.iter().find(|o| o.id == "body"))
            .expect("body");
        assert_eq!(body.place.as_deref().unwrap_or(&body.id), main, "{key}");
    }
}

#[test]
fn m110_s4_places_filled_in_any_order_are_read_in_the_designs_order() {
    let mut s = blank();
    let (id, _) = add(&mut s, "compare");
    for place in ["content2", "heading2", "content", "heading"] {
        fill(&mut s, &id, place, place);
    }
    let order: Vec<String> = s
        .course
        .slide(&id)
        .expect("slide")
        .objects
        .iter()
        .map(|o| o.place.clone().unwrap_or_else(|| o.id.clone()))
        .filter(|p| p != "title")
        .collect();
    assert_eq!(order, ["heading", "content", "heading2", "content2"]);
    assert!(frame_of(&s, &id, "content").x < frame_of(&s, &id, "content2").x);
}

#[test]
fn m110_s4_built_in_designs_validate_on_1440p_4k_and_8k_slides() {
    for (w, h) in [(2560, 1440), (3840, 2160), (7680, 4320)] {
        let mut s = blank();
        s.course.slide_size = Size { w, h };
        let clean = s.course.validate().len();
        for key in keys(&mut s) {
            let (sid, layout) = add(&mut s, &key);
            for o in &layout.objects {
                if let ObjectKind::Text { style, .. } = &o.kind {
                    assert!(
                        style.size <= coursecraft_course::MAX_TEXT_SIZE,
                        "{w}x{h} {key} {}: size {} > MAX_TEXT_SIZE",
                        o.id,
                        style.size
                    );
                }
            }
            // Switching design at large sizes must also validate cleanly.
            run(
                &mut s,
                "slide.set_design",
                json!({ "slides": [sid], "design": format!("builtin:{key}") }),
            );
        }
        let issues = s.course.validate();
        assert_eq!(
            issues.len(),
            clean,
            "{w}x{h} validation issues: {:?}",
            &issues[..issues.len().min(6)]
        );
    }
}

#[test]
fn m110_s4_order_by_places_keeps_free_object_z_order_and_groups() {
    // Case A: free button placed above picture in cover-block stays above picture when title is filled.
    let mut s = blank();
    let (sid, _) = add(&mut s, "cover-block");
    run(
        &mut s,
        "object.delete",
        json!({ "slide": sid, "object": "title" }),
    );
    let mut pic = picture(Some([1600.0, 900.0]));
    pic["slide"] = json!(sid);
    run(&mut s, "slide.fill_placeholder", pic);
    let badge_id = run(
        &mut s,
        "object.add",
        json!({
            "slide": sid,
            "kind": { "type": "button", "label": "Learn more" },
            "frame": { "x": 800, "y": 500, "w": 200, "h": 50 }
        }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    fill(&mut s, &sid, "title", "Safety");
    let order: Vec<&str> = s
        .course
        .slide(&sid)
        .expect("slide")
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    let title_idx = order.iter().position(|&id| id == "title").expect("title");
    let pic_idx = order
        .iter()
        .position(|&id| id == "picture")
        .expect("picture");
    let badge_idx = order
        .iter()
        .position(|&id| id == badge_id.as_str())
        .expect("badge");
    assert!(title_idx < pic_idx, "reading order expected: {order:?}");
    assert!(
        pic_idx < badge_idx,
        "free button must stay above picture: {order:?}"
    );

    // Case B: grouped picture never moves when another place is filled.
    let mut s2 = blank();
    let (sid2, _) = add(&mut s2, "cover-block");
    run(
        &mut s2,
        "object.delete",
        json!({ "slide": sid2, "object": "title" }),
    );
    let mut pic2 = picture(None);
    pic2["slide"] = json!(sid2);
    run(&mut s2, "slide.fill_placeholder", pic2);
    let shape_id = run(
        &mut s2,
        "object.add",
        json!({
            "slide": sid2,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
            "frame": { "x": 800, "y": 500, "w": 60, "h": 60 }
        }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &mut s2,
        "object.group",
        json!({ "slide": sid2, "objects": ["picture", shape_id] }),
    );
    let before_grp: Vec<(usize, String)> = s2
        .course
        .slide(&sid2)
        .expect("slide")
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.group.is_some())
        .map(|(i, o)| (i, o.id.clone()))
        .collect();
    fill(&mut s2, &sid2, "title", "Safety");
    let after_grp: Vec<(usize, String)> = s2
        .course
        .slide(&sid2)
        .expect("slide")
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.group.is_some())
        .map(|(i, o)| (i, o.id.clone()))
        .collect();
    assert_eq!(after_grp, before_grp, "grouped objects must never move");

    // Case C: when two pictures sit on opposite sides of a free object and switching design
    // wants them reversed, reading order gives way so the free object keeps its stack order
    // relative to both pictures.
    let mut s3 = blank();
    run(
        &mut s3,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic_right",
            "kind": { "type": "image", "src": "media/r.png", "alt": "Right" },
            "frame": { "x": 700, "y": 100, "w": 300, "h": 200 }
        }),
    );
    run(
        &mut s3,
        "object.add",
        json!({
            "slide": "slide1", "id": "free_btn",
            "kind": { "type": "button", "label": "Next" },
            "frame": { "x": 500, "y": 500, "w": 160, "h": 50 }
        }),
    );
    run(
        &mut s3,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic_left",
            "kind": { "type": "image", "src": "media/l.png", "alt": "Left" },
            "frame": { "x": 100, "y": 100, "w": 300, "h": 200 }
        }),
    );
    run(
        &mut s3,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:picture-pair" }),
    );
    let ids3: Vec<&str> = s3
        .course
        .slide("slide1")
        .expect("slide")
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids3, ["pic_right", "free_btn", "pic_left"]);

    // Case D: switching to picture-full with a free button below picture keeps button below
    // picture while still moving title above picture.
    let mut s4 = blank();
    run(
        &mut s4,
        "object.add",
        json!({
            "slide": "slide1", "id": "t1",
            "kind": { "type": "text", "text": "Heading" },
            "frame": { "x": 80, "y": 60, "w": 500, "h": 80 }
        }),
    );
    run(
        &mut s4,
        "object.add",
        json!({
            "slide": "slide1", "id": "free_btn",
            "kind": { "type": "button", "label": "Action" },
            "frame": { "x": 500, "y": 500, "w": 160, "h": 50 }
        }),
    );
    run(
        &mut s4,
        "object.add",
        json!({
            "slide": "slide1", "id": "p1",
            "kind": { "type": "image", "src": "media/p.png", "alt": "Photo" },
            "frame": { "x": 100, "y": 200, "w": 400, "h": 300 }
        }),
    );
    run(
        &mut s4,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:picture-full" }),
    );
    let ids4: Vec<&str> = s4
        .course
        .slide("slide1")
        .expect("slide")
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    let btn_i = ids4.iter().position(|&id| id == "free_btn").expect("btn");
    let p_i = ids4.iter().position(|&id| id == "p1").expect("p1");
    let t_i = ids4.iter().position(|&id| id == "t1").expect("t1");
    assert!(btn_i < p_i, "free button stayed below picture: {ids4:?}");
    assert!(p_i < t_i, "title sits above picture: {ids4:?}");
}

#[test]
fn m110_s4_author_crop_and_shape_mask_survive_full_bleed_switches() {
    use coursecraft_course::{CropRect, ShapeKind};

    let sizes = json!({ "media/p.png": [1600, 1000] });

    // Case A: author crop stays untouched across full-bleed switches and keeps its proportions.
    let mut s = blank();
    let (sid, _) = add(&mut s, "two-cards");
    let author_crop = CropRect {
        x: 0.4,
        y: 0.1,
        w: 0.4,
        h: 0.5,
    };
    run(
        &mut s,
        "slide.fill_placeholder",
        json!({
            "slide": sid,
            "placeholder": "content",
            "kind": { "type": "image", "src": "media/p.png", "alt": "A", "crop": author_crop },
            "size": [1600, 1000]
        }),
    );
    let expected_ratio = 1.6 * (author_crop.w / author_crop.h);
    for design in [
        "builtin:cover-block",
        "builtin:cover-band",
        "builtin:picture-edge",
        "builtin:two-cards",
    ] {
        run(
            &mut s,
            "slide.set_design",
            json!({ "slides": [sid], "design": design, "sizes": sizes }),
        );
        let pic = s
            .course
            .slide(&sid)
            .expect("slide")
            .objects
            .iter()
            .find(|o| matches!(o.kind, ObjectKind::Image { .. }))
            .expect("image");
        let ObjectKind::Image { crop, .. } = &pic.kind else {
            panic!("image");
        };
        assert_eq!(*crop, Some(author_crop), "crop altered after {design}");
        let got_ratio = pic.frame.w / pic.frame.h;
        assert!(
            (got_ratio - expected_ratio).abs() < 0.01,
            "aspect distorted after {design}: got {got_ratio}, expected {expected_ratio}"
        );
    }

    // Case B: slide.fill_placeholder with an existing author crop + size fits inside without
    // stretching or altering the crop.
    let mut s2 = blank();
    let (sid2, _) = add(&mut s2, "cover-block");
    let pre_crop = CropRect {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.25,
    };
    run(
        &mut s2,
        "slide.fill_placeholder",
        json!({
            "slide": sid2,
            "placeholder": "picture",
            "kind": { "type": "image", "src": "media/p.png", "alt": "A", "crop": pre_crop },
            "size": [1600, 1000]
        }),
    );
    let pic2 = s2
        .course
        .slide(&sid2)
        .expect("slide")
        .objects
        .iter()
        .find(|o| o.id == "picture")
        .expect("picture");
    let ObjectKind::Image { crop, .. } = &pic2.kind else {
        panic!("image");
    };
    assert_eq!(*crop, Some(pre_crop));
    let expected_pre = 1.6 * (pre_crop.w / pre_crop.h);
    assert!(
        (pic2.frame.w / pic2.frame.h - expected_pre).abs() < 0.01,
        "fill_placeholder distorted pre-cropped image: {:?} (expected aspect {expected_pre})",
        pic2.frame
    );

    // Case C: shape-masked picture keeps its shape and stays uncropped across full-bleed switches.
    let mut s3 = blank();
    let (sid3, _) = add(&mut s3, "two-cards");
    run(
        &mut s3,
        "slide.fill_placeholder",
        json!({
            "slide": sid3,
            "placeholder": "content",
            "kind": { "type": "image", "src": "media/p.png", "alt": "A", "shape": "ellipse" },
            "size": [1600, 1000]
        }),
    );
    for design in [
        "builtin:cover-block",
        "builtin:cover-band",
        "builtin:two-cards",
    ] {
        run(
            &mut s3,
            "slide.set_design",
            json!({ "slides": [sid3], "design": design, "sizes": sizes }),
        );
        let pic = s3
            .course
            .slide(&sid3)
            .expect("slide")
            .objects
            .iter()
            .find(|o| matches!(o.kind, ObjectKind::Image { .. }))
            .expect("image");
        let ObjectKind::Image { crop, shape, .. } = &pic.kind else {
            panic!("image");
        };
        assert_eq!(*shape, Some(ShapeKind::Ellipse), "shape lost on {design}");
        assert_eq!(*crop, None, "shape-masked picture cropped on {design}");
        assert!(
            (pic.frame.w / pic.frame.h - 1.6).abs() < 0.01,
            "shape-masked picture distorted on {design}: {:?}",
            pic.frame
        );
    }

    // Case D: a crop that set_design itself created for a full-bleed place is still undone
    // when leaving for a non-full-bleed place.
    let mut s4 = blank();
    let (sid4, _) = add(&mut s4, "two-cards");
    run(
        &mut s4,
        "slide.fill_placeholder",
        json!({
            "slide": sid4,
            "placeholder": "content",
            "kind": { "type": "image", "src": "media/p.png", "alt": "A" }
        }),
    );
    run(
        &mut s4,
        "slide.set_design",
        json!({ "slides": [sid4], "design": "builtin:cover-block", "sizes": sizes }),
    );
    assert!(image(&s4, &sid4).1, "expected full-bleed auto-crop");
    run(
        &mut s4,
        "slide.set_design",
        json!({ "slides": [sid4], "design": "builtin:two-cards", "sizes": sizes }),
    );
    assert!(
        !image(&s4, &sid4).1,
        "auto-crop must undo on leaving full-bleed"
    );
}

#[test]
fn m110_s4_paste_slide_across_courses_restores_builtin_design_or_clears_master() {
    // Part 1: built-in design is ensured in destination course and places survive.
    let mut src = blank();
    let (sid, _) = add(&mut src, "cover-block");
    fill(&mut src, &sid, "subtitle", "Sub");
    let slide_json = serde_json::to_value(src.course.slide(&sid).expect("slide")).expect("json");

    let mut dst = blank();
    let clean_dst = dst.course.validate().len();
    let pasted_id = run(&mut dst, "slide.paste", json!({ "slide": slide_json }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let pasted = dst.course.slide(&pasted_id).expect("pasted");
    assert_eq!(pasted.master.as_deref(), Some("design-cover-block"));
    assert!(dst.course.master("design-cover-block").is_some());
    assert!(pasted.place_is_filled("subtitle"));
    assert_eq!(
        dst.course.validate().len(),
        clean_dst,
        "pasted built-in design slide must add no validation issues: {:?}",
        dst.course.validate()
    );
    dst.undo().expect("undo paste");
    assert!(dst.course.master("design-cover-block").is_none());

    // Part 2: unknown custom master is cleared along with hide_master_graphics, places and
    // hidden_placeholders, leaving no dangling master warning.
    let mut custom_src = blank();
    let m = run(&mut custom_src, "master.add", json!({ "title": "M" }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let l = run(
        &mut custom_src,
        "master.add_layout",
        json!({ "master": m, "title": "Custom" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &mut custom_src,
        "master.add_placeholder",
        json!({ "master": l, "id": "note", "kind": "text",
                "frame": { "x": 80, "y": 80, "w": 600, "h": 120 } }),
    );
    let csid = run(
        &mut custom_src,
        "slide.add_with_layout",
        json!({ "layout": l }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &mut custom_src,
        "slide.update",
        json!({ "slide": csid, "hide_master_graphics": true }),
    );
    let custom_json =
        serde_json::to_value(custom_src.course.slide(&csid).expect("slide")).expect("json");
    let mut dst2 = blank();
    let clean_dst2 = dst2.course.validate().len();
    let pasted2_id = run(&mut dst2, "slide.paste", json!({ "slide": custom_json }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let pasted2 = dst2.course.slide(&pasted2_id).expect("pasted");
    assert_eq!(pasted2.master, None);
    assert!(!pasted2.hide_master_graphics);
    assert!(pasted2.hidden_placeholders.is_empty());
    assert!(pasted2.objects.iter().all(|o| o.place.is_none()));
    assert_eq!(
        dst2.course.validate().len(),
        clean_dst2,
        "pasted custom-master slide must add no validation issues: {:?}",
        dst2.course.validate()
    );
}

#[test]
fn m110_s4_theme_redraw_updates_saved_templates() {
    let mut s = blank();
    let (sid, _) = add(&mut s, "picture-full");
    let tid = run(
        &mut s,
        "template.save",
        json!({ "slide": sid, "title": "Full Picture Template" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // Theme where accent fails contrast against both background and text, so strong() falls
    // back to background_2 (#E8E8E8) with dark text (#222222).
    let fallback_theme: Theme = serde_json::from_value(json!({
        "background": "#F0F0F0",
        "background_2": "#E8E8E8",
        "text": "#222222",
        "accent": "#767676",
        "link": "#767676",
        "accent_2": "#767676",
        "accent_3": "#767676",
        "accent_4": "#767676",
        "accent_5": "#767676",
        "accent_6": "#767676"
    }))
    .expect("theme");

    let text_and_fill = |slide: &Slide| -> (String, Option<String>) {
        slide
            .objects
            .iter()
            .find(|o| o.id == "title")
            .and_then(|o| match &o.kind {
                ObjectKind::Text { style, fill, .. } => {
                    Some((style.color.0.clone(), fill.as_ref().map(|c| c.0.clone())))
                }
                _ => None,
            })
            .expect("title")
    };

    let (preview, _) = crate::apply_theme(&s.course, &fallback_theme).expect("apply_theme");
    let layout_tf = text_and_fill(preview.master("design-picture-full").expect("layout"));
    let slide_tf = text_and_fill(preview.slide(&sid).expect("slide"));
    let tpl_tf = text_and_fill(
        preview
            .templates
            .iter()
            .find(|t| t.id == tid)
            .expect("template"),
    );
    assert_eq!(
        layout_tf,
        ("#222222".to_owned(), Some("#E8E8E8".to_owned()))
    );
    assert_eq!(slide_tf, layout_tf);
    assert_eq!(tpl_tf, layout_tf);

    run(
        &mut s,
        "theme.apply",
        serde_json::to_value(&fallback_theme).expect("theme"),
    );
    let tpl_after = text_and_fill(
        s.course
            .templates
            .iter()
            .find(|t| t.id == tid)
            .expect("template"),
    );
    assert_eq!(tpl_after, layout_tf);
}

#[test]
fn m110_s4_author_layout_starting_with_design_uses_reading_order() {
    assert_eq!(
        coursecraft_course::builtin_design_key("design-custom"),
        None
    );
    assert_eq!(
        coursecraft_course::builtin_design_key("design-cover-block-custom"),
        None
    );
    assert_eq!(
        coursecraft_course::builtin_design_key("design-cover-block2"),
        None
    );
    assert_eq!(
        coursecraft_course::builtin_design_key("design-cover-block"),
        Some("cover-block")
    );
    assert_eq!(
        coursecraft_course::builtin_design_key("design-cover-block-2"),
        Some("cover-block")
    );

    let mut s = blank();
    let m1 = run(&mut s, "master.add", json!({ "title": "Master" }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let l1 = run(
        &mut s,
        "master.add_layout",
        json!({ "master": m1, "title": "Author Custom", "id": "design-custom" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert_eq!(l1, "design-custom");
    // Bottom placeholder added BEFORE top placeholder in z-order.
    run(
        &mut s,
        "master.add_placeholder",
        json!({ "master": "design-custom", "id": "bottom_box", "kind": "text",
                "frame": { "x": 100, "y": 400, "w": 800, "h": 150 } }),
    );
    run(
        &mut s,
        "master.add_placeholder",
        json!({ "master": "design-custom", "id": "top_box", "kind": "text",
                "frame": { "x": 100, "y": 100, "w": 800, "h": 150 } }),
    );

    let l2 = run(
        &mut s,
        "master.add_layout",
        json!({ "master": m1, "title": "Author Custom 2", "id": "design-custom2" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert_eq!(l2, "design-custom2");
    run(
        &mut s,
        "master.add_placeholder",
        json!({ "master": "design-custom2", "id": "heading", "kind": "text",
                "frame": { "x": 100, "y": 100, "w": 800, "h": 100 } }),
    );
    run(
        &mut s,
        "master.add_placeholder",
        json!({ "master": "design-custom2", "id": "body", "kind": "text",
                "frame": { "x": 100, "y": 300, "w": 800, "h": 200 } }),
    );

    run(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "id": "first",
                "kind": { "type": "text", "text": "First (top)" },
                "frame": { "x": 100, "y": 100, "w": 800, "h": 100 } }),
    );
    run(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "id": "second",
                "kind": { "type": "text", "text": "Second (bottom)" },
                "frame": { "x": 100, "y": 400, "w": 800, "h": 100 } }),
    );

    let fit1 = run(
        &mut s,
        "slide.design_fit",
        json!({ "slide": "slide1", "design": "design-custom" }),
    );
    assert_eq!(
        fit1["designs"][0]["assignments"],
        json!([
            { "object": "first", "place": "top_box" },
            { "object": "second", "place": "bottom_box" }
        ])
    );

    let fit2 = run(
        &mut s,
        "slide.design_fit",
        json!({ "slide": "slide1", "design": "design-custom2" }),
    );
    assert_eq!(
        fit2["designs"][0]["assignments"],
        json!([
            { "object": "first", "place": "heading" },
            { "object": "second", "place": "body" }
        ])
    );
}

#[test]
fn m110_s4_switch_free_to_cover_to_quote_and_back_to_cover() {
    let mut s = blank();
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "txt1", "name": "Heading",
            "kind": { "type": "text", "text": "Intro", "text_style": "h1" },
            "frame": { "x": 80, "y": 60, "w": 800, "h": 90 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "txt2", "name": "Body",
            "kind": { "type": "text", "text": "Details" },
            "frame": { "x": 80, "y": 200, "w": 800, "h": 200 }
        }),
    );
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:cover-block" }),
    );
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:quote" }),
    );
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:cover-block" }),
    );
    let slide = s.course.slide("slide1").expect("slide");
    let txt1 = slide.objects.iter().find(|o| o.id == "txt1").expect("txt1");
    let txt2 = slide.objects.iter().find(|o| o.id == "txt2").expect("txt2");
    assert_eq!(txt1.place.as_deref(), Some("title"));
    assert_eq!(txt2.place.as_deref(), Some("subtitle"));

    // Leaving a layout that DOES have an empty title place still keeps the title place empty.
    let mut s2 = blank();
    let (sid2, _) = add(&mut s2, "cover-block");
    run(
        &mut s2,
        "object.delete",
        json!({ "slide": sid2, "object": "title" }),
    );
    fill(&mut s2, &sid2, "subtitle", "Only subtitle");
    run(
        &mut s2,
        "slide.set_design",
        json!({ "slides": [sid2], "design": "builtin:margin-title" }),
    );
    let sl2 = s2.course.slide(&sid2).expect("slide");
    let sub = sl2
        .objects
        .iter()
        .find(|o| o.id == "subtitle")
        .expect("subtitle");
    assert_eq!(sub.place.as_deref(), Some("content"));
}

#[test]
fn m110_s4_design_fit_builtin_reuses_existing_layout_without_full_course_clone() {
    let mut s = blank();
    let all_keys = keys(&mut s);
    let (sid1, _) = add(&mut s, "cover-block");
    for j in 0..6 {
        run(
            &mut s,
            "object.add",
            json!({
                "slide": sid1,
                "kind": { "type": "text", "text": format!("Paragraph {j} with authored slide words.") },
                "frame": { "x": 100, "y": 100 + j * 50, "w": 400, "h": 40 }
            }),
        );
    }
    let base = s.course.slide(&sid1).expect("slide").clone();
    let mut sample_ids = vec![sid1.clone()];
    for i in 3..=2001 {
        let mut sl = base.clone();
        sl.id = format!("slide{i}");
        sl.title = format!("Slide {i}");
        if sample_ids.len() < 10 {
            sample_ids.push(sl.id.clone());
        }
        s.course.scenes[0].slides.push(sl);
    }
    assert_eq!(s.course.scenes[0].slides.len(), 2001);

    // Cold query: 1 design already exists (cover-block), 19 are missing.
    // Zero scenes/banks/templates slides are ever copied, and at most 2 masters per missing design.
    let before_masters = s.course.masters.len();
    crate::commands::reset_design_fit_work();
    let mut cold_fits = Vec::with_capacity(all_keys.len());
    for key in &all_keys {
        let out = run(
            &mut s,
            "slide.design_fit",
            json!({ "slide": sid1, "design": format!("builtin:{key}") }),
        );
        cold_fits.push((key.clone(), out["designs"][0]["fits"].as_bool()));
    }
    let cold_work = crate::commands::design_fit_work();
    assert_eq!(
        s.course.masters.len(),
        before_masters,
        "read-only query must not add masters"
    );
    assert_eq!(
        cold_work.slides_copied, 0,
        "must never copy course slides during design_fit: {cold_work:?}"
    );
    assert_eq!(
        cold_work.layouts_built, 19,
        "cover-block already existed; only 19 missing designs built: {cold_work:?}"
    );
    assert!(
        cold_work.masters_copied <= 19 * 2,
        "at most slide master chain (2) copied per missing design: {cold_work:?}"
    );

    // Materialise all 20 built-in designs, then query all 20 across 10 selected slides
    // (200 queries): zero slides copied, zero masters copied, zero layouts built.
    for key in &all_keys {
        run(
            &mut s,
            "slide.add_with_layout",
            json!({ "layout": format!("builtin:{key}") }),
        );
    }
    crate::commands::reset_design_fit_work();
    let mut warm_fits = Vec::with_capacity(all_keys.len());
    for (idx, sid) in sample_ids.iter().enumerate() {
        for key in &all_keys {
            let out = run(
                &mut s,
                "slide.design_fit",
                json!({ "slide": sid, "design": format!("builtin:{key}") }),
            );
            if idx == 0 {
                warm_fits.push((key.clone(), out["designs"][0]["fits"].as_bool()));
            }
        }
    }
    let warm_work = crate::commands::design_fit_work();
    assert_eq!(warm_fits, cold_fits, "warm and cold fit answers must match");
    assert_eq!(warm_work.slides_copied, 0);
    assert_eq!(warm_work.masters_copied, 0);
    assert_eq!(warm_work.layouts_built, 0);
}

#[test]
fn m110_s4_builtin_design_hides_parent_master_placeholders() {
    let mut s = blank();
    let parent = run(&mut s, "master.add", json!({ "title": "Main Master" }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &mut s,
        "object.add",
        json!({
            "slide": parent, "id": "master-bar",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 0, "y": 680, "w": 1280, "h": 40 }
        }),
    );
    run(
        &mut s,
        "master.add_placeholder",
        json!({
            "master": parent, "id": "footer", "kind": "text",
            "frame": { "x": 40, "y": 660, "w": 400, "h": 40 }
        }),
    );

    let (sid, _) = add(&mut s, "cover-block");
    let layout_id = s
        .course
        .slide(&sid)
        .and_then(|sl| sl.master.clone())
        .expect("layout");
    let slide = s.course.slide(&sid).expect("slide");

    assert!(
        !s.course
            .design_places(&layout_id)
            .iter()
            .any(|p| p.id == "footer"),
        "parent placeholder must not be a place of a built-in design"
    );
    assert!(
        !s.course
            .slide_placeholders(slide)
            .iter()
            .any(|p| p.id == "footer"),
        "parent placeholder must be hidden on a built-in design slide"
    );
    assert!(
        s.execute(
            "slide.fill_placeholder",
            &json!({ "slide": sid, "placeholder": "footer",
                     "kind": { "type": "text", "text": "Footer" } })
        )
        .is_err(),
        "filling a hidden parent placeholder on a built-in design must be refused"
    );

    // Extra text on a slide switching to the built-in design must not spill into the parent's footer.
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "t1",
            "kind": { "type": "text", "text": "Title" },
            "frame": { "x": 80, "y": 60, "w": 600, "h": 80 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "t2",
            "kind": { "type": "text", "text": "Subtitle" },
            "frame": { "x": 80, "y": 180, "w": 600, "h": 80 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "t3",
            "kind": { "type": "text", "text": "Extra" },
            "frame": { "x": 80, "y": 300, "w": 600, "h": 80 }
        }),
    );
    let fit = run(
        &mut s,
        "slide.design_fit",
        json!({ "slide": "slide1", "design": "builtin:cover-block" }),
    );
    assert_eq!(fit["designs"][0]["fits"], false);
    assert!(
        !fit["designs"][0]["assignments"]
            .as_array()
            .expect("assignments")
            .iter()
            .any(|a| a["place"] == "footer")
    );
}
