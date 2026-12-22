//! Break-it hunt 0.19.1 (M108), Area A: the Properties panel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::PropertiesTab;
use crate::dock::Panel;
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::{Event, Key, Modifiers, PointerButton, pos2};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

fn button(pos: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// A press and release in the *same* frame, as a quick click can be batched.
fn click_same_frame(h: &mut TestHarness, pos: egui::Pos2) {
    h.frame(vec![
        Event::PointerMoved(pos),
        button(pos, true),
        button(pos, false),
    ]);
}

fn widget_on_row(h: &mut TestHarness, label: &str, role: egui::accesskit::Role) -> egui::Pos2 {
    let label_pos = h
        .scroll_right_panel_to(label)
        .or_else(|| h.find_text(label))
        .unwrap_or_else(|| panic!("row label '{label}' not found"));
    h.last_widgets
        .iter()
        .find(|w| w.role == role && (w.bounds.center().y - label_pos.y).abs() < 16.0)
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("widget {role:?} on row '{label}' not found"))
}

fn two_table_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hunt-a-tables",
        "title": "Hunt A Tables",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "tblA",
                        "frame": { "x": 60.0, "y": 60.0, "w": 400.0, "h": 200.0 },
                        "kind": {
                            "type": "table",
                            "columns": [0.5, 0.5],
                            "rows": [
                                { "height": 0.5, "cells": [
                                    { "text": "Alpha", "fill": "#FF0000" },
                                    { "text": "A2" }
                                ] },
                                { "height": 0.5, "cells": [
                                    { "text": "A3" }, { "text": "A4" }
                                ] }
                            ],
                            "borders": {
                                "outer": { "color": "#1F1F1F", "width": 1 },
                                "inner": { "color": "#1F1F1F", "width": 1 }
                            }
                        }
                    },
                    {
                        "id": "tblB",
                        "frame": { "x": 520.0, "y": 60.0, "w": 400.0, "h": 200.0 },
                        "kind": {
                            "type": "table",
                            "columns": [0.5, 0.5],
                            "rows": [
                                { "height": 0.5, "cells": [
                                    { "text": "Beta", "fill": "#00FF00" },
                                    { "text": "B2" }
                                ] },
                                { "height": 0.5, "cells": [
                                    { "text": "B3" }, { "text": "B4" }
                                ] }
                            ],
                            "borders": {
                                "outer": { "color": "#1F1F1F", "width": 1 },
                                "inner": { "color": "#1F1F1F", "width": 1 }
                            }
                        }
                    }
                ]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid two table course")
}

fn two_shape_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hunt-a-shapes",
        "title": "Hunt A Shapes",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Old title",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "a",
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "rotation": 0.0,
                        "opacity": 0.5,
                        "states": [{ "name": "Hover" }],
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }
                    },
                    {
                        "id": "b",
                        "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "rotation": 30.0,
                        "opacity": 1.0,
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" }
                    }
                ]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid two shape course")
}

fn harness(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    h
}

fn table_cell_text(h: &TestHarness, table: &str, row: usize, col: usize) -> String {
    match &h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object(table)
        .expect("table")
        .0
        .kind
    {
        ObjectKind::Table { rows, .. } => rows[row].cells[col].text.clone(),
        other => panic!("expected table, got {other:?}"),
    }
}

