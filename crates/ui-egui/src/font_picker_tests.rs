//! Headless UI harness tests for the Format panel's Font picker (Step f20).

use std::time::Instant;

use crate::SystemFontChoice;
use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers, Popup, Rect, epaint::Shape};

pub(crate) fn montserrat_harness(font: &str) -> TestHarness {
    let mut course = course_with_text(font, &[]);
    let bytes: std::sync::Arc<[u8]> = include_bytes!("../../render/fonts/Inter-Medium.ttf")
        .as_slice()
        .into();
    // Use a bundled face as test data for each synthetic family/weight declaration.
    let src = "fonts/test.ttf".to_owned();
    course.fonts = (1..=9)
        .map(|step| coursecraft_course::FontFace {
            family: "Montserrat".to_owned(),
            style: coursecraft_course::FontStyle::Regular,
            weight: Some(step * 100),
            src: src.clone(),
            fallback: false,
        })
        .collect();
    let mut harness = TestHarness::new(course);
    harness.editor.set_media(vec![(src, bytes)]);
    harness.editor.ui.system_fonts = Some(vec![]);
    harness
}

#[test]
fn m100_51_font_picker_expands_weights_and_searches_directly() {
    let mut harness = montserrat_harness("Montserrat");
    open_font_picker(&mut harness, "Montserrat");
    assert!(harness.find_text("Montserrat Thin").is_none());
    harness.press(Key::ArrowRight, Modifiers::NONE);
    assert!(harness.find_text("Montserrat Thin").is_some());
    harness.press(Key::ArrowRight, Modifiers::NONE);
    harness.press(Key::ArrowLeft, Modifiers::NONE);
    assert!(harness.find_text("Montserrat Thin").is_none());

    // Click the accessible expander. Clicking it keeps the picker open.
    harness.idle_frame();
    let chevron = harness
        .last_widgets
        .iter()
        .find(|node| node.label.as_deref() == Some("Expand weights for Montserrat"))
        .expect("expand button")
        .bounds
        .center();
    harness.click_at(chevron);
    assert!(Popup::is_any_open(&harness.ctx));
    assert!(harness.find_text("Montserrat Thin").is_some());
    harness.press(Key::ArrowLeft, Modifiers::NONE);
    assert!(harness.find_text("Montserrat Thin").is_none());
    harness.type_text("montserrat extr");
    // Left/Right must still move the cursor when editing a nonempty query.
    harness.press(Key::ArrowLeft, Modifiers::NONE);
    harness.press(Key::ArrowRight, Modifiers::NONE);
    harness.type_text("a");
    assert!(harness.find_text("Montserrat ExtraLight").is_some());
    assert!(harness.find_text("Montserrat ExtraBold").is_some());
    assert!(harness.find_text("Montserrat Thin").is_none());
    harness.press(Key::ArrowDown, Modifiers::NONE);
    harness.press(Key::ArrowUp, Modifiers::NONE);
    harness.press(Key::ArrowDown, Modifiers::NONE);
    harness.press(Key::Enter, Modifiers::NONE);
    assert!(!Popup::is_any_open(&harness.ctx));
    assert_eq!(text_font(&harness), ("Montserrat".into(), Some(800)));
}

fn text_font(harness: &TestHarness) -> (String, Option<u16>) {
    let (object, _) = harness
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .object("t1")
        .unwrap();
    let coursecraft_course::ObjectKind::Text { style, runs, .. } = &object.kind else {
        panic!("expected text");
    };
    (
        runs.first()
            .and_then(|run| run.font.as_ref())
            .unwrap_or(&style.font)
            .clone(),
        runs.first().and_then(|run| run.weight).or(style.weight),
    )
}

#[test]
fn m100_51_picking_weight_row_sets_family_and_weight_in_one_undo() {
    let mut harness = montserrat_harness("Inter");
    let history = harness.editor.session.undo_len();
    open_font_picker(&mut harness, "Inter");
    harness.type_text("extrabold");
    let row = harness
        .find_text("Montserrat ExtraBold")
        .expect("weight search result");
    harness.click_at(row);
    assert_eq!(text_font(&harness), ("Montserrat".into(), Some(800)));
    assert_eq!(harness.editor.session.undo_len(), history + 1);

    open_font_picker(&mut harness, "Montserrat ExtraBold");
    harness.type_text("extrabold");
    let input = harness.next_raw_input(vec![]);
    let output = harness.ctx.run_ui(input, |ui| {
        let _ = harness.editor.show(ui);
    });
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accessibility update");
    assert!(update.nodes.iter().any(|(_, node)| {
        node.label() == Some("Font Montserrat ExtraBold") && node.is_selected() == Some(true)
    }));
    output.drop_without_applying_deltas();
    harness.press(Key::Escape, Modifiers::NONE);
    harness
        .editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo");
    assert_eq!(text_font(&harness), ("Inter".into(), None));

    harness
        .editor
        .run("edit.redo", serde_json::json!({}))
        .expect("redo");
    open_font_picker(&mut harness, "Montserrat ExtraBold");
    harness.type_text("inter");
    harness.press(Key::Enter, Modifiers::NONE);
    assert_eq!(text_font(&harness), ("Inter".into(), Some(800)));
}

