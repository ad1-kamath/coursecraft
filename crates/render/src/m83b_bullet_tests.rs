//! M83 B: bullets and numbering in the shared text layout (editor and player draw this).

use coursecraft_course::{
    Align, Autofit, Baseline, BulletIcon, IconStyle, ListKind, NumberScheme, Paragraph, VAlign,
};
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;
use crate::text_layout::{LaidText, format_number_scheme, layout_text};

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    ctx
}

fn run(text: &str) -> ResolvedTextRun {
    ResolvedTextRun {
        weight: None,
        highlight: None,
        shadow: false,
        text: text.to_owned(),
        size: 20.0,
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

fn lay(ctx: &egui::Context, text: &str, paragraph: Paragraph) -> LaidText {
    layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0)),
        1.0,
        &[run(text)],
        &[paragraph],
        Align::Left,
        VAlign::Top,
        Autofit::None,
    )
}

fn bullet(extra: impl FnOnce(&mut Paragraph)) -> Paragraph {
    let mut p = Paragraph {
        list: ListKind::Bullet,
        ..Paragraph::default()
    };
    extra(&mut p);
    p
}

#[test]
fn every_number_format_writes_its_marker() {
    use NumberScheme as N;
    let cases = [
        (N::ArabicPeriod, "3."),
        (N::ArabicParenR, "3)"),
        (N::ArabicParenBoth, "(3)"),
        (N::ArabicPlain, "3"),
        (N::AlphaLcPeriod, "c."),
        (N::AlphaLcParenR, "c)"),
        (N::AlphaLcParenBoth, "(c)"),
        (N::AlphaUcPeriod, "C."),
        (N::AlphaUcParenR, "C)"),
        (N::AlphaUcParenBoth, "(C)"),
        (N::RomanLcPeriod, "iii."),
        (N::RomanLcParenR, "iii)"),
        (N::RomanLcParenBoth, "(iii)"),
        (N::RomanUcPeriod, "III."),
        (N::RomanUcParenR, "III)"),
        (N::RomanUcParenBoth, "(III)"),
    ];
    assert_eq!(cases.len(), NumberScheme::ALL.len());
    for (scheme, expected) in cases {
        assert_eq!(format_number_scheme(3, scheme), expected, "{scheme:?}");
    }
    // Hostile numbers: Roman numerals above 3999 fall back to digits, keeping the brackets.
    assert_eq!(format_number_scheme(99_999, N::RomanUcParenBoth), "(99999)");
    assert_eq!(format_number_scheme(0, N::ArabicPlain), "1");
}

#[test]
fn margin_left_and_indent_place_the_text_and_the_marker() {
    let ctx = context();
    let plain = lay(&ctx, "Item", bullet(|_| {}));
    assert!((plain.paragraphs[0].indent - 24.0).abs() < 0.01);

    let laid = lay(&ctx, "Item", bullet(|p| p.margin_left = Some(100.0)));
    assert!((laid.paragraphs[0].indent - 100.0).abs() < 0.01);
    let marker = laid.paragraphs[0].marker.as_ref().expect("marker");
    // Without `indent` the marker keeps its place just left of the text.
    assert!(
        (marker.pos.x - (100.0 - 6.0)).abs() < 0.01,
        "{}",
        marker.pos.x
    );

    // A hanging indent puts the marker's left edge at margin_left + indent.
    let hung = lay(
        &ctx,
        "Item",
        bullet(|p| {
            p.margin_left = Some(100.0);
            p.indent = Some(-40.0);
        }),
    );
    let marker = hung.paragraphs[0].marker.as_ref().expect("marker");
    let left = marker.pos.x - marker.galley.size().x;
    assert!((left - 60.0).abs() < 0.5, "left edge {left}");
    assert!((hung.paragraphs[0].indent - 100.0).abs() < 0.01);
}

#[test]
fn hostile_margins_stay_finite() {
    let ctx = context();
    for value in [f32::NAN, f32::INFINITY, -5.0, 1.0e9] {
        let laid = lay(
            &ctx,
            "Item",
            bullet(|p| {
                p.margin_left = Some(value);
                p.indent = Some(value);
            }),
        );
        let p = &laid.paragraphs[0];
        assert!(p.indent.is_finite() && p.indent <= 2000.0 + 0.01, "{value}");
        let marker = p.marker.as_ref().expect("marker");
        assert!(marker.pos.x.is_finite());
    }
}

