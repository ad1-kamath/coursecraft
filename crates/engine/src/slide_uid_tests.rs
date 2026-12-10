//! Slide uids: new and copied slides get their own, edits keep them, undo restores them.

use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn uid(s: &Session, slide: &str) -> String {
    s.course
        .slide(slide)
        .map(|sl| sl.effective_uid(&s.course.id).into_owned())
        .unwrap_or_else(|| panic!("no slide {slide}"))
}

#[test]
fn a_slide_added_after_a_delete_gets_a_new_id_and_uid() {
    let mut s = Session::blank("Uids");
    let two = ok(&mut s, "slide.add", json!({ "title": "Two" }))["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let first_two = uid(&s, &two);
    let one = uid(&s, "slide1");

    ok(&mut s, "slide.delete", json!({ "slide": two }));
    let again = ok(&mut s, "slide.add", json!({ "title": "Two again" }))["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert_ne!(again, two, "a deleted slide's id is never handed out again");
    assert_ne!(uid(&s, &again), first_two, "and the identity is new too");
    assert_eq!(uid(&s, "slide1"), one, "untouched slides keep theirs");
}

#[test]
fn a_duplicate_gets_its_own_uid_and_edits_keep_uids() {
    let mut s = Session::blank("Uids");
    let one = uid(&s, "slide1");
    let copy = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }))["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let copy_uid = uid(&s, &copy);
    assert_ne!(copy_uid, one);

    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "title": "Renamed" }),
    );
    ok(
        &mut s,
        "slide.move",
        json!({ "slide": copy, "scene": "scene1", "index": 0 }),
    );
    assert_eq!(uid(&s, "slide1"), one);
    assert_eq!(uid(&s, &copy), copy_uid);

    // Undo back past the duplicate and redo it: the same uid comes back.
    while s.undo_len() > 0 {
        s.undo().expect("undo");
    }
    assert!(s.course.slide(&copy).is_none());
    s.redo().expect("redo");
    assert_eq!(uid(&s, &copy), copy_uid);
}