#[test]
fn m100_51_legacy_combined_family_name_still_renders() {
    let mut harness = montserrat_harness("Montserrat ExtraBold");
    harness.idle_frame();
    let input = harness.next_raw_input(vec![]);
    let output = harness.ctx.run_ui(input, |ui| {
        let ctx = ui.ctx();
        let exact = coursecraft_render::slide_font_weighted_loaded(
            ctx,
            Some("Montserrat"),
            800,
            false,
            18.0,
        )
        .expect("loaded ExtraBold face");
        assert_eq!(
            coursecraft_render::slide_font_weighted(
                ctx,
                Some("Montserrat ExtraBold"),
                400,
                false,
                18.0
            ),
            exact,
        );
        assert_ne!(
            coursecraft_render::slide_font_weighted(ctx, Some("Montserrat"), 400, false, 18.0),
            exact,
        );
    });
    output.drop_without_applying_deltas();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m100_51_installed_weight_embedding_and_formatting_share_undo() {
    let folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../render/fonts");
    let index = coursecraft_media::system_fonts::SystemFontIndex::from_folders(&[folder]);
    let family = index
        .families()
        .iter()
        .find(|family| {
            family
                .faces
                .iter()
                .any(|face| face.weight == 600 && !face.italic)
        })
        .expect("bundled semibold face");
    let mut harness = TestHarness::new(course_with_text("Georgia", &[]));
    let mut params = crate::font_picker::font_fields(&family.name, Some(600));
    params["slide"] = serde_json::json!("slide1");
    params["object"] = serde_json::json!("t1");
    params["start"] = serde_json::json!(0);
    params["end"] = serde_json::json!(0);
    harness.editor.apply_installed_font_weight(
        &index,
        &family.name,
        600,
        vec![("text.style_range".into(), params)],
    );
    assert_eq!(text_font(&harness), (family.name.clone(), Some(600)));
    assert!(
        harness
            .editor
            .session
            .course
            .fonts
            .iter()
            .any(|face| face.weight_value() == 600)
    );
    assert_eq!(harness.editor.session.undo_len(), 1);
    harness
        .editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo both");
    assert_eq!(text_font(&harness), ("Georgia".into(), None));
    assert!(harness.editor.session.course.fonts.is_empty());
}

#[test]
fn m100_51_font_picker_1000_families_fast_and_zero_disk_reads() {
    use coursecraft_render::SystemFontData;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[derive(Default)]
    struct CountingProvider(AtomicUsize);

    impl crate::SystemFontProvider for CountingProvider {
        fn load_face(
            &self,
            _: &str,
            _: coursecraft_course::FontStyle,
        ) -> Option<(coursecraft_course::FontStyle, SystemFontData)> {
            self.0.fetch_add(1, Ordering::Relaxed);
            None
        }

        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            if !italic && family.starts_with("Installed ") {
                (1..=9).map(|step| step * 100).collect()
            } else {
                Vec::new()
            }
        }
    }

    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    let provider = Arc::new(CountingProvider::default());
    harness
        .editor
        .set_system_font_provider(Some(provider.clone()));
    harness.editor.ui.system_fonts = Some(
        (0..1000)
            .map(|i| SystemFontChoice {
                name: format!("Installed {i:04}"),
                embedding_restricted: false,
            })
            .collect(),
    );
    let start = Instant::now();
    open_font_picker(&mut harness, "Inter");
    harness.press(Key::ArrowDown, Modifiers::NONE);
    harness.press(Key::ArrowRight, Modifiers::NONE);
    assert!(harness.find_text("Installed 0000 Thin").is_some());
    harness.type_text("installed 0999 black");
    assert!(harness.find_text("Installed 0999 Black").is_some());
    for _ in 0..4 {
        harness.idle_frame();
    }
    // Hang guard only (measured a fraction of a second here): the found
    // rows and the zero disk reads below prove the picker stayed virtualised.
    assert!(
        start.elapsed().as_secs_f32() < 20.0,
        "picker took {:?}",
        start.elapsed()
    );
    assert_eq!(provider.0.load(Ordering::Relaxed), 0);
}

fn find_text_left_x(shape: &Shape, label: &str) -> Option<f32> {
    match shape {
        Shape::Text(t) if t.galley.text() == label => Some(t.pos.x),
        Shape::Vec(v) => v.iter().find_map(|s| find_text_left_x(s, label)),
        _ => None,
    }
}

#[test]
fn m100_51_theme_font_rows_carry_weight_without_child_indent_or_collapse() {
    let mut harness = montserrat_harness("Inter");
    harness.editor.session.course.theme.heading_font = Some("Montserrat".into());
    harness.editor.session.course.theme.heading_font_weight = Some(800);
    harness.editor.session.course.theme.font = "Inter".into();
    harness.editor.session.course.theme.font_weight = None;

    open_font_picker(&mut harness, "Inter");
    let shapes = harness.frame_shapes(vec![]);
    let heading_x = shapes
        .iter()
        .find_map(|cs| find_text_left_x(&cs.shape, "Montserrat (Headings)"))
        .expect("Montserrat (Headings) row visible");
    let body_x = shapes
        .iter()
        .find_map(|cs| find_text_left_x(&cs.shape, "Inter (Body)"))
        .expect("Inter (Body) row visible");
    assert!(
        (heading_x - body_x).abs() < 1.0,
        "Theme Fonts rows must align without child indent: heading={heading_x}, body={body_x}"
    );

    // Highlight starts on current "Inter" in "In this course"; move up twice to "Montserrat (Headings)".
    harness.press(Key::ArrowUp, Modifiers::NONE);
    harness.press(Key::ArrowUp, Modifiers::NONE);
    harness.press(Key::ArrowLeft, Modifiers::NONE);
    harness.press(Key::Enter, Modifiers::NONE);
    assert!(!Popup::is_any_open(&harness.ctx));
    assert_eq!(text_font(&harness), ("Montserrat".into(), Some(800)));
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../media/src/test_font.rs"]
mod m101_font_fixture;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_58_aptos_display_appears_in_ribbon_inspector_theme_fonts_and_search() {
    use coursecraft_media::system_fonts::SystemFontIndex;
    use coursecraft_render::SystemFontData;
    use std::sync::Arc;

    struct IndexProvider(Arc<SystemFontIndex>);

    impl crate::SystemFontProvider for IndexProvider {
        fn load_face(
            &self,
            family: &str,
            style: coursecraft_course::FontStyle,
        ) -> Option<(coursecraft_course::FontStyle, SystemFontData)> {
            let (_, face) = self.0.resolve_face(
                family,
                match style {
                    coursecraft_course::FontStyle::Regular => {
                        coursecraft_media::FontFileStyle::Regular
                    }
                    coursecraft_course::FontStyle::Bold => coursecraft_media::FontFileStyle::Bold,
                    coursecraft_course::FontStyle::Italic => {
                        coursecraft_media::FontFileStyle::Italic
                    }
                    coursecraft_course::FontStyle::BoldItalic => {
                        coursecraft_media::FontFileStyle::BoldItalic
                    }
                },
            )?;
            let bytes = self.0.load_face_bytes(face)?;
            Some((
                style,
                SystemFontData {
                    bytes,
                    face_index: face.face_index,
                },
            ))
        }

        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            self.0.weights(family, italic)
        }
    }

    let folder = m101_font_fixture::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    for (weight, legacy, sub, file) in [
        (400, "Aptos", "Regular", "Aptos.ttf"),
        (700, "Aptos", "Bold", "Aptos-Bold.ttf"),
    ] {
        let bytes = m101_font_fixture::weighted_font(
            weight,
            &[(1, legacy), (2, sub), (16, "Aptos"), (17, sub)],
        );
        std::fs::write(folder.0.join(file), bytes).unwrap();
    }
    for (weight, id1, id2, id17, id22, file) in [
        (
            400,
            "Aptos Display",
            "Regular",
            "Display",
            "Regular",
            "Aptos-Display.ttf",
        ),
        (
            600,
            "Aptos Display SemiBold",
            "Regular",
            "Display SemiBold",
            "SemiBold",
            "Aptos-Display-SemiBold.ttf",
        ),
        (
            700,
            "Aptos Display",
            "Bold",
            "Display Bold",
            "Bold",
            "Aptos-Display-Bold.ttf",
        ),
    ] {
        let bytes = m101_font_fixture::weighted_font(
            weight,
            &[
                (1, id1),
                (2, id2),
                (16, "Aptos"),
                (17, id17),
                (21, "Aptos Display"),
                (22, id22),
            ],
        );
        std::fs::write(folder.0.join(file), bytes).unwrap();
    }

    let index = Arc::new(SystemFontIndex::from_folders(std::slice::from_ref(
        &folder.0,
    )));
    let choices: Vec<SystemFontChoice> = index
        .families()
        .iter()
        .map(|f| SystemFontChoice {
            name: f.name.clone(),
            embedding_restricted: f.embedding_restricted,
        })
        .collect();
    assert!(choices.iter().any(|c| c.name == "Aptos"));
    assert!(choices.iter().any(|c| c.name == "Aptos Display"));

    let mut harness = TestHarness::new(course_with_text("Georgia", &[]));
    harness
        .editor
        .set_system_font_provider(Some(Arc::new(IndexProvider(Arc::clone(&index)))));
    harness.editor.ui.system_fonts = Some(choices);
    harness.editor.ui.ribbon.visible = true;
    harness.editor.selection.slide = "slide1".into();
    harness.editor.selection.object = Some("t1".into());
    harness.editor.ui.properties_tab = PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();
    assert!(harness.find_text("Aptos Display").is_none());

    // 1. Format Inspector Font picker lists "Aptos Display", expands weights, and searches.
    open_font_picker(&mut harness, "Georgia");
    assert!(harness.find_text("Aptos").is_some());
    assert!(harness.find_text("Aptos Display").is_some());
    let chevron = harness
        .last_widgets
        .iter()
        .find(|node| node.label.as_deref() == Some("Expand weights for Aptos Display"))
        .expect("expand weights button for Aptos Display")
        .bounds
        .center();
    harness.click_at(chevron);
    assert!(harness.find_text("Aptos Display SemiBold").is_some());
    assert!(harness.find_text("Aptos Display Bold").is_some());

    // Search "display" and "aptos display".
    harness.type_text("display");
    assert!(harness.find_text("Aptos Display").is_some());
    assert!(harness.find_text("Aptos Display SemiBold").is_some());
    assert!(harness.find_text("Aptos").is_none());
    harness.press(Key::A, Modifiers::COMMAND);
    harness.press(Key::Backspace, Modifiers::NONE);
    harness.type_text("aptos display");
    assert!(harness.find_text("Aptos Display").is_some());
    assert!(harness.find_text("Aptos Display SemiBold").is_some());
    assert!(harness.find_text("Aptos").is_none());
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();

    // 2. Ribbon Font dropdown lists "Aptos Display" and its weights via search.
    let ribbon_rect = harness.editor.ui.ribbon.rect;
    let ribbon_font = harness
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Font") && ribbon_rect.contains(w.bounds.center()))
        .map(|w| w.bounds.center())
        .expect("Font combo in Ribbon");
    harness.click_at(ribbon_font);
    harness.idle_frame();
    harness.type_text("aptos display");
    assert!(harness.find_text("Aptos Display").is_some());
    assert!(harness.find_text("Aptos Display SemiBold").is_some());
    assert!(harness.find_text("Aptos").is_none());
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();

    // 3. Theme Fonts dialog lists "Aptos Display" and its weights via search.
    crate::theme_dialog::open_theme_fonts_dialog(&mut harness.editor);
    harness.idle_frame();
    harness.idle_frame();
    let theme_font = harness
        .find_text("Inter")
        .expect("Theme Fonts picker button");
    harness.click_at(theme_font);
    harness.idle_frame();
    harness.type_text("display");
    assert!(harness.find_text("Aptos Display").is_some());
    assert!(harness.find_text("Aptos Display SemiBold").is_some());
    assert!(harness.find_text("Aptos").is_none());
    harness.press(Key::Escape, Modifiers::NONE);
    harness.editor.ui.theme_dialog.fonts_open = false;
    harness.idle_frame();

    // 4. Format Inspector Weight dropdown shows Aptos Display's weights (400/600/700).
    let mut params = crate::font_picker::font_fields("Aptos Display", None);
    params["slide"] = serde_json::json!("slide1");
    params["object"] = serde_json::json!("t1");
    params["start"] = serde_json::json!(0);
    params["end"] = serde_json::json!(0);
    harness
        .editor
        .run("text.style_range", params)
        .expect("set t1 font to Aptos Display");
    harness.idle_frame();
    harness.idle_frame();
    let panel = harness.right_panel_rect();
    let weight_combo = harness
        .find_text_in("Regular (400)", panel)
        .expect("Weight combo in Format panel");
    harness.click_at(weight_combo);
    harness.idle_frame();
    assert!(harness.find_text("Semibold (600)").is_some());
    assert!(harness.find_text("Bold (700)").is_some());
    assert!(harness.find_text("Thin (100)").is_none());
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
}

