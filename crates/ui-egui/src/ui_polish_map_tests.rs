//! Spelling underlines in aligned text, short texts of a course without a language, the names
//! of filled places, and the schematic layout tiles of New Slide.

use crate::layout_schematic::{self, Sign};
use crate::object_names::display_name;
use crate::test_harness::TestHarness;
use crate::{Editor, spell_check};
use coursecraft_course::Course;
use coursecraft_engine::Session;
use egui::{Align, FontId, Id, Rect, TextEdit, pos2, vec2};
use serde_json::json;

/// The words that would be underlined and where, next to where the text edit drew them.
fn check_underlines(text: &str, align: Align, justify: bool, width: f32, zoom: f32) {
    let mut h = TestHarness::new(Session::new_course("Spelling").course);
    h.ctx.set_zoom_factor(zoom);
    h.idle_frame();
    let mut buffer = text.to_owned();
    let mut seen = None;
    let input = h.next_raw_input(Vec::new());
    let ctx = h.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| {
        let at = Rect::from_min_size(pos2(100.0, 80.0), vec2(width, 300.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at));
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let mut job = egui::text::LayoutJob::simple(
                text.as_str().to_owned(),
                FontId::proportional(20.0),
                egui::Color32::BLACK,
                wrap,
            );
            job.halign = align;
            job.justify = justify;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let output = TextEdit::multiline(&mut buffer)
            .id(Id::unique("aligned"))
            .desired_width(width)
            .align(egui::Align2([align, egui::Align::TOP]))
            .layouter(&mut layouter)
            .show(&mut child);
        seen = Some((output.galley, output.galley_pos, output.response.rect));
    });
    output.textures_delta.clear();
    let (galley, galley_pos, field) = seen.expect("text edit");
    let misses: Vec<_> = text
        .split_whitespace()
        .map(|word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            coursecraft_spell::Misspelling {
                start,
                end: start + word.len(),
                word: word.to_owned(),
            }
        })
        .collect();
    let words = spell_check::underline_rects(&galley, galley_pos, text, &misses);
    assert_eq!(words.len(), misses.len());
    // Where the text is painted: the galley's rows, moved so that its left edge is at
    // `galley_pos`.
    let origin = galley_pos - vec2(galley.rect.left(), 0.0);
    let mut at = 0usize;
    let mut glyphs: Vec<Rect> = Vec::new();
    for row in &galley.rows {
        for glyph in &row.glyphs {
            let min = origin + row.pos.to_vec2() + glyph.pos.to_vec2();
            glyphs.push(Rect::from_min_max(
                pos2(min.x, origin.y + row.min_y()),
                pos2(min.x + glyph.advance_width, origin.y + row.max_y()),
            ));
            at += 1;
        }
        if row.ends_with_newline {
            glyphs.push(Rect::NOTHING);
            at += 1;
        }
    }
    assert_eq!(at, text.chars().count());
    for word in &words {
        let first = text[..word.start].chars().count();
        let last = first + word.word.chars().count() - 1;
        let (left, right) = (glyphs[first], glyphs[last]);
        let case = format!("{} {align:?} {justify} zoom {zoom}", word.word);
        assert_eq!(word.rects.len(), 1, "{case}");
        let rect = word.rects[0];
        assert!(
            (rect.left() - left.left()).abs() < 1.5,
            "{case}: {rect:?} {left:?}"
        );
        assert!(
            (rect.right() - right.right()).abs() < 1.5,
            "{case}: {rect:?} {right:?}"
        );
        assert!((rect.bottom() - left.bottom()).abs() < 1.5, "{case}");
        assert!(
            field.expand(4.0).contains_rect(rect),
            "{case}: {rect:?} {field:?}"
        );
    }
}

#[test]
fn underlines_sit_under_the_words_whatever_the_alignment() {
    for text in [
        "Benvenuti al corso",
        "Benvenuti al corso di oggi per tutte le persone\nSeconda riga",
    ] {
        for zoom in [0.75, 1.0, 1.5] {
            for align in [Align::Min, Align::Center, Align::Max] {
                check_underlines(text, align, false, 320.0, zoom);
            }
            check_underlines(text, Align::Min, true, 320.0, zoom);
        }
    }
}

