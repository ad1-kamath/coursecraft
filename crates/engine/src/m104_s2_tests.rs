//! M104 s2: setting paragraph reading direction through the engine.

use coursecraft_course::{ObjectKind, ParagraphDirection};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session_with_text() -> (Session, String) {
    let mut s = Session::blank("Direction");
    let sid = s.course.scenes[0].slides[0].id.clone();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": sid,
            "id": "t1",
            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 },
            "kind": { "type": "text", "text": "one\ntwo\nthree" }
        }),
    );
    (s, sid)
}

fn directions(s: &Session, sid: &str) -> Vec<ParagraphDirection> {
    let (o, _) = s
        .course
        .slide(sid)
        .and_then(|slide| slide.object("t1"))
        .expect("text object");
    let ObjectKind::Text { paragraphs, .. } = &o.kind else {
        panic!("not text");
    };
    // Missing entries read as the default paragraphs.
    (0..3)
        .map(|i| {
            paragraphs
                .get(i)
                .map_or(ParagraphDirection::Auto, |p| p.direction)
        })
        .collect()
}

#[test]
fn m104_s2_set_paragraph_direction_and_undo() {
    let (mut s, sid) = session_with_text();
    ok(
        &mut s,
        "text.set_paragraphs",
        json!({ "slide": sid, "object": "t1", "direction": "rtl" }),
    );
    assert_eq!(
        directions(&s, &sid),
        vec![
            ParagraphDirection::Rtl,
            ParagraphDirection::Rtl,
            ParagraphDirection::Rtl
        ]
    );
    // One undo step takes it all back.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(
        directions(&s, &sid),
        vec![
            ParagraphDirection::Auto,
            ParagraphDirection::Auto,
            ParagraphDirection::Auto
        ]
    );
    ok(&mut s, "edit.redo", json!({}));
    assert_eq!(directions(&s, &sid)[0], ParagraphDirection::Rtl);
    // Back to automatic in one more step.
    ok(
        &mut s,
        "text.set_paragraphs",
        json!({ "slide": sid, "object": "t1", "direction": "auto" }),
    );
    assert_eq!(directions(&s, &sid)[0], ParagraphDirection::Auto);
}

#[test]
fn m104_s2_set_paragraph_direction_range_only() {
    let (mut s, sid) = session_with_text();
    // The inline-edit selection case: paragraph indices 1..2 only.
    ok(
        &mut s,
        "text.set_paragraphs",
        json!({ "slide": sid, "object": "t1", "start": 1, "end": 2, "direction": "ltr" }),
    );
    assert_eq!(
        directions(&s, &sid),
        vec![
            ParagraphDirection::Auto,
            ParagraphDirection::Ltr,
            ParagraphDirection::Auto
        ],
        "only the middle paragraph changes"
    );
    // An unknown direction is refused and changes nothing.
    assert!(
        s.execute(
            "text.set_paragraphs",
            &json!({ "slide": sid, "object": "t1", "direction": "sideways" })
        )
        .is_err()
    );
    assert_eq!(directions(&s, &sid)[1], ParagraphDirection::Ltr);
}
