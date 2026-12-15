//! M95 T5: Multi-select layers and batch Layer Settings editing.

use crate::BottomTab;
use crate::layers::open_multi_layer_settings;
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, RevisitMode, SeekMode};
use egui::{Key, Modifiers};

fn course_with_three_layers() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t5-multi-layer",
        "title": "M95 T5 Multi Layer",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [],
                "layers": [
                    {
                        "id": "l1",
                        "name": "Layer 1",
                        "duration_ms": 3000,
                        "hide_other_layers": true,
                        "hide_base_objects": false,
                        "allow_seek": "yes",
                        "revisit": "auto"
                    },
                    {
                        "id": "l2",
                        "name": "Layer 2",
                        "duration_ms": 5000,
                        "hide_other_layers": false,
                        "hide_base_objects": false,
                        "allow_seek": "no",
                        "revisit": "resume"
                    },
                    {
                        "id": "l3",
                        "name": "Layer 3",
                        "duration_ms": 4000,
                        "hide_other_layers": true,
                        "hide_base_objects": false,
                        "allow_seek": "auto",
                        "revisit": "auto"
                    }
                ]
            }]
        }]
    }))
    .expect("valid course")
}

fn setup_layers_panel(h: &mut TestHarness) {
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.dock.collapsed.bottom = false;
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
}

#[test]
fn m95_t5_shift_and_ctrl_click_select_several_layers() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    let l1_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 rect")
        .center();
    let l2_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l2")
        .expect("l2 rect")
        .center();
    let l3_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l3")
        .expect("l3 rect")
        .center();

    // Plain click L1 selects only L1.
    h.click_at(l1_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 1);
    assert!(h.editor.ui.layers.selected_layers.contains("l1"));

    // Shift+click L3 selects all 3 layers (L1, L2, L3).
    h.click_at_with(l3_pos, Modifiers::SHIFT);
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 3);
    assert!(h.editor.ui.layers.selected_layers.contains("l1"));
    assert!(h.editor.ui.layers.selected_layers.contains("l2"));
    assert!(h.editor.ui.layers.selected_layers.contains("l3"));

    // Ctrl/Cmd+click L2 toggles it off, leaving {L1, L3}.
    h.click_at_with(l2_pos, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 2);
    assert!(h.editor.ui.layers.selected_layers.contains("l1"));
    assert!(!h.editor.ui.layers.selected_layers.contains("l2"));
    assert!(h.editor.ui.layers.selected_layers.contains("l3"));

    // Clicking Base layer clears selection.
    let base_pos = h
        .editor
        .ui
        .layers
        .base_row_rect
        .expect("base row rect")
        .center();
    h.click_at(base_pos);
    h.idle_frame();
    assert!(h.editor.ui.layers.selected_layers.is_empty());
    assert!(h.editor.selection.layer.is_none());
}

#[test]
fn m95_t5_multi_layer_settings_shows_mixed_and_applies_only_changed_in_one_undo() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    open_multi_layer_settings(&mut h.editor, "s1", &["l1".to_owned(), "l2".to_owned()]);
    h.idle_frame();
    h.idle_frame();

    assert!(h.editor.ui.layer_settings.mixed_hide_other_layers);
    assert!(h.editor.ui.layer_settings.mixed_allow_seek);
    assert!(h.editor.ui.layer_settings.multi_duration_mixed);
    assert!(!h.editor.ui.layer_settings.mixed_hide_base_objects);

    // Toggle hide_base_objects to true and click OK.
    let hide_base_pos = h
        .editor
        .ui
        .layer_settings
        .hide_base_rect
        .expect("hide_base_rect")
        .center();
    h.click_at(hide_base_pos);
    h.idle_frame();

    let ok_pos = h
        .editor
        .ui
        .layer_settings
        .ok_rect
        .expect("ok_rect")
        .center();
    h.click_at(ok_pos);
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").expect("s1");
    let l1 = slide.layer("l1").expect("l1");
    let l2 = slide.layer("l2").expect("l2");
    assert!(l1.hide_base_objects);
    assert!(l2.hide_base_objects);
    // Differing fields are preserved!
    assert!(l1.hide_other_layers);
    assert!(!l2.hide_other_layers);
    assert_eq!(l1.allow_seek, SeekMode::Yes);
    assert_eq!(l2.allow_seek, SeekMode::No);
    assert_eq!(l1.duration_ms, 3000);
    assert_eq!(l2.duration_ms, 5000);

    // Single undo reverts both layers back to hide_base_objects == false.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("s1");
    assert!(!slide.layer("l1").expect("l1").hide_base_objects);
    assert!(!slide.layer("l2").expect("l2").hide_base_objects);
}

