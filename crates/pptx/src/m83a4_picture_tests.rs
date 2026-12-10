//! Tests for M83 A4 PPTX picture import (adjustments, recolour, soft edge,
//! reflection, glow, outer shadow, picture shape, outline, and 3D skip report).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{
    Color, MAX_REFLECTION_BLUR, MAX_REFLECTION_GAP, MAX_SOFT_EDGE, ObjectKind,
    REFLECTION_SIZE_RANGE, Recolor, Severity, ShapeKind,
};

use crate::m26_fidelity_tests::build_pptx;
use crate::{SkipKind, import_pptx};

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn slide_with_pics(pics_xml: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
      {pics_xml}
    </p:spTree>
  </p:cSld>
</p:sld>"#
    )
}

fn pic_xml(id: u32, blip_inner: &str, sp_pr_inner: &str) -> String {
    format!(
        r#"<p:pic>
  <p:nvPicPr><p:cNvPr id="{id}" name="Pic {id}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
  <p:blipFill>
    <a:blip r:embed="rId2">{blip_inner}</a:blip>
    <a:stretch><a:fillRect/></a:stretch>
  </p:blipFill>
  <p:spPr>
    <a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="1828800"/></a:xfrm>
    {sp_pr_inner}
  </p:spPr>
</p:pic>"#
    )
}

fn pic_rels(with_layout: bool) -> &'static str {
    if with_layout {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/pic.png"/>
</Relationships>"#
    } else {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/pic.png"/>
</Relationships>"#
    }
}

fn assert_no_validation_errors(course: &coursecraft_course::Course) {
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no validation errors, got: {errors:?}"
    );
}

#[test]
fn lum_brightness_and_contrast_import_and_cap_hostile_values() {
    let normal = pic_xml(2, r#"<a:lum bright="25000" contrast="-40000"/>"#, "");
    let hostile = pic_xml(
        3,
        r#"<a:lum bright="999999999" contrast="-999999999"/>"#,
        "",
    );
    let neutral = pic_xml(4, r#"<a:lum bright="0" contrast="0"/>"#, "");
    let slide = slide_with_pics(&format!("{normal}{hostile}{neutral}"));

    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "Lum test").unwrap();
    assert_no_validation_errors(&imported.course);

    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 3);

    let ObjectKind::Image { adjust: adj0, .. } = &objects[0].kind else {
        panic!("expected image");
    };
    let adj0 = adj0.as_ref().expect("normal lum should produce adjust");
    assert!((adj0.brightness - 0.25).abs() < 1e-4);
    assert!((adj0.contrast + 0.40).abs() < 1e-4);

    let ObjectKind::Image { adjust: adj1, .. } = &objects[1].kind else {
        panic!("expected image");
    };
    let adj1 = adj1
        .as_ref()
        .expect("hostile lum should produce clamped adjust");
    assert!((adj1.brightness - 1.0).abs() < 1e-6);
    assert!((adj1.contrast + 1.0).abs() < 1e-6);

    let ObjectKind::Image { adjust: adj2, .. } = &objects[2].kind else {
        panic!("expected image");
    };
    assert!(
        adj2.is_none(),
        "zero brightness and contrast should be None"
    );
}

#[test]
fn grayscl_and_duotone_recolour_import() {
    let grey = pic_xml(2, r#"<a:grayscl/>"#, "");
    let duotone_srgb = pic_xml(
        3,
        r#"<a:duotone><a:srgbClr val="1F6FB2"/><a:srgbClr val="FFFFFF"/></a:duotone>"#,
        "",
    );
    let duotone_scheme = pic_xml(
        4,
        r#"<a:duotone><a:schemeClr val="accent1"/><a:srgbClr val="FFFFFF"/></a:duotone>"#,
        "",
    );
    let slide = slide_with_pics(&format!("{grey}{duotone_srgb}{duotone_scheme}"));

    let theme_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Test">
  <a:themeElements>
    <a:clrScheme name="Custom">
      <a:dk1><a:srgbClr val="000000"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="111111"/></a:dk2>
      <a:lt2><a:srgbClr val="EEEEEE"/></a:lt2>
      <a:accent1><a:srgbClr val="2E8B57"/></a:accent1>
      <a:accent2><a:srgbClr val="B22222"/></a:accent2>
      <a:accent3><a:srgbClr val="4682B4"/></a:accent3>
      <a:accent4><a:srgbClr val="DAA520"/></a:accent4>
      <a:accent5><a:srgbClr val="6A5ACD"/></a:accent5>
      <a:accent6><a:srgbClr val="20B2AA"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink>
      <a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
  </a:themeElements>
</a:theme>"#;
    let master_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"#;
    let layout_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
</p:sldLayout>"#;
    let layout_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;
    let master_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;

    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(true).as_bytes(),
            ),
            ("ppt/slideLayouts/slideLayout1.xml", layout_xml.as_bytes()),
            (
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
                layout_rels.as_bytes(),
            ),
            ("ppt/slideMasters/slideMaster1.xml", master_xml.as_bytes()),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                master_rels.as_bytes(),
            ),
            ("ppt/theme/theme1.xml", theme_xml.as_bytes()),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "Recolour test").unwrap();
    assert_no_validation_errors(&imported.course);

    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 3);

    let ObjectKind::Image { adjust: a0, .. } = &objects[0].kind else {
        panic!("expected image");
    };
    assert_eq!(a0.as_ref().unwrap().recolor, Recolor::Greyscale);

    let ObjectKind::Image { adjust: a1, .. } = &objects[1].kind else {
        panic!("expected image");
    };
    assert_eq!(
        a1.as_ref().unwrap().recolor,
        Recolor::Duotone {
            color: Color("#1F6FB2".to_owned()),
        }
    );

    let ObjectKind::Image { adjust: a2, .. } = &objects[2].kind else {
        panic!("expected image");
    };
    assert_eq!(
        a2.as_ref().unwrap().recolor,
        Recolor::Duotone {
            color: Color("#2E8B57".to_owned()),
        }
    );
}

