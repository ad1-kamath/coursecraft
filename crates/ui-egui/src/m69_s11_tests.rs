//! M69 Step S11 tests: light-mode dock tabs, outline & icon disabled reasons,
//! empty states, selected states, and hover cursors (`Grab`, `ResizeColumn`, `ResizeRow`).

use crate::test_harness::{TestHarness, extract_widget_nodes};
use crate::{BottomTab, STATE_LOCK_TOOLTIP, spell_check};
use coursecraft_course::Course;
use coursecraft_engine::Session;
use coursecraft_render::ThemeMode;
use egui::{Color32, CursorIcon, Event, RawInput, Rect, pos2, vec2};

fn relative_luminance(c: Color32) -> f32 {
    let channel = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

fn cursor_at(h: &mut TestHarness, pos: egui::Pos2) -> CursorIcon {
    h.hover_at(pos);
    let raw = h.next_raw_input(vec![Event::PointerMoved(pos)]);
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let icon = output.platform_output.cursor_icon;
    output.drop_without_applying_deltas();
    icon
}

fn course_with_button_layer_and_table() -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m69-s11",
        "title": "M69 S11 Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "slide1",
                "title": "Slide 1",
                "layers": [{
                    "id": "layer1",
                    "name": "Feedback Layer",
                    "objects": []
                }],
                "objects": [
                    {
                        "id": "btn1",
                        "name": "Button 1",
                        "frame": { "x": 80.0, "y": 80.0, "w": 180.0, "h": 50.0 },
                        "flip_h": true,
                        "flip_v": false,
                        "kind": { "type": "button", "label": "Click", "fill": "#336699" },
                        "states": [
                            { "name": "hover", "fill": "#1E40AF" }
                        ]
                    },
                    {
                        "id": "tbl1",
                        "name": "Table 1",
                        "frame": { "x": 300.0, "y": 150.0, "w": 400.0, "h": 200.0 },
                        "kind": {
                            "type": "table",
                            "columns": [0.5, 0.5],
                            "rows": [
                                {
                                    "height": 0.5,
                                    "cells": [
                                        { "text": "A", "margins": { "left": 3.0, "top": 3.0, "right": 3.0, "bottom": 3.0 } },
                                        { "text": "B", "margins": { "left": 3.0, "top": 3.0, "right": 3.0, "bottom": 3.0 } }
                                    ]
                                },
                                {
                                    "height": 0.5,
                                    "cells": [
                                        { "text": "C", "margins": { "left": 3.0, "top": 3.0, "right": 3.0, "bottom": 3.0 } },
                                        { "text": "D", "margins": { "left": 3.0, "top": 3.0, "right": 3.0, "bottom": 3.0 } }
                                    ]
                                }
                            ]
                        }
                    }
                ]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn light_mode_dock_style_active_tab_is_lighter_than_strip() {
    let ctx = egui::Context::default();
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
        ..Default::default()
    };
    let mut active_bg = Color32::BLACK;
    let mut tab_bg = Color32::BLACK;
    let output = ctx.run_ui(raw, |ui| {
        let style = crate::dock::dock_style(ui);
        active_bg = style.active_background;
        tab_bg = style.tab_background;
    });
    output.drop_without_applying_deltas();
    assert!(
        relative_luminance(active_bg) > relative_luminance(tab_bg),
        "Light-mode active dock tab ({active_bg:?}) must be lighter than tab strip ({tab_bg:?})"
    );
}

#[test]
fn empty_outline_shows_add_slide_reason_not_fix_problems() {
    let mut h = TestHarness::new_with_size(Session::blank("Outline").course, (1280.0, 800.0));
    h.editor.ui.show_outline_dialog = true;
    h.editor.ui.outline_text.clear();
    h.idle_frame();

    let btn_pos = h.find_text("Add slides").expect("Add slides button");
    let tip = h
        .probe_tooltip(btn_pos)
        .expect("disabled Add slides button should have tooltip");
    assert!(
        tip.contains("Add at least one slide to the outline"),
        "expected empty-outline reason, got {tip:?}"
    );
    assert!(
        !tip.contains("Fix the problems above first"),
        "empty outline must not claim there are problems to fix: {tip:?}"
    );
}