#[test]
fn m95_t5_multi_layer_changing_mixed_setting_updates_all_in_one_undo() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    open_multi_layer_settings(&mut h.editor, "s1", &["l1".to_owned(), "l2".to_owned()]);
    h.idle_frame();
    h.idle_frame();

    assert!(h.editor.ui.layer_settings.mixed_hide_other_layers);
    assert!(h.editor.ui.layer_settings.mixed_revisit);

    // Click indeterminate hide_other_layers checkbox -> sets true.
    let hide_other_pos = h
        .editor
        .ui
        .layer_settings
        .hide_other_rect
        .expect("hide_other_rect")
        .center();
    h.click_at(hide_other_pos);
    h.idle_frame();
    assert!(!h.editor.ui.layer_settings.mixed_hide_other_layers);
    assert!(h.editor.ui.layer_settings.hide_other_layers);

    // Pick revisit = "Start over" (Reset).
    let revisit_pos = h
        .editor
        .ui
        .layer_settings
        .revisit_rect
        .expect("revisit_rect")
        .center();
    h.click_at(revisit_pos);
    h.idle_frame();
    let reset_pos = h.find_text("Start over").expect("Start over option");
    h.click_at(reset_pos);
    h.idle_frame();
    assert!(!h.editor.ui.layer_settings.mixed_revisit);
    assert_eq!(h.editor.ui.layer_settings.revisit, RevisitMode::Reset);

    let ok_pos = h
        .editor
        .ui
        .layer_settings
        .ok_rect
        .expect("ok_rect")
        .center();
    h.click_at(ok_pos);
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").expect("s1");
    let l1 = slide.layer("l1").expect("l1");
    let l2 = slide.layer("l2").expect("l2");
    assert!(l1.hide_other_layers);
    assert!(l2.hide_other_layers);
    assert_eq!(l1.revisit, RevisitMode::Reset);
    assert_eq!(l2.revisit, RevisitMode::Reset);

    // Single undo restores each layer's original distinct values.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let l1 = slide.layer("l1").expect("l1");
    let l2 = slide.layer("l2").expect("l2");
    assert!(l1.hide_other_layers);
    assert!(!l2.hide_other_layers);
    assert_eq!(l1.revisit, RevisitMode::Auto);
    assert_eq!(l2.revisit, RevisitMode::Resume);
}

#[test]
fn m95_t5_multi_layer_delete_and_copy_in_one_undo() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    let l1_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 rect")
        .center();
    let l2_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l2")
        .expect("l2 rect")
        .center();

    h.click_at(l1_pos);
    h.idle_frame();
    h.click_at_with(l2_pos, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 2);

    // Copy both selected layers via focused keyboard copy.
    h.copy();
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.copied_layers.len(), 2);

    // Delete both selected layers via footer Delete button in one undo step.
    let del_pos = h
        .editor
        .ui
        .layers
        .delete_button_rect
        .expect("delete_button_rect")
        .center();
    h.click_at(del_pos);
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(slide.layers.len(), 1);
    assert_eq!(slide.layers[0].id, "l3");

    // Single undo restores both deleted layers.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(slide.layers.len(), 3);
}

