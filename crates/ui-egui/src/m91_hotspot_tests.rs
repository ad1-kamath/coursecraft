//! Editor tests for standalone Hotspot objects (M91 T1).

use crate::test_harness::TestHarness;
use crate::{PlacementTool, PropertiesTab, canvas_fit_rect, canvas_rect};
use coursecraft_course::{Course, HotspotObjectShape, ObjectKind};
use coursecraft_render::SlideTransform;
use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};

fn blank_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hotspot-ui",
        "title": "Hotspot UI",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": []
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn transform(h: &TestHarness) -> SlideTransform {
    SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("transform")
}

fn find_widget_on_row(h: &mut TestHarness, row_label: &str, role: egui::accesskit::Role) -> Pos2 {
    let label_y = h
        .scroll_right_panel_to(row_label)
        .or_else(|| h.find_text(row_label))
        .unwrap_or_else(|| panic!("row label '{row_label}' not found"))
        .y;
    h.last_widgets
        .iter()
        .find(|w| w.role == role && (w.bounds.center().y - label_y).abs() < 14.0)
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("widget {role:?} on row '{row_label}' not found"))
}

fn count_diagonal_hatch_segments(shapes: &[egui::epaint::ClippedShape], bounds: Rect) -> usize {
    fn walk(shape: &egui::epaint::Shape, bounds: Rect, hatch_color: Color32, count: &mut usize) {
        match shape {
            egui::epaint::Shape::LineSegment {
                points: [a, b],
                stroke,
            } => {
                if stroke.color == hatch_color
                    && bounds.contains(*a)
                    && bounds.contains(*b)
                    && (a.x - b.x).abs() > 1.0
                    && (a.y - b.y).abs() > 1.0
                {
                    *count += 1;
                }
            }
            egui::epaint::Shape::Vec(items) => {
                for item in items {
                    walk(item, bounds, hatch_color, count);
                }
            }
            _ => {}
        }
    }

    let hatch_color = Color32::from_rgba_unmultiplied(0x0D, 0x94, 0x88, 96);
    let expanded = bounds.expand(2.0);
    let mut count = 0;
    for clipped in shapes {
        walk(&clipped.shape, expanded, hatch_color, &mut count);
    }
    count
}

#[test]
fn m91_t1_insert_hotspot_rect_oval_and_freeform_via_canvas() {
    let mut h = TestHarness::new(blank_course());
    h.editor.ui.snap_to_guides = false;
    h.editor.selection = crate::Selection::new("sl1");
    h.idle_frame();
    let t = transform(&h);

    // 1. Rectangle hotspot via drag.
    h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(HotspotObjectShape::Rect));
    let rect_start = t.to_screen_pos(pos2(100.0, 100.0));
    let rect_end = t.to_screen_pos(pos2(260.0, 200.0));
    h.drag_by(rect_start, rect_end - rect_start, 4, Modifiers::NONE);
    h.idle_frame();

    // 2. Oval hotspot via drag.
    h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(HotspotObjectShape::Oval));
    let oval_start = t.to_screen_pos(pos2(340.0, 120.0));
    let oval_end = t.to_screen_pos(pos2(500.0, 240.0));
    h.drag_by(oval_start, oval_end - oval_start, 4, Modifiers::NONE);
    h.idle_frame();

    // 3. Freeform hotspot via multi-click + Enter.
    h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(HotspotObjectShape::Freeform));
    h.click_at(t.to_screen_pos(pos2(600.0, 150.0)));
    h.click_at(t.to_screen_pos(pos2(750.0, 150.0)));
    h.click_at(t.to_screen_pos(pos2(700.0, 300.0)));
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert_eq!(slide.objects.len(), 3, "expected 3 hotspot objects");

    assert!(matches!(
        slide.objects[0].kind,
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Rect,
            ..
        }
    ));
    assert!(slide.objects[0].frame.w > 20.0 && slide.objects[0].frame.h > 20.0);

    assert!(matches!(
        slide.objects[1].kind,
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Oval,
            ..
        }
    ));
    assert!(slide.objects[1].frame.w > 20.0 && slide.objects[1].frame.h > 20.0);

    match &slide.objects[2].kind {
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Freeform,
            points,
            ..
        } => {
            assert!(points.len() >= 3, "freeform needs at least 3 points");
        }
        other => panic!("expected freeform hotspot, got {other:?}"),
    }
    assert!(slide.objects[2].frame.w > 20.0 && slide.objects[2].frame.h > 20.0);
}

