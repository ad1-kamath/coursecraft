//! M97 T1: dialog layer settings in the editor and canvas dimming while editing.

use crate::test_harness::TestHarness;
use coursecraft_course::{BaseSlideView, Course, LayerPresentation};
use coursecraft_render::{Hit, Visual};
use egui::{Key, Modifiers, Rect};

fn dialog_editor_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m97-t1-editor-dialog",
        "title": "M97 T1 Editor Dialog",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "base_text",
                        "name": "Base text",
                        "kind": { "type": "text", "text": "Base content" },
                        "frame": { "x": 100.0, "y": 20.0, "w": 300.0, "h": 50.0 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Confirm action",
                    "objects": [
                        {
                            "id": "dlg_title",
                            "name": "Dialog heading",
                            "kind": { "type": "text", "text": "Are you sure?" },
                            "frame": { "x": 300.0, "y": 200.0, "w": 400.0, "h": 40.0 }
                        },
                        {
                            "id": "dlg_desc",
                            "name": "Dialog body",
                            "kind": { "type": "text", "text": "This cannot be undone." },
                            "frame": { "x": 300.0, "y": 250.0, "w": 400.0, "h": 40.0 }
                        },
                        {
                            "id": "dlg_shape",
                            "name": "Shape only",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                            "frame": { "x": 300.0, "y": 320.0, "w": 120.0, "h": 50.0 }
                        }
                    ]
                }, {
                    "id": "extra",
                    "name": "Extra layer",
                    "objects": [
                        {
                            "id": "extra_shape",
                            "name": "Extra shape",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                            "frame": { "x": 500.0, "y": 120.0, "w": 120.0, "h": 50.0 }
                        }
                    ]
                }]
            }]
        }]
    }"##;
    Course::from_json(json).expect("valid course")
}

fn setup_editor(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.idle_frame();
    h.idle_frame();
    h
}

fn open_settings(h: &mut TestHarness) {
    crate::layers::open_layer_settings(&mut h.editor, "s1", "dlg");
    for _ in 0..4 {
        h.idle_frame();
    }
}

fn choose_dialog(h: &mut TestHarness) {
    let show_as = h
        .editor
        .ui
        .layer_settings
        .show_as_rect
        .expect("Show as rect");
    h.click_at(show_as.center());
    h.idle_frame();
    let dialog = h.find_text_last("Dialog").expect("Dialog item in popup");
    h.click_at(dialog);
    h.idle_frame();
    h.idle_frame();
}

fn widget_at(
    h: &TestHarness,
    pos: egui::Pos2,
    role: egui::accesskit::Role,
) -> Option<&crate::test_harness::WidgetNode> {
    h.last_widgets
        .iter()
        .find(|w| w.role == role && w.bounds.contains(pos))
}

