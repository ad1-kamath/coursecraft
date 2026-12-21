//! Hunt 0.18.0 area A: text layout with language, paragraph direction, bidi
//! and line breaking. Every test here fails on the 0.18.0 candidate.

use coursecraft_course::{
    Align, Autofit, Baseline, ListKind, Paragraph, ParagraphDirection, VAlign,
};
use egui::epaint::text::LineBreaker;
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;
use crate::line_breaking::CourseLineBreaker;

const BOX_W: f32 = 320.0;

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

fn laid_out(
    ctx: &egui::Context,
    runs: &[ResolvedTextRun],
    paragraphs: &[Paragraph],
    align: Align,
) -> crate::text_layout::LaidText {
    crate::text_layout::layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(BOX_W, 400.0)),
        1.0,
        runs,
        paragraphs,
        align,
        VAlign::Top,
        Autofit::None,
    )
}

fn row_edges(galley: &egui::Galley, row_index: usize) -> (f32, f32) {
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

fn break_offsets(text: &str, language: Option<&str>) -> Vec<usize> {
    let mut out = Vec::new();
    CourseLineBreaker.line_breaks(text, language, &mut out);
    out.into_iter()
        .map(|b| b.offset)
        .filter(|&o| o > 0 && o < text.len())
        .collect()
}

#[test]
fn hunt0180_a_inline_edit_galley_panics_on_multiline_explicit_direction() {
    let ctx = text_ctx();
    let style = Paragraph {
        direction: ParagraphDirection::Rtl,
        ..Paragraph::default()
    };
    // Two uniform, left-aligned paragraphs: their LayoutJob sections merge
    // into one section spanning the newline.
    let runs = [run("مرحبا\nHello")];
    let styles = [style.clone(), style];
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &runs,
        &styles,
        Align::Left,
        BOX_W,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &styles, Align::Left, BOX_W, 1.0);
    assert_eq!(galley.rows.len(), 2, "two paragraphs, two rows");
}

#[test]
fn hunt0180_a_auto_rtl_inline_edit_matches_slide_alignment() {
    let ctx = text_ctx();
    let text = "مرحبا بالعالم";
    let slide = laid_out(&ctx, &[run(text)], &[Paragraph::default()], Align::Left);
    let (slide_left, slide_right) = row_edges(&slide.paragraphs[0].galley, 0);
    let slide_left = slide.paragraphs[0].pos.x + slide_left;
    let slide_right = slide.paragraphs[0].pos.x + slide_right;
    assert!(
        (slide_right - BOX_W).abs() < 1.5 && slide_left > 0.0,
        "sanity: slide Auto Arabic is right-aligned: {slide_left}..{slide_right}"
    );

    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[run(text)],
        &[Paragraph::default()],
        Align::Left,
        BOX_W,
        true,
        true,
    );
    let galley =
        crate::inline_edit_galley(&ctx, job, &[Paragraph::default()], Align::Left, BOX_W, 1.0);
    let (inline_left, inline_right) = row_edges(&galley, 0);
    assert!(
        (inline_right - slide_right).abs() < 1.5,
        "inline edit of an Auto RTL paragraph must keep the slide's right alignment: \
         inline {inline_left}..{inline_right} vs slide {slide_left}..{slide_right}"
    );
}

#[test]
fn hunt0180_a_auto_rtl_inline_bullet_marker_sits_by_text() {
    let ctx = text_ctx();
    let text = "مرحبا بالعالم";
    let style = Paragraph {
        list: ListKind::Bullet,
        ..Paragraph::default()
    };
    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[run(text)],
        std::slice::from_ref(&style),
        Align::Left,
        BOX_W,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(
        &ctx,
        job,
        std::slice::from_ref(&style),
        Align::Left,
        BOX_W,
        1.0,
    );
    let (_, text_right) = row_edges(&galley, 0);
    let markers = crate::inline_edit_markers(
        &ctx,
        1.0,
        1.0,
        &[run(text)],
        &[style],
        Align::Left,
        &galley,
        pos2(0.0, 0.0),
    );
    let marker = markers.first().expect("bullet marker");
    let marker_left = marker.pos.x - marker.galley.size().x;
    assert!(
        marker.pos.x > text_right && marker_left - text_right < 20.0,
        "Auto RTL bullet marker must sit just right of the text: text right {text_right}, \
         marker {marker_left}..{}",
        marker.pos.x
    );
}

