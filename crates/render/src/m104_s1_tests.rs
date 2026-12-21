//! M104 s1: the course language reaches every text layout job.

use coursecraft_course::{Align, Autofit, Baseline, Paragraph, VAlign};
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;

fn text_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

fn plain_run(text: &str) -> ResolvedTextRun {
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

fn laid_out(ctx: &egui::Context, text: &str) -> crate::text_layout::LaidText {
    crate::text_layout::layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0)),
        1.0,
        &[plain_run(text)],
        &[Paragraph::default()],
        Align::Left,
        VAlign::Top,
        Autofit::None,
    )
}

#[test]
fn m104_s1_paragraph_job_carries_context_language() {
    let ctx = text_ctx();
    crate::text_layout::set_text_language(&ctx, Some("ar"));
    let laid = laid_out(&ctx, "مرحبا بالعالم");
    let paragraph = laid.paragraphs.first().expect("one paragraph");
    assert_eq!(paragraph.galley.job.language.as_deref(), Some("ar"));
    // Direction stays Auto in s1.
    assert_eq!(
        paragraph.galley.job.direction,
        egui::epaint::text::TextDirection::Auto
    );
    assert_eq!(
        crate::text_layout::text_language(&ctx).as_deref(),
        Some("ar")
    );
}

#[test]
fn m104_s1_inline_edit_job_carries_context_language() {
    let ctx = text_ctx();
    crate::text_layout::set_text_language(&ctx, Some("  he-IL "));
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[plain_run("שלום עולם")],
        &[Paragraph::default()],
        Align::Left,
        300.0,
        true,
        true,
    );
    assert_eq!(job.language.as_deref(), Some("he-IL"));
}

#[test]
fn m104_s1_hostile_language_tag_becomes_none() {
    let ctx = text_ctx();
    for hostile in ["../../x", "", "  ", "en US", "en\u{1}US"] {
        crate::text_layout::set_text_language(&ctx, Some(hostile));
        assert_eq!(
            crate::text_layout::text_language(&ctx),
            None,
            "{hostile:?} must normalise to None"
        );
    }
    crate::text_layout::set_text_language(&ctx, Some(&"a".repeat(500)));
    assert_eq!(crate::text_layout::text_language(&ctx), None);
    crate::text_layout::set_text_language(&ctx, Some(&"a".repeat(35)));
    assert_eq!(
        crate::text_layout::text_language(&ctx)
            .as_deref()
            .map(str::len),
        Some(35)
    );
    // A hostile stored tag never reaches a job either.
    crate::text_layout::set_text_language(&ctx, Some("../../x"));
    let job = crate::text_layout::inline_edit_layout_job(
        &ctx,
        1.0,
        1.0,
        &[plain_run("Hello world")],
        &[Paragraph::default()],
        Align::Left,
        300.0,
        true,
    );
    assert_eq!(job.language, None);
    let laid = laid_out(&ctx, "Hello world");
    assert_eq!(laid.paragraphs[0].galley.job.language, None);
}

#[test]
fn m104_s1_latin_paragraph_lays_out_identically_with_and_without_language() {
    let text = "A long English paragraph that wraps at least once in this narrow box, with punctuation and numbers 123.";
    let ctx = text_ctx();
    let without = laid_out(&ctx, text);
    crate::text_layout::set_text_language(&ctx, Some("en"));
    let with = laid_out(&ctx, text);
    assert_eq!(with.height, without.height);
    assert_eq!(with.width, without.width);
    assert_eq!(with.paragraphs.len(), without.paragraphs.len());
    for (a, b) in with.paragraphs.iter().zip(without.paragraphs.iter()) {
        assert_eq!(a.pos, b.pos);
        assert_eq!(a.height, b.height);
        assert_eq!(a.galley.rows.len(), b.galley.rows.len());
        assert_eq!(a.galley.size(), b.galley.size());
        for (row_a, row_b) in a.galley.rows.iter().zip(b.galley.rows.iter()) {
            assert_eq!(row_a.pos, row_b.pos);
            assert_eq!(row_a.size, row_b.size);
        }
    }
    // The second layout really did carry the language (no stale cache hit
    // could have produced it: the cache key includes the language).
    assert_eq!(
        with.paragraphs[0].galley.job.language.as_deref(),
        Some("en")
    );
    assert_eq!(without.paragraphs[0].galley.job.language, None);
}

#[test]
fn m104_s1_changing_language_relays_out_instead_of_serving_the_cache() {
    let ctx = text_ctx();
    let text = "مرحبا بالعالم";
    crate::text_layout::set_text_language(&ctx, Some("ar"));
    let arabic = laid_out(&ctx, text);
    crate::text_layout::set_text_language(&ctx, None);
    let unknown = laid_out(&ctx, text);
    assert_eq!(
        arabic.paragraphs[0].galley.job.language.as_deref(),
        Some("ar")
    );
    assert_eq!(unknown.paragraphs[0].galley.job.language, None);
    crate::text_layout::set_text_language(&ctx, Some("ar"));
    let arabic_again = laid_out(&ctx, text);
    assert_eq!(
        arabic_again.paragraphs[0].galley.job.language.as_deref(),
        Some("ar")
    );
    assert_eq!(arabic_again.height, arabic.height);
}
