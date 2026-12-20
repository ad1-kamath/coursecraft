//! M104 s6: inline editing helpers for every script — visual caret motion in
//! RTL text, selection rects over exactly the selected glyphs in mixed text,
//! dictionary word boundaries for Thai, and grapheme-safe byte limits.
//!
//! The bundled fonts cover Latin only, so the script tests assert on layout
//! inputs (cursor indices, rects over tofu glyph advances, break offsets),
//! never on pixels.

use coursecraft_course::{Align, Autofit, Baseline, Paragraph, VAlign};
use egui::epaint::text::cursor::CCursor;
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;

const ARABIC: &str = "مرحبا بالعالم";
const MIXED: &str = "Hello مرحبا world";
const THAI: &str = "สวัสดีชาวโลกนี่คือการทดสอบการตัดคำ";
const HINDI_CONJUNCT: &str = "क्षत्रिय";

fn text_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

fn run(text: &str) -> ResolvedTextRun {
    ResolvedTextRun {
        weight: None,
        highlight: None,
        shadow: false,
        text: text.to_owned(),
        size: 16.0,
        color: Color32::BLACK,
        bold: false,
        italic: false,
        underline: false,
        link: None,
        font: None,
        strikethrough: false,
        baseline: Baseline::Normal,
        letter_spacing: 0.0,
        caps: coursecraft_course::TextCaps::None,
        underline_style: None,
        underline_color: None,
    }
}

/// The galley of one paragraph of `text` laid out at `width` points.
fn galley_of(ctx: &egui::Context, text: &str, width: f32) -> std::sync::Arc<egui::Galley> {
    let laid = crate::text_layout::layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 400.0)),
        1.0,
        &[run(text)],
        &[Paragraph::default()],
        Align::Left,
        VAlign::Top,
        Autofit::None,
    );
    laid.paragraphs
        .first()
        .map(|p| p.galley.clone())
        .expect("one paragraph")
}

#[test]
fn m104_s6_rtl_right_arrow_moves_caret_one_grapheme_visually_right() {
    let ctx = text_ctx();
    let galley = galley_of(&ctx, ARABIC, 320.0);
    assert!(
        galley.rows.first().is_some_and(|row| row.rtl_paragraph),
        "Arabic paragraph row must be RTL: {:?}",
        galley.rows.first().map(|r| r.rtl_paragraph)
    );
    // Logical index 1 sits just left of the first letter (letters run
    // right-to-left): visually right is back to logical 0, one grapheme.
    let before = galley.pos_from_cursor(CCursor::new(1));
    let moved = galley.cursor_right_visually(&CCursor::new(1));
    assert_eq!(moved.index.0, 0, "Right arrow in RTL goes to logical start");
    let after = galley.pos_from_cursor(moved);
    assert!(
        after.min.x > before.min.x,
        "caret must move visually right: {before:?} -> {after:?}"
    );
    // And visually left from there goes back one grapheme.
    let back = galley.cursor_left_visually(&moved);
    assert_eq!(back.index.0, 1, "Left arrow in RTL goes one grapheme back");
    // Home/End are the row edges in reading order (egui's documented
    // behaviour, as in Cocoa/Word): in RTL, Home is the logical start,
    // which sits at the visual right edge.
    let home = galley.cursor_begin_of_row(&CCursor::new(3));
    assert_eq!(home.index.0, 0, "Home goes to the reading start of the row");
    assert!(
        galley.pos_from_cursor(home).min.x > galley.pos_from_cursor(CCursor::new(3)).min.x,
        "the reading start of an RTL row is its visual right side"
    );
    let end = galley.cursor_end_of_row(&CCursor::new(3));
    assert_eq!(
        end.index.0,
        ARABIC.chars().count(),
        "End goes to the reading end of the row"
    );
    // The visual row edges themselves (Cmd+Left/Right in egui) are the
    // other way round in RTL.
    let left_end = galley.cursor_left_end_of_row(&CCursor::new(0));
    assert_eq!(left_end.index.0, ARABIC.chars().count());
    let right_end = galley.cursor_right_end_of_row(&CCursor::new(0));
    assert_eq!(right_end.index.0, 0);
}

#[test]
fn m104_s6_selection_rects_cover_only_the_arabic_word_in_mixed_text() {
    let ctx = text_ctx();
    for align in [Align::Left, Align::Center, Align::Right] {
        let job = crate::text_layout::inline_edit_layout_job(
            &ctx,
            1.0,
            1.0,
            &[run(MIXED)],
            &[Paragraph::default()],
            align,
            320.0,
            true,
        );
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        check_arabic_selection(&galley);
    }
}

