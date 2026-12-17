//! M100 s5: `theme.set_color_slot` recolour, alpha keeping, unset slots and ambiguity.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Color, Course, ThemeColorSlot};
use serde_json::{Value as Json, json};

use crate::Session;

fn run(s: &mut Session, id: &str, params: Json) -> Json {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn course() -> Course {
    let doc = json!({
        "schema_version": 1,
        "id": "slots-engine",
        "title": "Slots Engine",
        "theme": {
            "accent": "#336699",
            "background": "#FFFFFF",
            "text": "#1F1F1F",
            "accent_2": "#336699",
            "palette": [{ "id": "brand", "name": "Brand", "color": "#336699" }]
        },
        "scenes": [{
            "id": "scene",
            "title": "Scene",
            "slides": [{
                "id": "slide",
                "title": "Slide",
                "objects": [
                    {
                        "id": "text",
                        "kind": {
                            "type": "text",
                            "text": "Hello",
                            "style": { "size": 20, "color": "#336699" },
                            "runs": [
                                { "text": "Hello", "color": "#33669980" },
                                { "text": " plain" }
                            ]
                        },
                        "frame": { "x": 10, "y": 10, "w": 300, "h": 60 }
                    },
                    {
                        "id": "box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 10, "y": 100, "w": 120, "h": 80 }
                    }
                ]
            }]
        }]
    });
    Course::from_json(&doc.to_string()).expect("course parses")
}

fn object_text_style(course: &Course) -> Color {
    let object = course
        .scenes
        .iter()
        .flat_map(|scene| scene.slides.iter())
        .find_map(|slide| slide.object("text"))
        .map(|(object, _)| object)
        .expect("text object");
    match &object.kind {
        coursecraft_course::ObjectKind::Text { style, .. } => style.color.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

fn run_colors(course: &Course) -> Vec<String> {
    let object = course
        .scenes
        .iter()
        .flat_map(|scene| scene.slides.iter())
        .find_map(|slide| slide.object("text"))
        .map(|(object, _)| object)
        .expect("text object");
    match &object.kind {
        coursecraft_course::ObjectKind::Text { runs, .. } => runs
            .iter()
            .filter_map(|r| r.color.as_ref().map(|c| c.0.clone()))
            .collect(),
        other => panic!("expected text, got {other:?}"),
    }
}

fn box_fill(course: &Course) -> Color {
    let object = course
        .scenes
        .iter()
        .flat_map(|scene| scene.slides.iter())
        .find_map(|slide| slide.object("box"))
        .map(|(object, _)| object)
        .expect("box object");
    match &object.kind {
        coursecraft_course::ObjectKind::Shape { fill, .. } => fill.clone(),
        other => panic!("expected shape, got {other:?}"),
    }
}

fn check_unset_slot(s: &mut Session) {
    // Setting an unset slot changes nothing else and recolours no object use.
    let before = s.course.clone();
    let result = run(
        s,
        "theme.set_color_slot",
        json!({ "slot": "accent_3", "color": "#00AA55" }),
    );
    assert_eq!(result["changed"], 0, "{result}");
    assert_eq!(result["ambiguous"], false, "{result}");
    assert_eq!(
        s.course.theme.slot(ThemeColorSlot::Accent3),
        Some(&Color("#00AA55".into()))
    );
    assert_eq!(object_text_style(&s.course), object_text_style(&before));
    assert_eq!(run_colors(&s.course), run_colors(&before));
    assert_eq!(box_fill(&s.course), box_fill(&before));
}

fn check_recolor_ambiguous(s: &mut Session) {
    // The old slot colour is shared with accent_2 and a palette entry, so
    // recolouring is ambiguous: those values stay, object uses change and keep
    // their alpha, and the whole edit is one undo step.
    let undo_before = s.undo_len();
    let result = run(
        s,
        "theme.set_color_slot",
        json!({ "slot": "accent_2", "color": "#445566" }),
    );
    let changed = result["changed"].as_u64().expect("changed count");
    assert!(changed >= 3, "object uses are counted: {result}");
    assert_eq!(result["ambiguous"], true, "{result}");
    assert_eq!(s.undo_len(), undo_before + 1, "one undo step");
    assert_eq!(
        s.course.theme.accent_2,
        Some(Color("#445566".into())),
        "the target slot takes the new colour"
    );
    assert_eq!(
        s.course.theme.accent,
        Color("#336699".into()),
        "the other slot keeps its own value"
    );
    assert_eq!(
        s.course.theme.palette[0].color,
        Color("#336699".into()),
        "the palette entry keeps its own value"
    );
    assert_eq!(object_text_style(&s.course), Color("#445566".into()));
    assert_eq!(run_colors(&s.course), vec!["#44556680".to_string()]);
    assert_eq!(box_fill(&s.course), Color("#445566".into()));

    s.undo().expect("undo");
    assert_eq!(s.course.theme.accent, Color("#336699".into()));
    assert_eq!(s.course.theme.accent_2, Some(Color("#336699".into())));
    assert_eq!(object_text_style(&s.course), Color("#336699".into()));
    assert_eq!(run_colors(&s.course), vec!["#33669980".to_string()]);
    assert_eq!(box_fill(&s.course), Color("#336699".into()));
}

fn check_recolor_false_and_clear(s: &mut Session) {
    // recolor: false updates only the slot.
    let result = run(
        s,
        "theme.set_color_slot",
        json!({ "slot": "accent_2", "color": "#445566", "recolor": false }),
    );
    assert_eq!(result["changed"], 0, "{result}");
    assert_eq!(s.course.theme.accent_2, Some(Color("#445566".into())));
    assert_eq!(object_text_style(&s.course), Color("#336699".into()));
    s.undo().expect("undo recolor false");
    assert_eq!(s.course.theme.accent_2, Some(Color("#336699".into())));

    // Clearing a slot with null leaves objects alone; clearing an unset slot
    // changes nothing.
    let result = run(
        s,
        "theme.set_color_slot",
        json!({ "slot": "accent_3", "color": null }),
    );
    assert_eq!(result["changed"], 0, "{result}");
    assert_eq!(s.course.theme.slot(ThemeColorSlot::Accent3), None);
    let result = run(
        s,
        "theme.set_color_slot",
        json!({ "slot": "accent_3", "color": null }),
    );
    assert_eq!(result["changed"], 0, "{result}");
}

fn check_course_set_theme_and_hostile_args(s: &mut Session) {
    // course.set_theme accepts the slot keys and null to clear them.
    run(
        s,
        "course.set_theme",
        json!({ "link": "#22AA44", "text_2": "#111111" }),
    );
    assert_eq!(s.course.theme.link, Some(Color("#22AA44".into())));
    assert_eq!(s.course.theme.text_2, Some(Color("#111111".into())));
    run(s, "course.set_theme", json!({ "text_2": null }));
    assert_eq!(s.course.theme.text_2, None);

    // Hostile arguments fail cleanly instead of panicking.
    assert!(
        s.execute(
            "theme.set_color_slot",
            &json!({ "slot": "not_a_slot", "color": "#000000" })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "theme.set_color_slot",
            &json!({ "slot": "link", "color": "nope" })
        )
        .is_err()
    );
    assert!(
        s.execute("theme.set_color_slot", &json!({ "slot": "link" }))
            .is_err()
    );
    assert!(
        s.execute(
            "theme.set_color_slot",
            &json!({ "slot": "link", "color": [1, 2, 3] })
        )
        .is_err()
    );
}

#[test]
fn m100_52_set_color_slot_recolor_alpha_unset_and_ambiguity() {
    let mut s = Session::new(course());
    check_unset_slot(&mut s);
    check_recolor_ambiguous(&mut s);
    check_recolor_false_and_clear(&mut s);
    check_course_set_theme_and_hostile_args(&mut s);
}
