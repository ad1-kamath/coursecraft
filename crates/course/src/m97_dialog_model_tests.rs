//! M97 T1: dialog layer model, validation and logic guard.

use crate::{Course, Layer, LayerPresentation, Severity};

fn dialog_course(label: Option<&str>, description: Option<&str>, foreign_layer: bool) -> Course {
    let mut layer = serde_json::json!({
        "id": "dlg",
        "name": "Dialog",
        "duration_ms": 5000,
        "presentation": "dialog",
        "objects": [
            {
                "id": "dlg-title",
                "kind": { "type": "text", "text": "Dialog title" },
                "frame": { "x": 100, "y": 100, "w": 300, "h": 40 }
            },
            {
                "id": "dlg-body",
                "kind": { "type": "text", "text": "Dialog body" },
                "frame": { "x": 100, "y": 150, "w": 300, "h": 80 }
            }
        ]
    });
    if let Some(map) = layer.as_object_mut() {
        if let Some(label) = label {
            map.insert("dialog_label".into(), serde_json::json!(label));
        }
        if let Some(description) = description {
            map.insert("dialog_description".into(), serde_json::json!(description));
        }
    }

    let mut layers = vec![layer];
    let mut triggers = vec![
        serde_json::json!({
            "when": { "event": "click", "object": "base-open" },
            "action": { "action": "show_layer", "layer": "dlg" }
        }),
        serde_json::json!({
            "when": { "event": "click", "object": "base-open" },
            "action": { "action": "complete_course", "status": "completed" }
        }),
    ];
    if foreign_layer {
        layers.push(serde_json::json!({
            "id": "other",
            "name": "Other",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "other-title",
                    "kind": { "type": "text", "text": "Other" },
                    "frame": { "x": 10, "y": 10, "w": 100, "h": 30 }
                }
            ]
        }));
        triggers.push(serde_json::json!({
            "when": { "event": "timeline_starts" },
            "action": { "action": "show_layer", "layer": "other" }
        }));
    }

    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "m97-dialog",
        "title": "M97 dialog",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "base-open",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 40, "y": 40, "w": 120, "h": 40 }
                    }
                ],
                "triggers": triggers,
                "layers": layers
            }]
        }]
    });
    Course::from_json(&raw.to_string()).expect("course loads")
}

fn trap_course(presentation: &str) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "m97-trap",
        "title": "M97 trap",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "base-open",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 40, "y": 40, "w": 120, "h": 40 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "base-open" },
                        "action": { "action": "show_layer", "layer": "modal" }
                    }
                ],
                "layers": [{
                    "id": "modal",
                    "name": "Modal",
                    "duration_ms": 5000,
                    "prevent_base_clicks": true,
                    "presentation": presentation
                }]
            }]
        }]
    });
    Course::from_json(&raw.to_string()).expect("course loads")
}

#[test]
fn m97_t1_standard_layer_omits_dialog_fields_on_serialize() {
    let layer = Layer {
        id: "l1".into(),
        name: "Layer".into(),
        duration_ms: 5000,
        objects: Vec::new(),
        triggers: Vec::new(),
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: crate::SeekMode::Auto,
        revisit: crate::RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    };
    let value = serde_json::to_value(&layer).expect("layer serialises");
    let map = value.as_object().expect("object");
    assert!(!map.contains_key("presentation"));
    assert!(!map.contains_key("dialog_label"));
    assert!(!map.contains_key("dialog_description"));
    assert!(!layer.is_dialog());
    assert!(!layer.pauses_base_timeline());
    assert!(!layer.prevents_base_clicks());

    let legacy: Layer =
        serde_json::from_value(serde_json::json!({ "id": "l1", "name": "Layer" })).expect("loads");
    assert_eq!(legacy.presentation, LayerPresentation::Standard);
    assert!(legacy.dialog_label.is_none());
    assert!(legacy.dialog_description.is_none());
}

#[test]
fn m97_t1_dialog_layer_round_trips_with_label_and_description() {
    let raw = serde_json::json!({
        "id": "dlg",
        "name": "Dialog",
        "duration_ms": 5000,
        "objects": [],
        "triggers": [],
        "hide_other_layers": true,
        "pause_base_timeline": false,
        "prevent_base_clicks": false,
        "hide_base_objects": false,
        "hide_when_timeline_ends": false,
        "allow_seek": "auto",
        "revisit": "auto",
        "presentation": "dialog",
        "dialog_label": "dlg-title",
        "dialog_description": "dlg-body"
    });
    let layer: Layer = serde_json::from_value(raw).expect("dialog layer loads");
    assert_eq!(layer.presentation, LayerPresentation::Dialog);
    assert_eq!(layer.dialog_label.as_deref(), Some("dlg-title"));
    assert_eq!(layer.dialog_description.as_deref(), Some("dlg-body"));
    assert!(layer.is_dialog());
    assert!(layer.pauses_base_timeline());
    assert!(layer.prevents_base_clicks());

    let saved = serde_json::to_value(&layer).expect("dialog layer serialises");
    assert_eq!(saved["presentation"], "dialog");
    assert_eq!(saved["dialog_label"], "dlg-title");
    assert_eq!(saved["dialog_description"], "dlg-body");
    let again: Layer = serde_json::from_value(saved).expect("dialog layer reloads");
    assert_eq!(layer, again);
}

#[test]
fn m97_t1_validation_accepts_same_layer_dialog_ids() {
    let course = dialog_course(Some("dlg-title"), Some("dlg-body"), false);
    let issues = course.validate();
    assert!(issues.is_empty(), "{issues:#?}");
}

#[test]
fn m97_t1_validation_warns_on_missing_or_foreign_dialog_ids() {
    let base_and_missing = dialog_course(Some("base-open"), Some("ghost"), false);
    let issues = base_and_missing.validate();
    let label_warning = issues
        .iter()
        .find(|i| i.path.ends_with("/dialog_label"))
        .expect("dialog_label warning");
    assert_eq!(label_warning.severity, Severity::Warning);
    assert!(label_warning.message.contains("\"base-open\""));
    let description_warning = issues
        .iter()
        .find(|i| i.path.ends_with("/dialog_description"))
        .expect("dialog_description warning");
    assert_eq!(description_warning.severity, Severity::Warning);
    assert!(description_warning.message.contains("\"ghost\""));
    assert!(issues.iter().all(|i| i.severity != Severity::Error));
    assert!(base_and_missing.is_playable());

    let foreign = dialog_course(Some("dlg-title"), Some("other-title"), true);
    let issues = foreign.validate();
    let description_warning = issues
        .iter()
        .find(|i| i.path.ends_with("/dialog_description"))
        .expect("foreign description warning");
    assert_eq!(description_warning.severity, Severity::Warning);
    assert!(description_warning.message.contains("\"other-title\""));
    assert!(issues.iter().all(|i| i.severity != Severity::Error));
    assert!(foreign.is_playable());
}

#[test]
fn m97_t1_logic_guard_does_not_flag_dialog_layer_as_trap() {
    let dialog = trap_course("dialog");
    assert!(
        dialog
            .validate()
            .iter()
            .all(|i| !i.message.contains("blocks clicks on the slide")),
        "{:#?}",
        dialog.validate()
    );

    let standard = trap_course("standard");
    assert!(
        standard
            .validate()
            .iter()
            .any(|i| i.message.contains("blocks clicks on the slide")),
        "standard modal layer should still warn"
    );
}