#[test]
fn a_first_line_indent_moves_text_without_a_marker() {
    let ctx = context();
    let plain = lay(&ctx, "Hello", Paragraph::default());
    let indented = lay(
        &ctx,
        "Hello",
        Paragraph {
            indent: Some(30.0),
            ..Paragraph::default()
        },
    );
    assert!(indented.width > plain.width + 29.0);
}

#[test]
fn bullet_scale_sizes_the_marker_from_the_first_run() {
    let ctx = context();
    let size = |p: Paragraph| {
        let laid = lay(&ctx, "Item", p);
        laid.paragraphs[0]
            .marker
            .as_ref()
            .and_then(|m| m.vector)
            .map(|v| v.size)
            .expect("the default bullet is a vector bullet")
    };
    assert!((size(bullet(|_| {})) - 20.0).abs() < 0.01);
    assert!((size(bullet(|p| p.bullet_scale = Some(2.0))) - 40.0).abs() < 0.01);
    assert!((size(bullet(|p| p.bullet_scale = Some(0.5))) - 10.0).abs() < 0.01);
    // The relative size wins over the absolute one; hostile values are clamped.
    assert!(
        (size(bullet(|p| {
            p.bullet_scale = Some(2.0);
            p.bullet_size = Some(8.0);
        })) - 40.0)
            .abs()
            < 0.01
    );
    assert!((size(bullet(|p| p.bullet_scale = Some(1000.0))) - 80.0).abs() < 0.01);
    assert!((size(bullet(|p| p.bullet_size = Some(30.0))) - 30.0).abs() < 0.01);
}

#[test]
fn an_icon_bullet_is_a_square_of_the_marker_size_on_the_text_middle() {
    let ctx = context();
    let icon = BulletIcon {
        name: "check".to_owned(),
        style: IconStyle::Filled,
        path: "M2 2h20v20H2z".to_owned(),
        even_odd: false,
    };
    let laid = lay(
        &ctx,
        "Item",
        bullet(|p| {
            p.bullet_icon = Some(icon);
            p.bullet_scale = Some(1.5);
            p.bullet = Some("★".to_owned());
        }),
    );
    let marker = laid.paragraphs[0].marker.as_ref().expect("marker");
    let drawn = marker.icon.as_ref().expect("icon marker");
    assert!(marker.vector.is_none(), "the icon wins over the glyph");
    assert!((drawn.rect.width() - 30.0).abs() < 0.01);
    assert!((drawn.rect.height() - 30.0).abs() < 0.01);
    assert!((drawn.rect.right() - (24.0 - 6.0)).abs() < 0.01);
    // Centred 0.27 of the text size above the first baseline.
    let baseline = laid.paragraphs[0].pos.y
        + crate::text_layout::first_baseline(&laid.paragraphs[0].galley).unwrap();
    assert!((drawn.rect.center().y - (baseline - 0.27 * 20.0)).abs() < 0.6);
    // Moving the marker (centred text blocks, effects) moves the icon too.
    let moved = marker.translated(vec2(5.0, 7.0));
    let moved_icon = moved.icon.as_ref().expect("icon");
    assert!((moved_icon.rect.center().x - drawn.rect.center().x - 5.0).abs() < 0.01);
    assert!((moved_icon.rect.center().y - drawn.rect.center().y - 7.0).abs() < 0.01);
}

