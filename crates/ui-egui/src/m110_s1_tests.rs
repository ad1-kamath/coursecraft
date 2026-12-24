//! M110 s1: picking a theme in the editor changes the whole course.

use crate::hover_preview::HoverTarget;
use crate::test_harness::TestHarness;
use coursecraft_course::{Color, Course};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let mut course = Course::from_json(HELLO_COURSE).unwrap_or_else(|e| panic!("{e}"));
    course.theme.accent = Color("#2F6FEB".to_owned());
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "s-intro".into();
    h.idle_frame();
    h
}

fn dark() -> serde_json::Value {
    serde_json::json!({ "accent": "#005500", "background": "#101010", "text": "#EEEEEE" })
}

#[test]
fn m110_s1_picking_keeps_the_selection_and_says_what_changed() {
    let mut h = harness();
    h.editor.selection.object = Some("title".into());
    h.editor.apply_theme(dark());
    assert_eq!(h.editor.selection.object.as_deref(), Some("title"));
    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.clone())
        .unwrap_or_default();
    assert!(status.starts_with("Theme applied: "), "{status}");
    assert_eq!(h.editor.session.undo_names().len(), 1);
}

#[test]
fn m110_s1_preview_draws_the_slide_as_picking_would_leave_it() {
    let mut h = harness();
    let course = &h.editor.session.course;
    let mut theme = course.theme.clone();
    theme.accent = Color("#005500".to_owned());
    theme.background = Color("#101010".to_owned());
    theme.text = Color("#EEEEEE".to_owned());
    let target = HoverTarget::Theme {
        index: 0,
        theme: Box::new(theme),
    };
    let previewed = h
        .editor
        .ui
        .hover_preview
        .themed_course(&h.editor.session.course, &target, 0, "s-intro")
        .unwrap_or_else(|| panic!("a theme has a preview"));
    assert!(h.editor.session.undo_names().is_empty());
    h.editor.apply_theme(dark());
    assert_eq!(
        previewed.slide("s-intro"),
        h.editor.session.course.slide("s-intro")
    );
    assert_eq!(previewed.theme, h.editor.session.course.theme);
}

#[test]
fn m110_s1_an_open_text_edit_survives_and_keeps_the_new_colour() {
    let mut h = harness();
    h.editor.selection.object = Some("title".into());
    crate::canvas::start_inline_edit(&mut h.editor, "title");
    h.idle_frame();
    h.editor.apply_theme(dark());
    h.idle_frame();
    let edit = h.editor.ui.inline_edit.as_mut();
    let edit = edit.unwrap_or_else(|| panic!("the edit stays open"));
    edit.buffer = "New words".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    let slide = h.editor.session.course.slide("s-intro");
    let object = slide.and_then(|s| s.object("title"));
    let Some((object, _)) = object else {
        panic!("title stays");
    };
    let saved = serde_json::to_value(object).unwrap_or_default();
    assert_eq!(saved["kind"]["text"], "New words");
    assert_eq!(saved["kind"]["style"]["color"], "#EEEEEE");
}

#[test]
fn m110_s1_picking_keeps_the_master_view_open() {
    let mut h = harness();
    h.editor.enter_master_view();
    let master = h.editor.selection.slide.clone();
    h.editor.apply_theme(dark());
    h.idle_frame();
    assert!(h.editor.ui.master_view);
    assert_eq!(h.editor.selection.slide, master);
}

#[test]
fn m110_s1_a_gallery_tile_applies_the_theme_to_the_whole_course() {
    let mut h = harness();
    let tile = |h: &TestHarness, label: &str| {
        h.last_widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(label))
            .map(|w| w.bounds.center())
            .unwrap_or_else(|| panic!("no {label}"))
    };
    let design = tile(&h, "Design");
    h.click_at(design);
    let lagoon = tile(&h, "Lagoon");
    h.click_at(lagoon);
    let names = h.editor.session.undo_names();
    assert_eq!(names.len(), 1);
    assert_eq!(names[0], "Apply theme");
}

