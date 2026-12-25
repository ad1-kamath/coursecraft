use coursecraft_course::{
    AuditSeverity, Course, ObjectKind, ThemeColorSlot, contrast_ratio, parse_color,
};
use coursecraft_engine::Session;
use serde_json::json;

fn ratio(fg: &str, bg: &str) -> f64 {
    let fg = parse_color(&coursecraft_course::Color(fg.to_owned())).expect("fg");
    let bg = parse_color(&coursecraft_course::Color(bg.to_owned())).expect("bg");
    contrast_ratio(fg.over(bg), bg)
}

#[test]
fn huntm110_a_hyperlink_invisible_on_strong_panel() {
    // Default theme has link = None, so effective link colour equals theme.accent.
    // Switching a text box containing a hyperlink (either uncoloured, or coloured white
    // across the whole box so restyle_runs strips run.color) onto builtin:section-fill
    // draws the link in theme.accent directly on top of the theme.accent background (1.0:1).
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-link",
        "title": "Hunt Link",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "t1",
                    "name": "Title",
                    "kind": {
                        "type": "text",
                        "text": "Visit guide",
                        "style": { "font": "Inter", "size": 32.0, "color": "#111111" },
                        "runs": [
                            { "text": "Visit " },
                            { "text": "guide", "link": { "type": "url", "url": "https://example.com" } }
                        ]
                    },
                    "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 }
                }]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    let accent = s.course.theme.effective_slot(ThemeColorSlot::Accent).0;
    let link = s.course.theme.effective_slot(ThemeColorSlot::Link).0;
    assert_eq!(accent, link, "default theme uses accent as link colour");

    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:section-fill" }),
    )
    .expect("set_design section-fill");

    let contrast_errors: Vec<String> = s
        .course
        .audit()
        .findings
        .into_iter()
        .filter(|f| f.check == "contrast" && f.severity == AuditSeverity::Error)
        .map(|f| f.message)
        .collect();
    assert!(
        contrast_errors.is_empty(),
        "hyperlink placed on builtin:section-fill became unreadable on the accent panel ({accent} on {accent}, {:.2}:1): {contrast_errors:?}",
        ratio(&link, &accent)
    );
}

#[test]
fn huntm110_a_restyle_runs_strips_whole_link_color_making_it_invisible() {
    // Even if the author explicitly coloured a whole-box hyperlink white so it reads
    // clearly on a dark accent panel, switching design strips run.color = None via
    // restyle_runs, falling back to theme.link (== theme.accent) = 1.0:1 invisible.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-link-whole",
        "title": "Hunt Link Whole",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "t1",
                    "name": "Title",
                    "kind": {
                        "type": "text",
                        "text": "Open handbook",
                        "style": { "font": "Inter", "size": 32.0, "color": "#FFFFFF" },
                        "runs": [
                            {
                                "text": "Open handbook",
                                "color": "#FFFFFF",
                                "link": { "type": "url", "url": "https://example.com" }
                            }
                        ]
                    },
                    "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 }
                }]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:section-fill" }),
    )
    .expect("set_design section-fill");

    let runs = match &s.course.play_slide("s1").expect("s1").objects[0].kind {
        ObjectKind::Text { runs, .. } => runs,
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(
        runs[0].color.as_ref().map(|c| c.0.as_str()),
        Some("#FFFFFF"),
        "restyle_runs stripped explicit white colour from whole-box link on section-fill; link now draws in theme.link (== theme.accent) at 1.0:1"
    );
}

#[test]
fn huntm110_a_stretched_picture_wrong_crop_and_stuck_on_full_bleed() {
    // A 1600x900 (1.778:1) uncropped, unshaped picture with stretch: true in a 400x400 frame
    // moving into cover-block (537.6x720 = 0.7467:1) should crop to w = 0.7467 / 1.778 = 0.42.
    // Instead place_media uses the old frame ratio (1.0), writes w = 0.7467, keeps stretch: true,
    // and uncrop_full_bleed fails to undo the wrong crop on the next switch.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-stretch",
        "title": "Hunt Stretch",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "pic",
                    "stretch": true,
                    "kind": { "type": "image", "src": "media/photo.png", "alt": "Photo" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 400.0 }
                }]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({
            "slides": ["s1"],
            "design": "builtin:cover-block",
            "sizes": { "media/photo.png": [1600, 900] }
        }),
    )
    .expect("set_design cover-block");

    let crop = match &s.course.play_slide("s1").expect("s1").objects[0].kind {
        ObjectKind::Image { crop, .. } => crop.expect("expected cover crop"),
        other => panic!("expected image, got {other:?}"),
    };
    let expected_w = (537.6_f32 / 720.0) / (1600.0_f32 / 900.0);
    assert!(
        (crop.w - expected_w).abs() < 0.01,
        "stretched image was cropped to old frame ratio instead of natural [1600, 900]: got crop.w={:.4}, expected {expected_w:.4}",
        crop.w
    );
}