/// Selecting the same cell coordinate on another table leaves Properties
/// showing the first table's cell text and fill, and editing the text field
/// overwrites the second table's cell with the first table's word.
#[test]
fn hunt0191_a_table_cell_switching_tables_keeps_stale_cell_buffers() {
    let mut h = harness(two_table_course());
    h.editor.selection.object = Some("tblA".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(&mut h, 4);
    assert_eq!(h.editor.ui.properties.text_body, "Alpha");
    assert_eq!(h.editor.ui.properties.table_cell_fill, "#FF0000");

    // Click the same cell coordinate on the second table.
    h.editor.selection.object = Some("tblB".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    h.editor.ui.table_cell_focus = None;
    frames(&mut h, 4);

    let stale_text = h.editor.ui.properties.text_body.clone();
    let stale_fill = h.editor.ui.properties.table_cell_fill.clone();

    // Typing into the cell text field must not carry table A's word over.
    let field = widget_on_row(
        &mut h,
        "Text content",
        egui::accesskit::Role::MultilineTextInput,
    );
    h.click_at(field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("Typed");
    h.idle_frame();
    frames(&mut h, 3);
    let cell_after = table_cell_text(&h, "tblB", 0, 0);

    assert_eq!(
        h.editor.ui.properties.table_cell_fill, "#00FF00",
        "Properties must show the newly selected table's cell fill (text was {stale_text:?})"
    );
    assert_eq!(
        stale_text, "Beta",
        "Properties must show the newly selected table's cell text"
    );
    assert_eq!(
        stale_fill, "#00FF00",
        "Properties must show the newly selected table's cell fill"
    );
    assert_eq!(
        cell_after, "Typed",
        "the edited cell must keep its own text, not table A's {stale_text:?}"
    );
}

/// After a table cell edit is undone, Properties keeps showing the undone
/// cell text because the cell buffers only resync when the cell coordinate
/// changes.
#[test]
fn hunt0191_a_table_cell_buffers_stale_after_undo() {
    let mut h = harness(two_table_course());
    h.editor.selection.object = Some("tblA".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(&mut h, 4);
    let field = widget_on_row(
        &mut h,
        "Text content",
        egui::accesskit::Role::MultilineTextInput,
    );
    h.click_at(field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("Edited");
    h.idle_frame();
    frames(&mut h, 3);
    assert_eq!(table_cell_text(&h, "tblA", 0, 0), "Edited");
    h.editor.session.undo().expect("undo");
    frames(&mut h, 3);
    assert_eq!(table_cell_text(&h, "tblA", 0, 0), "Alpha");
    assert_eq!(
        h.editor.ui.properties.text_body, "Alpha",
        "Properties must show the restored cell text after undo"
    );
}

/// Typing a slide title then clicking "Hide slide from navigation" in the
/// same frame drops the title edit.
#[test]
fn hunt0191_a_slide_title_dropped_when_hide_clicked_same_frame() {
    let mut h = harness(two_shape_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.collapse_sections_except(&[Section::SlideGeneral]);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::SlideGeneral),
    );
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let title_field = widget_on_row(&mut h, "Slide title", egui::accesskit::Role::TextInput);
    let hide_label = h
        .find_text_in("Hide slide from navigation", panel)
        .expect("Hide slide checkbox");

    h.click_at(title_field);
    h.idle_frame();
    h.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("New title".to_owned()),
    ]);
    // Click the checkbox: blur commit and click change land in one frame.
    click_same_frame(&mut h, hide_label);
    frames(&mut h, 4);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(slide.hide_from_menu, "Hide click took effect");
    assert_eq!(
        slide.title, "New title",
        "Slide title edit must not be lost"
    );
}

/// Typing an object's accessible description then clicking Decorative in the
/// same frame drops the description edit.
#[test]
fn hunt0191_a_a11y_description_dropped_when_decorative_clicked_same_frame() {
    let mut h = harness(two_shape_course());
    h.editor.selection.object = Some("a".to_owned());
    h.collapse_sections_except(&[Section::ObjectA11y]);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectA11y));
    frames(&mut h, 4);
    let desc_field = widget_on_row(&mut h, "Description", egui::accesskit::Role::TextInput);
    let decorative = widget_on_row(&mut h, "Decorative", egui::accesskit::Role::CheckBox);

    h.click_at(desc_field);
    h.idle_frame();
    h.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("A short description".to_owned()),
    ]);
    click_same_frame(&mut h, decorative);
    frames(&mut h, 4);

    let obj = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("a")
        .expect("shape")
        .0
        .clone();
    assert!(obj.decorative, "Decorative click took effect");
    assert_eq!(
        obj.description.as_deref(),
        Some("A short description"),
        "Description edit must not be lost"
    );
}