fn widget(h: &TestHarness, label: &str) -> egui::Pos2 {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label))
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("no {label}"))
}

/// Hover `pos` until the preview settles, keep what it drew, then click it and
/// check the slide is what was previewed.
fn hover_then_pick(h: &mut TestHarness, pos: egui::Pos2) {
    let before = h.editor.session.course.slide("s-intro").cloned();
    h.hover_at(pos);
    h.advance_time(0.20);
    h.frame(vec![egui::Event::PointerMoved(pos)]);
    let previewed = h
        .editor
        .ui
        .hover_preview
        .previewed_course()
        .unwrap_or_else(|| panic!("nothing previewed"));
    assert!(h.editor.session.undo_names().is_empty());
    h.click_at(pos);
    let course = &h.editor.session.course;
    assert_eq!(previewed.theme, course.theme);
    assert_eq!(previewed.slide("s-intro"), course.slide("s-intro"));
    assert_ne!(before.as_ref(), course.slide("s-intro"), "nothing changed");
}

#[test]
fn m110_s1_hovering_a_gallery_tile_shows_what_clicking_it_does() {
    let mut h = harness();
    let design = widget(&h, "Design");
    h.click_at(design);
    let lagoon = widget(&h, "Lagoon");
    hover_then_pick(&mut h, lagoon);
}

#[test]
fn m110_s1_hovering_a_font_pair_shows_what_clicking_it_does() {
    for pair in ["Inter / Lora", "Lora / Lora"] {
        let mut h = harness();
        for family in ["Lora", "Merriweather"] {
            h.editor
                .session
                .course
                .fonts
                .push(coursecraft_course::FontFace {
                    family: family.to_owned(),
                    style: coursecraft_course::FontStyle::Regular,
                    src: format!("fonts/{family}.ttf"),
                    weight: None,
                    fallback: false,
                });
        }
        h.editor.session.course.theme.font_weight = Some(600);
        h.editor.session.course.theme.font = "Merriweather".to_owned();
        for object in &mut h.editor.session.course.scenes[0].slides[0].objects {
            if let coursecraft_course::ObjectKind::Text { style, .. } = &mut object.kind {
                style.font = "Merriweather".to_owned();
                style.weight = Some(600);
            }
        }
        h.idle_frame();
        let design = widget(&h, "Design");
        h.click_at(design);
        h.idle_frame();
        let options = widget(&h, "Fonts options");
        h.click_at(options);
        h.idle_frame();
        if !h
            .last_widgets
            .iter()
            .any(|w| w.label.as_deref() == Some(pair))
        {
            assert_ne!(pair, "Inter / Lora", "the pair is offered");
            continue;
        }
        let entry = widget(&h, pair);
        hover_then_pick(&mut h, entry);
    }
}

