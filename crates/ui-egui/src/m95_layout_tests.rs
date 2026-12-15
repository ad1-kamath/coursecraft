//! M95 s10: Viewport reachability tests at 1280x720, 1366x768, and 1536x864.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Modifiers, Pos2, Rect, vec2};

const TARGET_SIZES: [(f32, f32); 3] = [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)];

fn assert_reachable(rect: Rect, viewport: Rect, label: &str, size: (f32, f32)) {
    assert!(
        rect.width() > 0.0 && rect.height() > 0.0,
        "{label} has zero size {rect:?} at {}x{}",
        size.0,
        size.1
    );
    assert!(
        viewport.contains_rect(rect),
        "{label} ({rect:?}) overflows viewport ({viewport:?}) at {}x{}",
        size.0,
        size.1
    );
}

fn triggers_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-layout-triggers",
        "title": "M95 Layout Triggers",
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
                        "id": "a",
                        "name": "Alpha",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#2563EB",
                            "text": { "text": "Alpha" }
                        },
                        "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                    },
                    {
                        "id": "b",
                        "name": "Beta",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#2563EB",
                            "text": { "text": "Beta" }
                        },
                        "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "a" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "click", "object": "b" },
                        "action": { "action": "resume_timeline" }
                    },
                    {
                        "when": { "event": "hover_start", "object": "a" },
                        "action": { "action": "change_state", "object": "b", "state": "Hidden" }
                    }
                ]
            }]
        }]
    }))
    .expect("valid course")
}

fn layers_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-layout-layers",
        "title": "M95 Layout Layers",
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
                        "frame": { "x": 80.0, "y": 100.0, "w": 240.0, "h": 80.0 },
                        "kind": { "type": "text", "text": "Base One" }
                    },
                    {
                        "id": "b2",
                        "name": "Base Two",
                        "frame": { "x": 80.0, "y": 240.0, "w": 240.0, "h": 80.0 },
                        "kind": { "type": "text", "text": "Base Two" }
                    }
                ],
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

#[test]
fn m95_layout_triggers_panel_reachable_at_all_target_sizes() {
    for size in TARGET_SIZES {
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let mut h = TestHarness::new_with_size(triggers_course(), size);
        h.editor.selection.slide = "s1".into();
        h.editor.selection.layer = None;
        h.editor.selection.object = None;
        h.editor.ui.bottom_tab = BottomTab::Triggers;
        h.editor.ui.dock.collapsed.bottom = false;
        h.idle_frame();
        h.idle_frame();

        let (filter_pos, filter_clip) = h
            .find_text_clipped("Filter triggers…")
            .expect("filter box visible");
        assert_reachable(
            Rect::from_center_size(filter_pos, vec2(20.0, 12.0)),
            viewport.intersect(filter_clip),
            "Filter triggers",
            size,
        );

        let (gbo_pos, gbo_clip) = h
            .find_text_clipped("Group by object")
            .expect("Group by object visible");
        assert_reachable(
            Rect::from_center_size(gbo_pos, vec2(20.0, 12.0)),
            viewport.intersect(gbo_clip),
            "Group by object",
            size,
        );

        let (gbe_pos, gbe_clip) = h
            .find_text_clipped("Group by event")
            .expect("Group by event visible");
        assert_reachable(
            Rect::from_center_size(gbe_pos, vec2(20.0, 12.0)),
            viewport.intersect(gbe_clip),
            "Group by event",
            size,
        );

        for idx in 0..3 {
            let row_rect = h
                .editor
                .ui
                .triggers
                .row_rects
                .get(&idx)
                .copied()
                .expect("trigger row rect");
            assert_reachable(row_rect, viewport, &format!("trigger row {idx}"), size);
        }

        assert!(
            !h.editor.ui.triggers.inline_token_rects.is_empty(),
            "inline token rects present at {}x{}",
            size.0,
            size.1
        );
        for ((row, tok), rect) in &h.editor.ui.triggers.inline_token_rects {
            assert_reachable(
                *rect,
                viewport,
                &format!("inline token ({row}, {tok})"),
                size,
            );
        }

        // Select two rows and verify bulk Copy / Delete buttons are reachable.
        let r0 = h.editor.ui.triggers.row_rects[&0];
        let r1 = h.editor.ui.triggers.row_rects[&1];
        h.click_at(Pos2::new(r0.min.x + 20.0, r0.center().y));
        h.idle_frame();
        h.click_at_with(
            Pos2::new(r1.min.x + 20.0, r1.center().y),
            Modifiers::COMMAND,
        );
        h.idle_frame();

        assert_eq!(h.editor.ui.triggers.selected_rows.len(), 2);
        let list_rect = h.editor.ui.triggers.list_rect.expect("triggers list rect");
        let header_area = Rect::from_min_max(
            Pos2::new(list_rect.min.x, list_rect.min.y - 40.0),
            Pos2::new(list_rect.max.x, list_rect.min.y + 4.0),
        );
        let copy_pos = h
            .find_text_in("Copy", header_area)
            .expect("bulk Copy button in triggers header");
        assert_reachable(
            Rect::from_center_size(copy_pos, vec2(20.0, 12.0)),
            viewport,
            "bulk Copy button",
            size,
        );
        let delete_pos = h
            .find_text_in("Delete", header_area)
            .expect("bulk Delete button in triggers header");
        assert_reachable(
            Rect::from_center_size(delete_pos, vec2(20.0, 12.0)),
            viewport,
            "bulk Delete button",
            size,
        );
    }
}

