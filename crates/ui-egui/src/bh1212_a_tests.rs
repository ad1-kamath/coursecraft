//! Bug hunt Part A (States, Layers, Gradients) — editor UI proofs.

use crate::test_harness::TestHarness;
use crate::{BottomTab, InspectorTab};
use coursecraft_course::Course;
use coursecraft_render::{Visual, compose_object_items};
use egui::{Event, Key, Modifiers, pos2};
use serde_json::json;

const SIZE: (f32, f32) = (1280.0, 900.0);

fn gradient_shape_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "bh_ui",
            "title": "UI Bug Hunt A",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "shp1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 240.0, "h": 140.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#3B82F6",
                                "fill_style": {
                                    "type": "linear",
                                    "angle": 45.0,
                                    "stops": [
                                        { "color": "#FF0000", "position": 0.0 },
                                        { "color": "#0000FF", "position": 1.0 }
                                    ]
                                },
                                "text": {
                                    "text": "Hello",
                                    "style": { "font": "Inter", "size": 24.0, "color": "#FFFFFF", "align": "center", "valign": "middle" },
                                    "runs": [{ "text": "Hello", "font": "Lato", "size": 40.0, "bold": true }]
                                }
                            }
                        },
                        {
                            "id": "shp2",
                            "frame": { "x": 450.0, "y": 100.0, "w": 200.0, "h": 120.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#10B981"
                            }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

#[test]
#[ignore = "BH-A5: adding a state in States panel copies Normal's solid fill, destroying gradients and breaking fill inheritance"]
fn adding_state_to_gradient_shape_destroys_gradient_and_breaks_normal_inheritance() {
    let mut h = TestHarness::new_with_size(gradient_shape_course(), SIZE);
    h.editor.selection.set_many(["shp1".to_owned()]);
    h.editor.ui.bottom_tab = BottomTab::States;
    h.idle_frame();

    // Click the "+ Hover" chip in the States panel.
    let btn = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("+ Hover"))
        .cloned()
        .expect("+ Hover chip");
    h.click_at(btn.bounds.center());
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp1")
        .unwrap();
    let items = compose_object_items(obj, "hover", Some(&h.editor.session.course.theme), None);
    let has_gradient_in_hover = matches!(
        items.first().map(|i| &i.visual),
        Some(Visual::Shape {
            fill_style: Some(_),
            ..
        })
    );
    assert!(
        has_gradient_in_hover,
        "newly added untouched Hover state should inherit Normal's gradient, not destroy it with a copied solid fill; state={:?}",
        obj.states
    );
}

#[test]
#[ignore = "BH-A2: flushing States panel Text edit drops run formatting"]
fn states_panel_text_flush_drops_run_formatting() {
    let mut course = gradient_shape_course();
    course.scenes[0].slides[0].objects[0]
        .states
        .push(coursecraft_course::StateDef {
            name: "selected".to_owned(),
            ..Default::default()
        });
    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.selection.set_many(["shp1".to_owned()]);
    h.editor.ui.bottom_tab = BottomTab::States;
    h.editor.ui.preview_state = Some("selected".to_owned());
    h.idle_frame();

    // Simulate user typing into the States panel's Text field, then clicking away to another object
    // (which triggers flush_pending_edits -> states::collect_pending_edits).
    h.editor
        .ui
        .states
        .edit_buffers
        .get_mut("selected")
        .expect("buffer")
        .text_override = "Picked".to_owned();
    h.editor.selection.set_many(["shp2".to_owned()]);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp1")
        .unwrap();
    let st = obj.states.iter().find(|s| s.name == "selected").unwrap();
    assert_eq!(st.text.as_deref(), Some("Picked"));
    let runs = st.runs.as_deref().unwrap_or(&[]);
    assert!(
        runs.len() == 1 && runs[0].font.as_deref() == Some("Lato") && runs[0].size == Some(40.0),
        "flushing States panel Text edit must preserve Lato 40pt formatting, got runs={runs:?}"
    );
}

#[test]
#[ignore = "BH-A3: flushing Format inspector Text edit in Edit-State Mode drops run formatting"]
fn properties_panel_edit_state_text_flush_drops_run_formatting() {
    let mut course = gradient_shape_course();
    course.scenes[0].slides[0].objects[0]
        .states
        .push(coursecraft_course::StateDef {
            name: "selected".to_owned(),
            ..Default::default()
        });
    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.enter_edit_state("s1", "shp1", "selected");
    h.idle_frame();

    // Simulate editing the Text field in the Format inspector while in Edit-State Mode, then exiting.
    h.editor.ui.properties.text_body = "Changed".to_owned();
    h.editor.exit_edit_state();
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp1")
        .unwrap();
    let st = obj.states.iter().find(|s| s.name == "selected").unwrap();
    assert_eq!(st.text.as_deref(), Some("Changed"));
    let runs = st.runs.as_deref().unwrap_or(&[]);
    assert!(
        runs.len() == 1 && runs[0].font.as_deref() == Some("Lato") && runs[0].size == Some(40.0),
        "flushing Format inspector text edit in Edit-State Mode must preserve Lato 40pt formatting, got runs={runs:?}"
    );
}

