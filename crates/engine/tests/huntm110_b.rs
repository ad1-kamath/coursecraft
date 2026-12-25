//! Break-it hunt (Area B, engine): minimal failing tests for confirmed M110 bugs.

use coursecraft_course::{Color, Course, ObjectKind, contrast_ratio, parse_color};
use coursecraft_engine::{Session, builtin_theme_pack};
use serde_json::{Value, json};

fn pack_params(pack_key: &str) -> Value {
    let pack = builtin_theme_pack(pack_key).expect("builtin pack");
    json!({
        "description": pack.description,
        "course": pack.course,
        "designs": true,
        "templates": true,
    })
}

fn dark_layout_pack(pack_id: &str, design_id: &str, design_title: &str) -> Value {
    json!({
        "description": { "format_version": 1, "id": pack_id, "name": "Dark design" },
        "course": {
            "schema_version": 1, "id": "p", "title": "P", "scenes": [],
            "theme": { "background": "#FFFFFF", "text": "#111111", "accent": "#2244AA" },
            "masters": [
                { "id": "pm1", "title": "Base", "background": "#FFFFFF" },
                { "id": design_id, "title": design_title, "master": "pm1", "background": "#111111", "objects": [
                    { "id": "title", "placeholder": "title", "frame": { "x": 80, "y": 80, "w": 800, "h": 100 },
                      "kind": { "type": "text", "text": "", "style": { "color": "#FFFFFF", "size": 48 } } },
                    { "id": "subtitle", "placeholder": "text", "frame": { "x": 80, "y": 200, "w": 800, "h": 60 },
                      "kind": { "type": "text", "text": "", "style": { "color": "#FFFFFF", "size": 24 } } }
                ]}
            ]
        }
    })
}

#[test]
fn huntm110_b_pack_switch_accumulates_unused_fonts_until_limit() {
    let mut s = Session::blank("FontAccumulation");
    for i in 0..17 {
        let fonts: Vec<Value> = (0..6)
            .map(|w| {
                json!({
                    "family": format!("PackFont_{i}_{w}"),
                    "style": "regular",
                    "weight": 400,
                    "src": format!("fonts/pf_{i}_{w}/regular.ttf"),
                })
            })
            .collect();
        let pack = json!({
            "description": { "format_version": 1, "id": format!("pack-f-{i}"), "name": format!("Pack {i}") },
            "course": {
                "schema_version": 1, "id": "p", "title": "P", "scenes": [],
                "theme": { "accent": "#224488", "font": format!("PackFont_{i}_0") },
                "fonts": fonts,
                "masters": [{ "id": "m1", "title": "Base" }]
            }
        });
        let res = s.execute("theme.apply_pack", &pack);
        assert!(
            res.is_ok(),
            "applying pack #{i} failed after {} accumulated unused fonts: {res:?}",
            s.course.fonts.len()
        );
    }
}

