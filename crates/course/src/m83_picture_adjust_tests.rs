use crate::{Color, Course, ObjectKind, PictureAdjust, Recolor};
use serde_json::json;

fn course_with_adjust(adjust: serde_json::Value) -> String {
    let mut kind = json!({ "type": "image", "src": "media/pic.png", "alt": "A picture" });
    if !adjust.is_null() {
        kind["adjust"] = adjust;
    }
    json!({
        "schema_version": 1,
        "id": "c-m83",
        "title": "M83",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1", "title": "Scene",
            "slides": [{
                "id": "s1", "title": "One",
                "objects": [{
                    "id": "pic", "frame": { "x": 0, "y": 0, "w": 200, "h": 100 }, "kind": kind
                }]
            }]
        }]
    })
    .to_string()
}

fn adjust_of(course: &Course) -> Option<PictureAdjust> {
    let slide = course.slide("s1")?;
    match &slide.object("pic")?.0.kind {
        ObjectKind::Image { adjust, .. } => adjust.clone(),
        _ => None,
    }
}

#[test]
fn adjust_round_trips_and_is_omitted_when_unset() {
    let plain = Course::from_json(&course_with_adjust(serde_json::Value::Null)).expect("loads");
    assert!(adjust_of(&plain).is_none());
    assert!(!plain.to_json().expect("saves").contains("adjust"));

    let styled = Course::from_json(&course_with_adjust(json!({
        "brightness": 0.2,
        "contrast": -0.3,
        "recolor": { "type": "duotone", "color": "#336699" }
    })))
    .expect("loads");
    let saved = styled.to_json().expect("saves");
    assert!(saved.contains("\"duotone\""));
    let reloaded = Course::from_json(&saved).expect("reloads");
    assert_eq!(reloaded, styled);
    assert_eq!(reloaded.to_json().expect("saves"), saved);
    let adjust = adjust_of(&reloaded).expect("adjust");
    assert!((adjust.brightness - 0.2).abs() < 1e-6);
    assert_eq!(
        adjust.recolor,
        Recolor::Duotone {
            color: Color("#336699".into())
        }
    );
}

#[test]
fn recolor_none_is_not_written() {
    let course = Course::from_json(&course_with_adjust(json!({ "brightness": 0.1 }))).expect("ok");
    let saved = course.to_json().expect("saves");
    assert!(saved.contains("brightness"));
    assert!(!saved.contains("recolor"));
}

#[test]
fn hostile_amounts_are_capped_when_loaded() {
    let course = Course::from_json(&course_with_adjust(json!({
        "brightness": 9000.0, "contrast": -9000.0
    })))
    .expect("loads");
    let adjust = adjust_of(&course).expect("adjust");
    assert_eq!(adjust.brightness, 1.0);
    assert_eq!(adjust.contrast, -1.0);
    assert!(course.first_error().is_none());
}

#[test]
fn unknown_recolor_and_stray_fields_are_refused() {
    assert!(
        Course::from_json(&course_with_adjust(
            json!({ "recolor": { "type": "neon" } })
        ))
        .is_err()
    );
    assert!(Course::from_json(&course_with_adjust(json!({ "sparkle": 1 }))).is_err());
}

#[test]
fn validation_flags_out_of_range_values_set_by_code() {
    let mut course =
        Course::from_json(&course_with_adjust(json!({ "brightness": 0.1 }))).expect("loads");
    assert!(course.first_error().is_none());
    for bad in [
        PictureAdjust {
            brightness: f32::NAN,
            ..PictureAdjust::default()
        },
        PictureAdjust {
            contrast: 4.0,
            ..PictureAdjust::default()
        },
        PictureAdjust {
            recolor: Recolor::Duotone {
                color: Color("blue-ish".into()),
            },
            ..PictureAdjust::default()
        },
    ] {
        let slide = course.scenes[0].slides.first_mut().expect("slide");
        if let Some(object) = slide.objects.first_mut()
            && let ObjectKind::Image { adjust, .. } = &mut object.kind
        {
            *adjust = Some(bad);
        }
        assert!(course.first_error().is_some());
    }
}

