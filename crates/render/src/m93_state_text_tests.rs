use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::Color32;

use crate::compose::{Visual, compose, compose_object_with_theme};

fn single_object_course(obj_json: serde_json::Value) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t1",
        "title": "M93 T1 Render Test",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": {
            "accent": "#2E6F9E",
            "text": "#111111",
            "background": "#FFFFFF",
            "font": "Inter"
        },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [obj_json]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn m93_t1_text_state_override_without_runs_inherits_base_run_formatting() {
    // Whole-text formatting in base runs (bold, italic, underline, colour, font, size)
    let whole_course = single_object_course(serde_json::json!({
        "id": "txt-whole",
        "name": "Txt Whole",
        "frame": { "x": 50, "y": 50, "w": 300, "h": 100 },
        "kind": {
            "type": "text",
            "text": "Base wording",
            "style": { "color": "#111111", "size": 16.0, "bold": false },
            "runs": [
                {
                    "text": "Base wording",
                    "bold": true,
                    "italic": true,
                    "underline": true,
                    "color": "#CC3300",
                    "font": "Georgia",
                    "size": 28.0
                }
            ]
        },
        "states": [
            {
                "name": "edited",
                "text": "New wording"
            }
        ]
    }));
    let obj = &whole_course.scenes[0].slides[0].objects[0];
    let composed =
        compose_object_with_theme(obj, "edited", Some(&whole_course.theme)).expect("edited");
    match &composed.visual {
        Visual::Text { runs, .. } => {
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].text, "New wording");
            assert!(runs[0].bold, "expected bold inherited from first base run");
            assert!(
                runs[0].italic,
                "expected italic inherited from first base run"
            );
            assert!(
                runs[0].underline,
                "expected underline inherited from first base run"
            );
            assert_eq!(runs[0].color, Color32::from_rgb(0xCC, 0x33, 0x00));
            assert_eq!(runs[0].font.as_deref(), Some("Georgia"));
            assert!((runs[0].size - 28.0).abs() < 0.01);
            assert!(runs[0].link.is_none());
        }
        other => panic!("expected Visual::Text, got {other:?}"),
    }

    // Partial bold: first run bold, second run plain; state overrides text without runs
    let partial_course = single_object_course(serde_json::json!({
        "id": "txt-partial",
        "name": "Txt Partial",
        "frame": { "x": 50, "y": 50, "w": 300, "h": 100 },
        "kind": {
            "type": "text",
            "text": "Bold plain",
            "style": { "color": "#111111", "size": 16.0, "bold": false },
            "runs": [
                { "text": "Bold ", "bold": true, "color": "#0055AA" },
                { "text": "plain", "bold": false }
            ]
        },
        "states": [
            {
                "name": "edited",
                "text": "Legacy override"
            }
        ]
    }));
    let obj = &partial_course.scenes[0].slides[0].objects[0];
    let composed =
        compose_object_with_theme(obj, "edited", Some(&partial_course.theme)).expect("edited");
    match &composed.visual {
        Visual::Text { runs, .. } => {
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].text, "Legacy override");
            assert!(runs[0].bold, "expected bold inherited from first base run");
            assert_eq!(runs[0].color, Color32::from_rgb(0x00, 0x55, 0xAA));
        }
        other => panic!("expected Visual::Text, got {other:?}"),
    }
}

#[test]
fn m93_t1_text_state_override_drops_base_run_link_and_link_color() {
    // Linked base run without explicit colour: state text override must drop the link
    // and fall back to base style colour (not theme accent / link_color), while keeping bold.
    let linked_course = single_object_course(serde_json::json!({
        "id": "txt-linked",
        "name": "Txt Linked",
        "frame": { "x": 50, "y": 50, "w": 300, "h": 100 },
        "kind": {
            "type": "text",
            "text": "Visit site",
            "style": { "color": "#111111", "size": 16.0, "bold": false },
            "runs": [
                {
                    "text": "Visit site",
                    "bold": true,
                    "link": { "type": "url", "url": "https://example.com" }
                }
            ]
        },
        "states": [
            {
                "name": "edited",
                "text": "Plain replacement"
            }
        ]
    }));
    let obj = &linked_course.scenes[0].slides[0].objects[0];
    let normal =
        compose_object_with_theme(obj, "Normal", Some(&linked_course.theme)).expect("Normal");
    match &normal.visual {
        Visual::Text { runs, .. } => {
            assert_eq!(runs.len(), 1);
            assert!(runs[0].link.is_some(), "Normal state should keep the link");
            assert_eq!(
                runs[0].color,
                Color32::from_rgb(0x2E, 0x6F, 0x9E),
                "Normal linked run without explicit colour should use theme accent"
            );
        }
        other => panic!("expected Visual::Text, got {other:?}"),
    }
    let edited =
        compose_object_with_theme(obj, "edited", Some(&linked_course.theme)).expect("edited");
    match &edited.visual {
        Visual::Text { runs, .. } => {
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].text, "Plain replacement");
            assert!(runs[0].bold, "expected bold inherited from linked base run");
            assert!(
                runs[0].link.is_none(),
                "replaced state text must not carry base run link"
            );
            assert_eq!(
                runs[0].color,
                Color32::from_rgb(0x11, 0x11, 0x11),
                "replaced state text without explicit colour must use base style colour, not link_color"
            );
        }
        other => panic!("expected Visual::Text, got {other:?}"),
    }
}