#[test]
fn huntm110_b_pack_update_skips_timer_and_shape_text_contrast() {
    let mut s = Session::blank("PackUpdateNonText");
    let sid = s.course.scenes[0].slides[0].id.clone();
    let v1 = json!({
        "description": { "format_version": 1, "id": "pack-v", "name": "V" },
        "course": {
            "schema_version": 1, "id": "p", "title": "P", "scenes": [],
            "theme": { "background": "#FFFFFF", "text": "#111111", "accent": "#2244AA" },
            "masters": [
                { "id": "m1", "title": "Base", "background": "#FFFFFF" },
                { "id": "l1", "title": "Card", "master": "m1", "background": "#FFFFFF", "objects": [
                    { "id": "ph_t", "placeholder": "title", "frame": { "x": 40, "y": 40, "w": 600, "h": 80 },
                      "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 32 } } }
                ]}
            ]
        }
    });
    s.execute("theme.apply_pack", &v1).expect("v1");
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "l1" }),
    )
    .expect("set design");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "timer1",
            "kind": { "type": "timer", "duration_ms": 60000, "style": { "color": "#111111", "size": 24 } },
            "frame": { "x": 40, "y": 200, "w": 200, "h": 60 }
        }),
    )
    .expect("timer");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "shape_txt",
            "kind": {
                "type": "shape", "shape": "rectangle", "fill": "#FFFFFF00",
                "text": { "text": "Shape words", "style": { "color": "#111111", "size": 20 } }
            },
            "frame": { "x": 40, "y": 300, "w": 200, "h": 60 }
        }),
    )
    .expect("shape_txt");

    let mut v2 = v1;
    v2["course"]["masters"][1]["background"] = json!("#111111");
    s.execute("theme.apply_pack", &v2).expect("v2");

    let bg = parse_color(&Color("#111111".to_owned())).expect("bg");
    let slide = s.course.play_slide(&sid).expect("slide");
    let timer_col = match &slide
        .objects
        .iter()
        .find(|o| o.id == "timer1")
        .expect("timer")
        .kind
    {
        ObjectKind::Timer { style, .. } => style.color.0.clone(),
        _ => panic!("expected timer"),
    };
    let shape_col = match &slide
        .objects
        .iter()
        .find(|o| o.id == "shape_txt")
        .expect("shape")
        .kind
    {
        ObjectKind::Shape { text: Some(t), .. } => t.style.color.0.clone(),
        _ => panic!("expected shape text"),
    };
    let timer_ratio = contrast_ratio(parse_color(&Color(timer_col.clone())).expect("fg"), bg);
    let shape_ratio = contrast_ratio(parse_color(&Color(shape_col.clone())).expect("fg"), bg);
    assert!(
        timer_ratio >= 4.5 && shape_ratio >= 4.5,
        "pack update to dark layout left timer={timer_col} ({timer_ratio:.2}:1) and shape_text={shape_col} ({shape_ratio:.2}:1) unreadable on #111111"
    );
}

#[test]
fn huntm110_b_pack_move_skips_timer_and_shape_text_contrast() {
    let mut s = Session::blank("PackMoveNonText");
    let sid = s.course.scenes[0].slides[0].id.clone();
    s.execute(
        "course.set_theme",
        &json!({ "background": "#FFFFFF", "text": "#111111", "accent": "#224488" }),
    )
    .expect("theme");
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "builtin:cover-type" }),
    )
    .expect("design");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "timer1",
            "kind": { "type": "timer", "duration_ms": 60000, "style": { "color": "#111111", "size": 24 } },
            "frame": { "x": 100, "y": 200, "w": 200, "h": 60 }
        }),
    )
    .expect("timer");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "shape_txt",
            "kind": {
                "type": "shape", "shape": "rectangle", "fill": "#FFFFFF00",
                "text": { "text": "Shape words", "style": { "color": "#111111", "size": 20 } }
            },
            "frame": { "x": 100, "y": 300, "w": 200, "h": 60 }
        }),
    )
    .expect("shape_txt");

    let pack = dark_layout_pack("pack-dark-move", "design-cover-type", "Type cover");
    s.execute("theme.apply_pack", &pack).expect("apply pack");

    let bg = parse_color(&Color("#111111".to_owned())).expect("bg");
    let slide = s.course.play_slide(&sid).expect("slide");
    let timer_col = match &slide
        .objects
        .iter()
        .find(|o| o.id == "timer1")
        .expect("timer")
        .kind
    {
        ObjectKind::Timer { style, .. } => style.color.0.clone(),
        _ => panic!("expected timer"),
    };
    let shape_col = match &slide
        .objects
        .iter()
        .find(|o| o.id == "shape_txt")
        .expect("shape")
        .kind
    {
        ObjectKind::Shape { text: Some(t), .. } => t.style.color.0.clone(),
        _ => panic!("expected shape text"),
    };
    let timer_ratio = contrast_ratio(parse_color(&Color(timer_col.clone())).expect("fg"), bg);
    let shape_ratio = contrast_ratio(parse_color(&Color(shape_col.clone())).expect("fg"), bg);
    assert!(
        timer_ratio >= 4.5 && shape_ratio >= 4.5,
        "moving slide to dark pack layout left timer={timer_col} ({timer_ratio:.2}:1) and shape_text={shape_col} ({shape_ratio:.2}:1) unreadable on #111111"
    );
}