#[test]
fn huntm110_a_big_number_content_collapses_on_square_slide() {
    // On a 720x720 square slide (tall mode), builtin:big-number hardcodes title height
    // and gap, leaving content only 25 px tall for a 28 px font (and number 158.6 px for 220 px).
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-square",
        "title": "Hunt Square",
        "slide_size": { "w": 720, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{ "id": "s1", "title": "S1", "duration_ms": 5000 }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    let out = s
        .execute(
            "slide.add_with_layout",
            &json!({ "layout": "builtin:big-number" }),
        )
        .expect("add big-number");
    let sid = out["id"].as_str().expect("id");
    let mid = s
        .course
        .play_slide(sid)
        .expect("slide")
        .master
        .clone()
        .expect("master");
    let content = s
        .course
        .master(&mid)
        .expect("layout")
        .objects
        .iter()
        .find(|o| o.id == "content")
        .expect("content place");
    let font_size = match &content.kind {
        ObjectKind::Text { style, .. } => style.size,
        other => panic!("expected text, got {other:?}"),
    };
    assert!(
        content.frame.h >= font_size * 1.2,
        "builtin:big-number content place collapsed on 720x720 slide: height={:.1} px < 1.2 * font_size={font_size:.1} px",
        content.frame.h
    );
}

#[test]
fn huntm110_a_blank_heading_steals_title_place() {
    // In title_of, the topmost fallback skips blank boxes, but the heading-style fallback
    // does not. An empty h1 box steals the title place from real content.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-blank-h1",
        "title": "Hunt Blank H1",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "blank_h1",
                        "kind": { "type": "text", "text": "", "text_style": "h1", "style": { "font": "Inter", "size": 36.0, "color": "#111111" } },
                        "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 60.0 }
                    },
                    {
                        "id": "real_text",
                        "kind": { "type": "text", "text": "Actual Content", "style": { "font": "Inter", "size": 24.0, "color": "#111111" } },
                        "frame": { "x": 60.0, "y": 140.0, "w": 500.0, "h": 100.0 }
                    }
                ]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:margin-title" }),
    )
    .expect("set_design margin-title");
    let sl = s.course.play_slide("s1").expect("s1");
    let real = sl
        .objects
        .iter()
        .find(|o| o.id == "real_text")
        .expect("real");
    assert_eq!(
        real.place.as_deref(),
        Some("title"),
        "blank h1 box stole title place; real_text got place={:?}",
        real.place
    );
}

#[test]
fn huntm110_a_near_square_landscape_crushes_steps_four() {
    // At 721x720 (aspect 1.001:1), Canvas::tall (h >= w) is false, so steps-four places
    // 4 columns side by side, leaving only 80.25 px inner width for 30 px headings.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-steps-narrow",
        "title": "Hunt Steps Narrow",
        "slide_size": { "w": 721, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{ "id": "s1", "title": "S1", "duration_ms": 5000 }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    let out = s
        .execute(
            "slide.add_with_layout",
            &json!({ "layout": "builtin:steps-four" }),
        )
        .expect("add steps-four");
    let sid = out["id"].as_str().expect("id");
    let mid = s
        .course
        .play_slide(sid)
        .expect("slide")
        .master
        .clone()
        .expect("master");
    let heading = s
        .course
        .master(&mid)
        .expect("layout")
        .objects
        .iter()
        .find(|o| o.id == "heading")
        .expect("heading place");
    let (size, inset_x) = match &heading.kind {
        ObjectKind::Text { style, .. } => {
            let ix = style.insets.as_ref().map_or(0.0, |i| i.left + i.right);
            (style.size, ix)
        }
        other => panic!("expected text, got {other:?}"),
    };
    let inner_w = heading.frame.w - inset_x;
    assert!(
        inner_w >= size * 4.0,
        "builtin:steps-four crushed on 721x720 slide: inner_w={inner_w:.2} px for {size:.1} px heading"
    );
}

#[test]
fn huntm110_a_check_places_blames_winning_explicit_place_object() {
    // Slide::place_claimants gives explicit `place` priority over id match, so `obj_a`
    // (index 0, place: "title") wins over `title` (index 1, place: None).
    // check_places pre-inserts id matches first, so it wrongly blames `obj_a`.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-check-places",
        "title": "Hunt Check Places",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            { "id": "m1", "title": "M1", "duration_ms": 5000, "objects": [] },
            {
                "id": "l1",
                "title": "L1",
                "master": "m1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "title",
                    "placeholder": "title",
                    "kind": { "type": "text", "text": "", "style": { "font": "Inter", "size": 32.0, "color": "#111111" } },
                    "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 }
                }]
            }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "master": "l1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "obj_a",
                        "place": "title",
                        "kind": { "type": "text", "text": "Winner", "style": { "font": "Inter", "size": 32.0, "color": "#111111" } },
                        "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 }
                    },
                    {
                        "id": "title",
                        "kind": { "type": "text", "text": "Shadowed", "style": { "font": "Inter", "size": 24.0, "color": "#111111" } },
                        "frame": { "x": 60.0, "y": 140.0, "w": 500.0, "h": 80.0 }
                    }
                ]
            }]
        }]
    }))
    .expect("parse course");
    let winner = course
        .play_slide("s1")
        .expect("s1")
        .place_filler("title", coursecraft_course::PlaceholderKind::Title)
        .expect("winner");
    assert_eq!(winner.id, "obj_a");

    let place_warnings: Vec<String> = course
        .validate()
        .into_iter()
        .filter(|i| i.path.contains("place"))
        .map(|i| i.message)
        .collect();
    assert!(
        place_warnings
            .iter()
            .any(|m| m.contains("\"title\" claims") || m.contains("object \"title\"")),
        "check_places blamed the winning object `obj_a` instead of shadowed `title`: {place_warnings:?}"
    );
}