#[test]
fn icon_dialog_in_state_edit_mode_shows_state_lock_tooltip() {
    let mut h = TestHarness::new_with_size(course_with_button_layer_and_table(), (1280.0, 800.0));
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.bottom_tab = BottomTab::States;
    h.idle_frame();

    let hover_pos = h.find_text("hover").expect("hover state card");
    h.click_at(hover_pos);
    h.idle_frame();
    let edit_pos = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.editing_state.is_some(),
        "expected Edit-State Mode to be active"
    );

    crate::icon_ui::open_picker(&mut h.editor);
    h.editor.ui.insert_text.icon.selected = Some("star");
    h.idle_frame();
    h.idle_frame();

    let dialog_rect = h.editor.ui.insert_text.icon.rect.expect("icon dialog rect");
    let insert_pos = h
        .find_text_in("Insert", dialog_rect)
        .expect("Insert button in icon dialog");
    let tip = h
        .probe_tooltip(insert_pos)
        .expect("disabled Insert button should show tooltip in Edit-State Mode");
    assert!(
        tip.contains(STATE_LOCK_TOOLTIP),
        "expected STATE_LOCK_TOOLTIP, got {tip:?}"
    );
    assert!(
        !tip.contains("Select an icon first"),
        "should not show 'Select an icon first' when an icon is selected: {tip:?}"
    );
}

#[test]
fn empty_states_for_builtin_vars_media_library_spell_and_effect_log() {
    // 1. Filtered Built-in variables empty state
    let mut h = TestHarness::new_with_size(Session::blank("Empty").course, (1280.0, 800.0));
    h.editor.ui.bottom_tab = BottomTab::Variables;
    h.editor.ui.variables.view = crate::variables::VariablesView::Builtin;
    h.editor.ui.variables.search = "zzz_no_match".to_owned();
    h.idle_frame();
    assert!(
        h.find_text("No built-in variable matches the search.")
            .is_some(),
        "expected empty state for filtered built-in variables"
    );

    // 2. Filtered Media Library empty state
    h.editor
        .media
        .push("pic.png".to_owned(), vec![1_u8, 2, 3].into());
    h.editor.ui.show_media_library = true;
    h.editor.ui.media_library.filter = "zzz_no_match".to_owned();
    h.idle_frame();
    assert!(
        h.find_text("No media files match the filter.").is_some(),
        "expected empty state for filtered media library"
    );
    h.editor.ui.show_media_library = false;

    // 3. Empty Spell Check suggestions
    let mut spell_course = Session::blank("Spell Empty").course;
    spell_course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "t_unk",
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 100.0 },
            "kind": { "type": "text", "text": "xzqwkj" }
        }))
        .expect("valid text object"),
    );
    let mut h_spell = TestHarness::new_with_size(spell_course, (1280.0, 800.0));
    spell_check::open(&mut h_spell.editor);
    h_spell.idle_frame();
    assert!(
        h_spell.find_text("No suggestions").is_some(),
        "expected 'No suggestions' empty state for unrecognisable word"
    );

    // 4. Empty Effect log in Preview
    h.editor.open_preview();
    h.idle_frame();
    if let Some(preview) = h.editor.preview.as_mut() {
        preview.show_log = true;
        preview.log.clear();
    }
    h.idle_frame();
    assert!(
        h.find_text("No effects recorded yet.").is_some(),
        "expected 'No effects recorded yet.' empty state in Preview Effect log"
    );
}