#[test]
fn soft_edge_and_reflection_import_and_cap_hostile_values() {
    let normal = pic_xml(
        2,
        "",
        r#"<a:effectLst>
  <a:softEdge rad="127000"/>
  <a:reflection blurRad="63500" stA="60000" endPos="45000" dist="38100"/>
</a:effectLst>"#,
    );
    let hostile = pic_xml(
        3,
        "",
        r#"<a:effectLst>
  <a:softEdge rad="99999999999"/>
  <a:reflection blurRad="99999999999" stA="999999" endPos="999999" dist="99999999999"/>
</a:effectLst>"#,
    );
    let slide = slide_with_pics(&format!("{normal}{hostile}"));

    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "Effects test").unwrap();
    assert_no_validation_errors(&imported.course);

    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 2);

    let ObjectKind::Image {
        soft_edge: se0,
        reflection: rf0,
        ..
    } = &objects[0].kind
    else {
        panic!("expected image");
    };
    let se0 = se0.expect("soft edge should be set");
    assert!(se0 > 0.0 && se0 <= MAX_SOFT_EDGE);
    let rf0 = rf0.as_ref().expect("reflection should be set");
    assert!((rf0.size - 0.45).abs() < 1e-4);
    assert!((rf0.opacity - 0.60).abs() < 1e-4);
    assert!(rf0.gap > 0.0);
    assert!(rf0.blur > 0.0);

    let ObjectKind::Image {
        soft_edge: se1,
        reflection: rf1,
        ..
    } = &objects[1].kind
    else {
        panic!("expected image");
    };
    let se1 = se1.expect("hostile soft edge should be capped");
    assert!((se1 - MAX_SOFT_EDGE).abs() < 1e-4);
    let rf1 = rf1.as_ref().expect("hostile reflection should be capped");
    assert!(rf1.size >= REFLECTION_SIZE_RANGE.0 && rf1.size <= REFLECTION_SIZE_RANGE.1);
    assert!(rf1.opacity >= 0.0 && rf1.opacity <= 1.0);
    assert!((rf1.gap - MAX_REFLECTION_GAP).abs() < 1e-4);
    assert!((rf1.blur - MAX_REFLECTION_BLUR).abs() < 1e-4);
}

#[test]
fn picture_glow_outer_shadow_shape_and_outline_import() {
    let styled = pic_xml(
        2,
        "",
        r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>
<a:ln w="25400"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:ln>
<a:effectLst>
  <a:outerShdw blurRad="50800" dist="38100" dir="2700000"><a:srgbClr val="000000"/></a:outerShdw>
  <a:glow rad="63500"><a:srgbClr val="FF8800"/></a:glow>
</a:effectLst>"#,
    );
    let rect_pic = pic_xml(3, "", r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#);
    let slide = slide_with_pics(&format!("{styled}{rect_pic}"));

    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "Styled picture test").unwrap();
    assert_no_validation_errors(&imported.course);

    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 2);

    let ObjectKind::Image {
        shape: sh0,
        outline: ol0,
        ..
    } = &objects[0].kind
    else {
        panic!("expected image");
    };
    assert_eq!(*sh0, Some(ShapeKind::Ellipse));
    let ol0 = ol0.as_ref().expect("outline should be imported");
    assert_eq!(ol0.color, Color("#112233".to_owned()));
    assert!(ol0.width > 0.0);

    let shadow = objects[0]
        .shadow
        .as_ref()
        .expect("shadow should be imported");
    assert_eq!(shadow.color, Color("#000000".to_owned()));
    assert!(shadow.blur > 0.0);

    let glow = objects[0].glow.as_ref().expect("glow should be imported");
    assert_eq!(glow.color, Color("#FF8800".to_owned()));
    assert!(glow.size > 0.0);

    let ObjectKind::Image { shape: sh1, .. } = &objects[1].kind else {
        panic!("expected image");
    };
    assert_eq!(*sh1, None, "rect prstGeom should stay None");
}