fn course_with_text(font: &str, extra_fonts: &[&str]) -> Course {
    let fonts_json: Vec<serde_json::Value> = extra_fonts
        .iter()
        .map(|f| {
            serde_json::json!({
                "family": f,
                "style": "regular",
                "src": format!("fonts/{}.ttf", f.to_lowercase().replace(' ', "_"))
            })
        })
        .collect();
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "font-picker-test",
        "title": "Font Picker Test",
        "slide_size": { "w": 1280, "h": 720 },
        "fonts": fonts_json,
        "scenes": [{
            "id": "s1",
            "title": "Scene",
            "slides": [{
                "id": "slide1",
                "title": "Slide",
                "objects": [{
                    "id": "t1",
                    "name": "Text 1",
                    "kind": {
                        "type": "text",
                        "text": "Hello",
                        "style": { "font": font, "size": 24, "color": "#000000" }
                    },
                    "frame": { "x": 40, "y": 40, "w": 400, "h": 100 }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn open_font_picker(harness: &mut TestHarness, current_label: &str) {
    // The Style section's More… rows above Text would push the picker to the panel's foot.
    close_style_more(harness);
    harness.editor.selection.slide = "slide1".into();
    harness.editor.selection.object = Some("t1".into());
    harness.editor.ui.properties_tab = PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();
    let combo = harness
        .scroll_right_panel_to(current_label)
        .expect("font picker button in Format panel");
    harness.click_at(combo);
    harness.idle_frame();
}

fn close_style_more(harness: &mut TestHarness) {
    harness
        .editor
        .ui
        .panels
        .sections
        .set_more_open(crate::panels::Section::ObjectStyle, false);
}

fn walk_rects(shape: &Shape, out: &mut Vec<Rect>) {
    match shape {
        Shape::Rect(r) => out.push(r.rect),
        Shape::Vec(v) => {
            for s in v {
                walk_rects(s, out);
            }
        }
        _ => {}
    }
}

/// Inspect the popup containing `"Add font…"`.
/// Returns `(popup_rect, distinct_scroll_clip_rects, scrollbar_rects)`.
fn inspect_popup(harness: &mut TestHarness) -> (Rect, Vec<Rect>, Vec<Rect>) {
    let shapes = harness.frame_shapes(vec![]);
    let add_font_pos = harness
        .find_text("Add font…")
        .expect("Add font… button must be visible in open popup");

    // Find the topmost popup background rect containing "Add font…".
    let mut popup_rect = Rect::NOTHING;
    let mut popup_idx = 0usize;
    for (idx, cs) in shapes.iter().enumerate() {
        let mut rects = Vec::new();
        walk_rects(&cs.shape, &mut rects);
        for r in rects {
            if r.contains(add_font_pos)
                && r.width() < 600.0
                && r.height() < 650.0
                && r.width() >= 200.0
                && r.height() >= 150.0
            {
                popup_rect = r;
                popup_idx = idx;
            }
        }
    }

    let mut scroll_clips: Vec<Rect> = Vec::new();
    let mut scrollbar_rects: Vec<Rect> = Vec::new();
    for cs in &shapes[popup_idx..] {
        let shape_bounds = cs.shape.visual_bounding_rect();
        if cs.clip_rect.top() >= popup_rect.top() - 8.0
            && cs.clip_rect.bottom() <= popup_rect.bottom() + 8.0
            && cs.clip_rect.height() < popup_rect.height() - 20.0
            && cs.clip_rect.height() > 50.0
            && shape_bounds.is_positive()
            && popup_rect.contains(shape_bounds.center())
            && !scroll_clips.contains(&cs.clip_rect)
        {
            scroll_clips.push(cs.clip_rect);
        }
        let mut rects = Vec::new();
        walk_rects(&cs.shape, &mut rects);
        for r in rects {
            if popup_rect.contains(r.center())
                && r.bottom() <= add_font_pos.y
                && r.width() >= 2.0
                && r.width() <= 18.0
                && r.height() > 20.0
            {
                scrollbar_rects.push(r);
            }
        }
    }

    (popup_rect, scroll_clips, scrollbar_rects)
}

#[test]
fn font_picker_has_one_scroll_area_and_large_fixed_popup() {
    let mut harness = TestHarness::new(course_with_text("Inter", &["Lato"]));
    harness.editor.ui.system_fonts = Some(
        (0..40)
            .map(|i| SystemFontChoice {
                name: format!("SysFont {i:02}"),
                embedding_restricted: false,
            })
            .collect(),
    );
    open_font_picker(&mut harness, "Inter");

    let (popup_rect, scroll_clips, _) = inspect_popup(&mut harness);
    assert!(
        popup_rect.width() >= 370.0 && popup_rect.width() <= 410.0,
        "popup width should be ~380 px, got {}",
        popup_rect.width()
    );
    assert!(
        popup_rect.height() >= 350.0 && popup_rect.height() <= 540.0,
        "popup height should be up to 520 px, got {}",
        popup_rect.height()
    );
    let in_course = harness.find_text_clipped("In this course");
    assert_eq!(
        scroll_clips.len(),
        1,
        "expected exactly 1 ScrollArea in font picker popup (popup_rect={popup_rect:?}, in_course={in_course:?}), got {}: {scroll_clips:?}",
        scroll_clips.len()
    );
    assert!(
        harness.find_text("In this course").is_some(),
        "expected 'In this course' section header"
    );

    // Clamping on a short window (height < 520).
    let mut small =
        TestHarness::new_with_size(course_with_text("Inter", &["Lato"]), (1100.0, 480.0));
    small.editor.ui.system_fonts = Some(
        (0..40)
            .map(|i| SystemFontChoice {
                name: format!("SysFont {i:02}"),
                embedding_restricted: false,
            })
            .collect(),
    );
    close_style_more(&mut small);
    small.editor.selection.slide = "slide1".into();
    small.editor.selection.object = Some("t1".into());
    small.editor.ui.properties_tab = PropertiesTab::Object;
    small.idle_frame();
    small.idle_frame();
    small.scroll_over(small.right_panel_rect().center(), -150.0);
    small.idle_frame();
    let combo = small
        .scroll_right_panel_to("Inter")
        .expect("font picker button in Format panel");
    small.click_at(combo);
    small.idle_frame();
    let (small_rect, _, _) = inspect_popup(&mut small);
    assert!(
        small_rect.width() <= 410.0 && small_rect.height() <= 480.0,
        "popup must clamp to short window, got {small_rect:?}"
    );
}

#[test]
fn font_picker_popup_width_and_scrollbar_stay_constant_with_short_and_long_names() {
    let mut choices: Vec<SystemFontChoice> = (0..50)
        .map(|i| SystemFontChoice {
            name: format!("A{i:02}"),
            embedding_restricted: false,
        })
        .collect();
    choices.extend((0..50).map(|i| SystemFontChoice {
        name: format!(
            "Z Very Long Font Family Name Number {i:02} That Should Not Resize Popup Or Scrollbar"
        ),
        embedding_restricted: false,
    }));

    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    harness.editor.ui.system_fonts = Some(choices);
    open_font_picker(&mut harness, "Inter");

    let (top_popup, top_clips, top_bars) = inspect_popup(&mut harness);
    assert_eq!(top_clips.len(), 1);
    assert!(!top_bars.is_empty(), "scrollbar should be painted");

    // Scroll down to the long font names (scroll inside the popup's ScrollArea).
    let scroll_pos = egui::pos2(top_popup.center().x, top_clips[0].center().y);
    for _ in 0..8 {
        harness.scroll_over(scroll_pos, -300.0);
    }
    let (bot_popup, bot_clips, bot_bars) = inspect_popup(&mut harness);
    assert_eq!(bot_clips.len(), 1);
    assert!(!bot_bars.is_empty(), "scrollbar should still be painted");

    assert!(
        (top_popup.width() - bot_popup.width()).abs() < 1.0,
        "popup width changed: {} vs {}",
        top_popup.width(),
        bot_popup.width()
    );
    assert!(
        (top_clips[0].height() - bot_clips[0].height()).abs() < 1.0,
        "scroll clip height changed: {} vs {}",
        top_clips[0].height(),
        bot_clips[0].height()
    );
    let top_bar = top_bars.last().expect("top scrollbar");
    let bot_bar = bot_bars.last().expect("bottom scrollbar");
    assert!(
        (top_bar.left() - bot_bar.left()).abs() < 1.0
            && (top_bar.height() - bot_bar.height()).abs() < 1.0,
        "scrollbar x or height jumped: {top_bar:?} vs {bot_bar:?}"
    );
}

#[test]
fn font_picker_search_filters_across_sections() {
    let mut harness = TestHarness::new(course_with_text("Inter", &["Lato"]));
    harness.editor.ui.properties.recent_fonts = vec!["Roboto".into()];
    harness.editor.ui.system_fonts = Some(vec![
        SystemFontChoice {
            name: "Georgia".into(),
            embedding_restricted: false,
        },
        SystemFontChoice {
            name: "Arial".into(),
            embedding_restricted: false,
        },
    ]);
    open_font_picker(&mut harness, "Inter");

    assert!(harness.find_text("In this course").is_some());
    assert!(harness.find_text("Recent").is_some());
    assert!(harness.find_text("On this computer").is_some());

    // Search field is focused on open; typing filters all three sections.
    harness.type_text("o");
    harness.idle_frame();
    assert!(harness.find_text("Lato").is_some());
    assert!(harness.find_text("Roboto").is_some());
    assert!(harness.find_text("Georgia").is_some());
    assert!(harness.find_text("Arial").is_none());

    // No matches.
    harness.type_text("zzz");
    harness.idle_frame();
    assert!(harness.find_text("No matching fonts").is_some());
    assert!(
        harness.find_text("Add font…").is_some(),
        "Add font… stays pinned"
    );
}

#[test]
fn font_picker_1200_fonts_render_quickly() {
    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    harness.editor.ui.system_fonts = Some(
        (0..1200)
            .map(|i| SystemFontChoice {
                name: format!("Font Family {i:04}"),
                embedding_restricted: i % 10 == 0,
            })
            .collect(),
    );

    let start = Instant::now();
    open_font_picker(&mut harness, "Inter");
    for _ in 0..4 {
        harness.idle_frame();
    }
    let elapsed = start.elapsed();
    // Hang guard only (measured a fraction of a second here): the
    // not-painted assertion below is what proves virtualisation.
    assert!(
        elapsed.as_secs_f32() < 20.0,
        "1200 fonts took too long to render: {elapsed:?}"
    );
    // Virtualised: far-down font should not be painted while at top.
    assert!(harness.find_text("Font Family 1199").is_none());
}

#[test]
fn font_picker_keyboard_navigation_and_selection() {
    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    harness.editor.ui.system_fonts = Some(vec![
        SystemFontChoice {
            name: "Arial".into(),
            embedding_restricted: false,
        },
        SystemFontChoice {
            name: "Georgia".into(),
            embedding_restricted: false,
        },
    ]);
    open_font_picker(&mut harness, "Inter");

    // Esc closes without changing font.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(!Popup::is_any_open(&harness.ctx));

    // Reopen, type "Geor", press Enter -> picks Georgia.
    open_font_picker(&mut harness, "Inter");
    harness.type_text("Geor");
    harness.idle_frame();
    harness.press(Key::Enter, Modifiers::NONE);
    let reqs = harness.idle_frame();
    // Note: press(Key::Enter) already ran one frame; check via frame or recent_fonts.
    let _ = reqs;
    assert!(!Popup::is_any_open(&harness.ctx));
    assert!(
        harness
            .editor
            .ui
            .properties
            .recent_fonts
            .iter()
            .any(|f| f == "Georgia"),
        "Enter should have selected Georgia into recent_fonts: {:?}",
        harness.editor.ui.properties.recent_fonts
    );
}

#[test]
fn font_picker_current_font_scrolled_into_view() {
    let extra: Vec<String> = (0..100).map(|i| format!("CourseFont {i:03}")).collect();
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let mut harness = TestHarness::new(course_with_text("CourseFont 080", &extra_refs));
    harness.editor.ui.system_fonts = Some(vec![]);

    open_font_picker(&mut harness, "CourseFont 080");
    let (_, scroll_clips, _) = inspect_popup(&mut harness);
    assert_eq!(scroll_clips.len(), 1);
    let scroll_clip = scroll_clips[0];

    let matches = harness.find_texts("CourseFont 080");
    assert!(
        matches
            .iter()
            .any(|pos| scroll_clip.top() <= pos.y && pos.y <= scroll_clip.bottom()),
        "current font CourseFont 080 should be scrolled into view ({scroll_clip:?}), found at {matches:?}"
    );
}

#[test]
fn font_picker_restricted_font_keeps_marker() {
    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "Georgia".into(),
        embedding_restricted: true,
    }]);
    open_font_picker(&mut harness, "Inter");
    assert!(harness.find_text("restricted").is_some());
}

#[test]
fn font_picker_selected_row_and_restricted_badge_pass_contrast_in_light_and_dark() {
    use coursecraft_render::{Palette, ThemeMode, contrast_ratio};
    for (mode, pal) in [
        (ThemeMode::Light, Palette::light()),
        (ThemeMode::Dark, Palette::dark()),
    ] {
        assert!(
            contrast_ratio(pal.text, pal.accent_subtle) >= 4.5,
            "mode={mode:?} selected row text contrast must be >= 4.5"
        );
        assert!(
            contrast_ratio(pal.text_secondary, pal.accent_subtle) >= 4.5,
            "mode={mode:?} selected row restricted badge contrast must be >= 4.5"
        );
        let mut harness =
            TestHarness::new_with_theme(course_with_text("Georgia", &[]), (1280.0, 800.0), mode);
        harness.editor.ui.system_fonts = Some(vec![
            SystemFontChoice {
                name: "Arial".into(),
                embedding_restricted: false,
            },
            SystemFontChoice {
                name: "Georgia".into(),
                embedding_restricted: true,
            },
        ]);
        open_font_picker(&mut harness, "Georgia");
        assert!(harness.find_text("restricted").is_some());
        let report = harness.layout_report(1);
        let popup_contrast: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.contains("low-contrast") && f.contains("Foreground"))
            .collect();
        assert!(
            popup_contrast.is_empty(),
            "mode={mode:?} should have 0 contrast failures in font picker popup, got: {popup_contrast:#?}"
        );
    }
}

#[test]
fn font_picker_long_names_keep_stable_width_and_show_full_name_tooltip() {
    let mut harness = TestHarness::new(course_with_text("Inter", &["Lato"]));
    let long_prefix =
        "Noto Sans Traditional Chinese ExtraCondensed SemiBold Italic Display UltraWide Extended";
    let sys: Vec<SystemFontChoice> = (0..120)
        .map(|i| {
            let name = if i % 2 == 0 {
                format!("Z{i:03}")
            } else {
                format!("{long_prefix} {i:03}")
            };
            SystemFontChoice {
                name,
                embedding_restricted: false,
            }
        })
        .collect();
    let first_long = sys[1].name.clone();
    harness.editor.ui.system_fonts = Some(sys);

    open_font_picker(&mut harness, "Inter");
    let (r0, scroll_clips, bars0) = inspect_popup(&mut harness);
    assert_eq!(scroll_clips.len(), 1, "must have exactly 1 ScrollArea");
    assert!(
        r0.width() >= 370.0 && r0.width() <= 410.0,
        "popup width should be ~380 pt (+ popup margin), got {}",
        r0.width()
    );
    let bar_x0 = bars0.first().map(|r| r.min.x);

    // Scroll top to bottom in 8 steps and verify width and scrollbar x never jump.
    for step in 0..8 {
        harness.scroll_over(r0.center(), -220.0);
        let (r_i, _, bars_i) = inspect_popup(&mut harness);
        assert!(
            (r_i.width() - r0.width()).abs() <= 1.0,
            "step {step}: popup width jumped from {} to {}",
            r0.width(),
            r_i.width()
        );
        if let (Some(x0), Some(bi)) = (bar_x0, bars_i.first()) {
            assert!(
                (bi.min.x - x0).abs() <= 1.0,
                "step {step}: scrollbar x jumped from {x0} to {}",
                bi.min.x
            );
        }
    }

    // Reopen at top and hover a truncated long font name to verify full-name tooltip.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    open_font_picker(&mut harness, "Inter");
    harness.idle_frame();
    harness.idle_frame();
    let long_pos = harness
        .find_text_containing("Noto Sans")
        .expect("long font row should be visible");
    let tip = harness.probe_tooltip(long_pos);
    assert_eq!(
        tip.as_deref(),
        Some(first_long.as_str()),
        "hovering truncated font name should show full name tooltip, got {tip:?}"
    );
}

#[test]
fn font_picker_shows_twelve_rows_and_clamps_to_small_viewports() {
    use coursecraft_render::ThemeMode;
    // 1440x900 @ 1.0: >= 12 font rows visible simultaneously.
    let mut big = TestHarness::new_with_config(
        course_with_text("Inter", &[]),
        (1440.0, 900.0),
        ThemeMode::Dark,
        1.0,
        true,
    );
    big.editor.ui.system_fonts = Some(
        (0..40)
            .map(|i| SystemFontChoice {
                name: format!("FontRow {i:02}"),
                embedding_restricted: false,
            })
            .collect(),
    );
    open_font_picker(&mut big, "Inter");
    let (_, scroll_clips, _) = inspect_popup(&mut big);
    assert_eq!(scroll_clips.len(), 1);
    let visible_rows = (0..40)
        .filter(|i| {
            big.find_text_in(&format!("FontRow {i:02}"), scroll_clips[0])
                .is_some()
        })
        .count();
    // The Theme Fonts section (header plus two rows) takes three of the twelve.
    assert!(
        visible_rows >= 9,
        "expected >= 9 visible installed font rows at 1440x900, got {visible_rows}"
    );

    // 1024x600 @ 1.5: popup clamps completely inside screen_rect with search & footer visible.
    let mut small = TestHarness::new_with_config(
        course_with_text("Inter", &[]),
        (1024.0, 600.0),
        ThemeMode::Dark,
        1.5,
        true,
    );
    small.editor.ui.system_fonts = Some(
        (0..40)
            .map(|i| SystemFontChoice {
                name: format!("FontRow {i:02}"),
                embedding_restricted: false,
            })
            .collect(),
    );
    close_style_more(&mut small);
    small.editor.selection.slide = "slide1".into();
    small.editor.selection.object = Some("t1".into());
    small.editor.ui.properties_tab = PropertiesTab::Object;
    small.idle_frame();
    small.idle_frame();
    let small_panel = small.right_panel_rect();
    for _ in 0..4 {
        if small.find_text_in("Inter", small_panel).is_some() {
            break;
        }
        small.scroll_over(small_panel.center(), -60.0);
    }
    let small_combo = small
        .find_text_in("Inter", small_panel)
        .expect("font picker button in Format panel at 1024x600@1.5");
    small.click_at(small_combo);
    small.idle_frame();
    let (popup_rect, _, _) = inspect_popup(&mut small);
    let screen = small.screen_rect;
    assert!(
        popup_rect.min.x >= screen.min.x - 1.0
            && popup_rect.min.y >= screen.min.y - 1.0
            && popup_rect.max.x <= screen.max.x + 1.0
            && popup_rect.max.y <= screen.max.y + 1.0,
        "popup {popup_rect:?} should clamp inside screen {screen:?}"
    );
    let search_pos = small
        .find_text("Search fonts")
        .expect("sticky search must be visible");
    let add_pos = small
        .find_text("Add font…")
        .expect("pinned Add font… footer must be visible");
    assert!(screen.contains(search_pos));
    assert!(screen.contains(add_pos));
}

#[test]
fn font_picker_escape_closes_only_picker_without_clearing_selection() {
    let mut harness = TestHarness::new(course_with_text("Inter", &[]));
    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "Georgia".into(),
        embedding_restricted: false,
    }]);
    open_font_picker(&mut harness, "Inter");
    assert!(Popup::is_any_open(&harness.ctx));

    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(!Popup::is_any_open(&harness.ctx));
    assert_eq!(
        harness.editor.selection.object.as_deref(),
        Some("t1"),
        "Esc should close only the font picker, not clear canvas selection"
    );
}