fn check_arabic_selection(galley: &egui::Galley) {
    let pos = pos2(50.0, 30.0);
    let origin = pos.x - galley.rect.left();
    // "Hello " is 6 chars; مرحبا is the next 5.
    let start = 6usize;
    let end = start + "مرحبا".chars().count();
    let row = galley.rows.first().expect("one row");
    // The Arabic run's on-screen span: min over its glyphs.
    let mut arabic_left = f32::INFINITY;
    let mut arabic_right = f32::NEG_INFINITY;
    for index in start..end {
        let glyph = &row.glyphs[index];
        arabic_left = arabic_left.min(origin + row.pos.x + glyph.pos.x);
        arabic_right = arabic_right.max(origin + row.pos.x + glyph.pos.x + glyph.advance_width);
    }
    assert!(arabic_right > arabic_left, "Arabic glyphs have a span");

    let rects = crate::text_layout::selection_rects(galley, pos, start, end);
    assert!(!rects.is_empty(), "selection must paint something");
    let mut covered_left = f32::INFINITY;
    let mut covered_right = f32::NEG_INFINITY;
    for rect in &rects {
        assert!(
            rect.min.x >= arabic_left - 1.0 && rect.max.x <= arabic_right + 1.0,
            "selection rect {rect:?} must stay over the Arabic glyphs \
             [{arabic_left}, {arabic_right}] in {MIXED:?}"
        );
        covered_left = covered_left.min(rect.min.x);
        covered_right = covered_right.max(rect.max.x);
    }
    assert!(
        (covered_left - arabic_left).abs() < 1.0 && (covered_right - arabic_right).abs() < 1.0,
        "selection must cover the whole Arabic run: [{covered_left}, {covered_right}] \
         vs [{arabic_left}, {arabic_right}]"
    );
    // Whole-text selection covers at least as much as the word alone.
    let all = crate::text_layout::selection_rects(galley, pos, 0, MIXED.chars().count());
    let all_right = all
        .iter()
        .map(|r| r.max.x)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(all_right >= covered_right, "full selection spans further");
}

#[test]
fn m104_s6_thai_word_boundaries_and_word_motion() {
    assert!(crate::text_layout::text_needs_dictionary_word_breaks(THAI));
    assert!(!crate::text_layout::text_needs_dictionary_word_breaks(
        "Hello world"
    ));
    let boundaries = crate::text_layout::word_boundaries(THAI, Some("th"));
    // สวัสดี | ชาว | โลก | นี่ | คือ | การ | ทดสอบ | การ | ตัด | คำ
    for expected in [18usize, 27, 36, 45, 54, 63, 78, 87, 96] {
        assert!(
            boundaries.contains(&expected),
            "Thai word boundary at {expected} missing from {boundaries:?}"
        );
    }
    assert_eq!(
        crate::text_layout::next_word_boundary(THAI, Some("th"), 0),
        18,
        "next word from the start ends the first Thai word"
    );
    assert_eq!(
        crate::text_layout::next_word_boundary(THAI, Some("th"), 18),
        27,
        "next word from a boundary ends the second Thai word"
    );
    assert_eq!(
        crate::text_layout::previous_word_boundary(THAI, Some("th"), 27),
        18,
        "previous word from a boundary starts the word before it"
    );
    assert_eq!(
        crate::text_layout::previous_word_boundary(THAI, Some("th"), 18),
        0,
        "previous word from the first boundary returns to the start"
    );
    // Double-click range inside the second word selects exactly that word.
    let (start, end) = crate::text_layout::word_range_at(THAI, Some("th"), 20);
    assert_eq!(&THAI[start..end], "ชาว", "word at byte 20 of {THAI:?}");
    // At the very end of the text the last word is selected.
    let (start, end) = crate::text_layout::word_range_at(THAI, Some("th"), THAI.len());
    assert_eq!(&THAI[start..end], "คำ");
}

