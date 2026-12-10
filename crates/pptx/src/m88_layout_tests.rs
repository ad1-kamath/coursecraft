//! M88 T3: slide layouts and masters import as course masters and layouts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;

use crate::import_pptx;

const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rect(id: u32, name: &str, x: u32) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFAA00"/></a:solidFill></p:spPr></p:sp>"#
    )
}

fn tree(shapes: &str) -> String {
    format!(
        r#"<p:cSld name="NAME"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld>"#
    )
}

/// A deck: one master (`master_shapes`), `layouts` as `(name, shapes, showMasterSp)`, and
/// slides as `(layout index or None, showMasterSp attribute, shapes)`.
fn deck(
    master_shapes: &str,
    layouts: &[(&str, &str, bool)],
    slides: &[(Option<usize>, bool, &str)],
) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let o = zip::write::SimpleFileOptions::default();
        let mut put = |path: &str, text: &str| {
            w.start_file(path, o).unwrap();
            w.write_all(text.as_bytes()).unwrap();
        };
        put(
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#,
        );
        put(
            "_rels/.rels",
            &format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#
            ),
        );
        let ids: String = (0..slides.len())
            .map(|i| format!(r#"<p:sldId id="{}" r:id="rS{}"/>"#, 256 + i, i + 1))
            .collect();
        put(
            "ppt/presentation.xml",
            &format!(
                r#"<p:presentation {NS}><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#
            ),
        );
        let slide_rels: String = (0..slides.len())
            .map(|i| {
                format!(
                    r#"<Relationship Id="rS{n}" Type="{REL}/slide" Target="slides/slide{n}.xml"/>"#,
                    n = i + 1
                )
            })
            .collect();
        put(
            "ppt/_rels/presentation.xml.rels",
            &format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rM" Type="{REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/>{slide_rels}</Relationships>"#
            ),
        );
        put(
            "ppt/theme/theme1.xml",
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:clrScheme name="C"><a:dk1><a:srgbClr val="111111"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="222222"/></a:dk2><a:lt2><a:srgbClr val="EEEEEE"/></a:lt2><a:accent1><a:srgbClr val="E91E63"/></a:accent1><a:accent2><a:srgbClr val="00BCD4"/></a:accent2><a:accent3><a:srgbClr val="FFC107"/></a:accent3><a:accent4><a:srgbClr val="673AB7"/></a:accent4><a:accent5><a:srgbClr val="4CAF50"/></a:accent5><a:accent6><a:srgbClr val="FF5722"/></a:accent6><a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme><a:fontScheme name="F"><a:majorFont><a:latin typeface="Arial"/></a:majorFont><a:minorFont><a:latin typeface="Arial"/></a:minorFont></a:fontScheme><a:fmtScheme name="Fmt"/></a:themeElements></a:theme>"#,
        );
        let layout_rels: String = (0..layouts.len())
            .map(|i| {
                format!(
                    r#"<Relationship Id="rL{n}" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout{n}.xml"/>"#,
                    n = i + 1
                )
            })
            .collect();
        put(
            "ppt/slideMasters/slideMaster1.xml",
            &format!(
                r#"<p:sldMaster {NS}>{}<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:sldMaster>"#,
                tree(master_shapes).replace(" name=\"NAME\"", "")
            ),
        );
        put(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            &format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{layout_rels}<Relationship Id="rT" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#
            ),
        );
        for (i, (name, shapes, hide)) in layouts.iter().enumerate() {
            let n = i + 1;
            let show = if *hide { r#" showMasterSp="0""# } else { "" };
            // A name ending in "!ovr" gives the layout a colour-map override (dark layout).
            let (name, ovr) = match name.strip_suffix("!ovr") {
                Some(plain) => (
                    plain,
                    r#"<p:clrMapOvr><a:overrideClrMapping bg1="dk1" tx1="lt1" bg2="dk2" tx2="lt2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:clrMapOvr>"#,
                ),
                None => (*name, ""),
            };
            put(
                &format!("ppt/slideLayouts/slideLayout{n}.xml"),
                &format!(
                    r#"<p:sldLayout {NS}{show}>{}{ovr}</p:sldLayout>"#,
                    tree(shapes).replace("NAME", name)
                ),
            );
            put(
                &format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"),
                &format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rM" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#
                ),
            );
        }
        for (i, (layout, hide, shapes)) in slides.iter().enumerate() {
            let n = i + 1;
            let show = if *hide { r#" showMasterSp="0""# } else { "" };
            put(
                &format!("ppt/slides/slide{n}.xml"),
                &format!(
                    r#"<p:sld {NS}{show}>{}</p:sld>"#,
                    tree(shapes).replace(" name=\"NAME\"", "")
                ),
            );
            let target = layout.map_or(String::new(), |l| {
                format!(
                    r#"<Relationship Id="rL" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout{}.xml"/>"#,
                    l + 1
                )
            });
            put(
                &format!("ppt/slides/_rels/slide{n}.xml.rels"),
                &format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{target}</Relationships>"#
                ),
            );
        }
        w.finish().unwrap();
    }
    buf
}

