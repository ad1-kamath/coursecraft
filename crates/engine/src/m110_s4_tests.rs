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