#[test]
fn m97_t1_layer_settings_dialog_choice_disables_implied_boxes_and_enables_pickers() {
    let mut h = setup_editor(dialog_editor_course(), (1280.0, 900.0));
    open_settings(&mut h);

    let show_as = h
        .editor
        .ui
        .layer_settings
        .show_as_rect
        .expect("Show as rect");
    let title = h
        .editor
        .ui
        .layer_settings
        .dialog_title_rect
        .expect("Dialog title rect");
    let description = h
        .editor
        .ui
        .layer_settings
        .dialog_description_rect
        .expect("Dialog description rect");

    let title_widget = widget_at(&h, title.center(), egui::accesskit::Role::ComboBox)
        .expect("Dialog title combo widget");
    assert!(title_widget.disabled, "Dialog title picker starts disabled");
    let desc_widget = widget_at(&h, description.center(), egui::accesskit::Role::ComboBox)
        .expect("Dialog description combo widget");
    assert!(
        desc_widget.disabled,
        "Dialog description picker starts disabled"
    );

    // Clicking a disabled picker does not open its list.
    h.click_at(title.center());
    h.idle_frame();
    assert!(
        h.find_text_last("Dialog heading").is_none(),
        "disabled picker must not open"
    );

    choose_dialog(&mut h);
    assert_eq!(
        h.editor.ui.layer_settings.presentation,
        LayerPresentation::Dialog
    );

    let pause_rect = h
        .editor
        .ui
        .layer_settings
        .pause_base_rect
        .expect("Pause rect");
    let prevent_rect = h
        .editor
        .ui
        .layer_settings
        .prevent_clicks_rect
        .expect("Block clicks rect");
    let pause = widget_at(&h, pause_rect.center(), egui::accesskit::Role::CheckBox)
        .expect("Pause checkbox widget");
    assert!(
        pause.disabled,
        "Pause base timeline is implied and disabled"
    );
    assert_eq!(
        pause.toggled,
        Some(egui::accesskit::Toggled::True),
        "Pause base timeline is checked for a dialog layer"
    );
    let prevent = widget_at(&h, prevent_rect.center(), egui::accesskit::Role::CheckBox)
        .expect("Block clicks checkbox widget");
    assert!(
        prevent.disabled,
        "Block base clicks is implied and disabled"
    );
    assert_eq!(
        prevent.toggled,
        Some(egui::accesskit::Toggled::True),
        "Block base clicks is checked for a dialog layer"
    );

    let title = h
        .editor
        .ui
        .layer_settings
        .dialog_title_rect
        .expect("Dialog title rect after switch");
    let description = h
        .editor
        .ui
        .layer_settings
        .dialog_description_rect
        .expect("Dialog description rect after switch");
    let title_widget = widget_at(&h, title.center(), egui::accesskit::Role::ComboBox)
        .expect("Dialog title combo widget after switch");
    assert!(
        !title_widget.disabled,
        "Dialog title picker is enabled for Dialog"
    );
    let desc_widget = widget_at(&h, description.center(), egui::accesskit::Role::ComboBox)
        .expect("Dialog description combo widget after switch");
    assert!(
        !desc_widget.disabled,
        "Dialog description picker is enabled for Dialog"
    );

    for (label, rect) in [("title", title), ("description", description)] {
        h.click_at(rect.center());
        h.idle_frame();
        let popup_labels: Vec<&str> = h
            .last_widgets
            .iter()
            .filter(|w| w.role == egui::accesskit::Role::Button)
            .filter_map(|w| w.label.as_deref())
            .collect();
        assert!(popup_labels.contains(&"None"), "{label} picker offers None");
        assert!(
            popup_labels.contains(&"Dialog heading"),
            "{label} picker lists the layer's first text object"
        );
        assert!(
            popup_labels.contains(&"Dialog body"),
            "{label} picker lists the layer's second text object"
        );
        assert!(
            !popup_labels.contains(&"Shape only"),
            "{label} picker must not list shapes"
        );
        assert!(
            !popup_labels.contains(&"Base text"),
            "{label} picker must not list base objects"
        );
        h.press(Key::Escape, Modifiers::NONE);
        h.idle_frame();
        h.idle_frame();
    }
    assert!(
        h.editor.ui.layer_settings.is_open(),
        "closing a picker popup leaves Layer settings open"
    );
    let show_as = h.editor.ui.layer_settings.show_as_rect.unwrap_or(show_as);
    assert!(show_as.is_positive(), "Show as row remains laid out");
}

#[test]
fn m97_t1_layer_settings_dialog_commits_in_one_undo_step() {
    let mut h = setup_editor(dialog_editor_course(), (1280.0, 900.0));
    open_settings(&mut h);
    choose_dialog(&mut h);

    let title = h
        .editor
        .ui
        .layer_settings
        .dialog_title_rect
        .expect("Dialog title rect");
    h.click_at(title.center());
    h.idle_frame();
    let heading = h
        .find_text_last("Dialog heading")
        .expect("Dialog heading item");
    h.click_at(heading);
    h.idle_frame();
    h.idle_frame();

    let description = h
        .editor
        .ui
        .layer_settings
        .dialog_description_rect
        .expect("Dialog description rect");
    h.click_at(description.center());
    h.idle_frame();
    let body = h.find_text_last("Dialog body").expect("Dialog body item");
    h.click_at(body);
    h.idle_frame();
    h.idle_frame();

    let undo_before = h.editor.session.undo_len();
    let ok = h.editor.ui.layer_settings.ok_rect.expect("OK rect");
    h.click_at(ok.center());
    h.idle_frame();
    h.idle_frame();
    assert!(!h.editor.ui.layer_settings.is_open());
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "dialog, title and description commit as one undo step"
    );

    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.layer("dlg"))
        .expect("dialog layer");
    assert_eq!(layer.presentation, LayerPresentation::Dialog);
    assert_eq!(layer.dialog_label.as_deref(), Some("dlg_title"));
    assert_eq!(layer.dialog_description.as_deref(), Some("dlg_desc"));

    h.editor.session.undo().expect("undo dialog settings");
    h.idle_frame();
    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.layer("dlg"))
        .expect("dialog layer after undo");
    assert_eq!(layer.presentation, LayerPresentation::Standard);
    assert_eq!(layer.dialog_label, None);
    assert_eq!(layer.dialog_description, None);

    h.editor.session.redo().expect("redo dialog settings");
    h.idle_frame();
    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|slide| slide.layer("dlg"))
        .expect("dialog layer after redo");
    assert_eq!(layer.presentation, LayerPresentation::Dialog);
    assert_eq!(layer.dialog_label.as_deref(), Some("dlg_title"));
    assert_eq!(layer.dialog_description.as_deref(), Some("dlg_desc"));
}

