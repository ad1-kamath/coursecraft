//! M83 step B in the editor: the Bullets gallery, the Bullets and Numbering window and the
//! bullet mode of the Symbol and icon pickers.

use crate::bullets_dialog::{BulletChoice, READY_BULLETS, choice_fields};
use crate::test_harness::TestHarness;
use crate::text_format::{self, Change};
use coursecraft_course::{Course, ListKind, NumberScheme, ObjectKind, Paragraph};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
    h
}

fn first_paragraph(h: &TestHarness) -> Paragraph {
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("title").expect("title");
    match &obj.kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs.first().cloned().unwrap_or_default(),
        _ => panic!("title is text"),
    }
}

#[test]
fn every_ready_bullet_is_drawn_by_the_bundled_fonts_or_as_a_vector() {
    for glyph in READY_BULLETS {
        let ch = glyph.chars().next().expect("one character");
        assert!(
            coursecraft_media::text_metrics::bundled_fonts_can_draw(ch),
            "{glyph} (U+{:04X}) is not in a bundled font",
            u32::from(ch)
        );
    }
}

#[test]
fn a_gallery_bullet_sets_a_glyph_and_none_clears_the_list() {
    let mut h = harness();
    let choice = BulletChoice::Glyph("\u{2756}".into());
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Bullets(choice_fields(&choice))
    ));
    let p = first_paragraph(&h);
    assert_eq!(p.list, ListKind::Bullet);
    assert_eq!(p.bullet.as_deref(), Some("\u{2756}"));
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Bullets(serde_json::json!({ "list": "none" }))
    ));
    assert_eq!(first_paragraph(&h).list, ListKind::None);
}

#[test]
fn the_window_applies_a_numbered_draft_with_size_and_indents() {
    let mut h = harness();
    crate::bullets_dialog::open(&mut h.editor);
    h.idle_frame();
    assert!(h.editor.ui.insert_text.bullets.open);
    assert!(h.find_text("Bullets and Numbering").is_some());
    let numbered = h.find_text("Numbered").expect("the Numbered tab");
    h.click_at(numbered);
    h.idle_frame();
    h.editor.ui.insert_text.bullets.set_draft_for_test(
        NumberScheme::RomanLcParenBoth,
        3,
        150.0,
        Some(40.0),
        Some(-20.0),
    );
    h.idle_frame();
    let apply = h.find_text("Apply").expect("the Apply button");
    h.click_at(apply);
    h.idle_frame();
    let p = first_paragraph(&h);
    assert_eq!(p.list, ListKind::Number);
    assert_eq!(p.number_scheme, Some(NumberScheme::RomanLcParenBoth));
    assert_eq!(p.start_at, Some(3));
    assert_eq!(p.bullet_scale, Some(1.5));
    assert_eq!(p.margin_left, Some(40.0));
    assert_eq!(p.indent, Some(-20.0));
    assert!(!h.editor.ui.insert_text.bullets.open);
}

#[test]
fn cancel_leaves_the_text_alone() {
    let mut h = harness();
    crate::bullets_dialog::open(&mut h.editor);
    h.idle_frame();
    h.editor
        .ui
        .insert_text
        .bullets
        .use_bullet(BulletChoice::Glyph("\u{2605}".into()));
    let cancel = h.find_text("Cancel").expect("the Cancel button");
    h.click_at(cancel);
    h.idle_frame();
    assert_eq!(first_paragraph(&h), Paragraph::default());
}

#[test]
fn the_bullets_arrow_offers_the_window() {
    let mut h = harness();
    let at = h
        .find_icon_last(coursecraft_render::Icon::ListBullets)
        .expect("the Bullets button");
    h.click_at(egui::pos2(at.x + 18.0, at.y));
    h.idle_frame();
    let entry = h
        .find_text("Bullets and Numbering…")
        .expect("the window entry");
    h.click_at(entry);
    h.idle_frame();
    assert!(h.editor.ui.insert_text.bullets.open);
}

#[test]
fn the_symbol_window_in_bullet_mode_hands_a_symbol_to_the_draft() {
    let mut h = harness();
    crate::bullets_dialog::open(&mut h.editor);
    h.idle_frame();
    crate::insert_text::open_symbol_for_bullet(&mut h.editor);
    h.editor.ui.insert_text.symbol_selected = Some('\u{2713}');
    h.idle_frame();
    assert!(h.find_text("Wingdings").is_some(), "symbol font tabs");
    let button = h.find_text("Use as bullet").expect("the button");
    h.click_at(button);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.insert_text.bullets.draft_bullet(),
        Some(&BulletChoice::Glyph("\u{2713}".into()))
    );
}

#[test]
fn apply_with_nothing_changed_still_closes_the_window() {
    let mut h = harness();
    for _ in 0..2 {
        crate::bullets_dialog::open(&mut h.editor);
        h.idle_frame();
        let apply = h.find_text("Apply").expect("the Apply button");
        h.click_at(apply);
        h.idle_frame();
        assert!(!h.editor.ui.insert_text.bullets.open, "closed after Apply");
    }
}