#[test]
fn m91_t1_format_inspector_edits_hotspot_shape_and_accessible_name() {
    let mut h = TestHarness::new(blank_course());
    h.editor.selection = crate::Selection::new("sl1");
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": "sl1",
                "name": "Hotspot 1",
                "kind": { "type": "hotspot", "shape": "rect" },
                "frame": { "x": 100, "y": 100, "w": 160, "h": 100 },
            }),
        )
        .expect("add hotspot");
    let id = res["id"].as_str().expect("id").to_owned();
    h.editor.select_object_group(&id);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();

    // Change shape via Format inspector combo.
    h.pick_combo("Rectangle", "Oval");
    h.idle_frame();
    let obj = &h.editor.session.course.slide("sl1").expect("slide").objects[0];
    assert!(matches!(
        obj.kind,
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Oval,
            ..
        }
    ));

    // Edit accessible name via the Format inspector TextEdit and commit with Enter.
    let label_pos = find_widget_on_row(&mut h, "Accessible name", egui::accesskit::Role::TextInput);
    h.type_field_then_enter(label_pos, "Target region");
    let obj = &h.editor.session.course.slide("sl1").expect("slide").objects[0];
    match &obj.kind {
        ObjectKind::Hotspot { label, .. } => assert_eq!(label, "Target region"),
        other => panic!("expected hotspot, got {other:?}"),
    }

    // Undo restores the previous accessible name.
    h.editor.session.undo().expect("undo");
    let obj = &h.editor.session.course.slide("sl1").expect("slide").objects[0];
    match &obj.kind {
        ObjectKind::Hotspot { label, .. } => assert_eq!(label, ""),
        other => panic!("expected hotspot, got {other:?}"),
    }
}

#[test]
fn m91_t1_freeform_hotspot_hover_backspace_close_and_cancel() {
    let mut h = TestHarness::new(blank_course());
    h.editor.ui.snap_to_guides = false;
    h.editor.selection = crate::Selection::new("sl1");
    h.idle_frame();
    let t = transform(&h);

    let v1 = t.to_screen_pos(pos2(200.0, 150.0));
    let v1_near = t.to_screen_pos(pos2(202.0, 151.0));
    let mid = t.to_screen_pos(pos2(320.0, 210.0));
    let v2 = t.to_screen_pos(pos2(420.0, 160.0));
    let v3 = t.to_screen_pos(pos2(310.0, 340.0));
    let after_backspace_hover = t.to_screen_pos(pos2(480.0, 280.0));

    // Arm Freeform hotspot, click vertex 1, and hover across the slide.
    h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(HotspotObjectShape::Freeform));
    h.click_at(v1);
    h.hover_at(mid);
    assert_eq!(
        h.editor.ui.draw.as_ref().map(|s| s.points.len()),
        Some(1),
        "hovering between clicks must not append vertices"
    );

    // Click vertex 2, then click near vertex 1 with only 2 vertices: must not close or append.
    h.click_at(v2);
    assert_eq!(h.editor.ui.draw.as_ref().map(|s| s.points.len()), Some(2));
    h.click_at(v1_near);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .objects
            .is_empty(),
        "clicking near start with < 3 vertices must not commit a degenerate polygon"
    );
    assert_eq!(h.editor.ui.draw.as_ref().map(|s| s.points.len()), Some(2));

    // Click vertex 3, press Backspace, then idle and hover: vertex must stay removed.
    h.click_at(v3);
    assert_eq!(h.editor.ui.draw.as_ref().map(|s| s.points.len()), Some(3));
    h.press(Key::Backspace, Modifiers::NONE);
    h.idle_frame();
    h.hover_at(after_backspace_hover);
    assert_eq!(
        h.editor.ui.draw.as_ref().map(|s| s.points.len()),
        Some(2),
        "Backspace must keep the removed vertex gone across idle and hover frames"
    );

    // Re-click vertex 3 and click near vertex 1 to close with exactly 3 vertices.
    h.click_at(v3);
    h.click_at(v1_near);
    h.idle_frame();

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert_eq!(
        slide.objects.len(),
        1,
        "closing 3-vertex freeform commits 1 hotspot"
    );
    match &slide.objects[0].kind {
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Freeform,
            points,
            ..
        } => {
            assert_eq!(
                points.len(),
                3,
                "closing near vertex 1 must not append a duplicate closing vertex"
            );
        }
        other => panic!("expected freeform hotspot, got {other:?}"),
    }

    // Arm Freeform, click 2 vertices, press Escape: clears tool and session without adding.
    h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(HotspotObjectShape::Freeform));
    h.click_at(v1);
    h.click_at(v2);
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.ui.placement_tool, None);
    assert!(h.editor.ui.draw.is_none());
    assert_eq!(
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .objects
            .len(),
        1
    );
}