#[test]
fn m97_t1_canvas_dims_everything_outside_dialog_layer_while_editing() {
    let mut course = dialog_editor_course();
    course.editor.base_slide_view = BaseSlideView::Show;
    let mut h = setup_editor(course, (1280.0, 900.0));
    h.editor
        .run(
            "layer.update",
            serde_json::json!({ "slide": "s1", "layer": "dlg", "presentation": "dialog" }),
        )
        .expect("set dialog layer");
    h.editor.selection.layer = Some("dlg".into());
    h.editor.ui.layers.shown_layers.insert("extra".into());
    h.idle_frame();
    h.idle_frame();

    let items = h.editor.ui.canvas_compose_cache.items();
    let base_index = items
        .iter()
        .position(|item| matches!(&item.hit, Hit::Object(id) if id == "base_text"))
        .expect("base item on canvas");
    let extra_index = items
        .iter()
        .position(|item| {
            matches!(
                &item.visual,
                Visual::Shape { fill, .. } if *fill == egui::Color32::from_rgb(0x25, 0x63, 0xEB)
            )
        })
        .expect("extra layer item on canvas");
    let scrim_index = items
        .iter()
        .position(|item| matches!(item.visual, Visual::DialogScrim { .. }))
        .expect("dialog scrim on canvas");
    let heading_index = items
        .iter()
        .position(|item| matches!(&item.hit, Hit::Object(id) if id == "dlg_title"))
        .expect("dialog layer item on canvas");

    assert!(
        items[base_index].dimmed,
        "base items dim while editing a dialog layer even with Dim base off"
    );
    assert!(
        items[extra_index].dimmed,
        "other visible layers dim under the dialog scrim"
    );
    assert!(
        base_index < scrim_index && extra_index < scrim_index,
        "base and extra layer items draw under the scrim"
    );
    assert!(
        scrim_index < heading_index,
        "the scrim draws below the dialog layer's items"
    );
    assert!(
        !items[heading_index].dimmed,
        "the focused dialog layer stays undimmed"
    );
}

#[test]
fn m97_t1_layer_settings_dialog_fits_laptop_viewports() {
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = setup_editor(dialog_editor_course(), (w, h_px));
        open_settings(&mut h);
        choose_dialog(&mut h);
        for _ in 0..3 {
            h.idle_frame();
        }
        let report = h.layout_report(2);
        assert!(
            report.findings.is_empty(),
            "Layer settings layout issues at {w}x{h_px}: {:?}",
            report.findings
        );
        let show_as = h
            .editor
            .ui
            .layer_settings
            .show_as_rect
            .expect("Show as rect");
        let title = h
            .editor
            .ui
            .layer_settings
            .dialog_title_rect
            .expect("Dialog title rect");
        let description = h
            .editor
            .ui
            .layer_settings
            .dialog_description_rect
            .expect("Dialog description rect");
        let ok = h.editor.ui.layer_settings.ok_rect.expect("OK rect");
        let cancel = h.editor.ui.layer_settings.cancel_rect.expect("Cancel rect");

        let window = report
            .windows
            .iter()
            .map(|(_, rect)| *rect)
            .find(|rect| rect.contains(show_as.center()))
            .expect("Layer settings window rect");
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h_px));
        assert!(
            screen.contains_rect(window),
            "Layer settings window {window:?} outside {w}x{h_px}"
        );
        for (name, rect) in [
            ("Show as", show_as),
            ("Dialog title", title),
            ("Dialog description", description),
            ("OK", ok),
            ("Cancel", cancel),
        ] {
            assert!(
                window.contains_rect(rect),
                "{name} control {rect:?} outside window {window:?} at {w}x{h_px}"
            );
        }
        for label in [
            "Show as",
            "Dialog title",
            "Dialog description",
            "Apply",
            "Cancel",
        ] {
            let (pos, clip) = h
                .find_text_clipped(label)
                .unwrap_or_else(|| panic!("{label} not painted in Layer settings at {w}x{h_px}"));
            assert!(
                screen.contains(pos) && clip.contains(pos) && window.contains(pos),
                "{label} at {pos:?} not reachable inside {window:?} / clip {clip:?} at {w}x{h_px}"
            );
        }
    }
}
