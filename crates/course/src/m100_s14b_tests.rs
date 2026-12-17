//! M100 s14b: off-slide reachability, once-per-slide notes and hostile input.

use crate::{
    Action, AuditSeverity, Course, Event, Object, ObjectKind, PlaceholderKind, Point, Severity,
    Trigger,
};
use serde_json::json;

fn base_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m100-s14b",
            "title": "Off-slide notes",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "slide1",
                    "title": "Slide 1",
                    "background": "#FFFFFF",
                    "objects": [{
                        "id": "inside",
                        "name": "Inside",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                        "frame": { "x": 100, "y": 100, "w": 100, "h": 80 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid base course")
}

fn shape_from_json(value: serde_json::Value) -> Object {
    serde_json::from_value(value).expect("valid object json")
}

fn object_mut<'a>(slide: &'a mut crate::Slide, id: &str) -> Option<&'a mut Object> {
    slide
        .objects
        .iter_mut()
        .chain(
            slide
                .layers
                .iter_mut()
                .flat_map(|layer| layer.objects.iter_mut()),
        )
        .find(|object| object.id == id)
}

#[test]
fn m100_s14b_off_slide_listed_once_per_slide_as_note_not_blocking_publish() {
    let mut course = base_course();
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(shape_from_json(json!({
        "id": "base_off",
        "name": "Base Draft",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": -200, "y": 100, "w": 100, "h": 100 }
    })));
    slide.objects.push(shape_from_json(json!({
        "id": "partial",
        "name": "Partly On",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": -50, "y": 100, "w": 100, "h": 100 }
    })));
    let mut layer: crate::Layer = serde_json::from_value(json!({
        "id": "layer1",
        "name": "Layer 1",
        "objects": [{
            "id": "layer_off",
            "name": "Layer Draft",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": 1400, "y": 100, "w": 100, "h": 100 }
        }]
    }))
    .expect("valid layer");
    layer.triggers.clear();
    slide.layers.push(layer);

    assert!(course.is_playable(), "notes must never block publishing");
    let notes: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|issue| issue.severity == Severity::Note)
        .collect();
    assert_eq!(notes.len(), 1, "one note per slide: {notes:#?}");
    let note = &notes[0];
    assert_eq!(note.path, "/scenes/0/slides/0");
    assert_eq!(note.objects, vec!["base_off", "layer_off"]);
    assert!(
        note.message.contains("2 objects are off the slide"),
        "unexpected note message: {}",
        note.message
    );
    assert!(!note.message.contains("Partly On"));
    assert!(!note.message.contains("partial"));

    let report = course.audit();
    let findings: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.check == "off-slide-objects")
        .collect();
    assert_eq!(findings.len(), 1, "one finding per slide: {findings:#?}");
    let finding = findings[0];
    assert_eq!(finding.severity, AuditSeverity::Note);
    assert_eq!(finding.criterion, "2.4.3");
    assert_eq!(finding.slide.as_deref(), Some("slide1"));
    assert_eq!(finding.object, None);
    assert_eq!(finding.objects, vec!["base_off", "layer_off"]);
    assert!(finding.message.contains("2 objects are off the slide"));
    assert_eq!(
        finding.fix,
        "Move the object onto the slide, hide it in the editor, or remove it if it is a draft."
    );
}