#[test]
fn multi_select_and_timer_open_unified_font_picker() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "t35-test",
        "title": "T3.5 Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "s1",
            "title": "Scene",
            "slides": [{
                "id": "slide1",
                "title": "Slide",
                "objects": [
                    {
                        "id": "t1",
                        "name": "Text 1",
                        "kind": { "type": "text", "text": "One", "style": { "font": "Inter", "size": 24, "color": "#000000" } },
                        "frame": { "x": 40, "y": 40, "w": 200, "h": 60 }
                    },
                    {
                        "id": "t2",
                        "name": "Text 2",
                        "kind": { "type": "text", "text": "Two", "style": { "font": "Inter", "size": 24, "color": "#000000" } },
                        "frame": { "x": 40, "y": 120, "w": 200, "h": 60 }
                    },
                    {
                        "id": "tm1",
                        "name": "Timer 1",
                        "kind": { "type": "timer", "duration_ms": 10000, "style": { "font": "Inter", "size": 24, "color": "#000000" } },
                        "frame": { "x": 40, "y": 200, "w": 200, "h": 60 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut harness = TestHarness::new(course);
    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "Georgia".into(),
        embedding_restricted: false,
    }]);

    // Multi-select two text objects.
    harness.editor.selection.slide = "slide1".into();
    harness.editor.selection.object = Some("t1".into());
    harness.editor.selection.also = vec!["t2".into()];
    harness.editor.ui.properties_tab = PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();
    let panel = harness.right_panel_rect();
    let combo = harness
        .find_text_in("Inter", panel)
        .expect("multi-select font picker button");
    harness.click_at(combo);
    harness.idle_frame();
    assert!(
        harness.find_text("Search fonts").is_some() && harness.find_text("Add font…").is_some(),
        "multi-select must open unified show_font_picker"
    );
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();

    // Timer object.
    harness.editor.selection.object = Some("tm1".into());
    harness.editor.selection.also.clear();
    harness.idle_frame();
    harness.idle_frame();
    let combo = harness
        .scroll_right_panel_to("Inter")
        .expect("timer font picker button");
    harness.click_at(combo);
    harness.idle_frame();
    assert!(
        harness.find_text("Search fonts").is_some() && harness.find_text("Add font…").is_some(),
        "timer must open unified show_font_picker"
    );
}

#[test]
fn installed_embeddable_fonts_raise_no_unknown_font_warning() {
    let font_warnings = |harness: &TestHarness| {
        harness
            .editor
            .ui
            .validation_issues
            .iter()
            .filter(|i| i.message.contains("is not Inter or a course font"))
            .count()
    };
    let mut harness = TestHarness::new(course_with_text("Arial", &[]));
    harness.editor.refresh_validate_only();
    assert_eq!(font_warnings(&harness), 1, "no installed fonts known yet");

    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "Arial".to_owned(),
        embedding_restricted: false,
    }]);
    harness.editor.set_system_font_provider(None);
    assert_eq!(
        font_warnings(&harness),
        0,
        "publish embeds an installed font, so it is not a warning"
    );

    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "arial".to_owned(),
        embedding_restricted: true,
    }]);
    harness.editor.refresh_validate_only();
    assert_eq!(
        font_warnings(&harness),
        1,
        "a restricted font is not embedded, so learners see Inter"
    );
}

