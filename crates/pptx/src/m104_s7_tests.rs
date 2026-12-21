//! M104 s7: PowerPoint right-to-left paragraphs and run languages.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Align, ObjectKind, ParagraphDirection};

use crate::import_pptx;
use crate::m26_fidelity_tests::build_pptx;

fn slide_with_rtl_paragraph() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>
      <p:txBody><a:bodyPr/>
        <a:p>
          <a:pPr rtl="1" algn="r"/>
          <a:r><a:rPr lang="ar-SA"/><a:t>مرحبا بالعالم</a:t></a:r>
          <a:endParaRPr lang="ar-SA"/>
        </a:p>
        <a:p>
          <a:pPr/>
          <a:r><a:rPr lang="ar-SA"/><a:t>نص آخر</a:t></a:r>
        </a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#
    .to_string()
}

#[test]
fn m104_s7_rtl_paragraph_imports_as_rtl_with_start_alignment() {
    let slide_xml = slide_with_rtl_paragraph();
    let imported = import_pptx(&build_pptx(&[&slide_xml], &[]), "Arabic deck").unwrap();
    let objects = &imported.course.scenes[0].slides[0].objects;
    let (paragraphs, style) = match &objects[0].kind {
        ObjectKind::Text {
            paragraphs, style, ..
        } => (paragraphs.clone(), style.clone()),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => (shape_text.paragraphs.clone(), shape_text.style.clone()),
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(paragraphs[0].direction, ParagraphDirection::Rtl);
    assert_eq!(paragraphs[1].direction, ParagraphDirection::Auto);
    // algn="r" on an RTL paragraph is the start edge, which the model
    // stores as Align::Left (see the s2 layout rule).
    assert_eq!(style.align, Align::Left);
    // The most common run language suggests the course language.
    assert_eq!(imported.course.language.as_deref(), Some("ar-SA"));
    assert!(imported.course.is_playable());
}

#[test]
fn m104_s7_no_rtl_attribute_keeps_auto_direction_and_right_alignment() {
    let slide_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>
      <p:txBody><a:bodyPr/>
        <a:p><a:pPr algn="r"/><a:r><a:rPr lang="en-US"/><a:t>Hello</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;
    let imported = import_pptx(&build_pptx(&[slide_xml], &[]), "English deck").unwrap();
    let objects = &imported.course.scenes[0].slides[0].objects;
    let (paragraphs, style) = match &objects[0].kind {
        ObjectKind::Text {
            paragraphs, style, ..
        } => (paragraphs.clone(), style.clone()),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => (shape_text.paragraphs.clone(), shape_text.style.clone()),
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(paragraphs[0].direction, ParagraphDirection::Auto);
    assert_eq!(style.align, Align::Right);
    assert_eq!(imported.course.language.as_deref(), Some("en-US"));
}

#[test]
#[ignore = "M106 s7: language tags, XLIFF and PowerPoint"]
fn hunt0180_d_explicit_rtl_zero_keeps_arabic_paragraph_ltr() {
    let slide_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>
      <p:txBody><a:bodyPr/>
        <a:p>
          <a:pPr rtl="0" algn="l"/>
          <a:r><a:rPr lang="ar-SA"/><a:t>مرحبا بالعالم</a:t></a:r>
        </a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;
    let imported = import_pptx(&build_pptx(&[slide_xml], &[]), "Explicit LTR Arabic").unwrap();
    let objects = &imported.course.scenes[0].slides[0].objects;
    let paragraphs = match &objects[0].kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs.clone(),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => shape_text.paragraphs.clone(),
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(
        paragraphs[0].direction,
        ParagraphDirection::Ltr,
        "rtl=\"0\" is an explicit left-to-right paragraph even with Arabic text"
    );
}
