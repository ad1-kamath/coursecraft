//! M83 B: PowerPoint bullets: symbol fonts, relative sizes, margins and the autonum types.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{ListKind, NumberScheme, ObjectKind, Paragraph};

use crate::m26_fidelity_tests::build_pptx;
use crate::{SkipKind, import_pptx};

fn paragraphs_of(ppr: &[&str]) -> (Vec<Paragraph>, bool) {
    let mut body = String::new();
    for p_pr in ppr {
        body.push_str(&format!(
            "<a:p><a:pPr {p_pr}</a:pPr><a:r><a:t>Item</a:t></a:r></a:p>"
        ));
    }
    let slide_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>
      <p:txBody><a:bodyPr/>{body}</p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#
    );
    let imported = import_pptx(&build_pptx(&[&slide_xml], &[]), "Bullets").unwrap();
    let replaced = imported
        .report
        .items
        .iter()
        .any(|i| i.kind == SkipKind::BulletSymbol);
    let objs = &imported.course.scenes[0].slides[0].objects;
    let paragraphs = match &objs[0].kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs.clone(),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => shape_text.paragraphs.clone(),
        other => panic!("expected text, got {other:?}"),
    };
    (paragraphs, replaced)
}

#[test]
fn symbol_font_bullets_become_unicode_characters() {
    let (paragraphs, replaced) = paragraphs_of(&[
        // Wingdings 0xA7 as the raw code, and 0xFC in the private-use area; Symbol 0xB7.
        r#"marL="342900" indent="-342900"><a:buFont typeface="Wingdings"/><a:buChar char="§"/>"#,
        r#"><a:buFont typeface="Wingdings"/><a:buChar char="&#xF0FC;"/>"#,
        r#"><a:buFont typeface="Symbol"/><a:buChar char="·"/>"#,
        // An ordinary font keeps its character.
        r#"><a:buFont typeface="Arial"/><a:buChar char="•"/>"#,
    ]);
    assert!(!replaced);
    assert_eq!(paragraphs[0].bullet.as_deref(), Some("\u{25AA}"));
    assert_eq!(paragraphs[1].bullet.as_deref(), Some("\u{2713}"));
    assert_eq!(paragraphs[2].bullet.as_deref(), Some("\u{2022}"));
    assert_eq!(paragraphs[3].bullet.as_deref(), Some("•"));
    assert!(paragraphs.iter().all(|p| p.list == ListKind::Bullet));
}

#[test]
fn an_unmapped_symbol_code_is_replaced_and_reported() {
    let (paragraphs, replaced) = paragraphs_of(&[
        r#"><a:buFont typeface="Symbol"/><a:buChar char="A"/>"#,
        r#"><a:buFont typeface="Wingdings"/><a:buChar char="&#xF001;"/>"#,
    ]);
    assert!(replaced, "a report row says the symbol was replaced");
    // A Greek capital the bundled font cannot draw, and a code below 0x21, have no mapping.
    for p in &paragraphs {
        assert_eq!(p.bullet.as_deref(), Some("\u{2022}"));
    }
}

#[test]
fn size_percentage_margins_and_hanging_indent_are_kept() {
    let (paragraphs, _) = paragraphs_of(&[
        r#"marL="342900" indent="-342900"><a:buSzPct val="75000"/><a:buChar char="•"/>"#,
        r#"marL="0" indent="171450"><a:buSzPts val="1800"/><a:buChar char="–"/>"#,
        r#"marL="99999999999" indent="-99999999999"><a:buChar char="–"/>"#,
    ]);
    // 9144000 EMU = 1280 px, so 342900 EMU = 48 px.
    assert!((paragraphs[0].margin_left.unwrap() - 48.0).abs() < 0.01);
    assert!((paragraphs[0].indent.unwrap() + 48.0).abs() < 0.01);
    assert!((paragraphs[0].bullet_scale.unwrap() - 0.75).abs() < 1e-4);
    assert!(paragraphs[0].bullet_size.is_none());
    assert!((paragraphs[1].indent.unwrap() - 24.0).abs() < 0.01);
    assert!(paragraphs[1].bullet_scale.is_none());
    assert!(paragraphs[1].bullet_size.is_some());
    // Hostile EMU values are clamped, never passed on.
    assert_eq!(paragraphs[2].margin_left, Some(2000.0));
    assert_eq!(paragraphs[2].indent, Some(-2000.0));
}

#[test]
fn every_autonum_type_maps_to_a_scheme() {
    let types = [
        ("arabicPlain", NumberScheme::ArabicPlain),
        ("arabicParenBoth", NumberScheme::ArabicParenBoth),
        ("alphaLcParenBoth", NumberScheme::AlphaLcParenBoth),
        ("alphaUcParenR", NumberScheme::AlphaUcParenR),
        ("alphaUcParenBoth", NumberScheme::AlphaUcParenBoth),
        ("romanLcParenR", NumberScheme::RomanLcParenR),
        ("romanLcParenBoth", NumberScheme::RomanLcParenBoth),
        ("romanUcParenR", NumberScheme::RomanUcParenR),
        ("romanUcParenBoth", NumberScheme::RomanUcParenBoth),
        ("arabicPeriod", NumberScheme::ArabicPeriod),
    ];
    let props: Vec<String> = types
        .iter()
        .map(|(t, _)| format!(r#"><a:buAutoNum type="{t}"/>"#))
        .collect();
    let refs: Vec<&str> = props.iter().map(String::as_str).collect();
    let (paragraphs, _) = paragraphs_of(&refs);
    for ((name, scheme), paragraph) in types.iter().zip(&paragraphs) {
        assert_eq!(paragraph.number_scheme, Some(*scheme), "{name}");
        assert_eq!(paragraph.list, ListKind::Number);
    }
}
