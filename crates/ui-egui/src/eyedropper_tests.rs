//! Headless tests for the eyedropper in the shared colour picker.

use crate::eyedropper;
use crate::test_harness::TestHarness;
use crate::{canvas_fit_rect, canvas_rect};
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::SlideTransform;
use egui::{Color32, ColorImage, Event, Key, Modifiers, PointerButton, pos2};
use std::sync::Arc;

fn course_with_shape() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "eyedropper-course",
        "title": "Colour pick course",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "sh1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn shape_fill(harness: &TestHarness) -> String {
    harness
        .editor
        .session
        .course
        .slide("sl1")
        .and_then(|slide| slide.object("sh1"))
        .and_then(|(obj, _)| match &obj.kind {
            ObjectKind::Shape { fill, .. } => Some(fill.0.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn course_with_theme_colors() -> Course {
    use coursecraft_course::{Color, PaletteColor};

    let mut course = course_with_shape();
    course.theme.text_2 = Some(Color("#112233".to_owned()));
    course.theme.accent_2 = Some(Color("#654321".to_owned()));
    course.theme.palette.push(PaletteColor {
        id: "shared".to_owned(),
        name: "Shared blue".to_owned(),
        color: Color("#112233".to_owned()),
    });
    course
}

#[test]
fn m100_52_theme_dialog_groups_reset_and_recolor_count() {
    use serde_json::json;

    let mut h = TestHarness::new_with_size(course_with_theme_colors(), (1280.0, 1800.0));
    h.editor.ui.show_theme_window = true;
    h.idle_frame();
    h.idle_frame();
    let headings = ["Text and background", "Accents", "Links", "Palette"].map(|label| {
        h.find_text(label)
            .unwrap_or_else(|| panic!("missing {label}"))
            .y
    });
    assert!(headings.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(h.find_text("1 uses").is_some());
    assert!(
        h.find_text("Shared with another colour; only course objects change")
            .is_some()
    );
    h.editor
        .run("object.duplicate", json!({"slide": "sl1", "object": "sh1"}))
        .expect("duplicate the shape");
    h.idle_frame();
    assert!(h.find_text("2 uses").is_some());

    h.idle_frame();
    let secondary_text_control = |h: &TestHarness, label: &str| {
        h.last_widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("missing {label}"))
            .bounds
            .center()
    };
    let field = secondary_text_control(&h, "Secondary text (Hex colour)");
    let undo_before = h.editor.session.undo_names().len();
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    for character in "#224466".chars() {
        h.type_text(&character.to_string());
    }
    assert_eq!(h.editor.session.undo_names().len(), undo_before);
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.session.undo_names().len(), undo_before + 1);
    assert_eq!(shape_fill(&h), "#224466");
    assert_eq!(h.editor.session.course.theme.palette[0].color.0, "#112233");
    assert_eq!(
        h.editor.session.course.theme.text_2.as_ref().unwrap().0,
        "#224466"
    );
    h.editor.run("edit.undo", json!({})).expect("undo recolour");
    h.idle_frame();
    assert_eq!(shape_fill(&h), "#112233");
    assert_eq!(
        h.editor.session.course.theme.text_2.as_ref().unwrap().0,
        "#112233"
    );

    let reset = secondary_text_control(&h, "Reset to automatic (Secondary text)");
    h.click_at(reset);
    h.idle_frame();
    assert!(h.editor.session.course.theme.text_2.is_none());
    assert_eq!(shape_fill(&h), "#112233");
}

#[test]
fn m100_52_color_picker_shows_theme_slots_first_with_accessible_names() {
    let mut h = selected_shape(TestHarness::new(course_with_theme_colors()));
    h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();
    let panel = h.right_panel_rect();
    let fill = h.find_text_in("Fill", panel).expect("Fill row");
    h.idle_frame();
    let swatch = h
        .last_widgets
        .iter()
        .filter(|w| w.role == egui::accesskit::Role::ColorWell && panel.contains(w.bounds.center()))
        .min_by(|a, b| {
            (a.bounds.center().y - fill.y)
                .abs()
                .total_cmp(&(b.bounds.center().y - fill.y).abs())
        })
        .expect("Fill colour swatch")
        .bounds
        .center();
    h.click_at(swatch);
    h.idle_frame();
    let theme_y = h.find_text("Theme").expect("Theme colours heading").y;
    let palette_y = h.find_text("Palette").expect("Palette heading").y;
    h.idle_frame();
    let slot = |prefix: &str| {
        h.last_widgets
            .iter()
            .find(|w| {
                w.role == egui::accesskit::Role::Button
                    && w.label
                        .as_deref()
                        .is_some_and(|label| label.starts_with(prefix))
            })
            .unwrap_or_else(|| panic!("missing accessible swatch {prefix}"))
            .bounds
            .center()
    };
    let accent = slot("Accent 2 (#654321)");
    let link = slot("Link (#");
    assert!(theme_y < accent.y && accent.y < palette_y);
    assert!(theme_y < link.y && link.y < palette_y);
    h.click_at(accent);
    h.idle_frame();
    assert_eq!(shape_fill(&h), "#654321");
}

fn selected_shape(mut harness: TestHarness) -> TestHarness {
    harness.editor.selection.slide = "sl1".into();
    harness.editor.selection.object = Some("sh1".into());
    harness
}

fn empty_canvas_point(harness: &TestHarness) -> egui::Pos2 {
    let rect = canvas_fit_rect(canvas_rect(harness.central_panel_rect()));
    let transform = SlideTransform::fit(rect, harness.editor.session.course.slide_size)
        .expect("slide transform");
    transform.to_screen_pos(pos2(700.0, 400.0))
}

fn uniform_screenshot() -> Arc<ColorImage> {
    uniform_screenshot_rgb(0x12, 0x34, 0x56)
}

fn uniform_screenshot_rgb(r: u8, g: u8, b: u8) -> Arc<ColorImage> {
    Arc::new(ColorImage::new(
        [64, 64],
        vec![Color32::from_rgb(r, g, b); 64 * 64],
    ))
}

fn start_pick_from_color_rect(harness: &mut TestHarness) {
    harness.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();
    let panel = harness.right_panel_rect();
    for _ in 0..8 {
        if let Some(pos) = harness.find_text("Fill")
            && pos.y >= panel.top() + 12.0
            && pos.y <= panel.bottom() - 16.0
        {
            break;
        }
        harness.scroll_over(panel.center(), -80.0);
    }
    let swatch = if let Some(fill_pos) = harness.find_text("Fill") {
        harness
            .last_widgets
            .iter()
            .filter(|w| {
                w.role == egui::accesskit::Role::ColorWell && panel.contains(w.bounds.center())
            })
            .min_by_key(|w| ((w.bounds.center().y - fill_pos.y).abs() * 100.0) as i32)
            .map(|w| w.bounds.center())
            .expect("Fill colour swatch")
    } else {
        let hex_field = harness
            .editor
            .ui
            .properties
            .color_rect
            .expect("colour hex field");
        egui::pos2(hex_field.left() - 15.0, hex_field.center().y)
    };
    harness.click_at(swatch);
    harness.idle_frame();
    let button = harness
        .find_text_containing("Eyedropper")
        .expect("the eyedropper button in the colour popup");
    harness.click_at(button);
    harness.idle_frame();
}

#[test]
fn picking_a_colour_changes_the_shape_fill_in_one_undo_step_and_keeps_selection() {
    let mut harness = selected_shape(TestHarness::new(course_with_shape()));
    harness.idle_frame();
    let empty = empty_canvas_point(&harness);
    let rev_before = harness.editor.session.revision;

    start_pick_from_color_rect(&mut harness);
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot());
    assert!(eyedropper::is_active(&harness.ctx));
    harness.idle_frame();

    harness.frame(vec![Event::PointerMoved(empty)]);
    harness.frame(vec![Event::PointerButton {
        pos: empty,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    harness.frame(vec![Event::PointerButton {
        pos: empty,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.idle_frame();

    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(shape_fill(&harness), "#123456");
    assert_eq!(harness.editor.session.revision, rev_before + 1);
    assert_eq!(harness.editor.selection.object.as_deref(), Some("sh1"));

    // Input ownership is handed back: a later canvas click can deselect again.
    harness.click_at(empty);
    harness.idle_frame();
    assert_eq!(harness.editor.selection.object, None);
}

#[test]
fn escape_cancels_pick_and_leaves_the_fill_and_selection_untouched() {
    let mut harness = selected_shape(TestHarness::new(course_with_shape()));
    harness.idle_frame();
    let empty = empty_canvas_point(&harness);
    let rev_before = harness.editor.session.revision;
    let fill_before = shape_fill(&harness);

    start_pick_from_color_rect(&mut harness);
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot());
    harness.idle_frame();
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();

    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(shape_fill(&harness), fill_before);
    assert_eq!(harness.editor.session.revision, rev_before);
    assert_eq!(harness.editor.selection.object.as_deref(), Some("sh1"));

    // A later click must not apply a stale pick.
    harness.frame(vec![Event::PointerMoved(empty)]);
    harness.frame(vec![Event::PointerButton {
        pos: empty,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    harness.frame(vec![Event::PointerButton {
        pos: empty,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.idle_frame();
    assert_eq!(shape_fill(&harness), fill_before);
}

#[test]
fn picking_blocks_toolbar_clicks_and_still_applies_the_colour() {
    let mut harness = selected_shape(TestHarness::new(course_with_shape()));
    harness.idle_frame();

    // A labelled toolbar toggle with an observable effect.
    let story = harness.find_text("Map").expect("the Map toolbar toggle");
    let story_before = harness.editor.ui.story_view;

    // Start a pick and give the full-window blocker a frame to register.
    start_pick_from_color_rect(&mut harness);
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot());
    harness.idle_frame();
    assert!(eyedropper::is_active(&harness.ctx));

    // A click on the toolbar button while picking must not press that button ...
    harness.click_at(story);
    harness.idle_frame();
    assert_eq!(harness.editor.ui.story_view, story_before);

    // ... but it still picks the colour sampled from the screenshot.
    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(shape_fill(&harness), "#123456");

    // Escape still cancels a fresh pick while the blocker is up.
    let fill_before = shape_fill(&harness);
    let rev_before = harness.editor.session.revision;
    start_pick_from_color_rect(&mut harness);
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot());
    harness.idle_frame();
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(shape_fill(&harness), fill_before);
    assert_eq!(harness.editor.session.revision, rev_before);

    // Once pick mode ends the very same button works again, so the earlier
    // non-trigger was the blocker, not a mis-aimed click.
    harness.click_at(story);
    harness.idle_frame();
    assert_eq!(harness.editor.ui.story_view, !story_before);
}

#[test]
fn eyedropper_button_in_the_popup_starts_pick_mode_for_that_field() {
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("course");
    let mut harness = TestHarness::new(course);
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.selection.object = Some("btn-start".into());
    harness.idle_frame();
    // `color_rect` tracks the hex text field; the 18 px swatch sits just left of it.
    let hex_field = harness
        .editor
        .ui
        .properties
        .color_rect
        .expect("the selected button's fill field");
    let swatch = egui::pos2(hex_field.left() - 15.0, hex_field.center().y);
    harness.click_at(swatch);
    harness.idle_frame();
    let button = harness
        .find_text_containing("Eyedropper")
        .expect("the eyedropper button in the colour popup");
    harness.click_at(button);
    harness.idle_frame();

    assert!(eyedropper::is_active(&harness.ctx));
    let btn_field = eyedropper::active_field(&harness.ctx);
    assert!(
        btn_field
            .as_deref()
            .is_some_and(|k| k.parse::<u64>().is_ok()),
        "expected full 64-bit popup id key for button fill, got {btn_field:?}"
    );
    eyedropper::cancel_pick(&harness.ctx);

    let mut shape_harness = selected_shape(TestHarness::new(course_with_shape()));
    start_pick_from_color_rect(&mut shape_harness);
    let shape_field = eyedropper::active_field(&shape_harness.ctx);
    assert!(
        shape_field
            .as_deref()
            .is_some_and(|k| k.parse::<u64>().is_ok()),
        "expected full 64-bit popup id key for shape fill, got {shape_field:?}"
    );
    assert_ne!(btn_field, shape_field);
}

#[test]
fn colour_picker_popup_clamps_inside_screen_when_swatch_near_bottom_right() {
    let mut harness = TestHarness::new_with_size(course_with_shape(), (900.0, 520.0));
    harness.editor.selection.slide = "sl1".into();
    harness.editor.selection.object = Some("sh1".into());
    harness.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();

    // Scroll inspector down until `color_rect` sits near the bottom-right of the screen.
    let panel = harness.right_panel_rect();
    for _ in 0..30 {
        if let Some(r) = harness.editor.ui.properties.color_rect
            && r.center().y <= panel.bottom() - 12.0
            && r.center().y >= panel.bottom() - 90.0
        {
            break;
        }
        harness.scroll_over(panel.center(), -60.0);
    }
    let hex_field = harness
        .editor
        .ui
        .properties
        .color_rect
        .expect("shape colour hex field");
    assert!(
        panel.contains(hex_field.center()),
        "hex_field {hex_field:?} should be visible in {panel:?}"
    );
    let swatch = egui::pos2(hex_field.left() - 15.0, hex_field.center().y);
    harness.click_at(swatch);
    harness.idle_frame();
    harness.idle_frame();

    let shapes = harness.frame_shapes(vec![]);
    let eyedropper_pos = harness
        .find_text_containing("Eyedropper")
        .expect("Eyedropper button in colour popup");
    let mut popup_rect = egui::Rect::NOTHING;
    for cs in &shapes {
        let mut rects = Vec::new();
        fn collect_rects(s: &egui::epaint::Shape, out: &mut Vec<egui::Rect>) {
            match s {
                egui::epaint::Shape::Rect(r) => out.push(r.rect),
                egui::epaint::Shape::Vec(v) => {
                    for child in v {
                        collect_rects(child, out);
                    }
                }
                _ => {}
            }
        }
        collect_rects(&cs.shape, &mut rects);
        for r in rects {
            if r.contains(eyedropper_pos)
                && r.width() >= 180.0
                && r.width() <= 400.0
                && r.height() >= 150.0
                && r.height() <= 520.0
            {
                popup_rect = r;
            }
        }
    }
    assert!(
        popup_rect.is_positive(),
        "colour picker popup rect not found"
    );
    let screen = harness.screen_rect;
    assert!(
        popup_rect.min.x >= screen.min.x - 1.0
            && popup_rect.min.y >= screen.min.y - 1.0
            && popup_rect.max.x <= screen.max.x + 1.0
            && popup_rect.max.y <= screen.max.y + 1.0,
        "colour picker popup {popup_rect:?} should clamp inside screen {screen:?}"
    );
    assert!(harness.find_text("Theme").is_some());
}

#[test]
fn colour_picker_hsv_drag_is_one_undo_step_and_invalid_hex_gives_feedback() {
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("course");
    let mut harness = TestHarness::new(course);
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.selection.object = Some("btn-start".into());
    harness.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();

    let btn_fill = |h: &TestHarness| -> String {
        h.editor
            .session
            .course
            .slide("s-intro")
            .and_then(|s| s.object("btn-start"))
            .and_then(|(o, _)| match &o.kind {
                ObjectKind::Button { fill, .. } => Some(fill.0.clone()),
                _ => None,
            })
            .unwrap_or_default()
    };

    let hex_field = harness
        .editor
        .ui
        .properties
        .color_rect
        .expect("button fill hex field");
    let swatch = egui::pos2(hex_field.left() - 15.0, hex_field.center().y);
    let fill_before = btn_fill(&harness);
    let rev_before = harness.editor.session.revision;

    // Open colour picker and drag inside the spectrum, folded under More colours.
    harness.click_at(swatch);
    harness.idle_frame();
    let more = harness
        .find_text_containing("More colours")
        .expect("More colours in colour picker");
    harness.click_at(more);
    harness.idle_frame();
    let more = harness
        .find_text_containing("More colours")
        .expect("More colours after the popup grew");
    let hsv_start = more + egui::vec2(20.0, 40.0);
    harness.drag_by(hsv_start, egui::vec2(40.0, 20.0), 10, Modifiers::NONE);
    harness.idle_frame();

    let fill_after_drag = btn_fill(&harness);
    assert_ne!(fill_after_drag, fill_before, "HSV drag should update fill");
    assert_eq!(
        harness.editor.session.revision,
        rev_before + 1,
        "10-frame HSV drag must commit exactly 1 undo step on release"
    );

    // Undo with Ctrl+Z restores previous colour.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    harness.press(Key::Z, Modifiers::COMMAND);
    harness.idle_frame();
    assert_eq!(btn_fill(&harness), fill_before);

    // Type invalid hex "#zzz" -> no crash, clear feedback, then valid "#2288CC" -> updates.
    let hex_field = harness
        .editor
        .ui
        .properties
        .color_rect
        .expect("button fill hex field");
    harness.set_field(hex_field.center(), "#zzz");
    harness.idle_frame();
    assert_eq!(btn_fill(&harness), fill_before);
    assert_eq!(
        harness.editor.ui.properties.button_fill, "#zzz",
        "button_fill should hold #zzz"
    );
    harness.hover_at(egui::pos2(10.0, 10.0));
    let tip = harness.probe_tooltip(hex_field.center());
    assert!(
        tip.as_deref()
            .is_some_and(|t| t.to_ascii_lowercase().contains("hex")
                || t.to_ascii_lowercase().contains("invalid")),
        "invalid hex field should show clear feedback tooltip, got {tip:?}"
    );

    harness.set_field(hex_field.center(), "#2288CC");
    harness.idle_frame();
    assert_eq!(btn_fill(&harness), "#2288CC");
}

#[test]
fn eyedropper_loupe_stays_inside_screen_near_edges_and_esc_cancels() {
    let mut harness = selected_shape(TestHarness::new(course_with_shape()));
    harness.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    harness.idle_frame();
    harness.idle_frame();

    let panel = harness.right_panel_rect();
    for _ in 0..6 {
        if let Some(r) = harness.editor.ui.properties.color_rect
            && r.center().y <= panel.bottom() - 16.0
        {
            break;
        }
        harness.scroll_over(panel.center(), -80.0);
    }
    let hex_field = harness
        .editor
        .ui
        .properties
        .color_rect
        .expect("shape colour hex field");
    let swatch = egui::pos2(hex_field.left() - 15.0, hex_field.center().y);
    harness.click_at(swatch);
    harness.idle_frame();
    let button = harness
        .find_text_containing("Eyedropper")
        .expect("Eyedropper button");
    harness.click_at(button);
    harness.idle_frame();

    // Colour picker closes immediately.
    assert!(!egui::Popup::is_any_open(&harness.ctx));
    assert!(eyedropper::is_active(&harness.ctx));

    // Move pointer near bottom-right corner and check sampling loupe stays inside screen.
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot());
    let corner = egui::pos2(
        harness.screen_rect.max.x - 8.0,
        harness.screen_rect.max.y - 8.0,
    );
    harness.frame(vec![Event::PointerMoved(corner)]);
    let shapes = harness.frame_shapes(vec![]);
    let hex_pos = harness
        .find_text("#123456")
        .expect("sampling loupe hex readout");
    let mut loupe_rect = egui::Rect::NOTHING;
    for cs in &shapes {
        if let egui::epaint::Shape::Rect(r) = &cs.shape
            && r.rect.contains(hex_pos)
            && r.rect.width() >= 40.0
            && r.rect.width() < 250.0
        {
            loupe_rect = r.rect;
        }
    }
    assert!(loupe_rect.is_positive(), "loupe rect not found");
    let screen = harness.screen_rect;
    assert!(
        loupe_rect.max.x <= screen.max.x + 1.0 && loupe_rect.max.y <= screen.max.y + 1.0,
        "eyedropper loupe {loupe_rect:?} must stay inside screen {screen:?}"
    );

    // Esc cancels cleanly without modifying colour or clearing selection.
    let fill_before = shape_fill(&harness);
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(shape_fill(&harness), fill_before);
    assert_eq!(harness.editor.selection.object.as_deref(), Some("sh1"));
}

#[test]
fn m74_s1_same_salt_in_different_push_id_scopes_gets_distinct_eyedropper_keys() {
    let ctx = egui::Context::default();
    coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.0;
    ctx.set_global_style(style);

    let mut c0 = "#112233".to_owned();
    let mut c1 = "#445566".to_owned();
    let mut time = 0.0_f64;

    let mut run_ui =
        |events: Vec<Event>| -> (Vec<egui::epaint::ClippedShape>, egui::Rect, egui::Rect) {
            time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    pos2(0.0, 0.0),
                    egui::vec2(800.0, 600.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut r0 = egui::Rect::NOTHING;
            let mut r1 = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(raw, |ui| {
                eyedropper::process_frame_with_revision(ui.ctx(), 1);
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.push_id(("fill_stop", 0usize), |ui| {
                        r0 = crate::properties::show_color_field(
                            ui,
                            "Stop 0",
                            &mut c0,
                            "prop_stop_color",
                        )
                        .0
                        .rect;
                    });
                    ui.push_id(("fill_stop", 1usize), |ui| {
                        r1 = crate::properties::show_color_field(
                            ui,
                            "Stop 1",
                            &mut c1,
                            "prop_stop_color",
                        )
                        .0
                        .rect;
                    });
                });
                if eyedropper::is_active(ui.ctx()) {
                    eyedropper::paint_overlay(ui.ctx());
                }
            });
            out.textures_delta.clear();
            (out.shapes, r0, r1)
        };

    fn find_eyedropper_pos(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Pos2> {
        fn walk(s: &egui::epaint::Shape) -> Option<egui::Pos2> {
            match s {
                egui::epaint::Shape::Text(t) if t.galley.text().contains("Eyedropper") => {
                    Some(crate::test_harness::text_center(t))
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(walk),
                _ => None,
            }
        }
        shapes.iter().find_map(|cs| walk(&cs.shape))
    }

    let click_events = |pos: egui::Pos2| {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]
    };

    let (_, r0, r1) = run_ui(vec![]);
    let swatch0 = pos2(r0.left() - 15.0, r0.center().y);
    let swatch1 = pos2(r1.left() - 15.0, r1.center().y);

    // Open scope 0's picker and start its eyedropper to capture its key.
    run_ui(click_events(swatch0));
    let (shapes, _, _) = run_ui(vec![]);
    let eye0 = find_eyedropper_pos(&shapes).expect("scope 0 Eyedropper button");
    run_ui(click_events(eye0));
    run_ui(vec![]);
    let key0 = eyedropper::active_field(&ctx);
    eyedropper::cancel_pick(&ctx);
    run_ui(vec![]);

    // Open scope 1's picker and start its eyedropper.
    run_ui(click_events(swatch1));
    let (shapes, _, _) = run_ui(vec![]);
    let eye1 = find_eyedropper_pos(&shapes).expect("scope 1 Eyedropper button");
    run_ui(click_events(eye1));
    run_ui(vec![]);
    let key1 = eyedropper::active_field(&ctx);

    assert!(key0.is_some());
    assert!(key1.is_some());
    assert_ne!(
        key0, key1,
        "distinct push_id scopes must produce distinct keys"
    );

    // Complete the pick for scope 1 and verify ONLY scope 1 changes.
    eyedropper::store_screenshot(&ctx, uniform_screenshot_rgb(0xAA, 0x55, 0x11));
    run_ui(vec![]);
    run_ui(click_events(pos2(10.0, 10.0)));
    run_ui(vec![]);

    assert!(!eyedropper::is_active(&ctx));
    assert_eq!(c0, "#112233", "scope 0 must remain unchanged");
    assert_eq!(c1, "#AA5511", "scope 1 must receive the picked colour");
}

#[test]
fn m74_s1_gradient_eyedropper_updates_chosen_stop_only() {
    let make_gradient_course = |kind: &str| {
        let fill_style = if kind == "linear" {
            serde_json::json!({
                "type": "linear",
                "angle": 0.0,
                "stops": [
                    { "color": "#112233", "position": 0.0 },
                    { "color": "#445566", "position": 1.0 }
                ]
            })
        } else {
            serde_json::json!({
                "type": "radial",
                "center": [0.5, 0.5],
                "stops": [
                    { "color": "#112233", "position": 0.0 },
                    { "color": "#445566", "position": 1.0 }
                ]
            })
        };
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "gradient-course",
            "title": "Gradient pick course",
            "slide_size": { "w": 1000, "h": 600 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "sl1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "sh1",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#112233",
                            "fill_style": fill_style
                        },
                        "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                    }]
                }]
            }]
        });
        Course::from_json(&json.to_string()).expect("valid gradient course")
    };

    for kind in ["linear", "radial"] {
        let mut harness = selected_shape(TestHarness::new(make_gradient_course(kind)));
        harness.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
        harness.idle_frame();
        harness.idle_frame();

        let panel = harness.right_panel_rect();
        for _ in 0..8 {
            if let Some(pos) = harness.find_text("Colour 2")
                && pos.y <= panel.bottom() - 20.0
            {
                break;
            }
            harness.scroll_over(panel.center(), -80.0);
        }
        let colour_2_pos = harness
            .find_text("Colour 2")
            .expect("Colour 2 gradient stop row");
        let swatch_2 = harness
            .last_widgets
            .iter()
            .filter(|w| w.role == egui::accesskit::Role::ColorWell)
            .min_by_key(|w| ((w.bounds.center().y - colour_2_pos.y).abs() * 100.0) as i32)
            .map(|w| w.bounds.center())
            .expect("Colour 2 swatch");

        harness.click_at(swatch_2);
        harness.idle_frame();
        let button = harness
            .find_text_containing("Eyedropper")
            .expect("Eyedropper button");
        harness.click_at(button);
        harness.idle_frame();

        assert!(eyedropper::is_active(&harness.ctx));
        eyedropper::store_screenshot(&harness.ctx, uniform_screenshot_rgb(0xAA, 0x55, 0x11));
        harness.idle_frame();

        let empty = empty_canvas_point(&harness);
        harness.click_at(empty);
        harness.idle_frame();

        assert!(!eyedropper::is_active(&harness.ctx));
        let slide = harness.editor.session.course.slide("sl1").expect("slide");
        let (obj, _) = slide.object("sh1").expect("sh1");
        let ObjectKind::Shape {
            fill_style: Some(fs),
            ..
        } = &obj.kind
        else {
            panic!("expected shape with fill_style for {kind}");
        };
        let stops = match fs {
            coursecraft_course::FillStyle::Linear { stops, .. }
            | coursecraft_course::FillStyle::Radial { stops, .. } => stops,
            _ => panic!("expected gradient fill_style for {kind}"),
        };
        assert_eq!(
            stops[0].color.0, "#112233",
            "{kind} gradient stop 1 must stay #112233"
        );
        assert_eq!(
            stops[1].color.0, "#AA5511",
            "{kind} gradient stop 2 must update to #AA5511"
        );
    }
}

#[test]
fn m74_s1_ribbon_font_color_eyedropper_still_applies_colour() {
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("course");
    let mut harness = TestHarness::new_with_size(course, (1600.0, 900.0));
    harness.editor.ui.ribbon.visible = true;
    harness.editor.selection = crate::Selection::new("s-intro");
    harness.editor.selection.object = Some("title".into());
    harness.idle_frame();

    let arrow = harness
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Font Colour options"))
        .map(|w| w.bounds.center())
        .expect("Font Colour options button");
    harness.click_at(arrow);
    harness.idle_frame();

    let button = harness
        .find_text_containing("Eyedropper")
        .expect("Eyedropper button in ribbon Font Colour menu");
    harness.click_at(button);
    harness.idle_frame();

    assert!(eyedropper::is_active(&harness.ctx));
    eyedropper::store_screenshot(&harness.ctx, uniform_screenshot_rgb(0xAA, 0x55, 0x11));
    harness.idle_frame();

    let empty = empty_canvas_point(&harness);
    harness.click_at(empty);
    harness.idle_frame();

    assert!(!eyedropper::is_active(&harness.ctx));
    assert_eq!(
        crate::text_format::state(&harness.editor).and_then(|s| s.color),
        Some("#AA5511".to_owned()),
    );
}