#[test]
fn m90_t3_cached_font_set_detects_font_list_change() {
    let font_warnings = |harness: &TestHarness| {
        harness
            .editor
            .ui
            .validation_issues
            .iter()
            .filter(|i| i.message.contains("is not Inter or a course font"))
            .count()
    };
    let mut harness = TestHarness::new(course_with_text("Arial", &[]));
    // TestHarness::new runs the initial frame which calls refresh_validate_only once.
    let initial_rebuilds = harness.editor.ui.embeddable_fonts_rebuilds;
    harness.editor.refresh_validate_only();
    harness.editor.refresh_validate_only();
    harness.editor.refresh_validate_only();
    assert_eq!(
        harness.editor.ui.embeddable_fonts_rebuilds, initial_rebuilds,
        "repeated refresh_validate_only calls must reuse the cached font set"
    );
    assert_eq!(font_warnings(&harness), 1);

    // Mutate system_fonts directly to an embeddable Arial.
    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "Arial".to_owned(),
        embedding_restricted: false,
    }]);
    harness.editor.refresh_validate_only();
    assert_eq!(
        harness.editor.ui.embeddable_fonts_rebuilds,
        initial_rebuilds + 1,
        "mutating system_fonts must invalidate the cached font set"
    );
    assert_eq!(font_warnings(&harness), 0);

    // Repeated calls reuse the new cache.
    harness.editor.refresh_validate_only();
    assert_eq!(
        harness.editor.ui.embeddable_fonts_rebuilds,
        initial_rebuilds + 1
    );

    // Mutate system_fonts with the same length and lowercase name, but restricted.
    harness.editor.ui.system_fonts = Some(vec![SystemFontChoice {
        name: "arial".to_owned(),
        embedding_restricted: true,
    }]);
    harness.editor.refresh_validate_only();
    assert_eq!(
        harness.editor.ui.embeddable_fonts_rebuilds,
        initial_rebuilds + 2
    );
    assert_eq!(font_warnings(&harness), 1);
}