#[test]
fn m95_layout_layers_panel_and_multi_settings_reachable_at_all_target_sizes() {
    for size in TARGET_SIZES {
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let mut h = TestHarness::new_with_size(layers_course(), size);
        h.editor.selection.slide = "s1".into();
        h.editor.ui.bottom_tab = BottomTab::Timeline;
        h.editor.ui.dock.collapsed.bottom = false;
        h.idle_frame();
        h.idle_frame();

        for id in ["l1", "l2", "l3"] {
            let rect = h
                .editor
                .ui
                .layers
                .layer_row_rects
                .get(id)
                .copied()
                .expect("layer row rect");
            assert_reachable(rect, viewport, &format!("layer row {id}"), size);
        }

        let base_rect = h
            .editor
            .ui
            .layers
            .base_row_rect
            .expect("base layer row rect");
        assert_reachable(base_rect, viewport, "base layer row", size);

        for (label, opt_rect) in [
            ("add layer", h.editor.ui.layers.add_button_rect),
            ("duplicate layer", h.editor.ui.layers.duplicate_button_rect),
            ("delete layer", h.editor.ui.layers.delete_button_rect),
            ("layer settings", h.editor.ui.layers.settings_button_rect),
        ] {
            let rect = opt_rect.expect("footer button rect");
            assert_reachable(rect, viewport, label, size);
        }

        // Select 2 layers and open multi-layer Layer settings.
        let l1_pos = h.editor.ui.layers.layer_row_rects["l1"].center();
        let l2_pos = h.editor.ui.layers.layer_row_rects["l2"].center();
        h.click_at(l1_pos);
        h.idle_frame();
        h.click_at_with(l2_pos, Modifiers::COMMAND);
        h.idle_frame();
        assert_eq!(h.editor.ui.layers.selected_layers.len(), 2);

        let settings_pos = h
            .editor
            .ui
            .layers
            .settings_button_rect
            .expect("settings button")
            .center();
        h.click_at(settings_pos);
        h.idle_frame();
        h.idle_frame();

        assert!(
            h.editor.ui.layer_settings.open.is_some(),
            "multi-layer settings dialog open at {}x{}",
            size.0,
            size.1
        );

        let ls = &h.editor.ui.layer_settings;
        for (label, opt_rect) in [
            ("Layer settings OK", ls.ok_rect),
            ("Layer settings Cancel", ls.cancel_rect),
            ("hide_other checkbox", ls.hide_other_rect),
            ("pause_base checkbox", ls.pause_base_rect),
            ("prevent_clicks checkbox", ls.prevent_clicks_rect),
            ("hide_base checkbox", ls.hide_base_rect),
            ("hide_when_ends checkbox", ls.hide_when_ends_rect),
        ] {
            let rect = opt_rect.expect("layer settings control rect");
            assert_reachable(rect, viewport, label, size);
        }
    }
}

#[test]
fn m95_layout_timeline_base_hide_toggles_reachable_at_all_target_sizes() {
    for size in TARGET_SIZES {
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let mut h = TestHarness::new_with_size(layers_course(), size);
        h.editor.selection.slide = "s1".into();
        h.editor.selection.layer = Some("l1".into());
        h.editor.ui.bottom_tab = BottomTab::Timeline;
        h.editor.ui.dock.collapsed.bottom = false;
        h.idle_frame();
        h.idle_frame();

        let panel_rect = h
            .editor
            .ui
            .timeline
            .panel_rect
            .expect("timeline panel rect");
        assert_reachable(panel_rect, viewport, "timeline panel", size);

        let (sec_pos, sec_clip) = h
            .find_text_clipped("Base layer objects")
            .expect("Base layer objects section visible");
        assert_reachable(
            Rect::from_center_size(sec_pos, vec2(20.0, 12.0)),
            viewport.intersect(sec_clip).intersect(panel_rect),
            "Base layer objects section",
            size,
        );

        for id in ["b1", "b2"] {
            let toggle_rect = h
                .editor
                .ui
                .timeline
                .base_hide_toggle_rects
                .get(id)
                .copied()
                .expect("base hide toggle rect");
            assert_reachable(
                toggle_rect,
                viewport.intersect(panel_rect),
                &format!("base hide toggle {id}"),
                size,
            );
        }

        // Verify clicking b1 toggle works at this viewport size.
        let b1_toggle = h.editor.ui.timeline.base_hide_toggle_rects["b1"];
        h.click_at(b1_toggle.center());
        h.idle_frame();
        let hidden = &h
            .editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.layer("l1"))
            .expect("layer l1")
            .hidden_base_objects;
        assert_eq!(hidden, &vec!["b1".to_owned()]);
    }
}