#[test]
fn huntm110_a_state_fill_loses_contrast_after_design_switch() {
    // A text box with a hover state carrying a white fill inherits style.color.
    // Moving it onto builtin:section-fill flips style.color to white for the dark blue
    // Normal backdrop, leaving the hover state white text on a white fill (1.0:1).
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-state-contrast",
        "title": "Hunt State Contrast",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "t1",
                    "name": "Title",
                    "kind": { "type": "text", "text": "Interactive", "style": { "font": "Inter", "size": 32.0, "color": "#1F1F1F" } },
                    "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 },
                    "states": [{ "name": "hover", "fill": "#FFFFFF" }]
                }]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:section-fill" }),
    )
    .expect("set_design section-fill");

    let obj = &s.course.play_slide("s1").expect("s1").objects[0];
    let normal_color = match &obj.kind {
        ObjectKind::Text { style, .. } => style.color.0.as_str(),
        other => panic!("expected text, got {other:?}"),
    };
    let hover = &obj.states[0];
    let hover_color = hover
        .text_style
        .as_ref()
        .map_or(normal_color, |ts| ts.color.0.as_str());
    let hover_fill = hover.fill.as_ref().expect("hover fill").0.as_str();
    let r = ratio(hover_color, hover_fill);
    assert!(
        r >= 4.5,
        "hover state text became unreadable after slide.set_design: {hover_color} on {hover_fill} ({r:.2}:1)"
    );
}

#[test]
fn huntm110_a_author_readable_link_color_kept_and_uncoloured_link_takes_box_color() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-link-author",
        "title": "Hunt Link Author",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "background": "#FFFFFF", "text": "#111111", "accent": "#1A2B4C" },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "t1",
                    "name": "Title",
                    "kind": {
                        "type": "text",
                        "text": "Author and default",
                        "style": { "font": "Inter", "size": 32.0, "color": "#111111" },
                        "runs": [
                            { "text": "Author", "color": "#FFE066", "link": { "type": "url", "url": "https://example.com/a" } },
                            { "text": " and " },
                            { "text": "default", "link": { "type": "url", "url": "https://example.com/b" } }
                        ]
                    },
                    "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 }
                }]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:section-fill" }),
    )
    .expect("set_design section-fill");

    let (style_color, runs) = match &s.course.play_slide("s1").expect("s1").objects[0].kind {
        ObjectKind::Text { style, runs, .. } => (style.color.0.as_str(), runs),
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(
        runs[0].color.as_ref().map(|c| c.0.as_str()),
        Some("#FFE066"),
        "author's readable custom link colour must stay"
    );
    assert!(runs[0].link.is_some());
    assert_eq!(
        runs[2].color.as_ref().map(|c| c.0.as_str()),
        Some(style_color),
        "uncoloured link on accent panel must take the box's text colour"
    );
    assert!(runs[2].link.is_some(), "link stays underlined/linked");
}