fn find_elided_galley_in(
    shapes: &[egui::epaint::ClippedShape],
    target_text: &str,
    in_rect: Rect,
) -> Option<Rect> {
    fn walk(shape: &Shape, target_text: &str, in_rect: Rect) -> Option<Rect> {
        match shape {
            Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                if in_rect.contains(rect.center())
                    && text.galley.text() == target_text
                    && text.galley.elided
                {
                    return Some(rect);
                }
                None
            }
            Shape::Vec(v) => v.iter().find_map(|s| walk(s, target_text, in_rect)),
            _ => None,
        }
    }
    shapes
        .iter()
        .find_map(|cs| walk(&cs.shape, target_text, in_rect))
}

#[test]
fn m101_59_closed_font_controls_show_family_and_weight() {
    use crate::font_picker::displayed_font_with_weight;

    // Unit checks on the label formatter.
    assert_eq!(displayed_font_with_weight("", Some(600)), "");
    assert_eq!(displayed_font_with_weight("Inter", None), "Inter");
    assert_eq!(displayed_font_with_weight("Inter", Some(400)), "Inter");
    assert_eq!(displayed_font_with_weight("Inter", Some(450)), "Inter");
    assert_eq!(
        displayed_font_with_weight("Open Sans", Some(700)),
        "Inter Bold"
    );
    assert_eq!(
        displayed_font_with_weight("Montserrat ExtraBold", Some(800)),
        "Montserrat ExtraBold"
    );
    for (w, expected) in [
        (100, "Inter Thin"),
        (200, "Inter ExtraLight"),
        (300, "Inter Light"),
        (400, "Inter"),
        (500, "Inter Medium"),
        (600, "Inter SemiBold"),
        (700, "Inter Bold"),
        (800, "Inter ExtraBold"),
        (900, "Inter Black"),
    ] {
        assert_eq!(displayed_font_with_weight("Inter", Some(w)), expected);
    }

    let mut harness = montserrat_harness("Inter");
    harness.editor.ui.ribbon.visible = true;
    harness.editor.ui.dock.enabled = true;
    harness.editor.selection.slide = "slide1".into();
    harness.editor.selection.object = Some("t1".into());
    harness.editor.ui.properties_tab = PropertiesTab::Object;

    for (family, weight, expected, weight_label) in [
        ("Inter", Some(400), "Inter", "Regular (400)"),
        ("Inter", None, "Inter", "Regular (400)"),
        ("Inter", Some(600), "Inter SemiBold", "Semibold (600)"),
        (
            "Montserrat",
            Some(800),
            "Montserrat ExtraBold",
            "Extra Bold (800)",
        ),
    ] {
        // Apply text font + weight.
        let mut params = serde_json::json!({
            "slide": "slide1",
            "object": "t1",
            "start": 0,
            "end": 0,
            "font": family,
            "weight": weight,
            "bold": weight.is_some_and(|w| w >= 600),
        });
        if weight.is_none() {
            params["weight"] = serde_json::Value::Null;
        }
        harness
            .editor
            .run("text.style_range", params)
            .expect("style text");
        // Apply theme fonts (heading + body) to match.
        harness
            .editor
            .run(
                "course.set_theme",
                serde_json::json!({
                    "font": family,
                    "heading_font": family,
                    "font_weight": weight,
                    "heading_font_weight": weight,
                }),
            )
            .expect("update theme");
        harness.editor.ui.properties_tab = PropertiesTab::Object;
        crate::panels::open_at(&mut harness.editor, crate::dock::Panel::Properties, None);
        for _ in 0..3 {
            harness.idle_frame();
        }

        // 1. Ribbon Font combo.
        assert_eq!(
            crate::ribbon::combo_text(
                &harness.editor,
                crate::ribbon::spec::Action::Text(crate::ribbon::spec::TextOp::Font),
            ),
            expected
        );
        let ribbon = harness.editor.ui.ribbon.rect;
        assert!(
            harness.find_text_in(expected, ribbon).is_some(),
            "ribbon should display {expected}"
        );

        // 2. Properties › Object (its Text section) + separate Weight combo.
        harness.scroll_right_panel_to(weight_label);
        let panel = harness
            .editor
            .ui
            .dock
            .rect(crate::dock::Panel::Properties)
            .expect("Format panel visible");
        assert!(
            harness.find_text_in(expected, panel).is_some(),
            "Format Inspector should display {expected}"
        );
        assert!(
            harness.find_text_in(weight_label, panel).is_some(),
            "Format Inspector should keep separate Weight combo ({weight_label})"
        );

        // 3. The Text panel is retired: Properties › Object › Text (2.) is its home.

        // 4. Theme Panel.
        crate::panels::open_at(
            &mut harness.editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::CourseTheme),
        );
        for _ in 0..3 {
            harness.idle_frame();
        }
        harness
            .scroll_right_panel_to("Font name")
            .expect("Font name row");
        let theme_panel = harness
            .editor
            .ui
            .dock
            .rect(crate::dock::Panel::Properties)
            .expect("Theme panel visible");
        assert!(
            harness.find_text_in(expected, theme_panel).is_some(),
            "Theme Panel should display {expected}"
        );

        // 5. Create New Theme Fonts dialog (heading & body).
        crate::theme_dialog::open_theme_fonts_dialog(&mut harness.editor);
        harness.idle_frame();
        harness.idle_frame();
        let expected_combo = format!("Font {expected}");
        let dialog_matches = harness
            .last_widgets
            .iter()
            .filter(|w| w.label.as_deref() == Some(expected_combo.as_str()))
            .count();
        assert!(
            dialog_matches >= 2,
            "expected heading and body font pickers to show {expected_combo}, found {dialog_matches}"
        );
        harness.editor.ui.theme_dialog.fonts_open = false;
        harness.idle_frame();
    }
}

