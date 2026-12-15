//! M95 T6: Timeline base-object hide toggles while editing a layer.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_render::{Hit, compose, compose_authoring_layers_with_override};

fn course_with_two_base_objects_and_layer() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t6-timeline-hide-base",
        "title": "M95 T6 Timeline Hide Base",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "b1",
                        "name": "Base One",
                        "frame": { "x": 80, "y": 100, "w": 240, "h": 80 },
                        "kind": { "type": "text", "text": "Base One" }
                    },
                    {
                        "id": "b2",
                        "name": "Base Two",
                        "frame": { "x": 80, "y": 240, "w": 240, "h": 80 },
                        "kind": { "type": "text", "text": "Base Two" }
                    }
                ],
                "layers": [
                    {
                        "id": "l1",
                        "name": "Layer 1",
                        "duration_ms": 5000,
                        "hide_other_layers": false,
                        "hide_base_objects": false,
                        "objects": []
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    }
                ]
            }]
        }]
    }))
    .expect("valid course")
}

fn setup_layer_timeline(h: &mut TestHarness) {
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.dock.collapsed.bottom = false;
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.layer = Some("l1".to_owned());
    h.idle_frame();
    h.idle_frame();
}

fn hidden_base_objects(h: &TestHarness) -> Vec<String> {
    h.editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.layer("l1"))
        .map(|l| l.hidden_base_objects.clone())
        .unwrap_or_default()
}

fn authoring_object_ids(h: &TestHarness) -> Vec<String> {
    let slide = h.editor.session.course.slide("s1").expect("slide s1");
    let items = compose_authoring_layers_with_override(
        &h.editor.session.course,
        slide,
        h.editor.selection.layer.as_deref(),
        &[],
        false,
        true,
        &Default::default(),
    );
    items
        .into_iter()
        .filter_map(|item| match item.hit {
            Hit::Object(id) => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn m95_t6_timeline_lists_base_objects_and_toggle_hides_on_canvas_with_one_undo() {
    let mut h = TestHarness::new(course_with_two_base_objects_and_layer());
    setup_layer_timeline(&mut h);

    let panel_rect = h
        .editor
        .ui
        .timeline
        .panel_rect
        .expect("timeline panel rect");
    assert!(
        h.find_text_in("Base layer objects", panel_rect).is_some(),
        "Timeline must show Base layer objects section when editing a layer"
    );

    let b1_toggle = *h
        .editor
        .ui
        .timeline
        .base_hide_toggle_rects
        .get("b1")
        .expect("b1 toggle rect");
    let _b2_toggle = *h
        .editor
        .ui
        .timeline
        .base_hide_toggle_rects
        .get("b2")
        .expect("b2 toggle rect");

    let canvas = h.central_panel_rect();
    assert!(h.find_text_in("Base One", canvas).is_some());
    assert!(h.find_text_in("Base Two", canvas).is_some());

    // Click b1's toggle -> hides b1, keeps b2 visible.
    h.click_at(b1_toggle.center());
    h.idle_frame();
    assert_eq!(hidden_base_objects(&h), vec!["b1".to_owned()]);
    let ids = authoring_object_ids(&h);
    assert!(!ids.iter().any(|id| id == "b1"), "b1 must be omitted");
    assert!(ids.iter().any(|id| id == "b2"), "b2 must remain visible");
    assert!(h.find_text_in("Base One", canvas).is_none());
    assert!(h.find_text_in("Base Two", canvas).is_some());

    // Click b1's toggle again -> clears hidden_base_objects.
    let b1_toggle = *h
        .editor
        .ui
        .timeline
        .base_hide_toggle_rects
        .get("b1")
        .expect("b1 toggle rect");
    h.click_at(b1_toggle.center());
    h.idle_frame();
    assert!(hidden_base_objects(&h).is_empty());
    assert!(h.find_text_in("Base One", canvas).is_some());

    // First undo restores ["b1"], second undo returns to empty.
    assert!(h.editor.session.undo().is_ok());
    h.idle_frame();
    assert_eq!(hidden_base_objects(&h), vec!["b1".to_owned()]);
    assert!(h.find_text_in("Base One", canvas).is_none());

    assert!(h.editor.session.undo().is_ok());
    h.idle_frame();
    assert!(hidden_base_objects(&h).is_empty());
    assert!(h.find_text_in("Base One", canvas).is_some());
}

#[test]
fn m95_t6_timeline_toggle_respects_hide_all_switch() {
    let mut h = TestHarness::new(course_with_two_base_objects_and_layer());
    setup_layer_timeline(&mut h);

    // Pre-hide b1 individually, then turn on hide_base_objects.
    assert!(
        h.editor
            .run(
                "layer.update",
                serde_json::json!({
                    "slide": "s1",
                    "layer": "l1",
                    "hidden_base_objects": ["b1"],
                    "hide_base_objects": true,
                }),
            )
            .is_some()
    );
    h.idle_frame();

    let canvas = h.central_panel_rect();
    assert!(h.find_text_in("Base One", canvas).is_none());
    assert!(h.find_text_in("Base Two", canvas).is_none());
    let ids = authoring_object_ids(&h);
    assert!(!ids.iter().any(|id| id == "b1"));
    assert!(!ids.iter().any(|id| id == "b2"));

    // Clicking disabled individual toggle must not mutate hidden_base_objects.
    let b1_toggle = *h
        .editor
        .ui
        .timeline
        .base_hide_toggle_rects
        .get("b1")
        .expect("b1 toggle rect");
    h.click_at(b1_toggle.center());
    h.idle_frame();
    assert_eq!(hidden_base_objects(&h), vec!["b1".to_owned()]);

    // Turning hide_base_objects back to false restores individual list behaviour.
    assert!(
        h.editor
            .run(
                "layer.update",
                serde_json::json!({
                    "slide": "s1",
                    "layer": "l1",
                    "hide_base_objects": false,
                }),
            )
            .is_some()
    );
    h.idle_frame();
    assert!(h.find_text_in("Base One", canvas).is_none());
    assert!(h.find_text_in("Base Two", canvas).is_some());
}

#[test]
fn m95_t6_editor_canvas_and_preview_agree_on_hidden_base_objects() {
    let mut h = TestHarness::new(course_with_two_base_objects_and_layer());
    setup_layer_timeline(&mut h);

    assert!(
        h.editor
            .run(
                "layer.update",
                serde_json::json!({
                    "slide": "s1",
                    "layer": "l1",
                    "hidden_base_objects": ["b1"],
                }),
            )
            .is_some()
    );
    h.idle_frame();

    // Editor canvas omits b1 and draws b2.
    let canvas_ids = authoring_object_ids(&h);
    assert!(!canvas_ids.iter().any(|id| id == "b1"));
    assert!(canvas_ids.iter().any(|id| id == "b2"));

    // Preview (with l1 shown via timeline_start trigger) also omits b1 and draws b2.
    h.editor.open_preview_at(Some("s1"));
    h.idle_frame();
    let preview = h.editor.preview.as_ref().expect("preview open");
    let mut player = Player::new(&preview.course).expect("player");
    let _ = player.handle(&Input::Start);
    let preview_items = compose(&player);
    let preview_ids: Vec<&str> = preview_items
        .iter()
        .filter_map(|item| match &item.hit {
            Hit::Object(id) => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert!(!preview_ids.contains(&"b1"), "preview must omit b1");
    assert!(preview_ids.contains(&"b2"), "preview must draw b2");
}