#[test]
fn huntm110_b_pack_update_skips_explicit_theme_color_runs() {
    let mut s = Session::blank("PackRuns");
    let sid = s.course.scenes[0].slides[0].id.clone();
    let v1 = json!({
        "description": { "format_version": 1, "id": "pack-runs", "name": "Runs" },
        "course": {
            "schema_version": 1, "id": "p", "title": "P", "scenes": [],
            "theme": { "background": "#FFFFFF", "text": "#111111", "accent": "#2244AA" },
            "masters": [
                { "id": "m1", "title": "Base", "background": "#FFFFFF" },
                { "id": "l1", "title": "Card", "master": "m1", "background": "#FFFFFF", "objects": [] }
            ]
        }
    });
    s.execute("theme.apply_pack", &v1).expect("v1");
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "l1" }),
    )
    .expect("set design");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "runs_txt",
            "kind": {
                "type": "text", "text": "Theme run",
                "style": { "color": "#111111", "size": 24 },
                "runs": [{ "text": "Theme run", "color": "#111111" }]
            },
            "frame": { "x": 40, "y": 200, "w": 300, "h": 60 }
        }),
    )
    .expect("runs_txt");

    let mut v2 = v1;
    v2["course"]["masters"][1]["background"] = json!("#111111");
    s.execute("theme.apply_pack", &v2).expect("v2");

    let run_col = match &s.course.play_slide(&sid).expect("slide").objects[0].kind {
        ObjectKind::Text { runs, .. } => runs[0].color.as_ref().expect("run color").0.clone(),
        _ => panic!("expected text"),
    };
    let ratio = contrast_ratio(
        parse_color(&Color(run_col.clone())).expect("fg"),
        parse_color(&Color("#111111".to_owned())).expect("bg"),
    );
    assert!(
        ratio >= 4.5,
        "pack update to dark layout left explicit theme-coloured run {run_col} on #111111 ({ratio:.2}:1)"
    );
}

#[test]
fn huntm110_b_pack_leftover_strands_slide_on_old_design() {
    let mut s = Session::blank("Leftover");
    let sid = s.course.scenes[0].slides[0].id.clone();
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "builtin:two-cards" }),
    )
    .expect("two-cards");
    for (ph, txt) in [("title", "T"), ("content", "C1"), ("content2", "C2")] {
        s.execute(
            "slide.fill_placeholder",
            &json!({ "slide": sid, "placeholder": ph, "kind": { "type": "text", "text": txt } }),
        )
        .expect("fill");
    }
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "builtin:margin-title", "leftovers": "keep" }),
    )
    .expect("margin-title keep");

    let report = s
        .execute("theme.apply_pack", &pack_params("builtin:signal"))
        .expect("apply signal");
    assert_eq!(
        report["slides_moved"].as_array().expect("moved").len(),
        1,
        "slide with waiting leftover (place: \"\") was not moved to matching design in Signal; slides_kept={}",
        report["slides_kept"]
    );
}