#[test]
#[ignore = "BH-A4: inline-editing a Button state with styled runs leaves stale runs and reverts the displayed label"]
fn button_state_with_styled_runs_inline_edit_leaves_stale_runs_and_reverts_label() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "btn_runs",
            "title": "Button state runs",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "btn1",
                        "frame": { "x": 200.0, "y": 200.0, "w": 200.0, "h": 60.0 },
                        "kind": { "type": "button", "label": "Go" },
                        "states": [{
                            "name": "selected",
                            "text": "Go",
                            "runs": [{ "text": "Go", "bold": true }]
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.enter_edit_state("s1", "btn1", "selected");
    h.idle_frame();

    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = slide_rect.width() / 1280.0;
    let center = pos2(
        slide_rect.min.x + 300.0 * scale,
        slide_rect.min.y + 230.0 * scale,
    );
    h.double_click_at(center);
    h.idle_frame();

    let edit = h.editor.ui.inline_edit.as_mut().expect("inline edit open");
    edit.buffer = "Next".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("btn1")
        .unwrap();
    let items = compose_object_items(obj, "selected", Some(&h.editor.session.course.theme), None);
    let shown_label = match items.first().map(|i| &i.visual) {
        Some(Visual::Button { label, .. }) => label.as_str(),
        other => panic!("expected button visual, got {other:?}"),
    };
    assert_eq!(
        shown_label, "Next",
        "button in 'selected' state should display the newly typed label 'Next', not stale runs; state={:?}",
        obj.states[0]
    );
}

#[test]
#[ignore = "BH-A12: changing Fill colour in States panel on a gradient state leaves fill_style shadowing it"]
fn states_panel_fill_change_on_gradient_state_is_shadowed_by_fill_style() {
    let mut course = gradient_shape_course();
    course.scenes[0].slides[0].objects[0].states.push(
        serde_json::from_value(json!({
            "name": "hover",
            "fill": "#3B82F6",
            "fill_style": {
                "type": "linear",
                "angle": 0.0,
                "stops": [
                    { "color": "#00FF00", "position": 0.0 },
                    { "color": "#FFFF00", "position": 1.0 }
                ]
            }
        }))
        .expect("state"),
    );
    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.selection.set_many(["shp1".to_owned()]);
    h.editor.ui.bottom_tab = BottomTab::States;
    h.editor.ui.preview_state = Some("hover".to_owned());
    h.idle_frame();

    // User changes the Fill hex in the States panel to solid #FF0000 and switches selection to flush.
    h.editor
        .ui
        .states
        .edit_buffers
        .get_mut("hover")
        .expect("buffer")
        .fill_hex = "#FF0000".to_owned();
    h.editor.selection.set_many(["shp2".to_owned()]);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp1")
        .unwrap();
    let items = compose_object_items(obj, "hover", Some(&h.editor.session.course.theme), None);
    let solid_shown = matches!(
        items.first().map(|i| &i.visual),
        Some(Visual::Shape {
            fill_style: None,
            ..
        })
    );
    assert!(
        solid_shown,
        "setting a solid Fill colour in the States panel should clear/override the state's gradient fill_style; got state={:?}",
        obj.states[0]
    );
}

#[test]
fn edit_state_inspector_shows_normal_gradient_when_state_draws_solid_fill() {
    let mut course = gradient_shape_course();
    course.scenes[0].slides[0].objects[0]
        .states
        .push(coursecraft_course::StateDef {
            name: "hover".to_owned(),
            fill: Some(coursecraft_course::Color("#FF0000".to_owned())),
            ..Default::default()
        });
    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.enter_edit_state("s1", "shp1", "hover");
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp1")
        .unwrap();
    let items = compose_object_items(obj, "hover", Some(&h.editor.session.course.theme), None);
    let canvas_has_fill_style = matches!(
        items.first().map(|i| &i.visual),
        Some(Visual::Shape {
            fill_style: Some(_),
            ..
        })
    );
    assert!(!canvas_has_fill_style, "ST-05 draws solid fill on canvas");
    assert_eq!(
        h.editor.ui.properties.fill_style, None,
        "Format inspector fill_style must match the canvas (Solid), not show Normal's gradient"
    );
}

#[test]
#[ignore = "BH-A6: typing into any gradient stop hex colour field in Format inspector is erased on the next frame"]
fn typing_into_gradient_stop_hex_field_is_immediately_erased_next_frame() {
    let mut h = TestHarness::new_with_size(gradient_shape_course(), SIZE);
    h.editor.selection.set_many(["shp1".to_owned()]);
    h.editor.ui.inspector_tab = InspectorTab::Format;
    h.idle_frame();

    // Find a gradient stop's hex TextEdit (currently "#FF0000") via accesskit/text or widget search.
    // Click into the first TextEdit whose value is "#FF0000" — let's locate it via TextInput widgets.
    let stop_widget = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::TextInput
                && w.bounds.min.x > 900.0
                && w.bounds.min.y > 200.0
        })
        .cloned();

    // Better: find exact stop TextEdit by scanning TextInputs in the inspector that hold "#FF0000".
    // Click each inspector TextInput until one gets focus, or directly locate the stop row below "Angle".
    let angle_y = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Angle"))
        .map(|w| w.bounds.max.y)
        .unwrap_or(200.0);
    let stop_input = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::TextInput
                && w.bounds.min.x > 900.0
                && w.bounds.min.y >= angle_y
        })
        .cloned()
        .or(stop_widget)
        .expect("gradient stop color TextEdit in inspector");

    h.click_at(stop_input.bounds.center());
    h.idle_frame();

    // Press Backspace to delete the last '0' of "#FF0000" (turning it into "#FF000").
    h.frame(vec![Event::Key {
        key: Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    // Run one idle frame — the edit buffer must still contain the user's in-progress text,
    // NOT snap back to "#FF0000".
    h.idle_frame();

    let stop0_hex = match &h.editor.ui.properties.fill_style {
        Some(coursecraft_course::FillStyle::Linear { stops, .. }) => stops[0].color.0.as_str(),
        other => panic!("expected linear gradient in props, got {other:?}"),
    };
    assert_ne!(
        stop0_hex, "#FF0000",
        "keystroke (Backspace) in gradient stop hex field must persist across frames, but it was erased back to {stop0_hex:?}"
    );
}

#[test]
#[ignore = "BH-A13: Edit-State Mode text.set_paragraphs routing drops line_height, bullet, bullet_color, margin_left, and indent"]
fn state_text_route_drops_line_height_and_bullet_fields_in_edit_state_mode() {
    let style = coursecraft_course::TextStyle::default();
    let view = crate::state_text_route::StateTextView {
        style: &style,
        runs: &[],
        paragraphs: &[],
        text: "Item one",
    };
    let action = (
        "text.set_paragraphs",
        json!({
            "slide": "s1",
            "object": "t1",
            "list": "bullet",
            "line_height": { "exactly": 28.0 },
            "bullet": "★",
            "bullet_color": "#FF0000",
            "margin_left": 24.0,
            "indent": -12.0
        }),
    );
    let patch = crate::state_text_route::patch_for(&action, &view).expect("routed patch");
    let para = &patch["paragraphs"][0];
    assert!(
        para.get("line_height").is_some()
            && para.get("bullet").is_some()
            && para.get("bullet_color").is_some()
            && para.get("margin_left").is_some()
            && para.get("indent").is_some(),
        "Edit-State Mode text.set_paragraphs router dropped paragraph fields; got: {para}"
    );
}

#[test]
#[ignore = "BH-A7: deleting a selected interactive group fails when initial_state is defined only on the first member"]
fn deleting_interactive_group_fails_when_initial_state_lives_on_first_member() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "grp_del",
            "title": "Delete interactive group",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "a",
                            "group": "grp1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                            "states": [{ "name": "selected", "fill": "#10B981" }]
                        },
                        {
                            "id": "b",
                            "group": "grp1",
                            "frame": { "x": 110.0, "y": 110.0, "w": 100.0, "h": 40.0 },
                            "kind": { "type": "text", "text": "Card" }
                        }
                    ],
                    "groups": [{
                        "id": "grp1",
                        "name": "Card Button",
                        "interactive": true,
                        "initial_state": "selected"
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor
        .selection
        .set_many(["a".to_owned(), "b".to_owned()]);
    h.idle_frame();

    h.editor.delete_selection();
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").unwrap();
    assert!(
        slide.objects.is_empty(),
        "deleting a selected interactive group should delete all its members, got objects={:?}, err={:?}",
        slide.objects.iter().map(|o| &o.id).collect::<Vec<_>>(),
        h.editor.ui.last_error
    );
}

#[test]
#[ignore = "BH-A1: cutting and pasting an interactive group across layers drops its Group record and group triggers"]
fn cut_and_paste_interactive_group_to_layer_loses_group_record_and_triggers() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "grp_cut",
            "title": "Cut interactive group",
            "variables": [{ "name": "hits", "value": 0 }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "a",
                            "group": "grp1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                            "states": [{ "name": "selected", "fill": "#10B981" }]
                        },
                        {
                            "id": "b",
                            "group": "grp1",
                            "frame": { "x": 110.0, "y": 110.0, "w": 100.0, "h": 40.0 },
                            "kind": { "type": "text", "text": "Card" }
                        }
                    ],
                    "groups": [{
                        "id": "grp1",
                        "name": "Card Button",
                        "interactive": true,
                        "initial_state": "normal"
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "grp1" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                    }],
                    "layers": [{
                        "id": "l1",
                        "name": "Layer 1",
                        "objects": []
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor
        .selection
        .set_many(["a".to_owned(), "b".to_owned()]);
    h.idle_frame();

    crate::clipboard::cut(&mut h.editor);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .objects
            .is_empty(),
        "cut removed base objects"
    );

    // Switch to Layer 1 and paste.
    h.editor.selection.layer = Some("l1".to_owned());
    h.editor.selection.clear_objects();
    let cb = h.editor.ui.clipboard.clone().expect("clipboard populated");
    crate::clipboard::paste(&mut h.editor, cb);
    h.idle_frame();

    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .layer("l1")
        .unwrap();
    assert_eq!(layer.objects.len(), 2, "both group shapes pasted to layer");
    assert!(
        layer.groups.iter().any(|g| g.interactive),
        "cutting and pasting an interactive group to a layer must preserve its Group record (interactive=true); got groups={:?}",
        layer.groups
    );
    assert!(
        !layer.triggers.is_empty(),
        "cutting and pasting an interactive group must preserve its group triggers; got triggers={:?}",
        layer.triggers
    );
}

