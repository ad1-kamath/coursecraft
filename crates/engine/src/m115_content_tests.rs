//! M115: outlines, scene order, question scaffolding, spreadsheets and interactions.

#![allow(clippy::unwrap_used)]

use coursecraft_course::{ObjectKind, Rect, Severity, Slide, outline_from_markdown};
use serde_json::{Value as Json, json};

use crate::Session;

fn run(s: &mut Session, id: &str, p: Json) -> Json {
    match s.execute(id, &p) {
        Ok(v) => v,
        Err(e) => panic!("{id} failed: {e}"),
    }
}

fn import(s: &mut Session, text: &str) -> (Json, Vec<Slide>) {
    let before = s.course.slides().count();
    let outline = outline_from_markdown(text).unwrap();
    let after = s.course.slides().last().unwrap().id.clone();
    let report = run(
        s,
        "course.import_outline",
        json!({ "outline": outline, "after": after }),
    );
    (report, s.course.slides().skip(before).cloned().collect())
}

fn text_of(slide: &Slide, wanted: &str) -> Option<Rect> {
    slide
        .objects
        .iter()
        .find(|o| matches!(&o.kind, ObjectKind::Text { text, .. } if text == wanted))
        .map(|o| o.frame)
}

fn apart(a: &Rect, b: &Rect) -> bool {
    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
}

#[test]
fn an_imported_question_keeps_its_text_clear_of_the_answers() {
    for mut s in [Session::blank("Plain"), Session::new_course("Layouts")] {
        let (report, slides) = import(
            &mut s,
            "# A\n## Check\n- Read this first\n- Then this\n? Which one?\n[x] Right\n[ ] Wrong\n",
        );
        assert_eq!(report["body_in_notes"], 0);
        let body = text_of(&slides[0], "Read this first\nThen this").unwrap();
        let size = s.course.slide_size;
        let layout = coursecraft_course::question_layout::question_layout(
            &slides[0],
            size.w as f32,
            size.h as f32,
            &[],
        )
        .unwrap();
        assert!(apart(&body, &layout.prompt), "{body:?} {:?}", layout.prompt);
        for row in &layout.choices {
            assert!(apart(&body, &row.rect), "{body:?} {:?}", row.rect);
        }
    }
}

#[test]
fn a_text_with_no_room_goes_to_the_notes_and_is_counted() {
    let mut text = "# A\n## Check\n".to_owned();
    for _ in 0..30 {
        text.push_str("- One more long line of the text that explains the question\n");
    }
    text.push_str("? Which one?\n[x] Right\n[ ] Wrong\n");
    let (report, slides) = import(&mut Session::new_course("Layouts"), &text);
    assert_eq!(report["body_in_notes"], 1);
    assert_eq!(slides[0].notes.lines().count(), 30);
}

#[test]
fn an_imported_slide_fills_the_places_of_its_layout() {
    let mut s = Session::new_course("Layouts");
    let (_, slides) = import(&mut s, "# A\n## Exits\n- One\n- Two\n");
    let slide = &slides[0];
    assert!(text_of(slide, "Exits").is_some() && text_of(slide, "One\nTwo").is_some());
    assert_eq!(slide.objects.len(), 2);
    for place in s.course.slide_placeholders(slide) {
        assert!(slide.place_is_filled(&place.id), "{} is empty", place.id);
    }
}

#[test]
fn a_scene_moves_and_the_move_can_be_undone() {
    let mut s = Session::blank("Scenes");
    run(&mut s, "scene.add", json!({ "id": "b", "title": "B" }));
    run(&mut s, "scene.add", json!({ "id": "c", "title": "C" }));
    let order =
        |s: &Session| -> Vec<String> { s.course.scenes.iter().map(|sc| sc.id.clone()).collect() };
    run(&mut s, "scene.move", json!({ "scene": "c", "index": 0 }));
    assert_eq!(order(&s), ["c", "scene1", "b"]);
    run(&mut s, "scene.move", json!({ "scene": "c", "index": 99 }));
    assert_eq!(order(&s), ["scene1", "b", "c"]);
    s.undo().unwrap();
    assert_eq!(order(&s), ["c", "scene1", "b"]);
    assert!(
        s.execute("scene.move", &json!({ "scene": "x", "index": 0 }))
            .is_err()
    );
}