#[test]
fn huntm110_b_pack_top_level_move_keeps_mismatched_place_kind() {
    let mut s = Session::blank("TopMismatch");
    let mut course = serde_json::to_value(&s.course).expect("json");
    course["masters"] = json!([{
        "id": "old_m", "title": "Old Master",
        "objects": [{
            "id": "slot1", "placeholder": "text",
            "frame": { "x": 40, "y": 40, "w": 400, "h": 80 },
            "kind": { "type": "text", "text": "", "style": { "color": "#111111", "size": 24 } }
        }]
    }]);
    course["scenes"][0]["slides"][0]["master"] = json!("old_m");
    course["scenes"][0]["slides"][0]["objects"] = json!([{
        "id": "my_text", "place": "slot1",
        "frame": { "x": 40, "y": 40, "w": 400, "h": 80 },
        "kind": { "type": "text", "text": "Hello", "style": { "color": "#111111", "size": 24 } }
    }]);
    s = Session::new(Course::from_json(&course.to_string()).expect("course"));

    let pack = json!({
        "description": { "format_version": 1, "id": "pack-pic-slot", "name": "PicSlot" },
        "course": {
            "schema_version": 1, "id": "p", "title": "P", "scenes": [],
            "theme": { "accent": "#224488" },
            "masters": [{
                "id": "pm1", "title": "New Master",
                "objects": [{
                    "id": "slot1", "placeholder": "picture",
                    "frame": { "x": 40, "y": 40, "w": 400, "h": 300 },
                    "kind": { "type": "image", "src": "" }
                }]
            }]
        }
    });
    s.execute("theme.apply_pack", &pack).expect("apply pack");
    let slide = &s.course.scenes[0].slides[0];
    assert_eq!(
        slide.objects[0].place,
        None,
        "text object kept place {:?} claiming picture placeholder \"slot1\" (place_is_filled={})",
        slide.objects[0].place,
        slide.place_is_filled("slot1")
    );
}

#[test]
fn huntm110_b_pack_report_drops_apply_design_contrast_fixes() {
    let mut s = Session::blank("ReportContrast");
    let sid = s.course.scenes[0].slides[0].id.clone();
    s.execute(
        "course.set_theme",
        &json!({ "background": "#FFFFFF", "text": "#111111", "accent": "#224488" }),
    )
    .expect("theme");
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "builtin:cover-type" }),
    )
    .expect("design");
    s.execute(
        "object.add",
        &json!({
            "slide": sid, "id": "locked_note",
            "kind": { "type": "text", "text": "Note", "style": { "color": "#111111", "size": 24 } },
            "frame": { "x": 100, "y": 300, "w": 400, "h": 60 }
        }),
    )
    .expect("note");
    s.course.scenes[0].slides[0].objects[0].locked = true;

    let pack = dark_layout_pack("pack-dark-ct", "design-cover-type", "Type cover");
    let report = s.execute("theme.apply_pack", &pack).expect("apply pack");
    let after_color = match &s.course.play_slide(&sid).expect("slide").objects[0].kind {
        ObjectKind::Text { style, .. } => style.color.0.clone(),
        _ => panic!("expected text"),
    };
    assert_ne!(
        after_color, "#111111",
        "setup sanity: text was contrast-fixed"
    );
    assert!(
        report["contrast_fixes"].as_u64().unwrap_or(0) >= 1,
        "theme.apply_pack recoloured locked_note from #111111 to {after_color} but reported contrast_fixes={}",
        report["contrast_fixes"]
    );
}