#[test]
fn hunt0180_a_rtl_first_line_indent_mirrors_from_right() {
    let ctx = text_ctx();
    let style = Paragraph {
        direction: ParagraphDirection::Rtl,
        indent: Some(60.0),
        ..Paragraph::default()
    };
    let laid = laid_out(&ctx, &[run("Hello")], &[style], Align::Left);
    let (_, right) = row_edges(&laid.paragraphs[0].galley, 0);
    let right = laid.paragraphs[0].pos.x + right;
    assert!(
        (right - (BOX_W - 60.0)).abs() < 1.5,
        "RTL first-line indent must move the line 60 px in from the right edge \
         ({:.1}), got right edge {right}",
        BOX_W - 60.0
    );
}

#[test]
fn hunt0180_a_auto_paragraph_inherits_previous_rtl_base_direction() {
    let ctx = text_ctx();
    let laid = laid_out(
        &ctx,
        &[run("مرحبا\n123 456")],
        &[Paragraph::default(), Paragraph::default()],
        Align::Left,
    );
    let second = &laid.paragraphs[1];
    let row = second.galley.rows.first().expect("second paragraph row");
    assert!(
        row.rtl_paragraph,
        "a paragraph with no strong character must inherit the previous RTL paragraph's \
         base direction in the galley, got rtl_paragraph={}",
        row.rtl_paragraph
    );
}

#[test]
fn hunt0180_a_lri_isolate_does_not_decide_auto_paragraph_direction() {
    let ctx = text_ctx();
    // UAX #9 P2 skips text inside an isolate, so the first strong character
    // outside it is 'h' (Latin): the paragraph is left to right.
    let text = "\u{2066}مرحبا\u{2069} hello";
    let laid = laid_out(&ctx, &[run(text)], &[Paragraph::default()], Align::Left);
    let para = &laid.paragraphs[0];
    let row = para.galley.rows.first().expect("one row");
    let (left, right) = row_edges(&para.galley, 0);
    let left = para.pos.x + left;
    let right = para.pos.x + right;
    assert!(
        !row.rtl_paragraph && left < 1.0,
        "LRI-isolated Arabic followed by Latin must be an LTR Auto paragraph: \
         rtl_paragraph={}, span {left}..{right}",
        row.rtl_paragraph
    );
}

#[test]
fn hunt0180_a_rlm_strong_character_sets_auto_direction() {
    let ctx = text_ctx();
    // U+200F RIGHT-TO-LEFT MARK is a strong right-to-left character in UAX #9:
    // the Auto direction of a paragraph starting with it is RTL.
    let text = "\u{200F}123 456";
    let laid = laid_out(&ctx, &[run(text)], &[Paragraph::default()], Align::Left);
    let para = &laid.paragraphs[0];
    let row = para.galley.rows.first().expect("one row");
    let (left, right) = row_edges(&para.galley, 0);
    let left = para.pos.x + left;
    let right = para.pos.x + right;
    assert!(
        row.rtl_paragraph,
        "sanity: egui sees RLM as strong RTL: rtl_paragraph={}",
        row.rtl_paragraph
    );
    assert!(
        right > left && (right - BOX_W).abs() < 1.5,
        "an Auto paragraph starting with RLM must be treated as RTL and anchored at the \
         right edge: span {left}..{right}"
    );
}