#[test]
fn m104_s6_word_motion_in_mixed_and_latin_text() {
    // Latin: option-right lands at word ends, option-left at word starts.
    assert_eq!(
        crate::text_layout::next_word_boundary("Hello world", Some("en"), 0),
        5
    );
    assert_eq!(
        crate::text_layout::next_word_boundary("Hello world", Some("en"), 5),
        11
    );
    assert_eq!(
        crate::text_layout::previous_word_boundary("Hello world", Some("en"), 11),
        6
    );
    assert_eq!(
        crate::text_layout::previous_word_boundary("Hello world", Some("en"), 6),
        0
    );
    // The Arabic word in mixed text ranges over exactly itself.
    let arabic_byte = MIXED.find("مرحبا").expect("arabic word present");
    let (start, end) = crate::text_layout::word_range_at(MIXED, None, arabic_byte + "مر".len());
    assert_eq!(&MIXED[start..end], "مرحبا");
    // Hindi word range never splits the conjunct's combining marks.
    let hindi = "नमस्ते दुनिया";
    let (start, end) = crate::text_layout::word_range_at(hindi, Some("hi"), 3);
    assert_eq!(&hindi[start..end], "नमस्ते", "first Hindi word ranges whole");
    let _ = HINDI_CONJUNCT;
}

#[test]
fn m104_s6_byte_limit_prefix_never_splits_char_or_grapheme() {
    // 4-byte emoji, a ZWJ family sequence (one grapheme, many code points),
    // and Hindi conjuncts with combining marks.
    let mut text = String::new();
    for _ in 0..300 {
        text.push_str("🎉👨‍👩‍👧क्षत्रिय नमस्ते ");
    }
    let graphemes: std::collections::HashSet<usize> =
        crate::text_layout::grapheme_boundaries(&text)
            .into_iter()
            .collect();
    for limit in [0usize, 1, 3, 4, 7, 10, 25, 100, 4095, 4096, 4097] {
        let prefix = crate::text_layout::prefix_within_byte_limit(&text, limit);
        assert!(
            prefix.len() <= limit,
            "limit {limit}: prefix is {} bytes",
            prefix.len()
        );
        assert!(
            text.is_char_boundary(prefix.len()),
            "limit {limit}: cut inside a UTF-8 char at {}",
            prefix.len()
        );
        assert!(
            graphemes.contains(&prefix.len()),
            "limit {limit}: cut inside a grapheme cluster at {}",
            prefix.len()
        );
    }
    // A limit landing inside the family emoji backs off to before it.
    let sample = "ab👨‍👩‍👧cd";
    let family_start = sample.find('👨').expect("family present");
    let cut = crate::text_layout::prefix_within_byte_limit(sample, family_start + 5);
    assert_eq!(cut, "ab", "never leave half a ZWJ sequence behind");
    // Hindi: a limit inside क्ष (क + ् + ष) backs off to the cluster start.
    let cut = crate::text_layout::prefix_within_byte_limit(HINDI_CONJUNCT, 4);
    assert_eq!(cut, "", "limit inside the first conjunct keeps nothing");
    let cut = crate::text_layout::prefix_within_byte_limit(HINDI_CONJUNCT, 9);
    assert_eq!(
        cut, "क्ष",
        "limit at the cluster end keeps the whole conjunct"
    );
    // Under the limit the text is untouched.
    assert_eq!(
        crate::text_layout::prefix_within_byte_limit(HINDI_CONJUNCT, 4096),
        HINDI_CONJUNCT
    );
}

#[test]
fn m104_s6_caret_screen_rect_is_the_visual_caret_position() {
    let ctx = text_ctx();
    let galley = galley_of(&ctx, ARABIC, 320.0);
    let placed = pos2(40.0, 90.0);
    // Logical start of an RTL row is to the visual right of its logical end.
    let rect = crate::text_layout::caret_screen_rect(&galley, placed, CCursor::new(0));
    let rect_end = crate::text_layout::caret_screen_rect(
        &galley,
        placed,
        CCursor::new(ARABIC.chars().count()),
    );
    assert!(
        rect.center().x > rect_end.center().x,
        "RTL logical start caret {rect:?} must sit right of logical end {rect_end:?}"
    );
    let row = galley.rows.first().expect("one row");
    assert!(
        rect.min.y >= placed.y - 1.0 && rect.max.y <= placed.y + row.size.y + 25.0,
        "caret rect stays on its row: {rect:?}"
    );
    // Latin caret at the start sits at the left edge.
    let latin = galley_of(&ctx, "Hello", 320.0);
    let rect = crate::text_layout::caret_screen_rect(&latin, placed, CCursor::new(0));
    let row = latin.rows.first().expect("one row");
    assert!(
        (rect.min.x - (placed.x + row.pos.x)).abs() < 2.0,
        "LTR caret at start sits at the left edge: {rect:?}"
    );
}
