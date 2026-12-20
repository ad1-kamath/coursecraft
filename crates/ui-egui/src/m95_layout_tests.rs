//! M95 s10: Viewport reachability tests at 1280x720, 1366x768, and 1536x864.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Modifiers, Pos2, Rect, vec2};

const TARGET_SIZES: [(f32, f32); 3] = [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)];

fn assert_reachable(rect: Rect, bounds: Rect, label: &str, ctx: &str) {
    assert!(
        rect.width() > 0.0 && rect.height() > 0.0,
        "{label} has zero size {rect:?} ({ctx})"
    );
    assert!(
        bounds.contains_rect(rect),
        "{label} ({rect:?}) overflows bounds ({bounds:?}) ({ctx})"
    );
}

fn find_text_in_panel_clipped(
    h: &mut TestHarness,
    label: &str,
    panel_rect: Rect,
    ctx: &str,
) -> (Pos2, Rect) {
    h.find_texts_clipped(label)
        .into_iter()
        .find(|(pos, _)| panel_rect.contains(*pos))
        .unwrap_or_else(|| panic!("expected {label:?} inside panel {panel_rect:?} ({ctx})"))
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
                        "action": { "action": "change_state", "object": "b", "state": "hidden" }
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
    for docked in [true, false] {
        let layout_label = if docked { "docked+ribbon" } else { "fixed" };
        for size in TARGET_SIZES {
            let ctx = format!("{}x{} {layout_label}", size.0, size.1);
            let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
            let mut h = TestHarness::new_with_size(triggers_course(), size);
            if docked {
                h.editor
                    .set_layout_prefs(&crate::dock::LayoutPrefs::default());
                crate::dock::reveal(&mut h.editor, crate::dock::Panel::Triggers);
            } else {
                h.editor.ui.bottom_tab = BottomTab::Triggers;
                h.editor.ui.dock.collapsed.bottom = false;
            }
            h.editor.selection.slide = "s1".into();
            h.editor.selection.layer = None;
            h.editor.selection.object = None;
            h.idle_frame();
            h.idle_frame();

            let panel_rect = if docked {
                h.editor
                    .ui
                    .dock
                    .rect(crate::dock::Panel::Triggers)
                    .expect("docked Triggers panel rect")
            } else {
                h.editor
                    .ui
                    .timeline
                    .panel_rect
                    .expect("fixed bottom panel rect")
            };
            assert_reachable(panel_rect, viewport, "Triggers panel", &ctx);
            let panel_bounds = viewport.intersect(panel_rect);

            let (filter_pos, filter_clip) =
                find_text_in_panel_clipped(&mut h, "Filter triggers…", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(filter_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(filter_clip),
                "Filter triggers",
                &ctx,
            );

            let (gbo_pos, gbo_clip) =
                find_text_in_panel_clipped(&mut h, "Group by object", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(gbo_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(gbo_clip),
                "Group by object",
                &ctx,
            );

            let (gbe_pos, gbe_clip) =
                find_text_in_panel_clipped(&mut h, "Group by event", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(gbe_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(gbe_clip),
                "Group by event",
                &ctx,
            );
            if docked {
                // The default right column is narrow: the header may wrap onto a second
                // row, but every control stays inside the panel and unclipped (asserted
                // above) and the wrap is at most one extra row.
                assert!(panel_rect.width() < 340.0, "default column width ({ctx})");
                for (label, pos) in [
                    ("Filter triggers", filter_pos),
                    ("Group by object", gbo_pos),
                    ("Group by event", gbe_pos),
                ] {
                    assert!(
                        panel_rect.contains(pos),
                        "{label} at {pos:?} inside the panel {panel_rect:?} ({ctx})"
                    );
                }
                let rows = [filter_pos.y, gbo_pos.y, gbe_pos.y];
                let top = rows.iter().copied().fold(f32::MAX, f32::min);
                let bottom = rows.iter().copied().fold(f32::MIN, f32::max);
                assert!(
                    bottom - top < 60.0,
                    "header wraps onto at most two rows ({ctx})"
                );
            } else {
                assert!(
                    (filter_pos.y - gbo_pos.y).abs() < 4.0
                        && (filter_pos.y - gbe_pos.y).abs() < 4.0,
                    "filter and grouping controls should stay on one row ({ctx})"
                );
            }

            let list_rect = h.editor.ui.triggers.list_rect.expect("triggers list rect");
            assert_reachable(list_rect, panel_bounds, "triggers list", &ctx);
            let list_bounds = viewport.intersect(list_rect);

            for idx in 0..2 {
                let row_rect = h
                    .editor
                    .ui
                    .triggers
                    .row_rects
                    .get(&idx)
                    .copied()
                    .expect("trigger row rect");
                // Half a point of slack: the list's scroll area rounds its top edge.
                assert_reachable(
                    row_rect,
                    list_bounds.expand(0.5),
                    &format!("trigger row {idx}"),
                    &ctx,
                );
            }

            assert!(
                !h.editor.ui.triggers.inline_token_rects.is_empty(),
                "inline token rects present ({ctx})"
            );
            for ((row, tok), rect) in &h.editor.ui.triggers.inline_token_rects {
                if *row < 2 {
                    assert_reachable(
                        *rect,
                        list_bounds,
                        &format!("inline token ({row}, {tok})"),
                        &ctx,
                    );
                }
            }

            // Row 2 fits directly on taller/fixed layouts, or scrolls cleanly into view inside
            // the Triggers list ScrollArea at 1280x720 docked+ribbon.
            let row2_rect = h.editor.ui.triggers.row_rects[&2];
            if list_bounds.contains_rect(row2_rect) {
                assert_reachable(row2_rect, list_bounds, "trigger row 2", &ctx);
                for ((row, tok), rect) in &h.editor.ui.triggers.inline_token_rects {
                    if *row == 2 {
                        assert_reachable(
                            *rect,
                            list_bounds,
                            &format!("inline token ({row}, {tok})"),
                            &ctx,
                        );
                    }
                }
            } else {
                assert!(
                    docked,
                    "trigger row 2 ({row2_rect:?}) should fit without scrolling ({ctx})"
                );
                h.scroll_over(list_rect.center(), -80.0);
                h.idle_frame();
                let scrolled_row2 = h.editor.ui.triggers.row_rects[&2];
                assert_reachable(
                    scrolled_row2,
                    list_bounds,
                    "trigger row 2 (after scroll)",
                    &ctx,
                );
                for ((row, tok), rect) in &h.editor.ui.triggers.inline_token_rects {
                    if *row == 2 {
                        assert_reachable(
                            *rect,
                            list_bounds,
                            &format!("inline token ({row}, {tok}) (after scroll)"),
                            &ctx,
                        );
                    }
                }
                h.scroll_over(list_rect.center(), 80.0);
                h.idle_frame();
            }

            // Select two rows and verify selection count + bulk Copy / Delete buttons are reachable
            // inside the Triggers panel without clipping.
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

            let (count_pos, count_clip) =
                find_text_in_panel_clipped(&mut h, "2 triggers selected", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(count_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(count_clip),
                "2 triggers selected label",
                &ctx,
            );

            let (copy_pos, copy_clip) =
                find_text_in_panel_clipped(&mut h, "Copy", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(copy_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(copy_clip),
                "bulk Copy button",
                &ctx,
            );

            let (delete_pos, delete_clip) =
                find_text_in_panel_clipped(&mut h, "Delete", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(delete_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(delete_clip),
                "bulk Delete button",
                &ctx,
            );

            // Clicking the visible bulk Copy button actually copies the two selected triggers.
            h.click_at(copy_pos);
            h.idle_frame();
            assert_eq!(
                h.editor.ui.copied_triggers.len(),
                2,
                "bulk Copy button should copy 2 selected triggers ({ctx})"
            );
        }
    }
}

#[test]
fn m95_layout_layers_panel_and_multi_settings_reachable_at_all_target_sizes() {
    for docked in [true, false] {
        let layout_label = if docked { "docked+ribbon" } else { "fixed" };
        for size in TARGET_SIZES {
            let ctx = format!("{}x{} {layout_label}", size.0, size.1);
            let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
            let mut h = TestHarness::new_with_size(layers_course(), size);
            if docked {
                h.editor
                    .set_layout_prefs(&crate::dock::LayoutPrefs::default());
                crate::dock::reveal(&mut h.editor, crate::dock::Panel::Layers);
            } else {
                h.editor.ui.bottom_tab = BottomTab::Timeline;
                h.editor.ui.dock.collapsed.bottom = false;
            }
            h.editor.selection.slide = "s1".into();
            h.idle_frame();
            h.idle_frame();

            let layers_panel = h.editor.ui.layers.panel_rect.expect("layers panel rect");
            assert_reachable(layers_panel, viewport, "Slide Layers panel", &ctx);
            let panel_bounds = viewport.intersect(layers_panel);

            for id in ["l1", "l2", "l3"] {
                let rect = h
                    .editor
                    .ui
                    .layers
                    .layer_row_rects
                    .get(id)
                    .copied()
                    .expect("layer row rect");
                assert_reachable(rect, panel_bounds, &format!("layer row {id}"), &ctx);
            }

            let base_rect = h
                .editor
                .ui
                .layers
                .base_row_rect
                .expect("base layer row rect");
            assert_reachable(base_rect, panel_bounds, "base layer row", &ctx);

            for (label, opt_rect) in [
                ("add layer", h.editor.ui.layers.add_button_rect),
                ("duplicate layer", h.editor.ui.layers.duplicate_button_rect),
                ("delete layer", h.editor.ui.layers.delete_button_rect),
                ("layer settings", h.editor.ui.layers.settings_button_rect),
                ("dim checkbox", h.editor.ui.layers.dim_rect),
            ] {
                let rect = opt_rect.expect("footer control rect");
                assert_reachable(rect, panel_bounds, label, &ctx);
            }

            let settings_rect = h
                .editor
                .ui
                .layers
                .settings_button_rect
                .expect("settings button rect");
            let dim_rect = h.editor.ui.layers.dim_rect.expect("dim checkbox rect");
            assert!(
                settings_rect.max.x <= dim_rect.min.x,
                "settings button ({settings_rect:?}) overlaps Dim checkbox ({dim_rect:?}) ({ctx})"
            );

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
            h.idle_frame();

            assert!(
                h.editor.ui.layer_settings.open.is_some(),
                "multi-layer settings dialog open ({ctx})"
            );

            let report = h.layout_report(2);
            assert!(
                report.findings.is_empty(),
                "Layer settings layout issues ({ctx}): {:?}",
                report.findings
            );

            let ls = &h.editor.ui.layer_settings;
            let show_as = ls.show_as_rect.expect("Show as rect");
            let window = report
                .windows
                .iter()
                .map(|(_, rect)| *rect)
                .find(|rect| rect.contains(show_as.center()))
                .expect("Layer settings window rect");
            assert_reachable(window, viewport, "Layer settings window", &ctx);
            let dialog_bounds = viewport.intersect(window);

            for (label, opt_rect) in [
                ("Layer settings Name", ls.name_rect),
                ("Layer settings Duration", ls.duration_rect),
                ("Layer settings Show as", ls.show_as_rect),
                ("hide_other checkbox", ls.hide_other_rect),
                ("pause_base checkbox", ls.pause_base_rect),
                ("prevent_clicks checkbox", ls.prevent_clicks_rect),
                ("hide_base checkbox", ls.hide_base_rect),
                ("hide_when_ends checkbox", ls.hide_when_ends_rect),
                ("Layer settings Allow seeking", ls.allow_seek_rect),
                ("Layer settings OK", ls.ok_rect),
                ("Layer settings Cancel", ls.cancel_rect),
            ] {
                let rect = opt_rect.expect("layer settings control rect");
                assert_reachable(rect, dialog_bounds, label, &ctx);
            }

            let revisit = ls
                .revisit_rect
                .expect("Layer settings When revisiting rect");
            if dialog_bounds.contains_rect(revisit) {
                assert_reachable(
                    revisit,
                    dialog_bounds,
                    "Layer settings When revisiting",
                    &ctx,
                );
            } else {
                // At 1280x720 with the ribbon open, Dialog::body scrolls the last row into view
                // while keeping OK/Cancel pinned in the fixed footer.
                assert!(
                    docked && size.1 <= 720.0,
                    "Layer settings When revisiting ({revisit:?}) should fit without scrolling ({ctx})"
                );
                h.scroll_over(window.center(), -200.0);
                h.idle_frame();
                let scrolled_revisit = h
                    .editor
                    .ui
                    .layer_settings
                    .revisit_rect
                    .expect("scrolled When revisiting rect");
                assert_reachable(
                    scrolled_revisit,
                    dialog_bounds,
                    "Layer settings When revisiting (after scroll)",
                    &ctx,
                );
                let ok_after = h.editor.ui.layer_settings.ok_rect.expect("OK rect");
                let cancel_after = h.editor.ui.layer_settings.cancel_rect.expect("Cancel rect");
                assert_reachable(
                    ok_after,
                    dialog_bounds,
                    "Layer settings OK (after scroll)",
                    &ctx,
                );
                assert_reachable(
                    cancel_after,
                    dialog_bounds,
                    "Layer settings Cancel (after scroll)",
                    &ctx,
                );
            }
        }
    }
}

#[test]
fn m95_layout_timeline_base_hide_toggles_reachable_at_all_target_sizes() {
    for docked in [true, false] {
        let layout_label = if docked { "docked+ribbon" } else { "fixed" };
        for size in TARGET_SIZES {
            let ctx = format!("{}x{} {layout_label}", size.0, size.1);
            let viewport = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
            let mut h = TestHarness::new_with_size(layers_course(), size);
            if docked {
                h.editor
                    .set_layout_prefs(&crate::dock::LayoutPrefs::default());
                crate::dock::reveal(&mut h.editor, crate::dock::Panel::Timeline);
            } else {
                h.editor.ui.bottom_tab = BottomTab::Timeline;
                h.editor.ui.dock.collapsed.bottom = false;
            }
            h.editor.selection.slide = "s1".into();
            h.editor.selection.layer = Some("l1".into());
            h.idle_frame();
            h.idle_frame();

            let panel_rect = h
                .editor
                .ui
                .timeline
                .panel_rect
                .expect("timeline panel rect");
            assert_reachable(panel_rect, viewport, "timeline panel", &ctx);
            let panel_bounds = viewport.intersect(panel_rect);

            let (sec_pos, sec_clip) =
                find_text_in_panel_clipped(&mut h, "Base layer objects", panel_rect, &ctx);
            assert_reachable(
                Rect::from_center_size(sec_pos, vec2(20.0, 12.0)),
                panel_bounds.intersect(sec_clip),
                "Base layer objects section",
                &ctx,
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
                    panel_bounds,
                    &format!("base hide toggle {id}"),
                    &ctx,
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
}
