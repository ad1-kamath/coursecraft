//! GitHub #35: trying installed fonts one after another must not fill the course's
//! font list.

use crate::test_harness::TestHarness;
use coursecraft_media::text_metrics::{INTER_BOLD, INTER_REGULAR};

fn families(h: &TestHarness) -> Vec<String> {
    let mut out: Vec<String> = h
        .editor
        .session
        .course
        .fonts
        .iter()
        .map(|f| f.family.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

fn add_family(h: &mut TestHarness, file: &str, bytes: &[u8], family: &str) {
    h.editor.import_font(file, bytes).expect("import");
    assert!(h.editor.rename_font_family("Inter", family));
}

#[test]
fn gh35_unused_installed_fonts_make_room_and_the_rest_stay() {
    let course = coursecraft_engine::Session::new_course("Fonts").course;
    let mut h = TestHarness::new(course);
    add_family(&mut h, "a.ttf", INTER_REGULAR, "Alpha");
    add_family(&mut h, "b.ttf", INTER_BOLD, "Beta");
    add_family(&mut h, "d.ttf", INTER_REGULAR, "Delta");
    let slide = h
        .editor
        .session
        .course
        .slides()
        .next()
        .expect("slide")
        .id
        .clone();
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide, "id": "t1",
                "kind": { "type": "text", "text": "Hi", "style": { "font": "Beta" } },
                "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 }
            }),
        )
        .expect("text");
    assert!(h.editor.font_family_in_use("Beta"));
    let undo_before = h.editor.session.undo_len();

    // Alpha and Beta are installed on this computer; Delta came from a file.
    let removed = h
        .editor
        .free_unused_installed_fonts("Gamma", &|f| f == "Alpha" || f == "Beta");

    assert_eq!(removed, 1);
    assert_eq!(
        families(&h),
        ["Beta", "Delta"],
        "unused installed Alpha goes"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "one undo step"
    );
}

#[test]
fn gh35_the_font_being_picked_is_never_removed() {
    let course = coursecraft_engine::Session::new_course("Fonts").course;
    let mut h = TestHarness::new(course);
    add_family(&mut h, "a.ttf", INTER_REGULAR, "Alpha");
    let removed = h.editor.free_unused_installed_fonts("alpha", &|_| true);
    assert_eq!(removed, 0);
    assert_eq!(families(&h), ["Alpha"]);
}