#[test]
fn scene3d_and_sp3d_add_one_import_report_row() {
    let s1 = slide_with_pics(&pic_xml(2, "", r#"<a:scene3d/>"#));
    let s2 = slide_with_pics(&pic_xml(2, "", r#"<a:sp3d/>"#));
    let s3 = slide_with_pics(&pic_xml(2, "", r#"<a:scene3d/><a:sp3d/>"#));

    let bytes = build_pptx(
        &[&s1, &s2, &s3],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            (
                "ppt/slides/_rels/slide3.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "3D effects test").unwrap();
    assert_no_validation_errors(&imported.course);

    for slide_num in 1..=3 {
        assert_eq!(
            imported.course.scenes[0].slides[slide_num - 1]
                .objects
                .len(),
            1,
            "picture should still import on slide {slide_num}"
        );
        let items: Vec<_> = imported
            .report
            .items
            .iter()
            .filter(|i| i.slide == slide_num && i.kind == SkipKind::Picture3dEffect)
            .collect();
        assert_eq!(
            items.len(),
            1,
            "expected exactly one Picture3dEffect row on slide {slide_num}"
        );
        assert_eq!(items[0].note, "3D picture effect left out");
    }
}

/// M88 T4: `a:softEdge` and `a:reflection` on a shape reach the shape, capped.
#[test]
fn shape_soft_edge_and_reflection_import_and_cap_hostile_values() {
    let shape = |id: u32, effects: &str| {
        format!(
            r#"<p:sp>
  <p:nvSpPr><p:cNvPr id="{id}" name="Box {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="914400"/></a:xfrm>
    <a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>
    <a:solidFill><a:srgbClr val="336699"/></a:solidFill>
    {effects}
  </p:spPr>
</p:sp>"#
        )
    };
    let normal = shape(
        2,
        r#"<a:effectLst>
  <a:softEdge rad="127000"/>
  <a:reflection blurRad="63500" stA="60000" endPos="45000" dist="38100"/>
</a:effectLst>"#,
    );
    let hostile = shape(
        3,
        r#"<a:effectLst>
  <a:softEdge rad="99999999999"/>
  <a:reflection blurRad="99999999999" stA="999999" endPos="999999" dist="99999999999"/>
</a:effectLst>"#,
    );
    let plain = shape(4, "");
    let slide = slide_with_pics(&format!("{normal}{hostile}{plain}"));
    let bytes = build_pptx(
        &[&slide],
        &[(
            "ppt/slides/_rels/slide1.xml.rels",
            pic_rels(false).as_bytes(),
        )],
    );
    let imported = import_pptx(&bytes, "Shape effects").unwrap();
    assert_no_validation_errors(&imported.course);
    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 3);
    let effects = |i: usize| match &objects[i].kind {
        ObjectKind::Shape {
            soft_edge,
            reflection,
            ..
        } => (*soft_edge, reflection.clone()),
        other => panic!("expected shape, got {other:?}"),
    };
    let (soft, reflection) = effects(0);
    assert!(soft.is_some_and(|w| w > 0.0 && w <= MAX_SOFT_EDGE));
    let r = reflection.expect("reflection");
    assert!((r.size - 0.45).abs() < 1e-4 && (r.opacity - 0.60).abs() < 1e-4);
    assert!(r.gap > 0.0 && r.blur > 0.0);
    let (soft, reflection) = effects(1);
    assert!((soft.expect("capped") - MAX_SOFT_EDGE).abs() < 1e-4);
    let r = reflection.expect("capped reflection");
    assert!((r.gap - MAX_REFLECTION_GAP).abs() < 1e-4);
    assert!((r.blur - MAX_REFLECTION_BLUR).abs() < 1e-4);
    assert_eq!(effects(2), (None, None));
}

/// M88 T5: `a:scene3d` camera rotation and `a:sp3d` extrusion and bevel map best effort on
/// pictures and shapes, clamped; an empty 3-D element keeps its report row.
#[test]
fn scene3d_and_sp3d_map_to_effect_3d_on_shapes_and_pictures() {
    let three_d = r#"<a:scene3d><a:camera prst="perspectiveFront"><a:rot lat="1200000" lon="21000000" rev="0"/></a:camera></a:scene3d>
<a:sp3d extrusionH="635000"><a:bevelT w="127000" h="63500" prst="angle"/><a:extrusionClr><a:srgbClr val="ff8800"/></a:extrusionClr></a:sp3d>"#;
    let shape = format!(
        r#"<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="914400"/></a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
    <a:solidFill><a:srgbClr val="336699"/></a:solidFill>
    {three_d}
  </p:spPr>
</p:sp>"#
    );
    let pic = pic_xml(3, "", three_d);
    let slide = slide_with_pics(&format!("{shape}{pic}"));
    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(false).as_bytes(),
            ),
            ("ppt/media/pic.png", TINY_PNG),
        ],
    );
    let imported = import_pptx(&bytes, "3D map").unwrap();
    assert_no_validation_errors(&imported.course);
    let objects = &imported.course.scenes[0].slides[0].objects;
    assert_eq!(objects.len(), 2);
    for object in objects {
        let (ObjectKind::Shape { effect_3d, .. } | ObjectKind::Image { effect_3d, .. }) =
            &object.kind
        else {
            panic!("shape or image");
        };
        let e = effect_3d.as_ref().expect("effect imported");
        assert!((e.rot_x - 20.0).abs() < 1e-3, "{}", e.rot_x);
        // 350 degrees folds to -10.
        assert!((e.rot_y + 10.0).abs() < 1e-3, "{}", e.rot_y);
        assert!(e.perspective > 0.0 && e.depth > 0.0);
        assert_eq!(
            e.depth_color.as_ref().map(|c| c.0.as_str()),
            Some("#FF8800")
        );
        assert!(e.bevel.is_some());
    }
    assert!(
        imported
            .report
            .items
            .iter()
            .all(|i| i.kind != SkipKind::Picture3dEffect),
        "a mapped effect is not reported as left out"
    );
}

/// M88 review: a theme-coloured extrusion keeps its colour, overflowing numbers land on the
/// caps, and a legacy oblique camera is flat.
#[test]
fn scene3d_scheme_colours_and_overflowing_numbers_are_handled() {
    let three_d = r#"<a:scene3d><a:camera prst="legacyObliqueTopLeft"><a:rot lat="1200000" lon="0" rev="0"/></a:camera></a:scene3d>
<a:sp3d extrusionH="1e50"><a:bevelT w="1e50" h="1e50"/><a:extrusionClr><a:schemeClr val="accent1"/></a:extrusionClr></a:sp3d>"#;
    let shape = format!(
        r#"<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="914400"/></a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
    <a:solidFill><a:srgbClr val="336699"/></a:solidFill>
    <a:effectLst><a:softEdge rad="1e50"/></a:effectLst>
    {three_d}
  </p:spPr>
</p:sp>"#
    );
    let slide = slide_with_pics(&shape);
    let theme_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Test">
  <a:themeElements>
    <a:clrScheme name="Custom">
      <a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="111111"/></a:dk2><a:lt2><a:srgbClr val="EEEEEE"/></a:lt2>
      <a:accent1><a:srgbClr val="2E8B57"/></a:accent1><a:accent2><a:srgbClr val="B22222"/></a:accent2>
      <a:accent3><a:srgbClr val="4682B4"/></a:accent3><a:accent4><a:srgbClr val="DAA520"/></a:accent4>
      <a:accent5><a:srgbClr val="6A5ACD"/></a:accent5><a:accent6><a:srgbClr val="20B2AA"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
  </a:themeElements>
</a:theme>"#;
    let master_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"#;
    let layout_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
</p:sldLayout>"#;
    let layout_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;
    let master_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;
    let bytes = build_pptx(
        &[&slide],
        &[
            (
                "ppt/slides/_rels/slide1.xml.rels",
                pic_rels(true).as_bytes(),
            ),
            ("ppt/slideLayouts/slideLayout1.xml", layout_xml.as_bytes()),
            (
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
                layout_rels.as_bytes(),
            ),
            ("ppt/slideMasters/slideMaster1.xml", master_xml.as_bytes()),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                master_rels.as_bytes(),
            ),
            ("ppt/theme/theme1.xml", theme_xml.as_bytes()),
        ],
    );
    let imported = import_pptx(&bytes, "3D scheme").unwrap();
    let object = &imported.course.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape {
        effect_3d,
        soft_edge,
        ..
    } = &object.kind
    else {
        panic!("shape");
    };
    let e = effect_3d.as_ref().expect("effect imported");
    assert_eq!(e.depth, 200.0, "an overflowing depth is capped, not zeroed");
    assert_eq!(e.bevel.as_ref().map(|b| b.width), Some(60.0));
    assert_eq!(
        e.depth_color.as_ref().map(|c| c.0.as_str()),
        Some("#2E8B57"),
        "the theme colour resolves"
    );
    assert_eq!(e.perspective, 0.0, "a legacy oblique camera is flat");
    assert_eq!(*soft_edge, Some(200.0));
}