#[test]
fn selected_states_for_flip_zoom_spell_and_table_margins() {
    // 1. Flip H/V selected state in Properties › Size and Position
    let mut h = TestHarness::new_with_size(course_with_button_layer_and_table(), (1280.0, 800.0));
    h.editor.selection.set_many(["btn1".to_owned()]);
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.scroll_right_panel_to("Flip").expect("Flip row");
    let flip_h_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|n| n.label.as_deref() == Some("Flip horizontal"))
        .collect();
    assert!(!flip_h_nodes.is_empty(), "Flip horizontal button node");
    assert!(
        flip_h_nodes
            .iter()
            .all(|n| n.toggled == Some(egui::accesskit::Toggled::True)),
        "Flip horizontal should report selected state when flip_h is true, got: {flip_h_nodes:?}"
    );
    let flip_v_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|n| n.label.as_deref() == Some("Flip vertical"))
        .collect();
    assert!(!flip_v_nodes.is_empty(), "Flip vertical button node");
    assert!(
        flip_v_nodes
            .iter()
            .all(|n| n.toggled == Some(egui::accesskit::Toggled::False)),
        "Flip vertical should report unselected state when flip_v is false, got: {flip_v_nodes:?}"
    );

    // 2. Zoom preset selected state in canvas zoom popup
    let zoom_btn = h
        .find_text_in(&h.editor.ui.zoom.label(), h.central_panel_rect())
        .expect("canvas zoom button");
    h.click_at(zoom_btn);
    h.idle_frame();
    let current_zoom = h.editor.ui.zoom.label();
    let zoom_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|n| n.label.as_deref() == Some(current_zoom.as_str()))
        .collect();
    assert!(
        zoom_nodes
            .iter()
            .any(|n| n.toggled == Some(egui::accesskit::Toggled::True)),
        "active zoom preset {current_zoom:?} must be marked selected in the popup"
    );

    // 3. Spell suggestion selected state
    let mut spell_course = Session::blank("Spell Sel").course;
    spell_course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "t_helo",
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 100.0 },
            "kind": { "type": "text", "text": "teh" }
        }))
        .expect("valid text object"),
    );
    let mut h_spell = TestHarness::new_with_size(spell_course, (1280.0, 800.0));
    spell_check::open(&mut h_spell.editor);
    h_spell.idle_frame();
    let first_word = h_spell
        .editor
        .ui
        .spell_check
        .issues
        .first()
        .map(|i| i.misspelling.word.clone())
        .expect("expected at least one spelling issue for 'teh'");
    let first_suggestion = h_spell
        .editor
        .spell_suggestions(&first_word)
        .into_iter()
        .next()
        .expect("expected at least one suggestion for 'teh'");
    h_spell.editor.ui.spell_check.change_to = first_suggestion.clone();
    h_spell.idle_frame();
    assert!(
        h_spell
            .last_widgets
            .iter()
            .any(|n| n.label.as_deref() == Some(first_suggestion.as_str())
                && n.toggled == Some(egui::accesskit::Toggled::True)),
        "matching spell suggestion {first_suggestion:?} should be marked selected"
    );

    // 4. Table Margins menu selected state
    let mut editor = crate::Editor::new(course_with_button_layer_and_table());
    editor.selection.set_many(["tbl1".to_owned()]);
    editor.ui.table_cell = Some((0, 0));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    coursecraft_render::apply_style(&ctx, ThemeMode::Dark);
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0))),
        ..Default::default()
    };
    let output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            crate::ribbon::contextual::margins_menu(&mut editor, ui);
        });
    });
    let nodes = extract_widget_nodes(output.platform_output.accesskit_update.as_ref());
    output.drop_without_applying_deltas();
    assert!(
        nodes
            .iter()
            .any(|n| n.label.as_deref().is_some_and(|l| l.contains("3 px"))
                && n.toggled == Some(egui::accesskit::Toggled::True)),
        "Narrow (3 px) margin preset should be marked selected for 3 px cell margins"
    );
}