/// With two objects at different rotations selected, focusing the Rotation
/// field and pressing Enter unchanged silently flattens both to the first
/// object's rotation and adds an undo step.
#[test]
fn hunt0191_a_multi_rotation_unchanged_commit_flattens_rotations() {
    let mut h = harness(two_shape_course());
    h.editor.selection.set_many(["a", "b"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.collapse_sections_except(&[Section::ObjectSize]);
    frames(&mut h, 4);
    let rect = properties_rect(&h);
    let label = h
        .scroll_right_panel_to("Rotation")
        .expect("Rotation row in multi selection");
    let field = pos2(rect.min.x + 160.0, label.y);
    let undo_before = h.editor.undo_len_for_test();
    let rev_before = h.editor.session.revision;

    h.click_at(field);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);

    let rot_b = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("b")
        .expect("shape b")
        .0
        .rotation;
    assert!(
        (rot_b - 30.0).abs() < 0.5,
        "object b's rotation must stay 30, got {rot_b}"
    );
    assert_eq!(
        h.editor.session.revision, rev_before,
        "focusing and committing Rotation unchanged must not edit the course"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// With two objects at different opacities selected, clicking the Opacity
/// slider handle without moving it flattens every object to the first's.
#[test]
fn hunt0191_a_multi_opacity_enter_unchanged_flattens_opacity() {
    let mut h = harness(two_shape_course());
    h.editor.selection.set_many(["a", "b"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.collapse_sections_except(&[Section::ObjectSize]);
    frames(&mut h, 4);
    let _ = h.scroll_right_panel_to("Opacity");
    h.idle_frame();
    let rect = h
        .editor
        .ui
        .properties
        .opacity_rect
        .expect("opacity slider rect");
    // Click the percentage value box and press Enter unchanged.
    let value_box = pos2(rect.right() - 18.0, rect.center().y);
    let rev_before = h.editor.session.revision;
    h.click_at(value_box);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);

    let (oa, ob) = {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        (
            slide.object("a").expect("a").0.opacity,
            slide.object("b").expect("b").0.opacity,
        )
    };
    assert!(
        (ob - 1.0).abs() < 0.001,
        "object b's opacity must stay 1.0 when the slider handle is not dragged, got {ob} (a={oa})"
    );
    assert_eq!(
        h.editor.session.revision, rev_before,
        "an unchanged click on the Opacity handle must not edit the course"
    );
}

/// Typing a new object width in Properties and clicking another object on
/// the canvas must commit the width before the selection changes.
#[test]
fn hunt0191_a_size_edit_lost_when_clicking_another_object() {
    let mut h = harness(two_shape_course());
    h.editor.selection.object = Some("a".to_owned());
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.collapse_sections_except(&[Section::ObjectSize]);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectSize));
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Size");
    h.idle_frame();
    // Let the panel's scroll settle before aiming at the field, so the
    // click lands on W rather than on whatever scrolls under it.
    frames(&mut h, 16);
    let width_field = h
        .find_text_in("120 px", panel)
        .or_else(|| h.find_text_in("120", panel))
        .expect("W field of object a");
    h.click_at(width_field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("200");
    h.idle_frame();
    // Click object b on the canvas, where it sits at slide (360, 140).
    let slide_rect = h.editor.ui.last_slide_rect.expect("canvas slide rect");
    let scale = slide_rect.width() / 1000.0;
    let b_pos = pos2(
        slide_rect.min.x + 360.0 * scale,
        slide_rect.min.y + 140.0 * scale,
    );
    h.click_at(b_pos);
    frames(&mut h, 4);
    let (w, sel) = {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        (
            slide.object("a").expect("shape a").0.frame.w,
            h.editor.selection.object.clone(),
        )
    };
    assert_eq!(sel.as_deref(), Some("b"), "click selected object b");
    assert!(
        (w - 200.0).abs() < 0.5,
        "the typed width must be committed before the selection changes, got {w}"
    );
}

/// Typing a Course ID in Properties › Course and clicking another Properties
/// tab without pressing Enter must still save the edit.
#[test]

fn hunt0191_a_course_id_lost_on_properties_tab_click() {
    let mut h = harness(two_shape_course());
    h.editor.ui.properties_tab = PropertiesTab::Course;
    h.collapse_sections_except(&[Section::CourseGeneral]);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseGeneral, true);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::CourseGeneral),
    );
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let id_field = widget_on_row(&mut h, "Course ID", egui::accesskit::Role::TextInput);
    h.click_at(id_field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("new-id");
    h.idle_frame();
    let object_tab = h
        .find_text_in("Object", panel)
        .expect("Object tab in Properties header");
    h.click_at(object_tab);
    frames(&mut h, 4);
    let course_tab = h
        .find_text_in("Course", panel)
        .expect("Course tab in Properties header");
    h.click_at(course_tab);
    frames(&mut h, 4);
    assert_eq!(
        h.editor.session.course.id, "new-id",
        "Course ID typed before switching tabs must be saved"
    );
}

/// Typing a valid custom colour in Properties › Course › Theme and clicking
/// another Properties tab must save the slot colour.
#[test]

fn hunt0191_a_theme_slot_hex_lost_on_properties_tab_click() {
    let mut h = harness(two_shape_course());
    h.editor.ui.properties_tab = PropertiesTab::Course;
    h.collapse_sections_except(&[Section::CourseTheme]);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseTheme, true);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::CourseTheme));
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let accent = h
        .scroll_right_panel_to("Accent 1")
        .expect("Accent 1 slot label");
    h.idle_frame();
    // The slot row puts its label above the swatch and hex field.
    let field = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.role == egui::accesskit::Role::TextInput
                && panel.contains(w.bounds.center())
                && w.bounds.center().y >= accent.y
                && w.bounds.center().y < accent.y + 70.0
        })
        .min_by_key(|w| (w.bounds.center().y - accent.y).abs() as i32)
        .map(|w| w.bounds.center())
        .expect("Accent 1 hex field");
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("#123456");
    h.idle_frame();
    let object_tab = h
        .find_text_in("Object", panel)
        .expect("Object tab in Properties header");
    h.click_at(object_tab);
    frames(&mut h, 4);
    assert_eq!(
        h.editor.session.course.theme.accent.0, "#123456",
        "the typed theme colour must be saved when switching tabs"
    );
    assert_eq!(
        h.editor.undo_len_for_test(),
        undo_before + 1,
        "a single theme edit must add exactly one undo step (no phantom course.update)"
    );
}

