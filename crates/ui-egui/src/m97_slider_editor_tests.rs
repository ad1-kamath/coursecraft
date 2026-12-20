//! M97 T2: slider handle size in the editor inspector panel.

use crate::Selection;
use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::{Hit, Visual};
use egui::accesskit::Role;
use egui::pos2;

fn slider_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m97-t2-editor-slider",
        "title": "M97 T2 Editor Slider",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "score", "value": 0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "slider_1",
                    "name": "Volume",
                    "kind": {
                        "type": "slider",
                        "variable": "score",
                        "min": 0,
                        "max": 100,
                        "step": 1
                    },
                    "frame": { "x": 300, "y": 300, "w": 400, "h": 60 }
                }]
            }]
        }]
    }"##;
    Course::from_json(json).expect("valid course")
}

fn setup_slider(size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(slider_course(), size);
    h.editor.selection = Selection::new("s1");
    h.editor.selection.object = Some("slider_1".into());
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();
    h
}

fn model_handle_size(h: &TestHarness) -> Option<f32> {
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("slider_1"))
        .expect("slider object");
    match &obj.kind {
        ObjectKind::Slider { handle_size, .. } => *handle_size,
        other => panic!("expected slider, got {other:?}"),
    }
}

fn canvas_handle_size(h: &TestHarness, object_id: &str) -> f32 {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id), Visual::Slider { handle_size, .. }) if id == object_id => {
                Some(*handle_size)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("slider {object_id} not in canvas compose cache"))
}

fn scroll_to_inspector_label(h: &mut TestHarness, label: &str) -> egui::Pos2 {
    let panel = h.right_panel_rect();
    let scroll_pos = pos2(panel.center().x, panel.center().y);
    for _ in 0..20 {
        if let Some(p) = h.find_text_in(label, panel)
            && p.y > panel.top() + 30.0
            && p.y < panel.bottom() - 30.0
        {
            return p;
        }
        h.scroll_over(scroll_pos, -200.0);
    }
    h.find_text_in(label, panel)
        .unwrap_or_else(|| panic!("inspector row {label:?} not found"))
}

fn handle_size_spin_center(h: &mut TestHarness) -> egui::Pos2 {
    let label_pos = scroll_to_inspector_label(h, "Handle size");
    let panel = h.right_panel_rect();
    h.last_widgets
        .iter()
        .find(|w| {
            w.role == Role::SpinButton
                && panel.contains(w.bounds.center())
                && (w.bounds.center().y - label_pos.y).abs() < 12.0
        })
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("SpinButton on Handle size row not found"))
}

#[test]
fn m97_t2_slider_panel_shows_handle_size_commits_and_undoes() {
    let mut h = setup_slider((1280.0, 900.0));

    assert_eq!(
        h.editor.ui.properties.input_handle_size,
        coursecraft_course::DEFAULT_SLIDER_HANDLE_SIZE
    );
    assert!(
        scroll_to_inspector_label(&mut h, "Handle size")
            .x
            .is_finite()
    );
    let control = handle_size_spin_center(&mut h);
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.role == Role::SpinButton && w.bounds.contains(control)),
        "Handle size drag control is present in the AccessKit tree"
    );

    let undo_before = h.editor.session.undo_len();
    h.type_field_then_enter(control, "48");
    for _ in 0..3 {
        h.idle_frame();
    }

    assert_eq!(model_handle_size(&h), Some(48.0));
    assert_eq!(h.editor.ui.properties.input_handle_size, 48.0);
    assert!(
        (canvas_handle_size(&h, "slider_1") - 48.0).abs() < f32::EPSILON,
        "canvas draws the slider with the committed handle size"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "editing Handle size is one undo step"
    );

    h.editor.session.undo().expect("undo handle size");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(model_handle_size(&h), None);
    assert_eq!(h.editor.ui.properties.input_handle_size, 20.0);
    assert!((canvas_handle_size(&h, "slider_1") - 20.0).abs() < f32::EPSILON);

    h.editor.session.redo().expect("redo handle size");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(model_handle_size(&h), Some(48.0));
    assert_eq!(h.editor.ui.properties.input_handle_size, 48.0);
    assert!((canvas_handle_size(&h, "slider_1") - 48.0).abs() < f32::EPSILON);
}

#[test]
fn m97_t2_slider_panel_clamps_and_resets_default_to_none() {
    let mut h = setup_slider((1280.0, 900.0));
    assert_eq!(model_handle_size(&h), None);

    let control = handle_size_spin_center(&mut h);
    h.type_field_then_enter(control, "48");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(model_handle_size(&h), Some(48.0));

    let control = handle_size_spin_center(&mut h);
    h.type_field_then_enter(control, "20");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(
        model_handle_size(&h),
        None,
        "the default size normalizes to None"
    );
    assert_eq!(h.editor.ui.properties.input_handle_size, 20.0);

    let control = handle_size_spin_center(&mut h);
    h.type_field_then_enter(control, "200");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(model_handle_size(&h), Some(96.0));
    assert_eq!(h.editor.ui.properties.input_handle_size, 96.0);

    let control = handle_size_spin_center(&mut h);
    h.type_field_then_enter(control, "1");
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(model_handle_size(&h), Some(8.0));
    assert_eq!(h.editor.ui.properties.input_handle_size, 8.0);
}

#[test]
fn m97_t2_slider_panel_reachable_at_laptop_viewports() {
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = setup_slider((w, h_px));
        scroll_to_inspector_label(&mut h, "Handle size");
        let panel = h.right_panel_rect();
        let (label_pos, clip) = h
            .find_text_clipped("Handle size")
            .unwrap_or_else(|| panic!("Handle size label not painted at {w}x{h_px}"));
        h.idle_frame();
        assert!(
            panel.contains(label_pos) && clip.contains(label_pos),
            "Handle size label at {label_pos:?} not visible in panel {panel:?} / clip {clip:?} at {w}x{h_px}"
        );
        let control = h
            .last_widgets
            .iter()
            .find(|widget| {
                widget.role == Role::SpinButton
                    && panel.contains(widget.bounds.center())
                    && (widget.bounds.center().y - label_pos.y).abs() < 12.0
            })
            .unwrap_or_else(|| panic!("Handle size control not found at {w}x{h_px}"));
        assert!(
            panel.contains_rect(control.bounds) && h.screen_rect.contains_rect(control.bounds),
            "Handle size control {:?} clipped outside panel {panel:?} at {w}x{h_px}",
            control.bounds
        );
    }
}