#[test]
fn identity_detection() {
    assert!(PictureAdjust::default().is_identity());
    assert!(
        !PictureAdjust {
            recolor: Recolor::Sepia,
            ..PictureAdjust::default()
        }
        .is_identity()
    );
    assert!(
        !PictureAdjust {
            brightness: 0.1,
            ..PictureAdjust::default()
        }
        .is_identity()
    );
}

fn effects_of(course: &Course) -> (Option<crate::Reflection>, Option<f32>) {
    let slide = course.slide("s1").expect("slide");
    match &slide.object("pic").expect("pic").0.kind {
        ObjectKind::Image {
            reflection,
            soft_edge,
            ..
        } => (reflection.clone(), *soft_edge),
        _ => (None, None),
    }
}

fn course_with_effects(extra: serde_json::Value) -> String {
    let mut text: serde_json::Value =
        serde_json::from_str(&course_with_adjust(serde_json::Value::Null)).expect("json");
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            text["scenes"][0]["slides"][0]["objects"][0]["kind"][k] = v.clone();
        }
    }
    text.to_string()
}

#[test]
fn reflection_and_soft_edge_round_trip_and_are_omitted_when_unset() {
    let plain = Course::from_json(&course_with_effects(json!({}))).expect("loads");
    let saved = plain.to_json().expect("saves");
    assert!(!saved.contains("reflection") && !saved.contains("soft_edge"));
    let styled = Course::from_json(&course_with_effects(json!({
        "reflection": { "size": 0.4, "opacity": 0.7, "gap": 6, "blur": 2 },
        "soft_edge": 15
    })))
    .expect("loads");
    let saved = styled.to_json().expect("saves");
    let reloaded = Course::from_json(&saved).expect("reloads");
    assert_eq!(reloaded, styled);
    let (reflection, soft) = effects_of(&reloaded);
    assert_eq!(soft, Some(15.0));
    assert!((reflection.expect("reflection").size - 0.4).abs() < 1e-6);
}

#[test]
fn hostile_reflection_and_soft_edge_are_capped_when_loaded() {
    let course = Course::from_json(&course_with_effects(json!({
        "reflection": { "size": 9000.0, "opacity": -9.0, "gap": 1.0e30, "blur": 1.0e30 },
        "soft_edge": 1.0e30
    })))
    .expect("loads");
    let (reflection, soft) = effects_of(&course);
    let r = reflection.expect("reflection");
    assert_eq!((r.size, r.opacity, r.gap, r.blur), (1.0, 0.0, 200.0, 50.0));
    assert_eq!(soft, Some(200.0));
    let tiny = Course::from_json(&course_with_effects(json!({
        "reflection": { "size": 0.0 }, "soft_edge": -5.0
    })))
    .expect("loads");
    let (reflection, soft) = effects_of(&tiny);
    assert!((reflection.expect("reflection").size - 0.05).abs() < 1e-6);
    assert_eq!(soft, Some(0.0));
    assert!(course.first_error().is_none() && tiny.first_error().is_none());
}

#[test]
fn validation_rejects_values_set_outside_the_range_in_code() {
    let mut course = Course::from_json(&course_with_effects(json!({}))).expect("loads");
    if let Some(slide) = course.scenes.first_mut().and_then(|s| s.slides.first_mut())
        && let Some(object) = slide.objects.first_mut()
        && let ObjectKind::Image {
            reflection,
            soft_edge,
            ..
        } = &mut object.kind
    {
        *reflection = Some(crate::Reflection {
            size: 5.0,
            ..crate::Reflection::default()
        });
        *soft_edge = Some(f32::NAN);
    }
    assert!(course.first_error().is_some());
}