#[test]
fn m100_s14b_reachable_by_motion_path_trigger_or_state_is_excluded() {
    let mut course = base_course();
    {
        let slide = &mut course.scenes[0].slides[0];
        slide.objects.push(shape_from_json(json!({
                "id": "timeline_move",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -300, "y": 100, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "p1",
                "points": [{ "x": 0, "y": 0 }, { "x": 500, "y": 0 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "trigger_move",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": 1400, "y": 100, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "p2",
                "points": [{ "x": 0, "y": 0 }, { "x": -500, "y": 0 }],
                "duration_ms": 1000
            }]
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "state_move",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -300, "y": 400, "w": 100, "h": 100 },
            "states": [{
                "name": "on_slide",
                "frame": { "x": 400, "y": 400, "w": 100, "h": 100 }
            }]
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "stranded",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": 600, "w": 100, "h": 100 }
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "path_stays_off",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -400, "y": -300, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "p3",
                "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
        slide.triggers.push(Trigger {
            action: Action::MoveOnPath {
                object: "trigger_move".to_owned(),
                path: "p2".to_owned(),
            },
            when: Event::TimelineStarts { layer: None },
            condition: None,
            disabled: false,
        });
        slide.triggers.push(Trigger {
            action: Action::ChangeState {
                object: "state_move".to_owned(),
                state: "on_slide".to_owned(),
            },
            when: Event::Click {
                object: "inside".to_owned(),
            },
            condition: None,
            disabled: false,
        });
    }

    let slide = &course.scenes[0].slides[0];
    let listed: Vec<String> = crate::off_slide_unreachable_objects(&course, slide)
        .into_iter()
        .map(|object| object.id)
        .collect();
    assert_eq!(
        listed,
        vec!["stranded".to_owned(), "path_stays_off".to_owned()],
        "only truly stranded objects are listed"
    );
    let note = course
        .validate()
        .into_iter()
        .find(|issue| issue.severity == Severity::Note)
        .expect("off-slide note");
    assert_eq!(note.objects, listed);
    let finding = course
        .audit()
        .findings
        .into_iter()
        .find(|finding| finding.check == "off-slide-objects")
        .expect("off-slide audit finding");
    assert_eq!(finding.objects, listed);
}

#[test]
fn m100_s14b_hostile_coords_and_hidden_or_audio_objects_safe() {
    let mut course = base_course();
    {
        let slide = &mut course.scenes[0].slides[0];

        // Kinds that must be skipped even when parked completely off the slide.
        slide.objects.push(shape_from_json(json!({
            "id": "off_audio",
            "kind": { "type": "audio", "src": "media/welcome.mp3" },
            "frame": { "x": -500, "y": -500, "w": 40, "h": 40 }
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "off_spotlight",
            "kind": { "type": "spotlight" },
            "frame": { "x": -500, "y": -500, "w": 40, "h": 40 }
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "off_placeholder",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": -500, "w": 40, "h": 40 }
        })));
        object_mut(slide, "off_placeholder")
            .expect("placeholder")
            .placeholder = Some(PlaceholderKind::Text);
        slide.objects.push(shape_from_json(json!({
            "id": "off_panel_child",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": -500, "w": 40, "h": 40 },
            "panel": "some_panel"
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "off_hidden",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": -500, "w": 40, "h": 40 },
            "editor_hidden": true
        })));

        // Hostile coordinates: non-finite frames and path points, plus huge values.
        slide.objects.push(shape_from_json(json!({
            "id": "nan_frame",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -200, "y": -200, "w": 100, "h": 80 }
        })));
        object_mut(slide, "nan_frame").expect("nan frame").frame.x = f32::NAN;
        slide.objects.push(shape_from_json(json!({
            "id": "huge_frame",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -1.0e30, "y": -1.0e30, "w": 100, "h": 80 }
        })));
        slide.objects.push(shape_from_json(json!({
            "id": "hostile_path",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": 600, "w": 100, "h": 80 },
            "motion_paths": [{
                "id": "bad",
                "points": [{ "x": 0, "y": 0 }, { "x": 10, "y": 10 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
        if let Some(object) = object_mut(slide, "hostile_path") {
            object.motion_paths[0].points[1] = Point {
                x: f32::NAN,
                y: f32::INFINITY,
            };
        }
    }

    let slide = &course.scenes[0].slides[0];
    let listed: Vec<String> = crate::off_slide_unreachable_objects(&course, slide)
        .into_iter()
        .map(|object| object.id)
        .collect();
    for skipped in [
        "off_audio",
        "off_spotlight",
        "off_placeholder",
        "off_panel_child",
        "off_hidden",
        "nan_frame",
        "inside",
    ] {
        assert!(
            !listed.contains(&skipped.to_owned()),
            "{skipped} must not be listed: {listed:?}"
        );
    }
    assert!(
        listed.contains(&"huge_frame".to_owned()),
        "finite huge-coordinate objects are handled safely: {listed:?}"
    );
    assert!(
        listed.contains(&"hostile_path".to_owned()),
        "non-finite path points must not falsely mark an off-slide object reachable: {listed:?}"
    );

    // Validation and the audit must also survive hostile input without panicking.
    let _ = course.validate();
    let _ = course.audit();
    assert!(matches!(
        slide.objects.first().map(|o| &o.kind),
        Some(ObjectKind::Shape { .. })
    ));
}

#[test]
fn m100_s14b_hostile_path_and_state_do_not_hide_off_slide_object() {
    let mut course = base_course();
    {
        let slide = &mut course.scenes[0].slides[0];

        // Overflowing relative path arithmetic (-1e38 + -1e38 -> -Infinity in f32).
        slide.objects.push(shape_from_json(json!({
            "id": "overflow_path",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -1.0e38, "y": 100, "w": 100, "h": 80 },
            "motion_paths": [{
                "id": "p_over",
                "points": [{ "x": 0, "y": 0 }, { "x": -1.0e38, "y": 0 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));

        // Huge finite frame whose center x + w * 0.5 overflows f32.
        slide.objects.push(shape_from_json(json!({
            "id": "huge_center_overflow",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": 3.0e38, "y": 100, "w": 2.0e38, "h": 80 }
        })));

        // Reachable state with non-finite frame coordinates must not hide off-slide object.
        slide.objects.push(shape_from_json(json!({
            "id": "nan_state",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -500, "y": 100, "w": 100, "h": 80 },
            "states": [{
                "name": "broken",
                "frame": { "x": 100, "y": 100, "w": 100, "h": 80 }
            }]
        })));
        if let Some(object) = object_mut(slide, "nan_state")
            && let Some(frame) = object.states[0].frame.as_mut()
        {
            frame.x = f32::NAN;
        }
        slide.triggers.push(Trigger {
            action: Action::ChangeState {
                object: "nan_state".to_owned(),
                state: "broken".to_owned(),
            },
            when: Event::Click {
                object: "inside".to_owned(),
            },
            condition: None,
            disabled: false,
        });

        // A non-finite resting point on an earlier path must not poison base_offset
        // for a later relative timeline path that genuinely brings the object on-slide.
        slide.objects.push(shape_from_json(json!({
            "id": "second_path_reaches",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -300, "y": 100, "w": 100, "h": 80 },
            "motion_paths": [
                {
                    "id": "p_nan",
                    "points": [{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }],
                    "start_ms": 0,
                    "duration_ms": 500
                },
                {
                    "id": "p_good",
                    "points": [{ "x": 0, "y": 0 }, { "x": 500, "y": 0 }],
                    "start_ms": 500,
                    "duration_ms": 500
                }
            ]
        })));
        if let Some(object) = object_mut(slide, "second_path_reaches") {
            object.motion_paths[0].points[1].x = f32::NAN;
        }
    }

    let slide = &course.scenes[0].slides[0];
    let listed: Vec<String> = crate::off_slide_unreachable_objects(&course, slide)
        .into_iter()
        .map(|object| object.id)
        .collect();
    assert_eq!(
        listed,
        vec![
            "overflow_path".to_owned(),
            "huge_center_overflow".to_owned(),
            "nan_state".to_owned(),
        ],
        "hostile path/state coordinates must not falsely hide off-slide objects: {listed:?}"
    );
}

#[test]
fn m100_s14b_straight_fly_across_motion_path_is_excluded() {
    let mut course = base_course();
    {
        let slide = &mut course.scenes[0].slides[0];
        // Starts off the left edge and flies straight across the slide to off the right edge.
        slide.objects.push(shape_from_json(json!({
            "id": "fly_across",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -200, "y": 300, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "across",
                "points": [{ "x": 0, "y": 0 }, { "x": 1700, "y": 0 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
        // Starts off top-left and flies straight horizontally above the slide.
        slide.objects.push(shape_from_json(json!({
            "id": "fly_above",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -400, "y": -300, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "above",
                "points": [{ "x": 0, "y": 0 }, { "x": 2000, "y": 0 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
        // Grazes the top-left corner (0, 0) without ever entering the slide interior.
        slide.objects.push(shape_from_json(json!({
            "id": "graze_corner",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": -100, "y": -100, "w": 100, "h": 100 },
            "motion_paths": [{
                "id": "graze",
                "points": [{ "x": -100, "y": 100 }, { "x": 100, "y": -100 }],
                "start_ms": 0,
                "duration_ms": 1000
            }]
        })));
    }

    let slide = &course.scenes[0].slides[0];
    let listed: Vec<String> = crate::off_slide_unreachable_objects(&course, slide)
        .into_iter()
        .map(|object| object.id)
        .collect();
    assert_eq!(
        listed,
        vec!["fly_above".to_owned(), "graze_corner".to_owned()],
        "straight fly-across path reaches the slide, while above-slide and corner-grazing stay off-slide: {listed:?}"
    );
}