#[test]
fn huntm110_b_transparent_theme_background_rejects_readable_dark_accent() {
    // Original hunt expectation was wrong for opaque #111111: with theme.background=#00000000
    // and theme.text=#000000, neither theme.text (1.07:1) nor theme.background (transparent,
    // 1.00:1) is readable on opaque #111111, so falling back to background_2 (#FFFFFF) is
    // required to keep text readable without computing a new colour.
    let mut s = Session::blank("TransparentBg");
    let sid = s.course.scenes[0].slides[0].id.clone();
    s.execute(
        "course.set_theme",
        &json!({
            "background": "#00000000",
            "text": "#000000",
            "accent": "#111111",
            "background_2": "#FFFFFF",
        }),
    )
    .expect("theme");
    s.execute(
        "slide.set_design",
        &json!({ "slides": [sid], "design": "builtin:section-fill" }),
    )
    .expect("section-fill");
    let layout_id = s.course.scenes[0].slides[0]
        .master
        .as_deref()
        .expect("master");
    let field_fill = s
        .course
        .master(layout_id)
        .expect("layout")
        .objects
        .iter()
        .find(|o| o.id == "deco-field")
        .and_then(|o| match &o.kind {
            ObjectKind::Shape { fill, .. } => Some(fill.0.clone()),
            _ => None,
        })
        .expect("deco-field fill");
    assert_eq!(
        field_fill, "#FFFFFF",
        "opaque #111111 has no readable theme ink when background is #00000000 and text is #000000; must fall back to #FFFFFF"
    );

    // Real Canvas::ratio bug: a translucent dark tint (#11111120) over transparent
    // theme.background composites over white to light grey (~16:1 against #000000) and must
    // be accepted rather than rejected.
    let mut s2 = Session::blank("TranslucentAccent");
    let sid2 = s2.course.scenes[0].slides[0].id.clone();
    s2.execute(
        "course.set_theme",
        &json!({
            "background": "#00000000",
            "text": "#000000",
            "accent": "#11111120",
            "background_2": "#FFFFFF",
        }),
    )
    .expect("theme");
    s2.execute(
        "slide.set_design",
        &json!({ "slides": [sid2], "design": "builtin:section-fill" }),
    )
    .expect("section-fill");
    let lid2 = s2.course.scenes[0].slides[0]
        .master
        .as_deref()
        .expect("master");
    let tint_fill = s2
        .course
        .master(lid2)
        .expect("layout")
        .objects
        .iter()
        .find(|o| o.id == "deco-field")
        .and_then(|o| match &o.kind {
            ObjectKind::Shape { fill, .. } => Some(fill.0.clone()),
            _ => None,
        })
        .expect("deco-field fill");
    assert_eq!(
        tint_fill, "#11111120",
        "translucent accent over transparent background composites over white and must pass contrast"
    );
}

#[test]
fn huntm110_b_pack_font_cleanup_keeps_author_and_used_fonts_and_undoes() {
    let mut s = Session::blank("PackFontRules");
    // Embed an author font that nothing uses: it must NEVER be removed.
    s.execute(
        "course.add_font",
        &json!({ "family": "AuthorBrand", "style": "regular", "src": "fonts/author-brand/regular.ttf" }),
    )
    .expect("author font");

    let atlas = pack_params("builtin:atlas");
    s.execute("theme.apply_pack", &atlas).expect("apply atlas");
    assert!(
        s.course.fonts.iter().any(|f| f.family == "Gelasio"),
        "atlas added Gelasio"
    );
    assert!(
        s.course.fonts.iter().any(|f| f.family == "Source Sans 3"),
        "atlas added Source Sans 3"
    );
    assert!(
        !s.course
            .editor
            .pack_fonts
            .contains("fonts/author-brand/regular.ttf"),
        "author font must not be marked as a pack font"
    );

    // Pin Gelasio in player captions while pointing theme.heading_font elsewhere so apply_theme
    // does not remap caption_style.font: Gelasio stays used while Source Sans 3 becomes unused.
    s.course.theme.heading_font = Some("AuthorBrand".to_owned());
    s.course.player.caption_style.font = Some("Gelasio".to_owned());
    let before_signal = s.course.clone();
    let signal = pack_params("builtin:signal");
    s.execute("theme.apply_pack", &signal)
        .expect("apply signal");

    assert!(
        s.course.fonts.iter().any(|f| f.family == "AuthorBrand"),
        "author-embedded font must never be removed"
    );
    assert!(
        s.course.fonts.iter().any(|f| f.family == "Gelasio"),
        "earlier pack font still used by player caption_style must stay"
    );
    assert!(
        !s.course.fonts.iter().any(|f| f.family == "Source Sans 3"),
        "unused earlier pack font Source Sans 3 must be removed"
    );

    // Single undo restores both fonts and pack_fonts exactly.
    s.undo().expect("undo");
    assert_eq!(s.course, before_signal);
}