#[test]
fn each_used_layout_becomes_a_layout_under_its_master() {
    let bytes = deck(
        &rect(2, "Logo", 0),
        &[
            ("Title Slide", &rect(2, "TitleBar", 914_400), false),
            ("Content", &rect(2, "SideBar", 1_828_800), false),
            ("Unused", &rect(2, "Nope", 0), false),
        ],
        &[
            (Some(0), false, &rect(2, "Own", 0)),
            (Some(1), false, &rect(2, "Own", 0)),
            (Some(0), false, &rect(2, "Own", 0)),
        ],
    );
    let imp = import_pptx(&bytes, "Layouts").expect("import");
    let course = &imp.course;
    let slides = &course.scenes[0].slides;
    // One master, two used layouts (the third layout is not used by any slide).
    assert_eq!(
        course.masters.len(),
        3,
        "{:?}",
        course.masters.iter().map(|m| &m.id).collect::<Vec<_>>()
    );
    let master = &course.masters[0];
    assert_eq!(master.master, None);
    assert_eq!(master.objects.len(), 1);
    let layouts: Vec<_> = course.layouts_of(&master.id).collect();
    assert_eq!(layouts.len(), 2);
    assert_eq!(layouts[0].title, "Title Slide");
    assert_eq!(layouts[1].title, "Content");
    assert_eq!(layouts[0].objects[0].name, "TitleBar");
    // Slides 1 and 3 share a layout; the slides keep only their own shape.
    assert_eq!(slides[0].master, slides[2].master);
    assert_ne!(slides[0].master, slides[1].master);
    assert_eq!(slides[0].master.as_deref(), Some(layouts[0].id.as_str()));
    for slide in slides {
        assert_eq!(slide.objects.len(), 1);
        assert_eq!(slide.objects[0].name, "Own");
        assert!(!slide.hide_master_graphics);
    }
    // Object ids never repeat across the master, its layout and the slide.
    let mut ids: Vec<&str> = vec![&master.objects[0].id, &layouts[0].objects[0].id];
    ids.push(&slides[0].objects[0].id);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 3, "{ids:?}");
    // The whole chain draws: no validation errors, no warnings about shared ids.
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .all(|i| i.severity != coursecraft_course::Severity::Error),
        "{issues:?}"
    );
    assert!(
        !issues.iter().any(|i| i.path.starts_with("/masters")),
        "{issues:?}"
    );
}

#[test]
fn layout_that_hides_master_shapes_keeps_the_flag() {
    let bytes = deck(
        &rect(2, "Logo", 0),
        &[
            ("Plain", &rect(2, "A", 0), false),
            ("Clean", &rect(2, "B", 0), true),
        ],
        &[
            (Some(0), false, ""),
            (Some(1), false, ""),
            (Some(1), true, ""),
        ],
    );
    let imp = import_pptx(&bytes, "Hide").expect("import");
    let course = &imp.course;
    let slides = &course.scenes[0].slides;
    let plain = course.master(slides[0].master.as_deref().unwrap()).unwrap();
    let clean = course.master(slides[1].master.as_deref().unwrap()).unwrap();
    assert!(!plain.hide_master_graphics);
    assert!(clean.hide_master_graphics);
    // The layout hides its master, so the slide draws the layout's own shape only.
    let drawn: Vec<&str> = course
        .slide_masters(&slides[1])
        .iter()
        .flat_map(|m| m.objects.iter().map(|o| o.name.as_str()))
        .collect();
    assert_eq!(drawn, ["B"]);
    // showMasterSp="0" on a slide hides everything under it.
    assert!(slides[2].hide_master_graphics);
    assert!(course.slide_masters(&slides[2]).is_empty());
}

