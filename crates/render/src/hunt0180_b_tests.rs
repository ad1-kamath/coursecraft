#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Hunt 0.18.0 area B: inline editing helpers (word boundaries, explicit
//! paragraph directions, inline galley).

use coursecraft_course::{Align, Baseline, Paragraph, ParagraphDirection};
use egui::Color32;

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
#[ignore = "M106 s4: word editing and IME"]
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
#[ignore = "M106 s1: inline editor galley keeps every paragraph and matches the slide's alignment"]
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
#[ignore = "M106 s1: inline editor galley keeps every paragraph and matches the slide's alignment"]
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
