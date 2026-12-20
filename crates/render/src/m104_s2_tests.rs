//! M104 s2: paragraph direction in layout (mirrored alignment, indents and
//! markers for right-to-left paragraphs; nothing moves for left-to-right).

use coursecraft_course::{
    Align, Autofit, Baseline, ListKind, Paragraph, ParagraphDirection, VAlign,
};
use egui::epaint::text::TextDirection as JobDirection;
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

const BOX_W: f32 = 320.0;

fn laid_out(
    ctx: &egui::Context,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
) -> crate::text_layout::LaidText {
    crate::text_layout::layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(BOX_W, 200.0)),
        1.0,
        runs,
        paragraphs,
        align,
        VAlign::Top,
        Autofit::None,
    )
}

/// The (left, right) screen edges of a paragraph's first-row glyphs.
fn first_row_edges(paragraph: &crate::text_layout::LaidParagraph) -> (f32, f32) {
    let row = paragraph.galley.rows.first().expect("one row");
    let mut left = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    for glyph in &row.glyphs {
        left = left.min(paragraph.pos.x + row.pos.x + glyph.pos.x);
        right = right.max(paragraph.pos.x + row.pos.x + glyph.pos.x + glyph.advance_width);
    }
    (left, right)
}

fn auto() -> Paragraph {
    Paragraph::default()
}

#[test]
fn m104_s2_arabic_auto_paragraph_is_rtl_and_latin_is_ltr() {
    let ctx = text_ctx();
    let arabic = laid_out(&ctx, &[run("مرحبا بالعالم")], &[auto()], Align::Left);
    let para = &arabic.paragraphs[0];
    // Auto stays Auto on the job; CourseCraft resolves the direction itself.
    assert_eq!(para.galley.job.direction, JobDirection::Auto);
    let (left, right) = first_row_edges(para);
    assert!(
        (right - BOX_W).abs() < 1.0,
        "Arabic (start-aligned) right edge at the box edge, got right={right}"
    );
    assert!(
        left > 0.0,
        "Arabic text must not start at the left edge: {left}"
    );

    let latin = laid_out(&ctx, &[run("Hello world")], &[auto()], Align::Left);
    let (l_left, l_right) = first_row_edges(&latin.paragraphs[0]);
    assert_eq!(l_left, 0.0, "Latin text starts at the left edge");
    assert!(l_right < BOX_W, "short Latin text stays left: {l_right}");
}

#[test]
fn m104_s2_explicit_ltr_keeps_arabic_at_left_and_sets_job_direction() {
    let ctx = text_ctx();
    let para = Paragraph {
        direction: ParagraphDirection::Ltr,
        ..Paragraph::default()
    };
    let laid = laid_out(&ctx, &[run("مرحبا بالعالم")], &[para], Align::Left);
    let p = &laid.paragraphs[0];
    assert_eq!(p.galley.job.direction, JobDirection::LeftToRight);
    let (left, _) = first_row_edges(p);
    assert_eq!(left, 0.0, "forced LTR anchors at the left");

    let para = Paragraph {
        direction: ParagraphDirection::Rtl,
        ..Paragraph::default()
    };
    let laid = laid_out(&ctx, &[run("Hello world")], &[para], Align::Left);
    let p = &laid.paragraphs[0];
    assert_eq!(p.galley.job.direction, JobDirection::RightToLeft);
    let (_, right) = first_row_edges(p);
    assert!(
        (right - BOX_W).abs() < 1.0,
        "forced RTL Latin is start-aligned at the right edge: {right}"
    );
}

#[test]
fn m104_s2_empty_paragraph_inherits_previous_direction() {
    let ctx = text_ctx();
    // Digits have no strong character: they inherit Arabic's RTL.
    let laid = laid_out(
        &ctx,
        &[run("مرحبا بالعالم\n123")],
        &[auto(), auto()],
        Align::Left,
    );
    let (_, second_right) = first_row_edges(&laid.paragraphs[1]);
    assert!(
        (second_right - BOX_W).abs() < 1.0,
        "digits after Arabic inherit RTL: right={second_right}"
    );
    // A Latin paragraph after Arabic is LTR again on its own first strong.
    let laid = laid_out(
        &ctx,
        &[run("مرحبا بالعالم\nHello")],
        &[auto(), auto()],
        Align::Left,
    );
    let (second_left, _) = first_row_edges(&laid.paragraphs[1]);
    assert_eq!(second_left, 0.0, "Latin after Arabic starts at the left");
}