#[test]
fn m110_s1_typing_not_yet_saved_survives_a_pick_with_coloured_runs() {
    let mut h = harness();
    let old_accent = h.editor.session.course.theme.accent.0.clone();
    h.editor.run(
        "text.style_range",
        serde_json::json!({ "slide": "s-intro", "object": "title", "start": 0, "end": 3,
            "color": old_accent }),
    );
    h.editor.selection.object = Some("title".into());
    crate::canvas::start_inline_edit(&mut h.editor, "title");
    h.idle_frame();
    let typed = {
        let edit = h.editor.ui.inline_edit.as_mut();
        let edit = edit.unwrap_or_else(|| panic!("editing"));
        edit.buffer.push_str(" typed");
        edit.buffer.clone()
    };
    h.idle_frame();
    // An accent light enough to read on the dark background, so it is kept.
    let mut theme = dark();
    theme["accent"] = serde_json::json!("#66FF66");
    h.editor.apply_theme(theme);
    h.idle_frame();
    crate::canvas::commit_inline_edit(&mut h.editor);
    let slide = h.editor.session.course.slide("s-intro");
    let Some((object, _)) = slide.and_then(|s| s.object("title")) else {
        panic!("title stays");
    };
    let saved = serde_json::to_value(object).unwrap_or_default();
    assert_eq!(saved["kind"]["runs"][0]["color"], "#66FF66", "{saved}");
    let words: String = saved["kind"]["runs"]
        .as_array()
        .map(|runs| runs.iter().filter_map(|r| r["text"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(words, typed);
}

#[test]
fn m110_s1_a_preview_copies_only_the_visible_slide() {
    let mut h = harness();
    let Some(first) = h.editor.session.course.scenes[0].slides.first().cloned() else {
        panic!("a slide");
    };
    for n in 0..500 {
        let mut slide = first.clone();
        slide.id = format!("copy{n}");
        h.editor.session.course.scenes[0].slides.push(slide);
    }
    let mut theme = h.editor.session.course.theme.clone();
    theme.text = Color("#EEEEEE".to_owned());
    let target = HoverTarget::Theme {
        index: 0,
        theme: Box::new(theme),
    };
    let previewed = h
        .editor
        .ui
        .hover_preview
        .themed_course(&h.editor.session.course, &target, 0, "s-intro")
        .unwrap_or_else(|| panic!("previewed"));
    assert_eq!(previewed.slides().count(), 1);
}

#[test]
fn m110_s1_hover_preview_placeholder_hints_use_themed_course() {
    fn prompt_color(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Color32> {
        fn walk(shape: &egui::epaint::Shape, label: &str) -> Option<egui::Color32> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == label => t
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|s| s.format.color)
                    .or(t.override_text_color),
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, label)),
                _ => None,
            }
        }
        shapes.iter().find_map(|cs| walk(&cs.shape, label))
    }

    let mut s = coursecraft_engine::Session::blank("Course");
    s.execute("master.add", &serde_json::json!({ "title": "Base" }))
        .expect("master.add");
    s.execute(
        "master.add_layout",
        &serde_json::json!({ "master": "master1", "id": "lay1" }),
    )
    .expect("master.add_layout");
    s.execute(
        "master.add_placeholder",
        &serde_json::json!({
            "master": "lay1",
            "kind": "title",
            "id": "ph_title",
            "frame": { "x": 80, "y": 40, "w": 900, "h": 90 }
        }),
    )
    .expect("master.add_placeholder");
    s.execute(
        "slide.set_master",
        &serde_json::json!({ "slides": ["slide1"], "master": "lay1" }),
    )
    .expect("slide.set_master");
    // Start on Night (dark background, light text) so hovering adjacent Slate switches hint ink to dark.
    s.execute(
        "theme.apply",
        &serde_json::json!({
            "accent": "#F2B13A",
            "background": "#1B1F27",
            "text": "#F1F3F6"
        }),
    )
    .expect("theme.apply");

    let mut h = TestHarness::new_with_size(s.course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.idle_frame();

    let design = widget(&h, "Design");
    h.click_at(design);
    h.idle_frame();
    let before_shapes = h.frame_shapes(vec![]);
    let dark_theme_color = prompt_color(&before_shapes, "Click to add title")
        .unwrap_or_else(|| panic!("expected unfilled title placeholder hint"));

    let slate = widget(&h, "Slate");
    h.hover_at(slate);
    h.advance_time(0.20);
    let hover_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(slate)]);
    let hover_color = prompt_color(&hover_shapes, "Click to add title")
        .unwrap_or_else(|| panic!("expected hovered title placeholder hint"));
    assert_ne!(
        hover_color, dark_theme_color,
        "hover preview must not keep the old theme's hint colour"
    );

    h.click_at(slate);
    let picked_shapes = h.frame_shapes(vec![]);
    let picked_color = prompt_color(&picked_shapes, "Click to add title")
        .unwrap_or_else(|| panic!("expected picked title placeholder hint"));
    assert_eq!(hover_color, picked_color);
}