#[test]
fn hunt0180_a_line_breaker_does_not_break_after_ascii_open_paren() {
    for (language, text) in [
        ("ja", "こんにちは(世界)これはテストです"),
        ("zh", "你好(世界)这是一个测试"),
        ("zh", "\u{30000}(\u{30001}"),
        ("ar", "مرحبا(العالم)هذااختبار"),
    ] {
        let open = text.find('(').expect("open paren");
        let after_open = open + '('.len_utf8();
        let offsets = break_offsets(text, Some(language));
        assert!(
            !offsets.contains(&after_open),
            "{language}: UAX #14 forbids a break after '(' at byte {after_open}, \
             but the breaker offers breaks {offsets:?} in {text:?}"
        );
    }
}

#[test]
fn hunt0180_a_line_breaker_never_breaks_inside_grapheme_cluster() {
    // A hyphen (or ASCII punctuation) followed by a combining mark is one
    // grapheme cluster. SimpleLineBreaker's penalty-1/2 break after the
    // punctuation must not split it in a paragraph that uses the new breaker.
    for (language, text, mark) in [
        ("ar", "مرحبا-\u{0301}العالم", "-\u{0301}"),
        ("ja", "こんにちは.\u{0301}世界", ".\u{0301}"),
        ("zh", "\u{30000}-\u{301}\u{30001}", "-\u{301}"),
        ("th", "สวัสดี-\u{0301}ชาวโลก", "-\u{0301}"),
    ] {
        let after_mark_base =
            text.find(mark).expect("mark sequence") + mark.chars().next().unwrap().len_utf8();
        let boundaries: std::collections::HashSet<usize> =
            crate::text_layout::grapheme_boundaries(text)
                .into_iter()
                .collect();
        assert!(
            !boundaries.contains(&after_mark_base),
            "sanity: offset {after_mark_base} is inside the mark's cluster"
        );
        let offsets = break_offsets(text, Some(language));
        assert!(
            !offsets.contains(&after_mark_base),
            "{language}: break at byte {after_mark_base} splits {mark:?} inside a grapheme \
             cluster: {offsets:?}"
        );
    }
}

#[test]
fn m106_s3_line_breaks_are_sorted_unique_and_keep_uax_allowed_punctuation_breaks() {
    for (language, text) in [
        ("ja", "こんにちは(世界)これはテストです"),
        ("ar", "مرحبا(العالم)هذااختبار مرحبا-العالم مرحبا/العالم"),
        (
            "ar",
            "مرحبا[العالم] {مرحبا} مرحبا-\u{200D}العالم مرحبا.\u{FE0F}العالم",
        ),
        ("th", "สวัสดี-\u{0301}ชาวโลก"),
    ] {
        let offsets = break_offsets(text, Some(language));
        assert!(
            offsets.windows(2).all(|pair| pair[0] < pair[1]),
            "{language}: break offsets must be strictly increasing (sorted, no \
             duplicates) in {text:?}: {offsets:?}"
        );
        let boundaries: std::collections::HashSet<usize> =
            crate::text_layout::grapheme_boundaries(text)
                .into_iter()
                .collect();
        assert!(
            offsets.iter().all(|o| boundaries.contains(o)),
            "{language}: every break in {text:?} must be on a grapheme boundary: \
             {offsets:?}"
        );
    }
    // No break after any opening bracket, and none before a ZWJ or a
    // variation selector (inside the punctuation mark's cluster).
    let bracketed = "مرحبا[العالم] {مرحبا} مرحبا-\u{200D}العالم مرحبا.\u{FE0F}العالم";
    let offsets = break_offsets(bracketed, Some("ar"));
    for opening in ['[', '{'] {
        let after_open = bracketed.find(opening).expect("opening bracket") + opening.len_utf8();
        assert!(
            !offsets.contains(&after_open),
            "ar: no break after opening bracket {opening:?} at byte {after_open}: \
             {offsets:?}"
        );
    }
    for (base, mark) in [('-', '\u{200D}'), ('.', '\u{FE0F}')] {
        let seq: String = [base, mark].into_iter().collect();
        let after_base = bracketed.find(&seq).expect("mark sequence") + base.len_utf8();
        assert!(
            !offsets.contains(&after_base),
            "ar: break after {base:?} at byte {after_base} splits {seq:?}: {offsets:?}"
        );
    }
    // Where UAX #14 does allow a break after ASCII punctuation, it is still
    // offered (craft-text gives it at penalty 0, which the merge keeps).
    let hyphenated = "مرحبا-العالم";
    let after_hyphen = hyphenated.find('-').expect("hyphen") + '-'.len_utf8();
    assert!(
        break_offsets(hyphenated, Some("ar")).contains(&after_hyphen),
        "ar: UAX #14 allows a break after '-' here, so it must be offered"
    );
    let slashed = "مرحبا/العالم";
    let after_slash = slashed.find('/').expect("slash") + '/'.len_utf8();
    assert!(
        break_offsets(slashed, Some("ar")).contains(&after_slash),
        "ar: UAX #14 allows a break after '/' here, so it must be offered"
    );
}