#[test]
fn m91_t1_hotspot_drag_preview_paints_hatched_rect_and_oval() {
    let mut h = TestHarness::new(blank_course());
    h.editor.ui.snap_to_guides = false;
    h.editor.selection = crate::Selection::new("sl1");
    h.idle_frame();
    let t = transform(&h);

    for shape in [HotspotObjectShape::Rect, HotspotObjectShape::Oval] {
        let start = t.to_screen_pos(pos2(120.0, 100.0));
        let end = t.to_screen_pos(pos2(360.0, 260.0));
        let preview_bounds = Rect::from_two_pos(start, end);

        h.editor.ui.placement_tool = Some(PlacementTool::Hotspot(shape));
        h.frame(vec![Event::PointerMoved(start)]);
        h.frame(vec![Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        let shapes = h.frame_shapes(vec![Event::PointerMoved(end)]);
        assert!(
            h.editor.ui.placement_drag.is_some(),
            "placement drag should be active for {shape:?}"
        );
        let hatch_count = count_diagonal_hatch_segments(&shapes, preview_bounds);
        assert!(
            hatch_count >= 5,
            "expected diagonal hatch segments inside {shape:?} preview bounds, got {hatch_count}"
        );

        h.frame(vec![Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        h.idle_frame();
    }
}

#[test]
fn m91_t1_hotspot_in_timeline_layers_focus_order_find_and_clipboard() {
    let mut h = TestHarness::new(blank_course());
    h.editor.selection = crate::Selection::new("sl1");

    // Add base hotspot with accessible name.
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": "sl1",
                "name": "Hotspot 1",
                "kind": {
                    "type": "hotspot",
                    "shape": "rect",
                    "label": "Click target"
                },
                "frame": { "x": 100, "y": 100, "w": 160, "h": 100 },
            }),
        )
        .expect("add hotspot");
    let id1 = res["id"].as_str().expect("id").to_owned();

    // Add a layer and a hotspot on that layer.
    let layer_res = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "sl1", "name": "Layer 1" }),
        )
        .expect("add layer");
    let layer_id = layer_res["id"].as_str().expect("layer id").to_owned();
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": "sl1",
                "layer": layer_id,
                "name": "Layer Hotspot",
                "kind": { "type": "hotspot", "shape": "oval", "label": "Layer target" },
                "frame": { "x": 300, "y": 100, "w": 120, "h": 80 },
            }),
        )
        .expect("add layer hotspot");

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let obj1 = &slide.objects[0];

    // Timeline icon & preview text.
    assert_eq!(
        crate::timeline_bars::kind_icon(&obj1.kind),
        coursecraft_render::Icon::Target
    );
    assert_eq!(
        crate::timeline_bars::bar_preview_text(&obj1.kind),
        Some("Click target".to_owned())
    );

    // Layer object is present.
    assert_eq!(slide.layers[0].objects.len(), 1);
    assert!(matches!(
        slide.layers[0].objects[0].kind,
        ObjectKind::Hotspot { .. }
    ));

    // Focus order window lists the hotspot.
    let mut fo = crate::focus_order::FocusOrderState::default();
    fo.open_for(slide);
    assert!(
        fo.items.iter().any(|item| item.id == id1),
        "focus order should list the hotspot"
    );

    // Find finds the hotspot by its accessible name.
    let found = h
        .editor
        .run(
            "course.find",
            serde_json::json!({ "query": "Click target" }),
        )
        .expect("course.find");
    let hits = found["hits"].as_array().expect("hits array");
    assert!(
        hits.iter()
            .any(|m| m["object"].as_str() == Some(id1.as_str())),
        "course.find should find the hotspot: {hits:?}"
    );

    // Copy/paste, duplicate, and group work on hotspots.
    h.editor.selection.layer = None;
    h.editor.ui.last_active_area = crate::ActiveArea::Canvas;
    h.editor.select_object_group(&id1);
    crate::clipboard::copy(&mut h.editor);
    crate::clipboard::paste_private(&mut h.editor);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .objects
            .len(),
        2
    );

    h.editor.duplicate_selection();
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert_eq!(slide.objects.len(), 3);

    let all_ids: Vec<String> = slide.objects.iter().map(|o| o.id.clone()).collect();
    h.editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "sl1", "objects": all_ids }),
        )
        .expect("object.group");
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(slide.objects.iter().all(|o| o.group.is_some()));
}