fn course(texts: &[&str]) -> Course {
    let mut session = Session::new_course("Untitled course");
    let slide = session.course.slides().next().expect("slide").id.clone();
    for (i, text) in texts.iter().enumerate() {
        session
            .execute(
                "object.add",
                &json!({
                    "slide": slide,
                    "kind": { "type": "text", "text": text },
                    "frame": { "x": 100, "y": 100 + i * 60, "w": 600, "h": 50 },
                }),
            )
            .expect("text");
    }
    session.course
}

#[test]
fn a_short_text_with_no_english_word_is_left_alone_until_the_course_is_english() {
    let mut new = Editor::new(course(&[]));
    assert!(new.spell_words("Benvenuti al corso").is_empty());
    // One word says nothing: it is marked as before.
    assert_eq!(new.spell_words("Recieve").len(), 1);
    // One known word is enough to read a short text as English.
    assert_eq!(new.spell_words("Teh course").len(), 1);

    let mut typed = Editor::new(course(&["Benvenuti al corso"]));
    assert!(typed.spell_words("Benvenuti al corso").is_empty());
    assert!(spell_check::collect_issues(&mut typed).is_empty());

    let mut english = Editor::new(course(&["Choose the right answer", "Wellcome evryone"]));
    assert_eq!(english.spell_words("Wellcome evryone").len(), 2);
    assert_eq!(spell_check::collect_issues(&mut english).len(), 2);

    // The author's word on the language settles it.
    let mut set = course(&[]);
    set.language = Some("en".to_owned());
    assert_eq!(Editor::new(set).spell_words("Benvenuti al corso").len(), 3);
}

#[test]
fn a_filled_place_is_called_by_its_text() {
    let place = |id: &str, name: &str, text: &str| {
        json!({ "id": id, "name": name, "kind": { "type": "text", "text": text },
                "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } })
    };
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One", "duration_ms": 1000,
                "objects": [
                    place("t1", "Title placeholder", "Welcome to the course"),
                    place("t2", "Title placeholder", ""),
                    place("t3", "Text placeholder", " "),
                    place("t4", "Opening line", "Hello"),
                    place("t5", "My placeholder", "Hello"),
                ]
            }] }]
        })
        .to_string(),
    )
    .expect("course");
    let slide = course.slide("s1").expect("slide");
    let names: Vec<_> = ["t1", "t2", "t3", "t4", "t5"]
        .iter()
        .filter_map(|id| display_name(slide, id))
        .collect();
    assert_eq!(
        names,
        [
            "Welcome to the course",
            "Title",
            "Text",
            "Opening line",
            "My placeholder"
        ]
    );
}

#[test]
fn the_schematic_tells_the_layouts_apart() {
    let course = Session::new_course("Course").course;
    type Drawn = Vec<(Sign, [i32; 4])>;
    let mut seen: Vec<(String, Drawn)> = Vec::new();
    for entry in crate::new_slide_menu::gallery_entries(&course) {
        let signs: Vec<_> = layout_schematic::blocks(&course, &entry.layout)
            .iter()
            .map(|b| {
                let f = b.frame;
                (
                    b.sign,
                    [f.min.x, f.min.y, f.max.x, f.max.y].map(|v| v as i32),
                )
            })
            .collect();
        if let Some((other, _)) = seen.iter().find(|(_, s)| *s == signs) {
            panic!("{} looks like {other}", entry.name);
        }
        seen.push((entry.name, signs));
    }
    assert!(seen.len() >= 9);
    let of = |name: &str| {
        let found = seen.iter().find(|(n, _)| n == name).expect("layout");
        found.1.iter().map(|(s, _)| *s).collect::<Vec<_>>()
    };
    assert!(of("Blank").is_empty());
    assert!(of("Picture with Caption").contains(&Sign::Picture));
    assert_eq!(
        of("Two Content"),
        [Sign::Title, Sign::Content, Sign::Content]
    );
    for slug in ["title", "title_content", "two_columns", "picture_text"] {
        assert_eq!(
            layout_schematic::basic_blocks(&course, slug)[0].sign,
            Sign::Title
        );
    }
}
