#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Hunt 0.18.0 area B: inline editing helpers (word boundaries, explicit
//! paragraph directions, inline galley).

use coursecraft_course::{Align, Autofit, Baseline, Paragraph, ParagraphDirection, VAlign};
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;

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

#[test]
fn hunt0180_b_word_range_at_word_ending_in_combining_mark() {
    // A decomposed (NFD) word ends in a combining mark that is not itself
    // alphanumeric. Word boundaries must still end the word after the cluster.
    let text = "cafe\u{301} world";
    let (start, end) = crate::text_layout::word_range_at(text, Some("en"), 0);
    assert_eq!(
        &text[start..end],
        "cafe\u{301}",
        "double-click / word selection must stop at the end of the word ending in a combining mark"
    );
    assert_eq!(
        crate::text_layout::next_word_boundary(text, Some("en"), 0),
        "cafe\u{301}".len(),
        "Option+Right must stop after the word ending in a combining mark"
    );
}

#[test]
fn m106_s4_japanese_script_run_word_motion_takes_more_than_one_step() {
    // No dictionary exists for Japanese: word boundaries fall where the
    // script run changes (Hiragana -> Han -> punctuation). Crossing the
    // sentence takes more than one word-motion step.
    let text = "こんにちは世界。";
    assert!(crate::text_layout::text_needs_dictionary_word_breaks(text));
    let hiragana_end = "こんにちは".len();
    assert_eq!(
        crate::text_layout::next_word_boundary(text, Some("ja"), 0),
        hiragana_end,
        "first step ends the Hiragana run"
    );
    assert_eq!(
        crate::text_layout::next_word_boundary(text, Some("ja"), hiragana_end),
        text.len() - "。".len(),
        "second step ends the Han run"
    );
    assert_eq!(
        crate::text_layout::previous_word_boundary(text, Some("ja"), text.len()),
        hiragana_end,
        "stepping back from the end lands at the start of the Han run"
    );
    let (start, end) = crate::text_layout::word_range_at(text, Some("ja"), 0);
    assert_eq!(&text[start..end], "こんにちは");
    // The same script-run rule covers Chinese and Korean text.
    assert_eq!(
        crate::text_layout::next_word_boundary("你好world", Some("zh"), 0),
        "你好".len(),
        "Han -> Latin is a word boundary"
    );
    assert_eq!(
        crate::text_layout::next_word_boundary("안녕世界", Some("ko"), 0),
        "안녕".len(),
        "Hangul -> Han is a word boundary"
    );
    assert!(crate::text_layout::text_needs_dictionary_word_breaks(
        "你好世界"
    ));
    assert!(crate::text_layout::text_needs_dictionary_word_breaks(
        "안녕하세요"
    ));
}

#[test]
fn hunt0180_b_auto_rtl_paragraph_inline_edit_is_right_aligned_like_canvas() {
    // An auto-direction Arabic paragraph is start-aligned at the right edge on
    // the slide (layout_text does this via paragraph_origin). The inline editor
    // lays the same paragraph at the left edge of its box instead.
    let ctx = text_ctx();
    let runs = vec![run("مرحبا بالعالم")];
    let paragraphs = vec![Paragraph::default()];
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &runs,
        &paragraphs,
        Align::Left,
        320.0,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &paragraphs, Align::Left, 320.0, 1.0);
    let row = galley.rows.first().expect("one row");
    let right = row
        .glyphs
        .iter()
        .map(|g| row.pos.x + g.pos.x + g.advance_width)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (right - 320.0).abs() < 2.0,
        "auto RTL paragraph must end at the right edge of the 320px edit box, got right={right}"
    );
}

#[test]
fn hunt0180_b_inline_edit_galley_with_explicit_direction_and_newline() {
    // A plain two-paragraph text box (one unstyled run, which LayoutJob::append
    // merges into a single section spanning the newline) whose paragraphs carry
    // a non-Auto reading direction. inline_edit_galley rebuilds each paragraph
    // and drops the tail of the section after the newline, then lays out a
    // paragraph with missing/zero-length sections (debug panic in epaint).
    let ctx = text_ctx();
    let text = "Hello\nWorld";
    let runs = vec![run(text)];
    let paragraphs = vec![
        Paragraph {
            direction: ParagraphDirection::Ltr,
            ..Default::default()
        },
        Paragraph::default(),
    ];
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &runs,
        &paragraphs,
        Align::Left,
        200.0,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &paragraphs, Align::Left, 200.0, 1.0);
    assert_eq!(galley.text(), text);
}

fn m106_row_edges(galley: &egui::Galley, row_index: usize) -> (f32, f32) {
    let row = &galley.rows[row_index];
    let mut left = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    for glyph in &row.glyphs {
        if glyph.chr == '\n' {
            continue;
        }
        left = left.min(row.pos.x + glyph.pos.x);
        right = right.max(row.pos.x + glyph.pos.x + glyph.advance_width);
    }
    (left, right)
}

fn assert_m106_inline_matches_slide(align: Align, direction: ParagraphDirection, text: &str) {
    let ctx = text_ctx();
    let runs = vec![run(text)];
    let count = text.split('\n').count();
    let paragraphs: Vec<Paragraph> = (0..count)
        .map(|_| Paragraph {
            direction,
            ..Default::default()
        })
        .collect();
    let slide = crate::text_layout::layout_text(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 400.0)),
        1.0,
        &runs,
        &paragraphs,
        align,
        VAlign::Top,
        Autofit::None,
    );
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &runs,
        &paragraphs,
        align,
        320.0,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &paragraphs, align, 320.0, 1.0);
    assert_eq!(
        galley.text(),
        text,
        "{align:?}: inline text must be kept whole"
    );
    assert_eq!(
        galley.rows.len(),
        count,
        "{align:?}: inline galley must keep every paragraph"
    );
    assert!(slide.paragraphs.len() >= count);
    for (i, paragraph) in slide.paragraphs.iter().enumerate().take(count) {
        let (slide_left, slide_right) = m106_row_edges(&paragraph.galley, 0);
        let slide_left = paragraph.pos.x + slide_left;
        let slide_right = paragraph.pos.x + slide_right;
        let (inline_left, inline_right) = m106_row_edges(&galley, i);
        assert!(
            (inline_left - slide_left).abs() < 1.5 && (inline_right - slide_right).abs() < 1.5,
            "{align:?} paragraph {i}: inline {inline_left}..{inline_right} \
             vs slide {slide_left}..{slide_right}"
        );
    }
}

#[test]
fn m106_s1_centred_multiparagraph_explicit_direction_inline_matches_slide() {
    assert_m106_inline_matches_slide(
        Align::Center,
        ParagraphDirection::Rtl,
        "مرحبا بالعالم\nمرحبا",
    );
}

#[test]
fn m106_s1_right_and_justified_multiparagraph_explicit_direction_inline_matches_slide() {
    for align in [Align::Right, Align::Justify] {
        assert_m106_inline_matches_slide(
            align,
            ParagraphDirection::Rtl,
            "مرحبا بالعالم\nHello world",
        );
    }
}