#[test]
fn m93_t1_shape_state_override_without_runs_inherits_base_run_formatting() {
    // Whole-text formatting in ShapeText base runs
    let whole_course = single_object_course(serde_json::json!({
        "id": "shp-whole",
        "name": "Shape Whole",
        "frame": { "x": 100, "y": 100, "w": 240, "h": 120 },
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#336699",
            "text": {
                "text": "Shape base",
                "style": { "color": "#FFFFFF", "size": 18.0, "bold": false },
                "runs": [
                    {
                        "text": "Shape base",
                        "bold": true,
                        "italic": true,
                        "underline": true,
                        "color": "#FFEE00",
                        "font": "Merriweather",
                        "size": 26.0
                    }
                ]
            }
        },
        "states": [
            {
                "name": "active",
                "text": "Shape updated"
            }
        ]
    }));
    let obj = &whole_course.scenes[0].slides[0].objects[0];
    let composed =
        compose_object_with_theme(obj, "active", Some(&whole_course.theme)).expect("active");
    match &composed.visual {
        Visual::Shape {
            text: Some(shape_text),
            ..
        } => {
            assert_eq!(shape_text.runs.len(), 1);
            assert_eq!(shape_text.runs[0].text, "Shape updated");
            assert!(shape_text.runs[0].bold);
            assert!(shape_text.runs[0].italic);
            assert!(shape_text.runs[0].underline);
            assert_eq!(
                shape_text.runs[0].color,
                Color32::from_rgb(0xFF, 0xEE, 0x00)
            );
            assert_eq!(shape_text.runs[0].font.as_deref(), Some("Merriweather"));
            assert!((shape_text.runs[0].size - 26.0).abs() < 0.01);
        }
        other => panic!("expected Visual::Shape with text, got {other:?}"),
    }

    // Partial bold in ShapeText base runs
    let partial_course = single_object_course(serde_json::json!({
        "id": "shp-partial",
        "name": "Shape Partial",
        "frame": { "x": 100, "y": 100, "w": 240, "h": 120 },
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#336699",
            "text": {
                "text": "First second",
                "style": { "color": "#FFFFFF", "size": 18.0, "bold": false },
                "runs": [
                    { "text": "First ", "bold": true },
                    { "text": "second", "bold": false }
                ]
            }
        },
        "states": [
            {
                "name": "active",
                "text": "Updated shape text"
            }
        ]
    }));
    let obj = &partial_course.scenes[0].slides[0].objects[0];
    let composed =
        compose_object_with_theme(obj, "active", Some(&partial_course.theme)).expect("active");
    match &composed.visual {
        Visual::Shape {
            text: Some(shape_text),
            ..
        } => {
            assert_eq!(shape_text.runs.len(), 1);
            assert_eq!(shape_text.runs[0].text, "Updated shape text");
            assert!(shape_text.runs[0].bold);
        }
        other => panic!("expected Visual::Shape with text, got {other:?}"),
    }
}