#[test]
fn hover_cursors_for_slide_map_layer_and_table_border() {
    let mut h = TestHarness::new_with_size(course_with_button_layer_and_table(), (1280.0, 800.0));
    h.idle_frame();

    // 1. Selected slide row in Slides navigator -> Grab
    let slide_thumb_pos = h
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Slide Slide 1"))
        .map(|n| n.bounds.center())
        .expect("slide1 thumb rect");
    assert_eq!(
        cursor_at(&mut h, slide_thumb_pos),
        CursorIcon::Grab,
        "hovering selected slide thumbnail in navigator must show Grab cursor"
    );

    // 2. Layer row in Layers panel -> Grab
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.idle_frame();
    let layer_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("layer1")
        .map(|r| r.center())
        .expect("layer1 row rect");
    assert_eq!(
        cursor_at(&mut h, layer_pos),
        CursorIcon::Grab,
        "hovering layer row body must show Grab cursor"
    );

    // 3. Table inner column & row border hover -> ResizeColumn / ResizeRow
    h.editor.selection.set_many(["tbl1".to_owned()]);
    h.idle_frame();
    let slide_rect = h.editor.ui.last_slide_rect.expect("last_slide_rect");
    // Table is at x=300..700 (midpoint 500), y=150..350 (midpoint 250) on 1280x720 slide.
    let col_border_screen = pos2(
        slide_rect.min.x + slide_rect.width() * (500.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (200.0 / 720.0),
    );
    assert_eq!(
        cursor_at(&mut h, col_border_screen),
        CursorIcon::ResizeColumn,
        "hovering table column border must show ResizeColumn"
    );
    let row_border_screen = pos2(
        slide_rect.min.x + slide_rect.width() * (400.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (250.0 / 720.0),
    );
    assert_eq!(
        cursor_at(&mut h, row_border_screen),
        CursorIcon::ResizeRow,
        "hovering table row border must show ResizeRow"
    );

    // 4. Map thumbnail in Course Map -> Grab
    h.editor.ui.story_view = true;
    h.idle_frame();
    let map_thumb_pos = h
        .editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .find(|(id, _)| id == "slide1")
        .map(|(_, r)| r.center())
        .expect("map slide1 thumb rect");
    assert_eq!(
        cursor_at(&mut h, map_thumb_pos),
        CursorIcon::Grab,
        "hovering map thumbnail must show Grab cursor"
    );
}

#[test]
fn focused_layer_eye_hover_is_not_pointing_hand_or_grab() {
    let mut h = TestHarness::new_with_size(course_with_button_layer_and_table(), (1280.0, 800.0));
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.selection.layer = Some("layer1".to_owned());
    h.idle_frame();

    let eye_pos = h
        .editor
        .ui
        .layers
        .eye_rects
        .get("layer1")
        .map(|r| r.center())
        .expect("layer1 eye rect");
    let cursor = cursor_at(&mut h, eye_pos);
    assert_ne!(
        cursor,
        CursorIcon::PointingHand,
        "focused layer eye must not show PointingHand"
    );
    assert_ne!(
        cursor,
        CursorIcon::Grab,
        "focused layer eye must not show Grab"
    );
}

#[test]
fn table_border_hover_in_edit_state_mode_has_no_resize_cursor() {
    let mut course = course_with_button_layer_and_table();
    course.scenes[0].slides[0].objects[1]
        .states
        .push(serde_json::from_value(serde_json::json!({ "name": "hover" })).expect("state"));
    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.editor.selection.set_many(["tbl1".to_owned()]);
    h.editor.ui.bottom_tab = BottomTab::States;
    h.idle_frame();

    let hover_pos = h.find_text("hover").expect("hover state card");
    h.click_at(hover_pos);
    h.idle_frame();
    let edit_pos = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.editing_state.is_some(),
        "expected Edit-State Mode to be active"
    );

    let slide_rect = h.editor.ui.last_slide_rect.expect("last_slide_rect");
    let col_border_screen = pos2(
        slide_rect.min.x + slide_rect.width() * (500.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (200.0 / 720.0),
    );
    let col_cursor = cursor_at(&mut h, col_border_screen);
    assert_ne!(col_cursor, CursorIcon::ResizeColumn);
    assert_ne!(col_cursor, CursorIcon::ResizeRow);

    let row_border_screen = pos2(
        slide_rect.min.x + slide_rect.width() * (400.0 / 1280.0),
        slide_rect.min.y + slide_rect.height() * (250.0 / 720.0),
    );
    let row_cursor = cursor_at(&mut h, row_border_screen);
    assert_ne!(row_cursor, CursorIcon::ResizeColumn);
    assert_ne!(row_cursor, CursorIcon::ResizeRow);
}

#[test]
fn multi_select_flipped_objects_marks_flip_horizontal_selected() {
    let mut course = course_with_button_layer_and_table();
    let mut btn2 = course.scenes[0].slides[0].objects[0].clone();
    btn2.id = "btn2".to_owned();
    btn2.frame.y = 160.0;
    course.scenes[0].slides[0].objects.push(btn2);

    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.editor
        .selection
        .set_many(["btn1".to_owned(), "btn2".to_owned()]);
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.scroll_right_panel_to("Flip").expect("Flip row");

    let flip_h_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|n| n.label.as_deref() == Some("Flip horizontal"))
        .collect();
    assert!(!flip_h_nodes.is_empty(), "Flip horizontal button node");
    assert!(
        flip_h_nodes
            .iter()
            .all(|n| n.toggled == Some(egui::accesskit::Toggled::True)),
        "Flip horizontal should report selected state when all selected objects have flip_h=true, got: {flip_h_nodes:?}"
    );
    let flip_v_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|n| n.label.as_deref() == Some("Flip vertical"))
        .collect();
    assert!(!flip_v_nodes.is_empty(), "Flip vertical button node");
    assert!(
        flip_v_nodes
            .iter()
            .all(|n| n.toggled == Some(egui::accesskit::Toggled::False)),
        "Flip vertical should report unselected state when flip_v=false, got: {flip_v_nodes:?}"
    );
}