#[test]
fn a_basic_layout_starts_with_empty_boxes() {
    let mut s = Session::blank("Layout");
    let id = run(
        &mut s,
        "slide.add_from_layout",
        json!({ "layout": "title_content" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let slide = s.course.slide(&id).unwrap();
    assert_eq!(slide.objects.len(), 2);
    assert!(
        slide
            .objects
            .iter()
            .all(|o| matches!(&o.kind, ObjectKind::Text { text, .. } if text.is_empty()))
    );
}

#[test]
fn a_new_drag_question_asks_above_its_objects() {
    let mut s = Session::new_course("Drag");
    run(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "drag_drop" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let size = s.course.slide_size;
    let prompt = coursecraft_course::question_layout::question_layout(
        slide,
        size.w as f32,
        size.h as f32,
        &[],
    )
    .unwrap()
    .prompt;
    for object in &slide.objects {
        assert!(apart(&prompt, &object.frame), "{}", object.name);
    }
}

#[test]
fn questions_import_with_semicolons_and_tabs() {
    for separator in [",", ";", "\t"] {
        let csv = "type,question,choice1,choice2,correct\nmultiple_choice,\"One, two; or three?\",A,B,1\n"
            .split('\n')
            .map(|line| match line.split_once('"') {
                Some((head, rest)) => {
                    let (quoted, tail) = rest.split_once('"').unwrap();
                    format!(
                        "{}\"{quoted}\"{}",
                        head.replace(',', separator),
                        tail.replace(',', separator)
                    )
                }
                None => line.replace(',', separator),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut s = Session::blank("CSV");
        run(&mut s, "bank.import_csv", json!({ "csv": csv }));
        let question = s.course.banks[0].slides[0].question.as_ref().unwrap();
        assert_eq!(question.prompt, "One, two; or three?");
        assert_eq!(question.choices.len(), 2);
    }
}

fn warnings(s: &Session) -> Vec<String> {
    s.course
        .validate()
        .into_iter()
        .filter(|i| i.severity != Severity::Error)
        .map(|i| i.message)
        .collect()
}

const KINDS: [&str; 8] = [
    "tabs",
    "accordion",
    "flip_cards",
    "hotspot_reveal",
    "process_steps",
    "timeline",
    "reveal_grid",
    "scenario_choice",
];

/// A slide with a title, and an interaction of `kind` on it.
fn with_interaction(kind: &str) -> Session {
    let mut s = Session::blank("Interactions");
    run(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "text", "text": "Our title" },
            "frame": { "x": 80, "y": 40, "w": 1000, "h": 70 } }),
    );
    run(
        &mut s,
        "interaction.insert",
        json!({ "slide": "slide1", "kind": kind }),
    );
    s
}

#[test]
fn an_interaction_starts_below_the_title_and_stays_on_the_slide() {
    for kind in KINDS {
        let s = with_interaction(kind);
        let slide = s.course.slide("slide1").unwrap();
        let height = s.course.slide_size.h as f32;
        let added = slide.objects.iter().skip(1);
        for object in added.chain(slide.layers.iter().flat_map(|l| &l.objects)) {
            assert!(object.frame.y >= 110.0, "{kind}: {}", object.name);
            assert!(
                object.frame.y + object.frame.h <= height,
                "{kind}: {}",
                object.name
            );
        }
    }
}

#[test]
fn an_interaction_reads_well_and_brings_no_warning_about_revisiting() {
    for kind in KINDS {
        let s = with_interaction(kind);
        let findings = s.course.audit().findings;
        assert!(
            !findings
                .iter()
                .any(|f| f.check == "contrast" && f.slide.as_deref() == Some("slide1")),
            "{kind}: {findings:?}"
        );
        assert!(
            !warnings(&s).iter().any(|w| w.contains("When revisiting")),
            "{kind}"
        );
    }
}

#[test]
fn an_open_accordion_section_leaves_the_rest_of_the_slide() {
    let s = with_interaction("accordion");
    let slide = s.course.slide("slide1").unwrap();
    for layer in &slide.layers {
        assert!(!layer.hide_base_objects);
        assert_eq!(layer.hidden_base_objects.len(), 3);
        assert!(!layer.hidden_base_objects.contains(&slide.objects[0].id));
        for (i, a) in layer.objects.iter().enumerate() {
            for b in layer.objects.iter().skip(i + 1) {
                assert!(apart(&a.frame, &b.frame), "{} {}", a.name, b.name);
            }
        }
    }
}

#[test]
fn panels_over_the_slide_are_solid() {
    for kind in ["hotspot_reveal", "scenario_choice"] {
        let s = with_interaction(kind);
        let slide = s.course.slide("slide1").unwrap();
        for object in slide.layers.iter().flat_map(|l| &l.objects) {
            if let ObjectKind::Shape { fill, .. } = &object.kind {
                assert_eq!(fill.0.len(), 7, "{kind}: {}", fill.0);
            }
        }
    }
}

#[test]
fn a_style_takes_the_size_and_weight_of_the_selected_text() {
    let mut s = Session::blank("Styles");
    let frame = json!({ "x": 80, "y": 40, "w": 1000, "h": 70 });
    let id = run(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "text", "text": "Large" }, "frame": frame }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let slide = s.course.slide_mut("slide1").unwrap();
    if let Some(object) = slide.objects.iter_mut().find(|o| o.id == id)
        && let ObjectKind::Text { runs, .. } = &mut object.kind
    {
        *runs = vec![coursecraft_course::TextRun {
            text: "Large".into(),
            size: Some(40.0),
            bold: Some(true),
            ..Default::default()
        }];
    }
    run(
        &mut s,
        "text_style.create",
        json!({ "name": "Big", "from_object": { "slide": "slide1", "object": id } }),
    );
    let style = &s.course.text_styles[0].style;
    assert!(style.bold);
    assert_eq!(style.size, 40.0);
}

#[test]
fn the_last_correct_region_is_refused_in_plain_words() {
    let mut s = Session::blank("Hotspot");
    run(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "hotspot" }),
    );
    let question = s.course.slide("slide1").unwrap().question.as_ref().unwrap();
    let id = question
        .regions
        .iter()
        .find(|r| r.correct)
        .unwrap()
        .id
        .clone();
    for (command, p) in [
        (
            "question.remove_region",
            json!({ "slide": "slide1", "id": id }),
        ),
        (
            "question.update_region",
            json!({ "slide": "slide1", "id": id, "correct": false }),
        ),
    ] {
        let message = s.execute(command, &p).unwrap_err().to_string();
        assert!(
            message.contains("A hotspot question needs at least one correct region."),
            "{message}"
        );
        assert!(!message.contains("question."), "{message}");
    }
}