#[test]
fn hunt0180_a_mixed_thai_word_motion_skips_spaces() {
    // With a Thai word anywhere in the text, the dictionary branch treats
    // every craft line break as both a word start and end. A space break then
    // makes word motion stop at the start of the next Latin word as if it
    // were a word end: from the end of "hello" it stops at byte 6 ("world"
    // start) instead of byte 11 ("world" end).
    let text = "hello world สวัสดี";
    assert_eq!(
        crate::text_layout::next_word_boundary(text, Some("th"), 5),
        11,
        "next word after the end of \"hello\" must be the end of \"world\""
    );
}

#[test]
fn m106_s1_aligned_bullets_follow_slide_when_direction_changes() {
    let ctx = text_ctx();
    let runs = [run("שלום\nעולם\nLatin")];
    let rect = Rect::from_min_size(pos2(37.0, 19.0), vec2(BOX_W, 400.0));
    for align in [Align::Center, Align::Right] {
        for direction in [ParagraphDirection::Auto, ParagraphDirection::Rtl] {
            let mut styles = vec![
                Paragraph {
                    list: ListKind::Bullet,
                    direction,
                    ..Default::default()
                };
                3
            ];
            styles[2].direction = ParagraphDirection::Ltr;
            let slide = crate::text_layout::layout_text(
                &ctx,
                rect,
                1.0,
                &runs,
                &styles,
                align,
                VAlign::Top,
                Autofit::None,
            );
            let job = crate::inline_edit_layout_job_with_wrap(
                &ctx, 1.0, 1.0, &runs, &styles, align, BOX_W, true, true,
            );
            let galley = crate::inline_edit_galley(&ctx, job, &styles, align, BOX_W, 1.0);
            let markers = crate::inline_edit_markers(
                &ctx, 1.0, 1.0, &runs, &styles, align, &galley, rect.min,
            );
            assert_eq!(markers.len(), 3);
            for (marker, paragraph) in markers.iter().zip(&slide.paragraphs) {
                let expected = paragraph.marker.as_ref().expect("slide bullet");
                assert!(
                    marker.pos.distance(expected.pos) < 1.0,
                    "{:?} {:?}",
                    marker.pos,
                    expected.pos
                );
            }
        }
    }
}

#[test]
fn m106_s2_decorations_end_in_first_rtl_column() {
    let ctx = text_ctx();
    let mut first = run("שלום");
    first.underline = true;
    first.highlight = Some(Color32::RED);
    let laid = crate::text_layout::layout_text_with_columns(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(BOX_W, 90.0)),
        1.0,
        &[first, run(&" עולם".repeat(40))],
        &[Paragraph {
            direction: ParagraphDirection::Rtl,
            ..Default::default()
        }],
        Align::Left,
        VAlign::Top,
        Autofit::None,
        true,
        2,
        0.0,
    );
    assert_eq!(laid.paragraphs.len(), 2);
    assert_eq!(laid.paragraphs[0].underlines.len(), 1);
    assert_eq!(laid.paragraphs[0].highlights.len(), 1);
    assert!(laid.paragraphs[1].underlines.is_empty());
    assert!(laid.paragraphs[1].highlights.is_empty());
}