#[test]
fn m93_t1_button_state_text_keeps_style_and_runs() {
    let course = single_object_course(serde_json::json!({
        "id": "btn-1",
        "name": "Button 1",
        "frame": { "x": 100, "y": 100, "w": 200, "h": 60 },
        "kind": {
            "type": "button",
            "label": "Submit",
            "fill": "#2E6F9E",
            "style": {
                "color": "#FFFFFF",
                "size": 20.0,
                "bold": true,
                "italic": true
            }
        },
        "states": [
            {
                "name": "plain_override",
                "text": "New label"
            },
            {
                "name": "partial_runs",
                "text": "Click here",
                "runs": [
                    { "text": "Click ", "bold": true },
                    { "text": "here", "bold": false }
                ]
            }
        ]
    }));
    let obj = &course.scenes[0].slides[0].objects[0];

    let plain = compose_object_with_theme(obj, "plain_override", Some(&course.theme))
        .expect("plain_override");
    match &plain.visual {
        Visual::Button {
            label,
            runs,
            text_style,
            ..
        } => {
            assert_eq!(label, "New label");
            assert!(runs.is_empty());
            let st = text_style.as_ref().expect("button text_style");
            assert!(st.bold, "button style bold should be preserved");
            assert!(st.italic, "button style italic should be preserved");
        }
        other => panic!("expected Visual::Button, got {other:?}"),
    }

    let partial =
        compose_object_with_theme(obj, "partial_runs", Some(&course.theme)).expect("partial_runs");
    match &partial.visual {
        Visual::Button { label, runs, .. } => {
            assert_eq!(label, "Click here");
            assert_eq!(runs.len(), 2);
            assert_eq!(runs[0].text, "Click ");
            assert!(runs[0].bold);
            assert_eq!(runs[1].text, "here");
            assert!(!runs[1].bold);
        }
        other => panic!("expected Visual::Button, got {other:?}"),
    }
}

#[test]
fn m93_t1_explicit_state_runs_win_over_base_runs() {
    let course = single_object_course(serde_json::json!({
        "id": "txt-1",
        "name": "Txt 1",
        "frame": { "x": 50, "y": 50, "w": 300, "h": 100 },
        "kind": {
            "type": "text",
            "text": "Base",
            "style": { "color": "#111111", "size": 16.0, "bold": false },
            "runs": [
                { "text": "Base", "bold": true, "color": "#FF0000", "size": 28.0 }
            ]
        },
        "initial_state": "custom",
        "states": [
            {
                "name": "custom",
                "text": "State A State B",
                "runs": [
                    { "text": "State A ", "bold": false, "color": "#00AA00", "size": 18.0 },
                    { "text": "State B", "italic": true }
                ]
            }
        ]
    }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let item = compose(&player)
        .into_iter()
        .find(|i| matches!(&i.hit, crate::compose::Hit::Object(id) if id == "txt-1"))
        .expect("txt-1 item");
    match item.visual {
        Visual::Text { runs, .. } => {
            assert_eq!(runs.len(), 2);
            assert_eq!(runs[0].text, "State A ");
            assert!(!runs[0].bold);
            assert_eq!(runs[0].color, Color32::from_rgb(0x00, 0xAA, 0x00));
            assert!((runs[0].size - 18.0).abs() < 0.01);
            assert_eq!(runs[1].text, "State B");
            assert!(runs[1].italic);
            assert!(!runs[1].bold);
        }
        other => panic!("expected Visual::Text, got {other:?}"),
    }
}

#[test]
fn m110_s1_button_state_contrast_renders_fixed_run_color() {
    let mut course = single_object_course(serde_json::json!({
        "id": "btn-1",
        "name": "Next",
        "frame": { "x": 10, "y": 10, "w": 120, "h": 40 },
        "kind": {
            "type": "button",
            "label": "Next",
            "fill": "#123456",
            "style": { "font": "Inter", "size": 18, "color": "#FAFAFA" }
        },
        "states": [{ "name": "selected", "fill": "#2E6F9E" }]
    }));
    let new_theme = coursecraft_course::Theme {
        accent: coursecraft_course::Color("#FEF08A".into()),
        background: coursecraft_course::Color("#101010".into()),
        text: coursecraft_course::Color("#EEEEEE".into()),
        ..course.theme.clone()
    };
    let (out, report) = coursecraft_course::apply_theme(&course, &new_theme).expect("apply");
    assert_eq!(report.contrast_fixes, 1);
    course = out;
    let obj = &course.scenes[0].slides[0].objects[0];
    let composed =
        compose_object_with_theme(obj, "selected", Some(&course.theme)).expect("selected");
    match composed.visual {
        Visual::Button { runs, .. } => {
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].text, "Next");
            assert_eq!(runs[0].color, Color32::from_rgb(0x10, 0x10, 0x10));
        }
        other => panic!("expected Visual::Button, got {other:?}"),
    }
}