#[test]
fn m95_t5_external_selection_and_row_drag_keep_selected_layers_in_sync() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    let l1_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 rect")
        .center();
    h.click_at(l1_pos);
    h.idle_frame();
    assert!(h.editor.ui.layers.selected_layers.contains("l1"));

    // Clicking "+ New layer" selects the newly added layer; selected_layers must
    // drop stale "l1" so footer Delete removes the new layer, not "l1".
    let add_pos = h
        .editor
        .ui
        .layers
        .add_button_rect
        .expect("add_button_rect")
        .center();
    h.click_at(add_pos);
    h.idle_frame();
    let new_id = h
        .editor
        .selection
        .layer
        .clone()
        .expect("new layer selected");
    assert_ne!(new_id, "l1");
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 1);
    assert!(h.editor.ui.layers.selected_layers.contains(&new_id));
    assert!(!h.editor.ui.layers.selected_layers.contains("l1"));

    let del_pos = h
        .editor
        .ui
        .layers
        .delete_button_rect
        .expect("delete_button_rect")
        .center();
    h.click_at(del_pos);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("s1");
    assert!(slide.layer("l1").is_some(), "l1 must remain intact");
    assert!(
        slide.layer(&new_id).is_none(),
        "new layer should be deleted"
    );

    // Select {l1, l2}, then drag unselected l3 downward to reorder -> selected_layers becomes {l3}.
    let l1_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 rect")
        .center();
    let l2_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l2")
        .expect("l2 rect")
        .center();
    let l3_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l3")
        .expect("l3 rect")
        .center();
    h.click_at(l1_pos);
    h.idle_frame();
    h.click_at_with(l2_pos, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 2);

    h.drag_by(l3_pos, l1_pos - l3_pos, 4, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.selection.layer.as_deref(), Some("l3"));
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 1);
    assert!(h.editor.ui.layers.selected_layers.contains("l3"));
}

#[test]
fn m95_t5_narrow_layers_footer_controls_do_not_overlap() {
    let mut h = TestHarness::new_with_size(course_with_three_layers(), (880.0, 600.0));
    setup_layers_panel(&mut h);
    h.idle_frame();

    let panel_rect = h.editor.ui.layers.panel_rect.expect("panel_rect");
    assert!(
        (panel_rect.width() - crate::layers::LAYERS_PANEL_NARROW_WIDTH).abs() <= 2.0,
        "expected narrow panel width, got {}",
        panel_rect.width()
    );
    let add = h.editor.ui.layers.add_button_rect.expect("add_button_rect");
    let dup = h
        .editor
        .ui
        .layers
        .duplicate_button_rect
        .expect("duplicate_button_rect");
    let del = h
        .editor
        .ui
        .layers
        .delete_button_rect
        .expect("delete_button_rect");
    let settings = h
        .editor
        .ui
        .layers
        .settings_button_rect
        .expect("settings_button_rect");
    let dim = h.editor.ui.layers.dim_rect.expect("dim_rect");

    for (name, rect) in [
        ("add", add),
        ("duplicate", dup),
        ("delete", del),
        ("settings", settings),
        ("dim", dim),
    ] {
        assert!(
            panel_rect.expand(1.5).contains_rect(rect),
            "narrow footer '{name}' rect {rect:?} must stay inside {panel_rect:?}"
        );
    }
    assert!(
        add.max.x <= dup.min.x
            && dup.max.x <= del.min.x
            && del.max.x <= settings.min.x
            && settings.max.x <= dim.min.x,
        "narrow footer controls overlap: add={add:?} dup={dup:?} del={del:?} settings={settings:?} dim={dim:?}"
    );
}

#[test]
fn m95_t5_focused_copy_syncs_before_reading_selected_layers() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    let l1_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 rect")
        .center();
    let l2_pos = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l2")
        .expect("l2 rect")
        .center();
    h.click_at(l1_pos);
    h.idle_frame();
    h.click_at_with(l2_pos, Modifiers::COMMAND);
    h.idle_frame();
    assert!(h.editor.ui.layers.panel_focused);
    assert_eq!(h.editor.ui.layers.selected_layers.len(), 2);

    // Clear selection.layer without an intermediate frame so handle_focused_keys
    // sees the change before Editor::show reaches the end-of-frame sync().
    h.editor.selection.layer = None;
    h.copy();
    h.idle_frame();
    assert!(
        h.editor.ui.layers.copied_layers.is_empty(),
        "copy must not copy stale selected_layers after selection.layer became None"
    );
}

#[test]
fn m95_t5_multi_layer_settings_closes_when_any_target_layer_is_missing() {
    let mut h = TestHarness::new(course_with_three_layers());
    setup_layers_panel(&mut h);

    open_multi_layer_settings(&mut h.editor, "s1", &["l1".to_owned(), "l2".to_owned()]);
    assert!(h.editor.ui.layer_settings.is_open());

    // Simulate a partially missing target list at the current revision.
    if let Some(target) = h.editor.ui.layer_settings.open.as_mut() {
        target.layers = vec!["l1".to_owned(), "missing".to_owned()];
    }
    h.idle_frame();
    assert!(
        !h.editor.ui.layer_settings.is_open(),
        "multi-layer settings dialog must close when any target layer is missing"
    );
}