#[test]
fn m104_s2_rtl_bulleted_paragraph_marker_sits_right_of_text() {
    let ctx = text_ctx();
    let style = Paragraph {
        list: ListKind::Bullet,
        ..Paragraph::default()
    };
    let laid = laid_out(&ctx, &[run("مرحبا بالعالم")], &[style], Align::Left);
    let para = &laid.paragraphs[0];
    // One indent step (24px) for a level-0 bullet, measured from the right.
    let (text_left, text_right) = first_row_edges(para);
    assert!(
        (text_right - (BOX_W - 24.0)).abs() < 1.0,
        "text right edge at right inset minus indent, got {text_right} (left {text_left})"
    );
    let marker = para.marker.as_ref().expect("bullet marker");
    // The marker's right edge is past the text's right edge (it sits in the
    // indent, on the right of the text), 6px gap plus its own width.
    assert!(
        marker.pos.x > text_right,
        "marker right edge {} must be right of the text edge {text_right}",
        marker.pos.x
    );
    let centre = crate::text_layout::vector_bullet_centre(marker)
        .unwrap_or_else(|| pos2(marker.pos.x - marker.galley.size().x * 0.5, marker.pos.y));
    assert!(
        centre.x > text_right,
        "marker ink centre {} must sit right of the text edge {text_right}",
        centre.x
    );
}

#[test]
fn m104_s2_ltr_bulleted_layout_positions_unchanged() {
    let ctx = text_ctx();
    let style = Paragraph {
        list: ListKind::Bullet,
        ..Paragraph::default()
    };
    let laid = laid_out(&ctx, &[run("Hello world")], &[style], Align::Left);
    let para = &laid.paragraphs[0];
    // Pre-change values: text starts one indent step (24px) in, and the
    // marker's right edge sits 6px left of the text.
    assert_eq!(para.pos.x, 24.0);
    let marker = para.marker.as_ref().expect("bullet marker");
    assert_eq!(marker.pos.x, 18.0);
    let (left, _) = first_row_edges(para);
    assert_eq!(left, 24.0);
}

#[test]
fn m104_s2_rtl_underline_and_highlight_cover_the_glyphs() {
    let ctx = text_ctx();
    let mut highlighted = run("مرحبا بالعالم");
    highlighted.underline = true;
    highlighted.highlight = Some(Color32::from_rgb(0xFF, 0xE0, 0x00));
    let laid = laid_out(&ctx, &[highlighted], &[auto()], Align::Left);
    let para = &laid.paragraphs[0];
    let (glyph_left, glyph_right) = first_row_edges(para);

    let rects = crate::text_layout::highlight_rects(para, para.pos);
    assert!(!rects.is_empty(), "expected a highlight rect");
    let hl_left = rects
        .iter()
        .map(|(r, _)| r.min.x)
        .fold(f32::INFINITY, f32::min);
    let hl_right = rects
        .iter()
        .map(|(r, _)| r.max.x)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (hl_left - glyph_left).abs() < 0.5 && (hl_right - glyph_right).abs() < 0.5,
        "highlight {hl_left}..{hl_right} must cover glyphs {glyph_left}..{glyph_right}"
    );

    let prims = crate::text_layout::underline_primitives(para, para.pos);
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for prim in &prims {
        match prim {
            crate::text_layout::UnderlinePrimitive::Segment([a, b], _) => {
                lo = lo.min(a.x.min(b.x));
                hi = hi.max(a.x.max(b.x));
            }
            crate::text_layout::UnderlinePrimitive::Polyline(points, _) => {
                for p in points {
                    lo = lo.min(p.x);
                    hi = hi.max(p.x);
                }
            }
        }
    }
    assert!(
        (lo - glyph_left).abs() < 0.5 && (hi - glyph_right).abs() < 0.5,
        "underline {lo}..{hi} must sit over glyphs {glyph_left}..{glyph_right}"
    );
}

