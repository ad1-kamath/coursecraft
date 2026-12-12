//! Bug hunt Part A (States, Layers, Gradients) — course model & validation proofs.

use crate::{Course, Severity, normalize_rotation};
use serde_json::json;

fn has_error(course: &Course) -> bool {
    course
        .validate()
        .iter()
        .any(|issue| issue.severity == Severity::Error)
}

#[test]
fn state_text_style_and_run_accept_absurd_font_sizes() {
    let raw = json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Absurd state text sizes",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "shp1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#3B82F6",
                        "text": { "text": "Hello" }
                    },
                    "states": [
                        {
                            "name": "neg_style",
                            "text_style": { "size": -50.0, "color": "#000000" }
                        },
                        {
                            "name": "huge_style",
                            "text_style": { "size": 1e30, "color": "#000000" }
                        },
                        {
                            "name": "neg_run",
                            "text": "Hi",
                            "runs": [{ "text": "Hi", "size": -100.0 }]
                        },
                        {
                            "name": "extra_huge_text",
                            "extras": [{
                                "id": "ex1",
                                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 },
                                "kind": {
                                    "type": "text",
                                    "text": "Badge",
                                    "style": { "size": 1e30, "color": "#000000" }
                                }
                            }]
                        }
                    ]
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("deserializes");
    assert!(
        has_error(&course),
        "validation should reject negative and 1e30 font sizes in state text_style, runs, and state extras, got: {:?}",
        course.validate()
    );
}

#[test]
fn empty_and_huge_state_names_pass_validation_without_error() {
    let huge = "x".repeat(100_000);
    let raw = json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Hostile state names",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "shp1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                    "states": [
                        { "name": "" },
                        { "name": "   " },
                        { "name": huge }
                    ]
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("deserializes");
    assert!(
        has_error(&course),
        "validation should error on empty, whitespace-only, and 100,000-char state names, got: {:?}",
        course.validate()
    );
}

#[test]
fn normalize_rotation_tiny_negative_produces_invalid_360() {
    let r = normalize_rotation(-1e-20_f32);
    assert!(
        (0.0..360.0).contains(&r),
        "normalize_rotation(-1e-20) must be strictly in 0.0..360.0, got {r}"
    );
}

#[test]
fn empty_layer_name_passes_validation_without_error() {
    let raw = json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Empty layer name",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "layers": [{ "id": "l1", "name": "" }]
            }]
        }]
    });
    // Course::validate() strictly rejects empty layer names when bypassing from_json,
    // while Course::from_json() repairs legacy empty layer names to "Layer N" so
    // previously saved courses remain playable.
    let direct: Course = serde_json::from_str(&raw.to_string()).expect("deserializes");
    assert!(
        has_error(&direct),
        "validation should reject an empty layer name, got: {:?}",
        direct.validate()
    );
    let repaired = Course::from_json(&raw.to_string()).expect("deserializes and repairs");
    assert_eq!(repaired.scenes[0].slides[0].layers[0].name, "Layer 1");
    assert!(!has_error(&repaired), "repaired course should validate");
}

#[test]
fn gradient_deserialization_and_validation_guard_stops_and_angles() {
    // 0 stops and 1 stop are rejected by validation; > MAX_GRADIENT_STOPS is capped on load.
    for style in [
        json!({ "type": "linear", "angle": 0.0, "stops": [] }),
        json!({ "type": "linear", "angle": 0.0, "stops": [{ "color": "#FF0000", "position": 0.0 }] }),
    ] {
        let raw = json!({
            "schema_version": 1,
            "id": "c1",
            "title": "Bad gradient stops",
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "shp1",
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#3B82F6",
                            "fill_style": style
                        }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&raw.to_string()).expect("deserializes");
        assert!(has_error(&course), "expected error for {style}");
    }

    // Out-of-range stop positions and angles are clamped/normalised cleanly on load.
    let raw = json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Clamped gradient",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "shp1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#3B82F6",
                        "fill_style": {
                            "type": "linear",
                            "angle": 360.0,
                            "stops": [
                                { "color": "#FF0000", "position": -0.5 },
                                { "color": "#0000FF", "position": 1.5 }
                            ]
                        }
                    }
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("deserializes");
    assert!(!has_error(&course));
}