#[test]
#[ignore = "BH-A14: shape with #00000000 solid fill and gradient fill_style hides gradient controls in Format inspector"]
fn shape_with_transparent_solid_fill_and_gradient_hides_gradient_controls() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "nofill_grad",
            "title": "No fill with gradient",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "shp1",
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#00000000",
                            "fill_style": {
                                "type": "linear",
                                "angle": 0.0,
                                "stops": [
                                    { "color": "#FF0000", "position": 0.0 },
                                    { "color": "#0000FF", "position": 1.0 }
                                ]
                            }
                        }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.selection.set_many(["shp1".to_owned()]);
    h.editor.ui.inspector_tab = InspectorTab::Format;
    h.idle_frame();

    assert!(
        h.editor.ui.properties.fill_add_stop_rect.is_some(),
        "a shape drawn with a gradient fill_style should show its gradient editor even when solid fallback fill is #00000000"
    );
}

#[test]
#[ignore = "BH-A15: Slide inspector hides 'Use theme' button when a slide has only a gradient background_fill"]
fn slide_inspector_hides_use_theme_for_gradient_only_background() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "bg_grad",
            "title": "Gradient slide background",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background_fill": {
                        "type": "linear",
                        "angle": 90.0,
                        "stops": [
                            { "color": "#112233", "position": 0.0 },
                            { "color": "#445566", "position": 1.0 }
                        ]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.ui.inspector_tab = InspectorTab::Slide;
    h.idle_frame();

    let has_use_theme = h
        .last_widgets
        .iter()
        .any(|w| w.label.as_deref() == Some("Use theme"));
    assert!(
        has_use_theme,
        "Slide inspector should offer 'Use theme' to reset a gradient background_fill when slide.background is None"
    );
}

#[test]
fn deleting_layer_being_edited_cleanly_exits_edit_state_mode() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "del_layer",
            "title": "Delete active layer",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "layers": [{
                        "id": "l1",
                        "name": "Popup",
                        "objects": [{
                            "id": "lobj",
                            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                            "states": [{ "name": "hover", "fill": "#FF0000" }]
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.selection.layer = Some("l1".to_owned());
    h.editor.enter_edit_state("s1", "lobj", "hover");
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_some());

    h.editor
        .run("layer.delete", json!({ "slide": "s1", "layer": "l1" }));
    h.idle_frame();

    assert_eq!(h.editor.selection.layer, None);
    assert!(h.editor.ui.editing_state.is_none());
    assert!(h.editor.ui.preview_state.is_none());
}