#[test]
fn a_symbol_bullet_is_drawn_from_the_bundled_font_and_centred() {
    let ctx = context();
    // Wingdings 0xD8 (an arrowhead) is Unicode U+2B9A; no hand-drawn shape stands in for it.
    let laid = lay(
        &ctx,
        "Item",
        bullet(|p| p.bullet = Some("\u{2B9A}".to_owned())),
    );
    let paragraph = &laid.paragraphs[0];
    let marker = paragraph.marker.as_ref().expect("marker");
    assert!(marker.vector.is_none(), "drawn from the font, not by hand");
    let glyph = marker.galley.rows[0].glyphs[0];
    assert_eq!(glyph.chr, '\u{2B9A}');
    assert!(
        !glyph.uv_rect.is_nothing(),
        "the bundled font has the glyph"
    );
    // The ink's middle sits near 0.27 of the size above the text baseline.
    let text_baseline =
        paragraph.pos.y + crate::text_layout::first_baseline(&paragraph.galley).unwrap();
    let marker_baseline =
        marker.pos.y + crate::text_layout::first_baseline(&marker.galley).unwrap();
    let ink_mid = marker_baseline + glyph.uv_rect.offset.y + glyph.uv_rect.size.y * 0.5;
    assert!(
        (ink_mid - (text_baseline - 0.27 * 20.0)).abs() < 1.5,
        "ink {ink_mid} baseline {text_baseline}"
    );
}

#[test]
fn an_overlong_custom_bullet_is_cut_to_eight_bytes() {
    let ctx = context();
    let laid = lay(&ctx, "Item", bullet(|p| p.bullet = Some("★".repeat(40))));
    let marker = laid.paragraphs[0].marker.as_ref().expect("marker");
    assert!(marker.galley.text().len() <= coursecraft_course::BULLET_MAX_BYTES);
}

#[test]
fn the_layout_cache_tells_new_paragraph_fields_apart() {
    let ctx = context();
    let a = lay(&ctx, "Item", bullet(|p| p.margin_left = Some(50.0)));
    let b = lay(&ctx, "Item", bullet(|p| p.margin_left = Some(80.0)));
    let c = lay(&ctx, "Item", bullet(|p| p.indent = Some(-10.0)));
    let d = lay(&ctx, "Item", bullet(|p| p.indent = Some(-20.0)));
    assert!((a.paragraphs[0].indent - 50.0).abs() < 0.01);
    assert!((b.paragraphs[0].indent - 80.0).abs() < 0.01);
    let left = |l: &LaidText| {
        let m = l.paragraphs[0].marker.as_ref().unwrap();
        m.pos.x - m.galley.size().x
    };
    assert!((left(&c) - left(&d) - 10.0).abs() < 0.5);
    let icon = |path: &str| BulletIcon {
        name: "x".to_owned(),
        style: IconStyle::Filled,
        path: path.to_owned(),
        even_odd: false,
    };
    let e = lay(
        &ctx,
        "Item",
        bullet(|p| p.bullet_icon = Some(icon("M0 0h4v4H0z"))),
    );
    let f = lay(
        &ctx,
        "Item",
        bullet(|p| p.bullet_icon = Some(icon("M0 0h8v8H0z"))),
    );
    let path = |l: &LaidText| {
        l.paragraphs[0]
            .marker
            .as_ref()
            .unwrap()
            .icon
            .as_ref()
            .unwrap()
            .icon
            .path
            .clone()
    };
    assert_ne!(path(&e), path(&f));
}

#[test]
fn the_in_place_editor_indents_list_text_and_gets_one_marker_per_list_paragraph() {
    let ctx = context();
    let runs = [run("One\nTwo\nThree")];
    let paragraphs = vec![
        Paragraph {
            list: ListKind::Bullet,
            ..Paragraph::default()
        },
        Paragraph::default(),
        Paragraph {
            list: ListKind::Number,
            ..Paragraph::default()
        },
    ];
    let job = crate::inline_edit_layout_job_with_wrap(
        &ctx,
        1.0,
        1.0,
        &runs,
        &paragraphs,
        Align::Left,
        400.0,
        true,
        true,
    );
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let x = |row: usize| galley.rows[row].glyphs[0].pos.x + galley.rows[row].pos.x;
    assert!(x(0) > x(1) + 1.0, "a list paragraph starts indented");
    assert!(x(2) > x(1) + 1.0);
    let markers = crate::inline_edit_markers(
        &ctx,
        1.0,
        1.0,
        &runs,
        &paragraphs,
        Align::Left,
        &galley,
        pos2(10.0, 10.0),
    );
    assert_eq!(markers.len(), 2);
    assert!(markers[0].pos.y < markers[1].pos.y);
}