#[test]
fn m106_s4_japanese_punctuation_and_decimal_boundaries() {
    for (text, first, prefix) in [("ア・イ", "ア", "ア・"), ("東京１２駅", "東京", "東京１２")]
    {
        let lang = Some("ja");
        assert_eq!(crate::next_word_boundary(text, lang, 0), first.len());
        assert_eq!(
            crate::previous_word_boundary(text, lang, text.len()),
            prefix.len()
        );
        assert_eq!(
            crate::word_range_at(text, lang, prefix.len()),
            (prefix.len(), text.len())
        );
    }
}

#[test]
fn hunt0180_a_rtl_multicolumn_text_stays_inside_box() {
    let ctx = text_ctx();
    let style = Paragraph {
        direction: ParagraphDirection::Rtl,
        ..Paragraph::default()
    };
    // Two columns in a 320-px box: each column is 160 px wide. One huge
    // glyph cannot shrink below the full box width check, so the first RTL
    // column's right-anchored glyph spills out of the left side of the box.
    let mut huge = run("W");
    huge.size = 400.0;
    let laid = crate::text_layout::layout_text_with_columns(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(BOX_W, 300.0)),
        1.0,
        &[huge],
        std::slice::from_ref(&style),
        Align::Left,
        VAlign::Top,
        Autofit::Shrink,
        true,
        2,
        0.0,
    );
    let para = laid.paragraphs.first().expect("one paragraph");
    let row = para.galley.rows.first().expect("one row");
    let left = para.pos.x
        + row
            .glyphs
            .iter()
            .map(|g| row.pos.x + g.pos.x)
            .fold(f32::INFINITY, f32::min);
    let right = para.pos.x
        + row
            .glyphs
            .iter()
            .map(|g| row.pos.x + g.pos.x + g.advance_width)
            .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        left >= -0.5 && right <= BOX_W + 0.5,
        "RTL text in a 2-column box must stay inside 0..{BOX_W}: span {left}..{right} \
         (shrink {})",
        laid.shrink
    );
}

#[test]
fn m106_s2_inline_edit_neutral_paragraph_inherits_previous_rtl() {
    let ctx = text_ctx();
    let styles = [Paragraph::default(), Paragraph::default()];
    // A line of digits after an Arabic paragraph has no strong character, so
    // it inherits the Arabic paragraph's right-to-left base direction.
    let slide = laid_out(&ctx, &[run("مرحبا\n123 456")], &styles, Align::Left);
    let (_, slide_right) = row_edges(&slide.paragraphs[1].galley, 0);
    let slide_right = slide.paragraphs[1].pos.x + slide_right;
    assert!(
        (slide_right - BOX_W).abs() < 1.5,
        "sanity: the digits line is right-aligned on the slide: right {slide_right}"
    );

    let job = crate::text_layout::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &[run("مرحبا\n123 456")],
        &styles,
        Align::Left,
        BOX_W,
        true,
        true,
    );
    let galley = crate::inline_edit_galley(&ctx, job, &styles, Align::Left, BOX_W, 1.0);
    let row = galley.rows.get(1).expect("second paragraph row");
    assert!(
        row.rtl_paragraph,
        "inline editing must give the neutral digits line the inherited RTL base \
         direction, got rtl_paragraph={}",
        row.rtl_paragraph
    );
    let (_, inline_right) = row_edges(&galley, 1);
    assert!(
        (inline_right - slide_right).abs() < 1.5,
        "inline edit must keep the digits line where the slide puts it: \
         inline right {inline_right} vs slide {slide_right}"
    );
}
