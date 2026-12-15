//! M95 T5: Copy and paste layers between slides.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn course_with_two_slides_and_layer() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t5-copy-paste",
        "title": "M95 T5",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Button 1",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Button 1" }
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "l1",
                            "name": "Notes",
                            "duration_ms": 5000,
                            "objects": [],
                            "triggers": [
                                {
                                    "when": { "event": "click", "object": "btn1" },
                                    "action": { "action": "hide_layer" }
                                },
                                {
                                    "when": { "event": "timeline_starts", "layer": "l1" },
                                    "action": { "action": "change_state", "object": "btn1", "state": "Hover" }
                                }
                            ]
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    }))
    .expect("valid course")
}

#[test]
fn m95_t5_ui_copy_paste_layer_to_another_slide_flags_trigger_problems_and_status() {
    let mut h = TestHarness::new(course_with_two_slides_and_layer());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.dock.collapsed.bottom = false;
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    let row_center = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 row rect")
        .center();
    h.click_at(row_center);
    h.idle_frame();
    assert_eq!(h.editor.selection.layer.as_deref(), Some("l1"));
    assert!(h.editor.ui.layers.panel_focused);

    // Copy via focused keyboard event.
    h.copy();
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.copied_layers.len(), 1);

    // Switch to Slide 2 and focus the Slide Layers panel.
    h.editor.selection.slide = "s2".to_owned();
    h.editor.selection.layer = None;
    h.editor.selection.repair(&h.editor.session.course);
    h.idle_frame();
    let base_center = h
        .editor
        .ui
        .layers
        .base_row_rect
        .expect("base row rect")
        .center();
    h.click_at(base_center);
    h.idle_frame();
    assert!(h.editor.ui.layers.panel_focused);

    let undo_before = h.editor.session.undo_len();
    h.paste_text("");
    h.idle_frame();

    let s2 = h.editor.session.course.slide("s2").expect("s2");
    assert_eq!(s2.layers.len(), 1);
    let pasted_id = s2.layers[0].id.clone();
    assert_ne!(pasted_id, "l1");
    assert_eq!(
        h.editor.selection.layer.as_deref(),
        Some(pasted_id.as_str())
    );
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    assert_eq!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .map(|(msg, _)| msg.as_str()),
        Some("2 triggers point at objects not on this slide")
    );

    // Switch to Triggers tab on the pasted layer: Trigger Problems flags both triggers.
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    let has_issue_0 = h
        .editor
        .ui
        .trigger_issues_by_path
        .keys()
        .any(|k| k.ends_with("/layers/0/triggers/0"));
    let has_issue_1 = h
        .editor
        .ui
        .trigger_issues_by_path
        .keys()
        .any(|k| k.ends_with("/layers/0/triggers/1"));
    assert!(
        has_issue_0 && has_issue_1,
        "expected trigger issues on pasted layer, got: {:?}",
        h.editor
            .ui
            .trigger_issues_by_path
            .keys()
            .collect::<Vec<_>>()
    );

    // Single undo removes the pasted layer.
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s2")
            .expect("s2")
            .layers
            .is_empty()
    );
}

#[test]
fn m95_t5_ui_layer_copy_paste_blocked_while_layer_settings_open() {
    let mut h = TestHarness::new(course_with_two_slides_and_layer());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.dock.collapsed.bottom = false;
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    let row_center = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 row rect")
        .center();
    h.click_at(row_center);
    h.idle_frame();
    h.copy();
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.copied_layers.len(), 1);

    // Clicking the gear icon keeps panel_focused true while opening Layer Settings.
    let gear_center = h
        .editor
        .ui
        .layers
        .gear_rects
        .get("l1")
        .expect("l1 gear rect")
        .center();
    h.click_at(gear_center);
    h.idle_frame();
    assert!(h.editor.ui.layer_settings.is_open());
    assert!(h.editor.ui.layers.panel_focused);

    let layer_count_before = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .layers
        .len();
    h.paste_text("");
    h.idle_frame();
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("s1")
            .layers
            .len(),
        layer_count_before,
        "layer paste must not run while Layer Settings is open"
    );
}

#[test]
fn m95_t5_ui_panel_focus_clears_when_layers_panel_hidden() {
    let mut h = TestHarness::new(course_with_two_slides_and_layer());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.dock.collapsed.bottom = false;
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();

    let row_center = h
        .editor
        .ui
        .layers
        .layer_row_rects
        .get("l1")
        .expect("l1 row rect")
        .center();
    h.click_at(row_center);
    h.idle_frame();
    assert!(h.editor.ui.layers.panel_focused);

    h.copy();
    h.idle_frame();
    assert_eq!(h.editor.ui.layers.copied_layers.len(), 1);

    // Hiding the Slide Layers panel clears panel_focused.
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    assert!(
        !h.editor.ui.layers.panel_focused,
        "panel_focused must clear when Slide Layers is hidden"
    );

    // Returning to Timeline without clicking inside Slide Layers must not paste a layer.
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.idle_frame();
    assert!(!h.editor.ui.layers.panel_focused);
    let layer_count_before = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .layers
        .len();
    h.paste_text("");
    h.idle_frame();
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("s1")
            .layers
            .len(),
        layer_count_before,
        "paste must not hit Slide Layers after returning without focusing it"
    );
}
