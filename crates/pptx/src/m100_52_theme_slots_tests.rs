//! M100 s5: PowerPoint import fills the course theme's colour slots from the
//! theme part it already reads.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Color;

use crate::import_pptx;
use crate::m26_fidelity_tests::build_pptx;

#[test]
fn m100_52_pptx_import_fills_theme_color_slots() {
    let theme_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <a:themeElements>
    <a:clrScheme name="Custom">
      <a:dk1><a:srgbClr val="111111"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1B2A49"/></a:dk2>
      <a:lt2><a:srgbClr val="F4EBD0"/></a:lt2>
      <a:accent1><a:srgbClr val="E91E63"/></a:accent1>
      <a:accent2><a:srgbClr val="00BCD4"/></a:accent2>
      <a:accent3><a:srgbClr val="FFC107"/></a:accent3>
      <a:accent4><a:srgbClr val="673AB7"/></a:accent4>
      <a:accent5><a:srgbClr val="4CAF50"/></a:accent5>
      <a:accent6><a:srgbClr val="FF5722"/></a:accent6>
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

    let slide_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
      <p:spPr>
        <a:xfrm><a:off x="0" y="0"/><a:ext cx="1000000" cy="1000000"/></a:xfrm>
        <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
        <a:solidFill><a:schemeClr val="accent1"/></a:solidFill>
      </p:spPr>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
</Relationships>"#;
    let layout_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;
    let master_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;

    let bytes = build_pptx(
        &[slide_xml],
        &[
            ("ppt/slides/_rels/slide1.xml.rels", slide_rels.as_bytes()),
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

    let imported = import_pptx(&bytes, "Theme slots").expect("deck imports");
    let theme = &imported.course.theme;
    assert_eq!(theme.accent, Color("#E91E63".into()));
    assert_eq!(theme.text, Color("#111111".into()));
    assert_eq!(theme.background, Color("#FFFFFF".into()));
    assert_eq!(theme.text_2, Some(Color("#1B2A49".into())));
    assert_eq!(theme.background_2, Some(Color("#F4EBD0".into())));
    assert_eq!(theme.accent_2, Some(Color("#00BCD4".into())));
    assert_eq!(theme.accent_3, Some(Color("#FFC107".into())));
    assert_eq!(theme.accent_4, Some(Color("#673AB7".into())));
    assert_eq!(theme.accent_5, Some(Color("#4CAF50".into())));
    assert_eq!(theme.accent_6, Some(Color("#FF5722".into())));
    assert_eq!(theme.link, Some(Color("#0000FF".into())));
    assert_eq!(theme.visited_link, Some(Color("#800080".into())));
}