#[test]
fn parts_without_shapes_link_to_nothing() {
    let bytes = deck(
        "",
        &[("Empty", "", false)],
        &[(Some(0), false, &rect(2, "Own", 0)), (None, false, "")],
    );
    let imp = import_pptx(&bytes, "Plain").expect("import");
    assert!(imp.course.masters.is_empty());
    for slide in &imp.course.scenes[0].slides {
        assert_eq!(slide.master, None);
    }
}

#[test]
fn a_master_without_a_layout_shows_on_a_slide_that_names_none() {
    let bytes = deck(&rect(2, "Logo", 0), &[], &[(None, false, "")]);
    let imp = import_pptx(&bytes, "NoLayout").expect("import");
    let course = &imp.course;
    assert_eq!(course.masters.len(), 1);
    assert_eq!(
        course.scenes[0].slides[0].master.as_deref(),
        Some(course.masters[0].id.as_str())
    );
}

fn scheme_rect(id: u32, name: &str) -> String {
    rect(id, name, 0).replace(
        r#"<a:srgbClr val="FFAA00"/>"#,
        r#"<a:schemeClr val="bg1"/>"#,
    )
}

#[test]
fn fixa_master_keeps_its_own_colours_despite_the_first_layouts_colour_map_override() {
    // Slide 1 uses a dark layout (bg1 and tx1 swapped); slide 2 a plain one. The shared
    // master is imported once, with the master's own colour map: bg1 stays white.
    let bytes = deck(
        &scheme_rect(2, "Back"),
        &[("Dark!ovr", "", false), ("Plain", &rect(2, "B", 0), false)],
        &[(Some(0), false, ""), (Some(1), false, "")],
    );
    let imp = import_pptx(&bytes, "Ovr").expect("import");
    let master = &imp.course.masters[0];
    assert_eq!(master.master, None);
    let kind = format!("{:?}", master.objects[0].kind).to_uppercase();
    assert!(kind.contains("FFFFFF"), "{kind}");
    assert!(!kind.contains("111111"), "{kind}");
}

fn group_of(id: u32, child_id: u32) -> String {
    format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{id}" name="G"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/><a:chOff x="0" y="0"/><a:chExt cx="914400" cy="914400"/></a:xfrm></p:grpSpPr>{}{}</p:grpSp>"#,
        rect(child_id, "Child", 0),
        rect(child_id + 1, "Child2", 0)
    )
}

#[test]
fn fixa_group_ids_are_prefixed_so_master_layout_and_slide_never_share_one() {
    let bytes = deck(
        &group_of(4, 5),
        &[("Layout", &group_of(4, 5), false)],
        &[(Some(0), false, &group_of(4, 5))],
    );
    let imp = import_pptx(&bytes, "Groups").expect("import");
    let course = &imp.course;
    let master = &course.masters[0];
    let layout = course
        .master(&course.scenes[0].slides[0].master.clone().unwrap())
        .unwrap();
    let slide = &course.scenes[0].slides[0];
    let group = |s: &coursecraft_course::Slide| s.objects[0].group.clone().expect("grouped");
    let mut ids = vec![group(master), group(layout), group(slide)];
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(group(master).starts_with("m1_"), "{ids:?}");
    assert!(group(layout).starts_with("l1_"), "{ids:?}");
    let issues = course.validate();
    assert!(
        !issues.iter().any(|i| i.path.starts_with("/masters")),
        "{issues:?}"
    );
}