/// In Edit-State Mode, focusing the Opacity value box and pressing Enter
/// unchanged must not add an opacity override to the state or an undo step.
#[test]
fn hunt0191_a_state_edit_opacity_unchanged_commit_adds_override() {
    let mut h = harness(two_shape_course());
    h.editor.enter_edit_state("sl1", "a", "Hover");
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .properties
        .opacity_rect
        .expect("single-object Opacity slider");
    let value_box = pos2(rect.right() - 18.0, rect.center().y);
    let rev_before = h.editor.session.revision;
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(value_box);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    let obj = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("a")
        .expect("shape a")
        .0
        .clone();
    let state = obj
        .states
        .iter()
        .find(|st| st.name == "Hover")
        .expect("Hover state");
    assert!(
        state.opacity.is_none(),
        "unchanged Opacity focus/Enter must not create an override, got {:?}",
        state.opacity
    );
    assert_eq!(
        h.editor.session.revision, rev_before,
        "unchanged Opacity focus/Enter must not edit the course"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// Focusing the slide's Background hex field (showing the theme's background)
/// and pressing Enter unchanged must not write an explicit slide background
/// override that detaches the slide from the theme.
#[test]
fn hunt0191_a_slide_background_unchanged_commit_overrides_theme() {
    let mut h = harness(two_shape_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    let before_slide = h.editor.session.course.slide("sl1").expect("slide").clone();
    assert!(
        before_slide.background.is_none(),
        "slide starts on the theme"
    );
    h.collapse_sections_except(&[Section::SlideGeneral, Section::SlideBackground]);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::SlideBackground),
    );
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let labels = h.find_texts("Background");
    let label_y = labels.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    h.idle_frame();
    let field = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.role == egui::accesskit::Role::TextInput
                && panel.contains(w.bounds.center())
                && (w.bounds.center().y - label_y).abs() < 24.0
        })
        .min_by_key(|w| ((w.bounds.center().y - label_y).abs() * 100.0) as i32)
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("Background hex field not found; labels at {labels:?}"));
    let rev_before = h.editor.session.revision;
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(field);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    let slide = h.editor.session.course.slide("sl1").expect("slide").clone();
    assert!(
        slide.background.is_none(),
        "unchanged Background field must leave the slide on the theme, got {:?}",
        slide.background
    );
    assert_eq!(
        h.editor.session.revision, rev_before,
        "unchanged Background field must not edit the slide"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// Visiting Properties › Course on a course with `language: None` and switching
/// tabs or pressing Enter unchanged in Language must not invent a `course.update`.
#[test]
fn hunt0191_a_course_language_none_switch_tab_and_enter_make_no_phantom_undo() {
    let mut h = harness(two_shape_course());
    assert!(h.editor.session.course.language.is_none());
    h.editor.ui.properties_tab = PropertiesTab::Course;
    h.collapse_sections_except(&[Section::CourseGeneral]);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseGeneral, true);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::CourseGeneral),
    );
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let rev_before = h.editor.session.revision;
    let undo_before = h.editor.undo_len_for_test();

    // Switch Properties tab without editing anything.
    let object_tab = h
        .find_text_in("Object", panel)
        .expect("Object tab in Properties header");
    h.click_at(object_tab);
    frames(&mut h, 4);
    assert_eq!(
        h.editor.session.revision, rev_before,
        "switching away from Course tab with language: None must not edit the course"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);

    // Return to Course tab, focus empty Language field, press Enter unchanged.
    let course_tab = h
        .find_text_in("Course", panel)
        .expect("Course tab in Properties header");
    h.click_at(course_tab);
    frames(&mut h, 4);
    let lang_field = widget_on_row(&mut h, "Language", egui::accesskit::Role::TextInput);
    h.click_at(lang_field);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    assert_eq!(
        h.editor.session.revision, rev_before,
        "pressing Enter unchanged in empty Language field must not edit the course"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// With mixed multi-selection (a: 0° / 50%, b: 30° / 100%), explicitly typing
/// the first object's value (0 in Rotation, 50 in Opacity) + Enter must align
/// b to a's value in one undo step, while unchanged focus+Enter stays idle.
#[test]
fn hunt0191_a_multi_rotation_and_opacity_can_set_to_first_objects_value() {
    let mut h = harness(two_shape_course());
    h.editor.selection.set_many(["a", "b"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.collapse_sections_except(&[Section::ObjectSize]);
    frames(&mut h, 4);

    // Rotation: unchanged focus + Enter leaves b at 30 with no undo step.
    let rect = properties_rect(&h);
    let label = h
        .scroll_right_panel_to("Rotation")
        .expect("Rotation row in multi selection");
    let rot_field = pos2(rect.min.x + 160.0, label.y);
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(rot_field);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
    assert!(
        (h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .object("b")
            .expect("b")
            .0
            .rotation
            - 30.0)
            .abs()
            < 0.5
    );

    // Explicitly typing 0 + Enter aligns b to 0° in one undo step.
    h.click_at(rot_field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("0");
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    let rot_b = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("b")
        .expect("b")
        .0
        .rotation;
    assert!(
        rot_b.abs() < 0.01,
        "explicitly typing 0 in mixed Rotation must set b to 0°, got {rot_b}"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before + 1);

    // Opacity: unchanged focus + Enter leaves b at 1.0 with no extra undo step.
    let _ = h.scroll_right_panel_to("Opacity");
    h.idle_frame();
    let op_rect = h
        .editor
        .ui
        .properties
        .opacity_rect
        .expect("opacity slider rect");
    let op_box = pos2(op_rect.right() - 18.0, op_rect.center().y);
    let undo_before_op = h.editor.undo_len_for_test();
    h.click_at(op_box);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    assert_eq!(h.editor.undo_len_for_test(), undo_before_op);
    assert!(
        (h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .object("b")
            .expect("b")
            .0
            .opacity
            - 1.0)
            .abs()
            < 0.001
    );

    // Explicitly typing 50 + Enter aligns b to 50% (0.5) in one undo step.
    h.click_at(op_box);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("50");
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    frames(&mut h, 3);
    let op_b = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("b")
        .expect("b")
        .0
        .opacity;
    assert!(
        (op_b - 0.5).abs() < 0.001,
        "explicitly typing 50 in mixed Opacity must set b to 0.5, got {op_b}"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before_op + 1);
}

/// Typing a new Slide duration in Properties › Slide › General and clicking
/// another Properties tab without pressing Enter must save the duration.
#[test]
fn hunt0191_a_slide_duration_lost_on_properties_tab_click() {
    let mut h = harness(two_shape_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.collapse_sections_except(&[Section::SlideGeneral]);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::SlideGeneral),
    );
    frames(&mut h, 4);
    let panel = properties_rect(&h);
    let dur_label = h
        .scroll_right_panel_to("Duration")
        .expect("Duration row in Slide General");
    frames(&mut h, 4);
    let dur_field = h
        .find_text_in("5.0 s", panel)
        .or_else(|| h.find_text_in("5 s", panel))
        .unwrap_or_else(|| pos2(panel.min.x + 160.0, dur_label.y));
    h.click_at(dur_field);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("8");
    h.idle_frame();
    let object_tab = h
        .find_text_in("Object", panel)
        .expect("Object tab in Properties header");
    h.click_at(object_tab);
    frames(&mut h, 4);
    let duration_ms = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .duration_ms;
    assert_eq!(
        duration_ms, 8000,
        "Slide duration typed before switching tabs must be saved"
    );
}