#[test]
fn huntm110_a_state_own_text_color_and_button_shape_states_keep_contrast() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "hunt-states-all",
        "title": "Hunt States All",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "t_own",
                        "name": "Title",
                        "kind": { "type": "text", "text": "Own state", "style": { "font": "Inter", "size": 32.0, "color": "#1F1F1F" } },
                        "frame": { "x": 60.0, "y": 40.0, "w": 500.0, "h": 80.0 },
                        "states": [{ "name": "hover", "text_style": { "font": "Inter", "size": 32.0, "color": "#1F1F1F" } }]
                    },
                    {
                        "id": "sh_state",
                        "kind": {
                            "type": "shape", "shape": "rectangle", "fill": "#FFFFFF00",
                            "text": { "text": "Shape", "style": { "font": "Inter", "size": 24.0, "color": "#1F1F1F" } }
                        },
                        "frame": { "x": 60.0, "y": 300.0, "w": 300.0, "h": 80.0 },
                        "states": [
                            { "name": "hover", "fill": "#FFFFFF" },
                            { "name": "active", "text_style": { "font": "Inter", "size": 24.0, "color": "#1F1F1F" } }
                        ]
                    },
                    {
                        "id": "btn_state",
                        "kind": {
                            "type": "button", "label": "Go", "fill": "#FFFFFF00",
                            "style": { "font": "Inter", "size": 24.0, "color": "#1F1F1F" }
                        },
                        "frame": { "x": 400.0, "y": 300.0, "w": 200.0, "h": 60.0 },
                        "states": [{ "name": "hover", "fill": "#FFFFFF" }]
                    }
                ]
            }]
        }]
    }))
    .expect("parse course");
    let mut s = Session::new(course);
    s.execute(
        "slide.set_design",
        &json!({ "slides": ["s1"], "design": "builtin:section-fill" }),
    )
    .expect("set_design section-fill");

    let accent = s.course.theme.effective_slot(ThemeColorSlot::Accent).0;
    let slide = s.course.play_slide("s1").expect("s1");

    // 1. Text state with its own text_style colour over the new accent panel.
    let t_own = slide
        .objects
        .iter()
        .find(|o| o.id == "t_own")
        .expect("t_own");
    let t_hover_col = t_own.states[0]
        .text_style
        .as_ref()
        .expect("hover text_style")
        .color
        .0
        .as_str();
    assert!(
        ratio(t_hover_col, &accent) >= 4.5,
        "text state own colour unreadable on accent: {t_hover_col} on {accent}"
    );

    // 2. Shape with transparent fill: Normal & active flip for accent; hover (#FFFFFF fill) stays dark.
    let sh = slide
        .objects
        .iter()
        .find(|o| o.id == "sh_state")
        .expect("sh_state");
    let sh_normal = match &sh.kind {
        ObjectKind::Shape { text: Some(t), .. } => t.style.color.0.as_str(),
        other => panic!("expected shape text, got {other:?}"),
    };
    assert!(
        ratio(sh_normal, &accent) >= 4.5,
        "shape normal {sh_normal} on {accent}"
    );
    let sh_hover = sh.states[0]
        .text_style
        .as_ref()
        .map_or(sh_normal, |ts| ts.color.0.as_str());
    assert!(
        ratio(sh_hover, "#FFFFFF") >= 4.5,
        "shape hover {sh_hover} on #FFFFFF"
    );
    let sh_active = sh.states[1]
        .text_style
        .as_ref()
        .map_or(sh_normal, |ts| ts.color.0.as_str());
    assert!(
        ratio(sh_active, &accent) >= 4.5,
        "shape active {sh_active} on {accent}"
    );

    // 3. Button with transparent fill: Normal flips for accent; hover (#FFFFFF fill) sets dark state.runs.
    let btn = slide
        .objects
        .iter()
        .find(|o| o.id == "btn_state")
        .expect("btn_state");
    let btn_normal = match &btn.kind {
        ObjectKind::Button {
            style: Some(st), ..
        } => st.color.0.as_str(),
        other => panic!("expected styled button, got {other:?}"),
    };
    assert!(
        ratio(btn_normal, &accent) >= 4.5,
        "button normal {btn_normal} on {accent}"
    );
    let btn_hover_col = btn.states[0]
        .runs
        .as_ref()
        .and_then(|r| r.first())
        .and_then(|r| r.color.as_ref())
        .map_or(btn_normal, |c| c.0.as_str());
    assert!(
        ratio(btn_hover_col, "#FFFFFF") >= 4.5,
        "button hover {btn_hover_col} on #FFFFFF"
    );
}