#[test]
fn m101_59_long_font_weight_truncates_without_widening_and_shows_hover_tooltip_at_1280x720() {
    let long_family = "Supercalifragilistic Display Serif";
    let full_label = format!("{long_family} ExtraBold");

    let mut course = course_with_text(long_family, &[]);
    let bytes: std::sync::Arc<[u8]> = include_bytes!("../../render/fonts/Inter-Medium.ttf")
        .as_slice()
        .into();
    let src = "fonts/long.ttf".to_owned();
    course.fonts = vec![
        coursecraft_course::FontFace {
            family: long_family.to_owned(),
            style: coursecraft_course::FontStyle::Regular,
            weight: Some(400),
            src: src.clone(),
            fallback: false,
        },
        coursecraft_course::FontFace {
            family: long_family.to_owned(),
            style: coursecraft_course::FontStyle::Regular,
            weight: Some(800),
            src: src.clone(),
            fallback: false,
        },
    ];
    let mut harness = TestHarness::new_with_size(course, (1280.0, 720.0));
    harness.editor.set_media(vec![(src, bytes)]);
    harness.editor.ui.system_fonts = Some(vec![]);
    harness.editor.ui.ribbon.visible = true;
    harness.editor.ui.dock.enabled = true;
    harness.editor.selection.slide = "slide1".into();
    harness.editor.selection.object = Some("t1".into());
    harness.editor.ui.properties_tab = PropertiesTab::Object;
    harness
        .editor
        .run(
            "text.style_range",
            serde_json::json!({
                "slide": "slide1",
                "object": "t1",
                "start": 0,
                "end": 0,
                "font": long_family,
                "weight": 800,
                "bold": true,
            }),
        )
        .expect("apply long ExtraBold font");
    harness
        .editor
        .run(
            "course.set_theme",
            serde_json::json!({
                "font": long_family,
                "heading_font": long_family,
                "font_weight": 800,
                "heading_font_weight": 800,
            }),
        )
        .expect("update theme with long ExtraBold font");
    for _ in 0..3 {
        harness.idle_frame();
    }

    // 1. Ribbon Font combo stays <= 128.0 px wide, elides with '…', and shows full name on hover.
    let ribbon_rect = harness.editor.ui.ribbon.rect;
    let ribbon_combo = harness
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Font") && ribbon_rect.contains(w.bounds.center()))
        .map(|w| w.bounds)
        .expect("ribbon Font combo");
    assert!(
        ribbon_combo.width() <= 128.0 + 0.5,
        "ribbon Font combo widened to {} px",
        ribbon_combo.width()
    );
    let shapes = harness.frame_shapes(vec![]);
    assert!(
        find_elided_galley_in(&shapes, &full_label, ribbon_combo).is_some(),
        "ribbon Font combo must elide long font+weight label with '…'"
    );
    let ribbon_tip = harness
        .probe_tooltip(ribbon_combo.center())
        .expect("hovering truncated ribbon Font combo must show tooltip");
    assert!(
        ribbon_tip.contains(&full_label),
        "ribbon tooltip {ribbon_tip:?} must contain {full_label:?}"
    );

    // 2. Properties › Object font picker stays within panel bounds, elides, and shows full name
    // on hover.
    harness.scroll_right_panel_to("Weight");
    let panel = harness.right_panel_rect();
    let expected_combo = format!("Font {full_label}");
    let inspector_combo = harness
        .last_widgets
        .iter()
        .find(|w| {
            w.label.as_deref() == Some(expected_combo.as_str()) && panel.contains(w.bounds.center())
        })
        .map(|w| w.bounds)
        .unwrap_or_else(|| {
            let fonts: Vec<_> = harness
                .last_widgets
                .iter()
                .filter(|w| w.label.as_deref().is_some_and(|l| l.starts_with("Font")))
                .map(|w| (w.label.clone(), w.bounds))
                .collect();
            panic!(
                "Format Inspector font picker {expected_combo:?} not found in {panel:?}; Font widgets: {fonts:?}"
            );
        });
    assert!(
        inspector_combo.left() >= panel.left() - 0.5
            && inspector_combo.right() <= panel.right() + 0.5,
        "Format Inspector font picker {inspector_combo:?} overflowed panel {panel:?}"
    );
    let shapes = harness.frame_shapes(vec![]);
    assert!(
        find_elided_galley_in(&shapes, &full_label, inspector_combo).is_some(),
        "Format Inspector font picker must elide long font+weight label with '…'"
    );
    let inspector_tip = harness
        .probe_tooltip(inspector_combo.center())
        .expect("hovering truncated Format Inspector font picker must show tooltip");
    assert!(
        inspector_tip.contains(&full_label),
        "Format Inspector tooltip {inspector_tip:?} must contain {full_label:?}"
    );

    // 3. Theme Panel font picker stays within panel bounds, elides, and shows full name on hover.
    crate::panels::open_at(
        &mut harness.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::CourseTheme),
    );
    for _ in 0..3 {
        harness.idle_frame();
    }
    // Properties › Course › Theme: the body font row may sit below the fold.
    harness
        .scroll_right_panel_to("Font name")
        .expect("Font name row");
    let theme_panel = harness
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Theme panel visible");
    let theme_combo = harness
        .last_widgets
        .iter()
        .find(|w| {
            w.label.as_deref() == Some(expected_combo.as_str())
                && theme_panel.contains(w.bounds.center())
        })
        .map(|w| w.bounds)
        .expect("Theme Panel font picker");
    assert!(
        theme_combo.left() >= theme_panel.left() - 0.5
            && theme_combo.right() <= theme_panel.right() + 0.5,
        "Theme Panel font picker {theme_combo:?} overflowed panel {theme_panel:?}"
    );
    let shapes = harness.frame_shapes(vec![]);
    assert!(
        find_elided_galley_in(&shapes, &full_label, theme_combo).is_some(),
        "Theme Panel font picker must elide long font+weight label with '…'"
    );
    let theme_tip = harness
        .probe_tooltip(theme_combo.center())
        .expect("hovering truncated Theme Panel font picker must show tooltip");
    assert!(
        theme_tip.contains(&full_label),
        "Theme Panel tooltip {theme_tip:?} must contain {full_label:?}"
    );
}