#[test]
fn m104_s2_rtl_justified_last_line_flush_right() {
    let ctx = text_ctx();
    let style = Paragraph {
        direction: ParagraphDirection::Rtl,
        ..Paragraph::default()
    };
    let text = "مرحبا بالعالم هذا اختبار طويل جدا لالتفاف الأسطر في المربع الضيق";
    let styles = [style];
    let laid = laid_out(&ctx, &[run(text)], &styles, Align::Justify);
    let para = &laid.paragraphs[0];
    assert!(para.galley.rows.len() > 1, "the text must wrap");
    let last = para.galley.rows.last().expect("last row");
    let mut right = f32::NEG_INFINITY;
    for glyph in &last.glyphs {
        if glyph.chr == '\n' {
            continue;
        }
        right = right.max(para.pos.x + last.pos.x + glyph.pos.x + glyph.advance_width);
    }
    assert!(
        (right - BOX_W).abs() < 1.0,
        "justified RTL last line flush right at {BOX_W}, got {right}"
    );

    // Without wrapping there is nothing to stretch: justify is the start
    // edge, so the single line's right edge anchors at the box edge.
    let unwrapped = crate::text_layout::layout_text_with_wrap(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(BOX_W, 200.0)),
        1.0,
        &[run("مرحبا بالعالم")],
        &styles,
        Align::Justify,
        VAlign::Top,
        Autofit::None,
        false,
    );
    let (_, unwrapped_right) = first_row_edges(&unwrapped.paragraphs[0]);
    assert!(
        (unwrapped_right - BOX_W).abs() < 1.0,
        "unwrapped justified RTL anchors at the right edge, got {unwrapped_right}"
    );
}

#[test]
fn m104_s2_short_wrapped_rtl_with_margin() {
    let ctx = text_ctx();
    let styles = [Paragraph {
        direction: ParagraphDirection::Rtl,
        margin_left: Some(24.0),
        ..Default::default()
    }];
    for align in [Align::Center, Align::Justify] {
        let layout = laid_out(&ctx, &[run("Short")], &styles, align);
        let (left, right) = first_row_edges(&layout.paragraphs[0]);
        let edge = if align == Align::Center {
            left + right
        } else {
            right
        };
        assert!((edge - (BOX_W - 24.0)).abs() < 1.5, "{align:?} {edge}");
    }
}

#[test]
fn m104_s2_inline_edit_job_direction() {
    let ctx = text_ctx();
    let rtl = [Paragraph {
        direction: ParagraphDirection::Rtl,
        ..Paragraph::default()
    }];
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[run("مرحبا بالعالم")],
        &rtl,
        Align::Left,
        300.0,
        true,
        true,
    );
    assert_eq!(job.direction, JobDirection::RightToLeft);

    // Opposite directions must survive even with two Latin paragraphs.
    let mixed = [
        Paragraph {
            list: ListKind::Bullet,
            direction: ParagraphDirection::Rtl,
            ..Paragraph::default()
        },
        Paragraph {
            list: ListKind::Bullet,
            direction: ParagraphDirection::Ltr,
            ..Paragraph::default()
        },
    ];
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[run("First\nHello")],
        &mixed,
        Align::Left,
        BOX_W,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &mixed, Align::Left, BOX_W, 1.0);
    let runs = [run("First\nHello")];
    let slide = laid_out(&ctx, &runs, &mixed, Align::Left);
    let markers = crate::inline_edit_markers(
        &ctx,
        1.0,
        1.0,
        &runs,
        &mixed,
        Align::Left,
        &galley,
        egui::Pos2::ZERO,
    );
    for (i, para) in slide.paragraphs.iter().enumerate() {
        let row = &galley.rows[i];
        assert_eq!(row.rtl_paragraph, i == 0);
        let (left, _) = first_row_edges(para);
        let edit_left = row
            .glyphs
            .iter()
            .map(|g| row.pos.x + g.pos.x)
            .fold(f32::INFINITY, f32::min);
        assert!((edit_left - left).abs() < 1.0, "{i}: {edit_left} vs {left}");
        assert!((markers[i].pos.x - para.marker.as_ref().unwrap().pos.x).abs() < 1.0);
        // Check both ends of the selection against the same slide glyphs.
        for offset in [1, 4] {
            let cursor = egui::text::CCursor::new(i * 6 + offset);
            let caret = galley.pos_from_cursor(cursor);
            let slide_cursor = egui::text::CCursor::new(offset);
            let slide_x = para.pos.x + para.galley.pos_from_cursor(slide_cursor).left();
            assert!((slide_x - caret.left()).abs() < 1.0);
            assert_eq!(
                galley.cursor_from_pos(caret.center().to_vec2()).index,
                cursor.index
            );
        }
    }
    assert_eq!(galley.text(), "First\nHello");
}
