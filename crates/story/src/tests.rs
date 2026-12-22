//! Import tests on small packages built here, field by field, from the format
//! notes. No sample project is ever committed (see `docs/formats/story/README.md`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;

use coursecraft_course::{Action, Condition, Direction, Event, ObjectKind, SlideTarget};

use crate::hash::md5_hex;
use crate::{NoteKind, StoryError, import_story};

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn zip(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut out);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in parts {
            w.start_file(*name, opts).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap();
    }
    out.into_inner()
}

/// XML-escape a document so it can sit as text content, as rich text does.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn doc(text: &str, size: u32) -> String {
    esc(&format!(
        r##"<Document><Content><Block><Style Justification="Center" /><Span Text="{text}"><Style FontSize="{size}" FontIsBold="True" ForegroundColor="#112233" /></Span></Block></Content></Document>"##
    ))
}

const VAR_SCORE: &str = "11111111-0000-0000-0000-000000000001";
pub(crate) const VAR_NAME: &str = "11111111-0000-0000-0000-000000000002";
const SLIDE_A: &str = "22222222-0000-0000-0000-000000000001";
const SLIDE_B: &str = "22222222-0000-0000-0000-000000000002";
const BUTTON: &str = "33333333-0000-0000-0000-000000000001";
const LAYER: &str = "44444444-0000-0000-0000-000000000001";
pub(crate) const ASSET: &str = "55555555-0000-0000-0000-000000000001";

fn story_xml(media_hash: &str, media_len: usize) -> String {
    story_xml_with(media_hash, media_len, "")
}

/// [`story_xml`] with `library` (more `mediaLst` entries) appended.
fn story_xml_with(media_hash: &str, media_len: usize, library: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><story id="p">
<varLst>
  <var g="{VAR_SCORE}" name="Score" dataType="num" val="3" type="user" />
  <var g="{VAR_NAME}" name="Learner Name!" dataType="text" val="" type="user" />
  <var g="99999999-0000-0000-0000-000000000009" name="Project.Progress" dataType="num" val="0" type="builtIn" />
</varLst>
<mediaLst><mediaLst>
  <media g="{ASSET}" type="Png" bytes="{bytes}"><md5Checksum><stream>{media_hash}</stream></md5Checksum></media>{library}
</mediaLst></mediaLst>
<sceneLst>
  <scene g="s1" name="Intro"><sldIdLst><sldId>RslideA</sldId><sldId>RslideB</sldId></sldIdLst></scene>
</sceneLst>
<propLst><prop id="15"><sz w="1280" h="720" /></prop></propLst>
</story>"#,
        bytes = media_len
    )
}

fn slide_a() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="Welcome">
<tmProps min="4000" />
<shapeLst>
  <textBox g="t1" name="Title"><tmCtxLst><txtTmCtx start="500" dur="1000" untilEnd="false" /></tmCtxLst>
    <loc l="100" t="50" r="600" b="150" /><text>{title}</text>
    <animEffect><entr><fly dur="PT0.75S" dir="l" easingType="cubic" easingDir="out" /></entr></animEffect></textBox>
  <btn g="{BUTTON}" name="Next"><loc l="10" t="10" r="110" b="60" />
    <bG><solidFill><clr><schemeClr val="accent2" /></clr></solidFill></bG><text>{label}</text>
    <stateLst><state name="Normal" /><state name="Hover"><shapeLst><btn><bG><solidFill><clr><srgbClr val="FF0000" /></clr></solidFill></bG></btn></shapeLst></state></stateLst>
    <trigLst>
      <trig type="user"><data event="OnClick" action="jumpToSlide" actSubType="next"><slide jumpG="{SLIDE_B}" /></data>
        <condLst><trigCond dataType="value" op="gte" varG="{VAR_SCORE}" floatVal1="2" andOr="and" /></condLst></trig>
      <trig type="user"><data event="OnClick" action="adjustVar" actSubType="audio"><other varG="{VAR_SCORE}" op="add" dblVal="1" /></data><condLst /></trig>
      <trig type="user"><data event="OnClick" action="showSubSlide" actSubType="spec"><sldLayer showG="{LAYER}" /></data></trig>
    </trigLst></btn>
  <pic g="p1" name="Picture" assetG="{ASSET}"><loc l="200" t="200" r="300" b="300" /><alt>A dot</alt></pic>
  <dragDropIntr g="q1" />
</shapeLst>
<sldLayerLst><sldLayer g="{LAYER}" name="Details" modal="true" pause="true" hideEnd="false"><tmProps min="2000" />
  <shapeLst><textBox g="t2"><loc l="0" t="0" r="10" b="10" /><text>{more}</text></textBox></shapeLst>
  <trigLst><trig type="user"><data event="OnTimelineEvent" action="hideSubSlide" actSubType="me"><other time="PT1.5S" /></data></trig></trigLst>
</sldLayer></sldLayerLst>
<trigLst><trig type="user"><data event="OnNextButtonClick" action="jumpToSlide" actSubType="next" /></trig>
  <trig type="user"><data event="OnDrop" action="jumpToSlide" actSubType="next" /></trig></trigLst>
<trans dur="PT0.5S"><fade type="smooth" /></trans>
<note>{note}</note>
</sld>"#,
        title = doc("Hello", 24),
        label = doc("Go", 14),
        more = doc("More", 12),
        note =
            esc(r#"<Document><Content><Block><Span Text="Say hi" /></Block></Content></Document>"#),
    )
}

fn slide_b() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_B}" name=""><shapeLst /></sld>"#
    )
}

fn package() -> Vec<u8> {
    package_with(PNG_1X1)
}

/// The test project with `media` as the picture's file.
fn package_with(media: &[u8]) -> Vec<u8> {
    package_with_slide(media, &slide_a())
}

/// The test project with `media` as the picture's file and `slide` as its first slide.
fn package_with_slide(media: &[u8], slide: &str) -> Vec<u8> {
    let hash = md5_hex(media);
    zip(&[
        ("story/story.xml", story_xml(&hash, media.len()).into_bytes()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide.as_bytes().to_vec()),
        ("story/slides/slide2.xml", slide_b().into_bytes()),
        ("story/media/R5abcdefghij.jpg", media.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ])
}

#[test]
fn scenes_slides_and_size_come_from_the_project_part() {
    let imported = import_story(&package(), "Fallback").unwrap();
    let c = &imported.course;
    assert_eq!(c.title, "Fallback");
    assert_eq!((c.slide_size.w, c.slide_size.h), (1280, 720));
    assert_eq!(c.scenes.len(), 1);
    assert_eq!(c.scenes[0].title, "Intro");
    let slides = &c.scenes[0].slides;
    assert_eq!(slides.len(), 2);
    assert_eq!(slides[0].title, "Welcome");
    assert_eq!(slides[0].duration_ms, 4000);
    assert_eq!(slides[1].title, "Slide 2");
    assert_eq!(slides[0].notes, "Say hi");
    assert!(slides[0].transition.is_some());
    assert_eq!(imported.report.slides, 2);
}

#[test]
fn user_variables_import_with_safe_names_and_built_ins_do_not() {
    let c = import_story(&package(), "T").unwrap().course;
    let names: Vec<&str> = c.variables.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["Score", "Learner_Name_"]);
}

#[test]
fn rich_text_keeps_size_colour_weight_alignment_and_timing() {
    let c = import_story(&package(), "T").unwrap().course;
    let title = &c.scenes[0].slides[0].objects[0];
    let ObjectKind::Text { text, style, .. } = &title.kind else {
        panic!("title is not text: {:?}", title.kind);
    };
    assert_eq!(text, "Hello");
    assert!((style.size - 32.0).abs() < 0.01, "24 pt is 32 slide px");
    assert_eq!(style.color.0, "#112233");
    assert!(style.bold);
    assert_eq!(format!("{:?}", style.align), "Center");
    assert_eq!(title.frame.x, 100.0);
    assert_eq!(title.frame.w, 500.0);
    assert_eq!(title.timing.start_ms, 500);
    assert_eq!(title.timing.end_ms, Some(1500));
    let entrance = title.entrance.as_ref().unwrap();
    assert_eq!(entrance.effect.id, "fly_in");
    assert_eq!(entrance.duration_ms, 750);
}

#[test]
fn buttons_become_shapes_with_scheme_fill_text_and_states() {
    let c = import_story(&package(), "T").unwrap().course;
    let button = &c.scenes[0].slides[0].objects[1];
    let ObjectKind::Shape { fill, text, .. } = &button.kind else {
        panic!("button is not a shape");
    };
    assert_eq!(fill.0, "#C0504D", "accent2 of the default palette");
    assert_eq!(text.as_ref().unwrap().text, "Go");
    assert_eq!(button.states.len(), 1);
    assert_eq!(button.states[0].name, "hover");
    assert_eq!(button.states[0].fill.as_ref().unwrap().0, "#FF0000");
}

#[test]
fn pictures_find_their_file_through_the_library_hash() {
    let imported = import_story(&package(), "T").unwrap();
    let pic = &imported.course.scenes[0].slides[0].objects[2];
    let ObjectKind::Image { src, alt, .. } = &pic.kind else {
        panic!("not an image");
    };
    assert_eq!(
        src, "R5abcdefghij.png",
        "extension from the bytes, not the part name"
    );
    assert_eq!(alt, "A dot");
    assert!(pic.stretch, "Storyline stretches a picture to its loc");
    assert_eq!(imported.media.len(), 1);
    assert_eq!(imported.media[0].1, PNG_1X1);
}

/// A 100 × 50 pt clip-art picture: a red square, written as EMF or WMF.
fn clip_art(wmf: bool) -> Vec<u8> {
    use craft_metafile::write::{self, Op};
    use kurbo::Shape as _;
    let square = kurbo::Rect::new(10.0, 10.0, 30.0, 30.0).to_path(0.1);
    let ops = [Op::Fill {
        path: square,
        even_odd: false,
        rgb: [255, 0, 0],
    }];
    let region = kurbo::Rect::new(0.0, 0.0, 100.0, 50.0);
    if wmf {
        write::wmf(&ops, region).expect("WMF written").bytes
    } else {
        write::emf(&ops, region, "test", "clip art").expect("EMF written")
    }
}

#[test]
fn emf_and_wmf_clip_art_import_as_svg() {
    for wmf in [false, true] {
        let imported = import_story(&package_with(&clip_art(wmf)), "T").unwrap();
        let pic = &imported.course.scenes[0].slides[0].objects[2];
        let ObjectKind::Image { src, .. } = &pic.kind else {
            panic!("not an image");
        };
        assert_eq!(src, "R5abcdefghij.svg");
        assert_eq!(imported.media.len(), 1);
        let (w, h) = coursecraft_media::svg_natural_size(&imported.media[0].1).unwrap();
        assert!(w > 0.0 && h > 0.0);
        assert!(
            !imported
                .report
                .notes
                .iter()
                .any(|n| n.kind == NoteKind::Media),
            "{:?}",
            imported.report.notes
        );
    }
}

#[test]
fn broken_clip_art_is_reported_not_fatal() {
    let mut emf = clip_art(false);
    emf.truncate(60);
    let imported = import_story(&package_with(&emf), "T").unwrap();
    let objects = &imported.course.scenes[0].slides[0].objects;
    assert!(
        !objects
            .iter()
            .any(|o| matches!(o.kind, ObjectKind::Image { .. }))
    );
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.kind == NoteKind::Media)
    );
}

#[test]
fn triggers_map_targets_conditions_and_layers() {
    let c = import_story(&package(), "T").unwrap().course;
    let slide = &c.scenes[0].slides[0];
    let triggers = &slide.triggers;
    assert_eq!(triggers.len(), 3, "{triggers:#?}");
    let jump = &triggers[0];
    assert!(matches!(&jump.when, Event::Click { object } if object == &slide.objects[1].id));
    assert!(
        matches!(&jump.action, Action::JumpToSlide { target: SlideTarget::Id(id) } if id == "slide2")
    );
    assert!(
        matches!(&jump.condition, Some(Condition::Compare { variable, .. }) if variable == "Score")
    );
    assert!(
        matches!(&triggers[1].action, Action::SetVariable { variable, .. } if variable == "Score")
    );
    let layer = &slide.layers[0];
    assert!(matches!(&triggers[2].action, Action::ShowLayer { layer: l } if l == &layer.id));
    assert_eq!(layer.name, "Details");
    assert!(layer.prevent_base_clicks && layer.pause_base_timeline);
    assert!(matches!(
        &layer.triggers[0].when,
        Event::TimelineReaches { ms: 1500, layer: Some(l), .. } if l == &layer.id
    ));
}

#[test]
fn a_random_value_imports_as_a_random_range() {
    let slide = slide_a().replace(
        &format!(r#"<other varG="{VAR_SCORE}" op="add" dblVal="1" />"#),
        &format!(
            r#"<other varG="{VAR_SCORE}" op="ass" dblVal="0" useRandom="true" randomMin="1" randomMax="20" />"#
        ),
    );
    assert_ne!(slide, slide_a(), "the test trigger was found");
    let c = import_story(&package_with_slide(PNG_1X1, &slide), "T")
        .unwrap()
        .course;
    let action = &c.scenes[0].slides[0].triggers[1].action;
    let Action::SetVariable {
        variable,
        op,
        value: Some(coursecraft_course::ValueSource::Random { random }),
    } = action
    else {
        panic!("not a random set_variable: {action:?}");
    };
    assert_eq!(variable, "Score");
    assert_eq!(*op, coursecraft_course::VarOp::Assign);
    assert_eq!(random.whole_bounds(), Some((1, 20)));
}

#[test]
fn emphasize_plays_the_emphasis_stored_on_its_target() {
    const PULSE: &str = "22222222-0000-0000-0000-00000000e001";
    const FLASH: &str = "22222222-0000-0000-0000-00000000e002";
    const SPIN: &str = "22222222-0000-0000-0000-00000000e003";
    let emph = |anim: &str| {
        format!(
            r#"<trig type="user"><data event="OnClick" action="Emphasize" actSubType="next"><emphasisAnimationData ShapeGuid="{BUTTON}" EmphasisAnimationGuid="{anim}" /></data><condLst /></trig>"#
        )
    };
    let slide = slide_a()
        .replace(
            &format!(r#"<btn g="{BUTTON}" name="Next">"#),
            &format!(
                r#"<btn g="{BUTTON}" name="Next"><animEffect><emphAnims><pulseEmphasisAnimation g="{PULSE}" dur="PT0.75S" amt="high" eas="out" /><flashEmphasisAnimation g="{FLASH}" dur="PT0.5S" amt="medium" eas="in" /><spinEmphasisAnimation g="{SPIN}" dur="PT1S" /></emphAnims></animEffect>"#
            ),
        )
        .replace(
            "<trigLst>\n      <trig",
            &format!("<trigLst>{}{}{}\n      <trig", emph(PULSE), emph(FLASH), emph(SPIN)),
        );
    assert_ne!(slide, slide_a(), "the test markup was found");
    let imported = import_story(&package_with_slide(PNG_1X1, &slide), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let button = &s.objects[1].id;
    let plays: Vec<(&str, u32, String)> = s
        .triggers
        .iter()
        .filter_map(|t| match &t.action {
            Action::Emphasize { object, emphasis } => {
                assert_eq!(object, button);
                Some((
                    emphasis.effect.id.as_str(),
                    emphasis.duration_ms,
                    format!("{:?}", emphasis.easing),
                ))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        plays,
        [
            ("grow_shrink", 750, "EaseOut".to_owned()),
            ("blink", 500, "EaseIn".to_owned())
        ]
    );
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.kind == NoteKind::Trigger && n.detail.contains("spinEmphasisAnimation"))
    );
}

#[test]
fn the_end_of_an_emphasis_animation_and_internal_triggers_make_no_trigger() {
    // `OnAnimationComplete` naming an emphasis animation: the runtime has no such
    // event, and read as the end of the entrance it would fire at once. A
    // `type="internal"` trigger (`fakeTrigger`) is the editor's own: the player
    // never runs it.
    const PULSE: &str = "22222222-0000-0000-0000-00000000e001";
    let done = format!(
        r#"<trig type="user"><data event="OnAnimationComplete" action="Move" actSubType="next"><slide showNav="false" /><other animationG="{PULSE}" time="PT0S" /></data><condLst /></trig>"#
    );
    let fake = r#"<trig name="fakeTrigger" type="internal"><data event="OnStart" action="jumpToSlide" actSubType="next"><slide showNav="false" /></data><condLst /></trig>"#;
    let slide = slide_a()
        .replace(
            &format!(r#"<btn g="{BUTTON}" name="Next">"#),
            &format!(
                r#"<btn g="{BUTTON}" name="Next"><animEffect><emphAnims><pulseEmphasisAnimation g="{PULSE}" dur="PT0.75S" amt="high" eas="out" /></emphAnims></animEffect>"#
            ),
        )
        .replace(
            "<trigLst>\n      <trig",
            &format!("<trigLst>{done}{fake}\n      <trig"),
        );
    assert_ne!(slide, slide_a(), "the test markup was found");
    let plain = import_story(&package_with_slide(PNG_1X1, &slide_a()), "T").unwrap();
    let imported = import_story(&package_with_slide(PNG_1X1, &slide), "T").unwrap();
    assert_eq!(
        imported.course.scenes[0].slides[0].triggers.len(),
        plain.course.scenes[0].slides[0].triggers.len(),
        "neither makes a trigger"
    );
    assert!(imported.report.notes.iter().any(|n| {
        n.kind == NoteKind::Trigger
            && n.detail
                .contains("OnAnimationComplete of an emphasis animation")
    }));
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("fakeTrigger"))
    );
}

#[test]
fn a_title_linked_to_a_missing_placeholder_finds_its_layout_title_by_kind() {
    // The slide's title names a placeholder GUID no layout has; the layout holds
    // one title placeholder, with the theme's default box, and the title keeps it.
    let layout = r#"<ph g="pht"><bG><solidFill><clr /></solidFill></bG><loc l="0" t="0" r="100" b="20" /><ph type="title" /></ph>"#;
    let slide = r#"<textBox g="title" name="Title"><bG><lineStyle w="0" /></bG><loc l="64" t="43" r="183" b="92" /><text>Exercise</text><ph g="99999999-0000-0000-0000-000000000000" type="title" /><plain>Exercise</plain></textBox>"#;
    let c = import_story(&themed_package_with("", "", ["", layout, slide]), "T")
        .unwrap()
        .course;
    let title = &c.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape { fill, .. } = &title.kind else {
        panic!("a boxed text: {:?}", title.kind)
    };
    assert_eq!(fill.0, "#4F81BD", "the theme accent");
}

#[test]
fn what_has_no_equivalent_is_reported_not_imported() {
    let report = import_story(&package(), "T").unwrap().report;
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.kind == NoteKind::Trigger && n.detail.starts_with("event OnDrop"))
    );
    assert!(report.notes.iter().any(|n| n.kind == NoteKind::Question));
    // The player's own Next button needs no trigger and is not reported.
    assert!(
        !report
            .notes
            .iter()
            .any(|n| n.detail.contains("OnNextButtonClick"))
    );
    assert!(
        report
            .summary_text()
            .starts_with("Imported 2 slides in 1 scene with 1 media file.")
    );
}

#[test]
fn bytes_that_are_not_a_package_are_refused() {
    assert!(matches!(
        import_story(b"not a zip", "T"),
        Err(StoryError::Package(_))
    ));
}

#[test]
fn a_package_without_a_project_part_is_refused() {
    let bytes = zip(&[("hello.txt", b"hi".to_vec())]);
    assert_eq!(import_story(&bytes, "T"), Err(StoryError::MissingProject));
}

#[test]
fn a_project_without_slides_is_refused() {
    let bytes = zip(&[("story/story.xml", b"<story><sceneLst /></story>".to_vec())]);
    assert_eq!(import_story(&bytes, "T"), Err(StoryError::NoSlides));
}

#[test]
fn malformed_rich_text_is_skipped_without_failing() {
    let slide = format!(
        r#"<sld g="{SLIDE_A}"><shapeLst><textBox g="x"><loc l="0" t="0" r="1" b="1" /><text>{}</text></textBox></shapeLst></sld>"#,
        esc("<Document><Content><Block>")
    );
    let bytes = zip(&[
        ("story/story.xml", br#"<story><sceneLst><scene name="S"><sldIdLst><sldId>R1</sldId></sldIdLst></scene></sceneLst></story>"#.to_vec()),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide.into_bytes()),
    ]);
    let c = import_story(&bytes, "T").unwrap().course;
    assert!(c.scenes[0].slides[0].objects.is_empty());
}

#[test]
fn looks_like_story_checks_for_the_project_part() {
    assert!(crate::looks_like_story(&package()));
    assert!(!crate::looks_like_story(&zip(&[("a.txt", b"a".to_vec())])));
    assert!(!crate::looks_like_story(b"nope"));
}

/// A project whose only slide names its layout by the layout's `internalG`; the
/// slide, the layout and the master each may paint a background.
fn themed_package(slide_bg: &str, layout_bg: &str) -> Vec<u8> {
    themed_package_with(slide_bg, layout_bg, ["", "", ""])
}

/// [`themed_package`] with objects in the master's, the layout's and the slide's
/// `shapeLst`, in that order.
fn themed_package_with(slide_bg: &str, layout_bg: &str, shapes: [&str; 3]) -> Vec<u8> {
    themed_package_master(
        slide_bg,
        layout_bg,
        r#"<solidFill><clr><schemeClr val="dk2" /></clr></solidFill>"#,
        shapes,
    )
}

/// [`themed_package_with`] with `master_bg` inside the used master's `bg`.
fn themed_package_master(
    slide_bg: &str,
    layout_bg: &str,
    master_bg: &str,
    shapes: [&str; 3],
) -> Vec<u8> {
    let [master_shapes, layout_shapes, slide_shapes] = shapes;
    let rels = |body: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        )
        .into_bytes()
    };
    zip(&[
        (
            "_rels/.rels",
            rels(r#"<Relationship Type="main" Target="/story/story.xml" Id="R1" />"#),
        ),
        (
            "story/story.xml",
            br#"<story id="p"><sceneLst><scene g="s1" name="S"><sldIdLst><sldId>Rs</sldId></sldIdLst></scene></sceneLst></story>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            rels(
                r#"<Relationship Type="slide" Target="/story/slides/slide.xml" Id="Rs" /><Relationship Type="theme" Target="/story/theme/theme.xml" Id="Rt" />"#,
            ),
        ),
        ("story/theme/theme.xml", b"<theme />".to_vec()),
        (
            "story/theme/_rels/theme.xml.rels",
            rels(
                r#"<Relationship Type="slideMaster" Target="/story/slideMasters/slideMaster.xml" Id="Rm0" /><Relationship Type="slideMaster" Target="/story/slideMasters/slideMaster2.xml" Id="Rm" />"#,
            ),
        ),
        (
            "story/slideMasters/slideMaster.xml",
            br#"<master g="m0"><bg><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bg></master>"#.to_vec(),
        ),
        (
            "story/slideMasters/slideMaster2.xml",
            format!(r#"<master g="m1" name="Clean"><bg>{master_bg}</bg><clrLst><dk2><srgbClr val="001F35" /></dk2></clrLst><shapeLst>{master_shapes}</shapeLst></master>"#).into_bytes(),
        ),
        (
            "story/slideMasters/_rels/slideMaster2.xml.rels",
            rels(r#"<Relationship Type="slideLayout" Target="/story/slideLayouts/slideLayout.xml" Id="Rl" />"#),
        ),
        (
            "story/slideLayouts/slideLayout.xml",
            format!(r#"<layout g="66666666-0000-0000-0000-000000000001" internalG="66666666-0000-0000-0000-000000000002" name="Title Only" showMasterSp="false"><bg>{layout_bg}</bg><shapeLst>{layout_shapes}</shapeLst></layout>"#).into_bytes(),
        ),
        (
            "story/slides/slide.xml",
            format!(r#"<sld g="{SLIDE_A}" layoutG="66666666-0000-0000-0000-000000000002" name="A" showMasterSp="false"><bg>{slide_bg}</bg><shapeLst>{slide_shapes}</shapeLst></sld>"#).into_bytes(),
        ),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ])
}

#[test]
fn slides_inherit_the_background_of_their_layout_or_master() {
    let bg = |slide: &str, layout: &str| {
        let c = import_story(&themed_package(slide, layout), "T")
            .unwrap()
            .course;
        c.scenes[0].slides[0].background.clone().unwrap().0
    };
    let fill = |hex: &str| format!(r#"<solidFill><clr><srgbClr val="{hex}" /></clr></solidFill>"#);
    assert_eq!(bg("", ""), "#001F35", "the master's, in its own palette");
    assert_eq!(bg("", &fill("112233")), "#112233", "the layout's");
    assert_eq!(
        bg(&fill("445566"), &fill("112233")),
        "#445566",
        "the slide's own"
    );
}

/// A pill button whose Normal state carries its own look, and a text that flies in
/// along a reversed path with letter spacing.
fn styled_package() -> Vec<u8> {
    styled_package_with(r#"<p><tmCtxLst><paraTmCtx start="2250" dur="750" /></tmCtxLst></p>"#)
}

/// The styled slide with `peek_paragraphs` as the `parLst` of the "Peek" text box.
fn styled_package_with(peek_paragraphs: &str) -> Vec<u8> {
    let normal = esc(
        r##"<Document><Content><Block><Style /><Span Text="Start"><Style FontSize="10" ForegroundColor="#000000" /></Span></Block></Content></Document>"##,
    );
    let base = esc(
        r##"<Document><Content><Block><Style /><Span Text="Old"><Style FontSize="10" /></Span></Block></Content></Document>"##,
    );
    let spaced = esc(
        r##"<Document><Content><Block><Style Justification="Left" /><Span Text="SPACED"><Style FontSize="15" FontIsItalic="True" Spacing="3" /></Span></Block></Content></Document>"##,
    );
    let first = esc(
        r##"<Content><Block><Style /><Span Text="First&#xA;"><Style FontSize="15" /></Span></Block><Block><Style /><Span Text=""><Style FontSize="15" /></Span></Block></Content>"##,
    );
    let second = esc(
        r##"<Content><Block><Style /><Span Text="Second"><Style FontSize="15" /></Span></Block></Content>"##,
    );
    let slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="S"><shapeLst>
  <roundRect g="b1" name="Pill" initState="Normal" horzAlign="c" vertAlign="m">
    <stateLst>
      <state name="Normal"><shapeLst><roundRect><bG><solidFill><clr><srgbClr val="FFC20D" /></clr></solidFill></bG><text>{normal}</text></roundRect></shapeLst></state>
      <state name="Hover"><shapeLst><roundRect><bG><solidFill><clr><srgbClr val="FFE905" /></clr></solidFill></bG></roundRect></shapeLst></state>
    </stateLst>
    <bG><solidFill><clr><srgbClr val="FFEA00" /></clr></solidFill></bG>
    <loc l="0" t="0" r="372" b="72" /><text>{base}</text>
    <rndC rTL="0.5" rTR="0.5" rBL="0.5" rBR="0.5" usePc="true" /></roundRect>
  <textBox g="t1" name="Spaced"><loc l="100" t="200" r="600" b="260" /><text>{spaced}</text></textBox>
  <linePath g="m1" shapeG="t1" aniDur="PT1S" reverse="true"><loc l="0" t="0" r="0" b="90" /></linePath>
  <textBox g="t2" name="Peek"><tmCtxLst><txtTmCtx start="1000" dur="2000" /></tmCtxLst><loc l="100" t="300" r="600" b="360" /><text>{spaced}</text>
    <animEffect><entr><wipe dur="PT0.5S" lvl="txt1" dir="none" wd="t" /></entr></animEffect>
    <parLst>{peek_paragraphs}</parLst>
    <trigLst><trig type="user"><data event="OnStart" action="Move"><other moveG="t2" motionPathG="m2" time="PT0S" /></data><condLst /></trig></trigLst></textBox>
  <linePath g="m2" shapeG="t2" aniDur="PT1S" reverse="true" easingType="cubic" easingDir="out"><loc l="0" t="0" r="1" b="-88" /></linePath>
  <textBox g="t3" name="Paras" state="107047"><tmCtxLst><txtTmCtx start="5000" dur="2000" /></tmCtxLst><loc l="0" t="0" r="400" b="100" /><text>{spaced}</text>
    <animEffect><entr><fade dur="PT0.5S" lvl="txt1" dir="none" /></entr></animEffect>
    <bounds l="30" t="7" r="370" b="92" />
    <parLst>
      <p start="7" end="13"><tmCtxLst><paraTmCtx start="2500" /></tmCtxLst><fmtText>{second}</fmtText></p>
      <p start="0" end="6"><tmCtxLst><paraTmCtx start="1500" /></tmCtxLst><fmtText>{first}</fmtText></p>
    </parLst></textBox>
</shapeLst>
<trigLst><trig type="user"><data event="OnTimelineStart" action="moveOnPath"><other motionPathG="m1" /></data></trig></trigLst>
</sld>"#
    );
    zip(&[
        ("story/story.xml", story_xml(&md5_hex(PNG_1X1), PNG_1X1.len()).into_bytes()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide.into_bytes()),
        ("story/slides/slide2.xml", slide_b().into_bytes()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ])
}

#[test]
fn the_normal_state_gives_the_look_and_rounded_corners_carry_over() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let pill = &c.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape {
        fill, text, adjust, ..
    } = &pill.kind
    else {
        panic!("pill is not a shape: {:?}", pill.kind);
    };
    assert_eq!(fill.0, "#FFC20D", "the Normal state's fill, not the base's");
    assert_eq!(adjust, &vec![0.5]);
    let text = text.as_ref().unwrap();
    assert_eq!(text.text, "Start");
    assert_eq!(
        format!("{:?}", text.style.align),
        "Center",
        "from horzAlign"
    );
    let hover = pill.states.iter().find(|s| s.name == "hover").unwrap();
    assert_eq!(hover.fill.as_ref().unwrap().0, "#FFE905");
}

#[test]
fn spacing_is_in_points_and_a_reversed_path_arrives_where_the_object_sits() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let t = &c.scenes[0].slides[0].objects[1];
    let ObjectKind::Text { style, .. } = &t.kind else {
        panic!("not text");
    };
    assert!((style.size - 20.0).abs() < 0.01);
    assert!((style.letter_spacing - 4.0).abs() < 0.01);
    assert!(style.italic);
    let path = &t.motion_paths[0];
    assert_eq!((path.points[0].x, path.points[0].y), (0.0, 90.0));
    assert_eq!((path.points[1].x, path.points[1].y), (0.0, 0.0));
}

#[test]
fn a_path_that_brings_its_object_in_becomes_the_entrance() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let slide = &c.scenes[0].slides[0];
    let t = &slide.objects[2];
    let entrance = t.entrance.as_ref().unwrap();
    assert_eq!(entrance.effect.id, "float_peek", "a wipe that travels");
    assert_eq!(
        format!("{:?}", entrance.effect.from),
        "Some(Top)",
        "it comes from where the path starts"
    );
    assert_eq!(entrance.effect.distance, Some(88), "the path's length");
    assert_eq!(entrance.duration_ms, 1000, "the longer of the two");
    assert_eq!(
        t.timing.start_ms, 2250,
        "played by paragraph, it starts with its first paragraph"
    );
    assert!(t.motion_paths.is_empty());
    assert!(
        !slide
            .triggers
            .iter()
            .any(|tr| format!("{:?}", tr.action).contains("MoveOnPath")
                && format!("{:?}", tr.action).contains(&t.id)),
        "the move trigger is folded too"
    );
}

#[test]
fn a_folded_entrance_keeps_playing_by_paragraph() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let entrance = c.scenes[0].slides[0].objects[2].entrance.as_ref().unwrap();
    assert_eq!(entrance.effect.id, "float_peek");
    assert_eq!(entrance.sequence, coursecraft_course::Sequence::ByParagraph);
}

#[test]
fn paragraphs_with_their_own_starts_keep_the_path_that_brings_the_object_in() {
    let package = styled_package_with(
        r#"<p start="0"><tmCtxLst><paraTmCtx start="2250" /></tmCtxLst></p><p start="5"><tmCtxLst><paraTmCtx start="4250" /></tmCtxLst></p>"#,
    );
    let c = import_story(&package, "T").unwrap().course;
    let t = &c.scenes[0].slides[0].objects[2];
    let entrance = t.entrance.as_ref().unwrap();
    assert_eq!(
        entrance.effect.id, "wipe",
        "not folded into Float & peek in"
    );
    assert_eq!(entrance.sequence, coursecraft_course::Sequence::ByParagraph);
    assert_eq!(
        entrance.paragraph_starts_ms.as_deref(),
        Some([0, 2000].as_slice())
    );
    assert_eq!(
        t.motion_paths.len(),
        1,
        "the path still moves the object in"
    );
}

#[test]
fn paragraphs_read_in_text_order_with_their_padding_hidden_flag_and_first_start() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let t = &c.scenes[0].slides[0].objects[3];
    let ObjectKind::Text { text, style, .. } = &t.kind else {
        panic!("not text: {:?}", t.kind);
    };
    assert_eq!(
        text, "First\nSecond",
        "ordered by start, the paragraph's own break dropped"
    );
    let ins = style.insets.unwrap();
    assert_eq!(
        (ins.left, ins.top, ins.right, ins.bottom),
        (30.0, 7.0, 30.0, 8.0)
    );
    assert_eq!(t.initial_state, "hidden", "state bit 0x20");
    assert!(t.editor_hidden, "the timeline eye is off");
    assert_eq!(
        t.timing.start_ms, 1500,
        "the first paragraph's start, even before the object's own"
    );
}

#[test]
fn master_and_layout_objects_draw_on_their_slides() {
    let text = |g: &str, state: u32, words: &str| {
        format!(
            r#"<textBox g="{g}" name="{g}" state="{state}"><loc l="0" t="0" r="100" b="20" /><text>{}</text></textBox>"#,
            doc(words, 12)
        )
    };
    let master = format!(
        "{}{}",
        text("footer", 0, "Page %Scene.SlideNumber%"),
        text("note", 0x20, "Hidden")
    );
    let layout = format!(
        r#"{}<oval g="dot" name="Dot"><loc l="5" t="5" r="15" b="15" /><animEffect><entr><fade dur="PT0.25S" /></entr></animEffect></oval>"#,
        r#"<ph g="title"><loc l="0" t="30" r="100" b="60" /></ph>"#
    );
    let c = import_story(&themed_package_with("", "", [&master, &layout, ""]), "T")
        .unwrap()
        .course;
    assert_eq!(c.masters.len(), 1);
    let m = &c.masters[0];
    assert_eq!(m.title, "Title Only");
    let names: Vec<&str> = m.objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(
        names,
        ["footer", "note", "Dot"],
        "placeholders are not drawn"
    );
    assert_eq!(m.objects[1].initial_state, "hidden");
    assert!(m.objects[1].editor_hidden);
    assert!(
        m.objects[2].entrance.is_some(),
        "an animated layout object plays on the master"
    );
    let slide = &c.scenes[0].slides[0];
    assert_eq!(slide.master.as_deref(), Some(m.id.as_str()));
    assert!(slide.objects.is_empty());
}

#[test]
fn a_layout_button_takes_clicks_on_every_slide() {
    let layout = r#"<oval g="next" name="Next"><loc l="0" t="0" r="50" b="20" /><trigLst><trig type="user"><data event="OnClick" action="jumpToSlide" actSubType="next" /><condLst /></trig></trigLst></oval>"#;
    let c = import_story(&themed_package_with("", "", ["", layout, ""]), "T")
        .unwrap()
        .course;
    let slide = &c.scenes[0].slides[0];
    assert!(slide.objects.is_empty() && slide.triggers.is_empty());
    let master = &c.masters[0];
    assert_eq!(slide.master.as_deref(), Some(master.id.as_str()));
    let button = master
        .objects
        .iter()
        .find(|o| o.name == "Next")
        .expect("a layout object with a trigger stays on the master");
    let t = serde_json::to_value(&master.triggers).unwrap();
    assert_eq!(t[0]["when"]["event"], "click");
    assert_eq!(t[0]["when"]["object"], button.id.as_str());
    assert_eq!(t[0]["action"]["action"], "jump_to_slide");
    assert_eq!(t[0]["action"]["target"], "next");
}

#[test]
fn a_group_plays_its_entrance_as_one() {
    let member = |g: &str, start: u32, anim: &str| {
        format!(
            r#"<oval g="{g}" name="{g}" parentG="grp"><tmCtxLst><txtTmCtx start="{start}" dur="1000" /></tmCtxLst><loc l="0" t="0" r="72" b="72" />{anim}</oval>"#
        )
    };
    let shapes = format!(
        r#"<group g="grp" name="Group"><tmCtxLst><tmCtx start="0" dur="9000" /></tmCtxLst><loc l="0" t="0" r="72" b="72" /><animEffect><entr><shpMask dur="PT0.75S" mask="circle" maskDir="out" /></entr></animEffect></group>{}{}"#,
        member("disc", 3500, "<animEffect />"),
        member(
            "digit",
            3500,
            r#"<animEffect><entr><fade dur="PT0.5S" /></entr></animEffect>"#
        )
    );
    let c = import_story(&themed_package_with("", "", ["", "", &shapes]), "T")
        .unwrap()
        .course;
    let slide = &c.scenes[0].slides[0];
    let objs = &slide.objects;
    let disc = objs.iter().find(|o| o.name == "disc").unwrap();
    let digit = objs.iter().find(|o| o.name == "digit").unwrap();
    let group = slide.groups.first().expect("a group record");
    assert_eq!(disc.group.as_deref(), Some(group.id.as_str()));
    assert_eq!(digit.group.as_deref(), Some(group.id.as_str()));
    let group_in = group.entrance.as_ref().expect("the group's entrance");
    assert_eq!(group_in.effect.id, "shape");
    assert_eq!(group_in.duration_ms, 750);
    assert!(
        disc.entrance.is_none(),
        "the group plays it, not each member"
    );
    assert_eq!(disc.timing.start_ms, 3500, "its own start, not the group's");
    assert_eq!(
        digit.entrance.as_ref().unwrap().duration_ms,
        500,
        "its own entrance wins"
    );
}

#[test]
fn a_group_that_travels_in_floats_and_peeks_as_one() {
    let member = |g: &str| {
        format!(
            r#"<oval g="{g}" name="{g}" parentG="grp"><loc l="0" t="0" r="50" b="50" /><animEffect /></oval>"#
        )
    };
    let shapes = format!(
        r#"<group g="grp" name="Icon"><loc l="0" t="0" r="100" b="100" />
<animEffect><entr><wipe dur="PT0.25S" dir="none" wd="t" /></entr></animEffect>
<trigLst><trig type="user"><data event="OnStart" action="Move"><other moveG="grp" motionPathG="p1" time="PT0S" /></data><condLst /></trig></trigLst></group>
{}{}
<linePath g="p1" shapeG="grp" aniDur="PT2S" reverse="true" easingType="quin" easingDir="out"><loc l="0" t="0" r="0" b="-84" /></linePath>"#,
        member("a"),
        member("b")
    );
    let c = import_story(&themed_package_with("", "", ["", "", &shapes]), "T")
        .unwrap()
        .course;
    let slide = &c.scenes[0].slides[0];
    let group = slide.groups.first().expect("a group record");
    assert!(
        slide
            .objects
            .iter()
            .all(|o| o.group.as_deref() == Some(group.id.as_str()) && o.entrance.is_none()),
        "the pieces stay one group and do not animate on their own"
    );
    let entrance = group.entrance.as_ref().expect("the group's entrance");
    assert_eq!(entrance.effect.id, "float_peek");
    assert_eq!(format!("{:?}", entrance.effect.from), "Some(Top)");
    assert_eq!(entrance.effect.distance, Some(84));
    assert_eq!(entrance.duration_ms, 2000, "the longer of wipe and travel");
    assert!(
        slide.triggers.is_empty(),
        "the starter trigger is folded in"
    );
}

#[test]
fn vectors_keep_their_curves_and_colours_keep_their_alpha() {
    // A line and one cubic, closed: types 0, 1, 3, 3, 3|0x80.
    let shapes = r#"<importedVector g="v" name="Gear"><loc l="0" t="0" r="50" b="50" />
<points><point x="0" y="0" /><point x="100" y="0" /><point x="100" y="50" /><point x="50" y="100" /><point x="0" y="100" /></points><types>AAEDA4M=</types>
<bG><solidFill><clr><srgbClr val="FFFFFF" /><alpha val="15000" /></clr></solidFill><noLine /></bG></importedVector>
<oval g="o" name="Ring"><loc l="0" t="0" r="10" b="10" /><bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill><gradLine><stops><stop pos="0"><clr><srgbClr val="FFEA00" /></clr></stop><stop pos="100"><clr><srgbClr val="FBB544" /></clr></stop></stops></gradLine><lineStyle w="10" /></bG></oval>"#;
    let c = import_story(&themed_package_with("", "", ["", "", shapes]), "T")
        .unwrap()
        .course;
    let objs = &c.scenes[0].slides[0].objects;
    let ObjectKind::Path { path } = &objs[0].kind else {
        panic!("a path")
    };
    assert_eq!(path.style, coursecraft_course::PathStyle::Bezier);
    let pts: Vec<(f32, f32)> = path.points.iter().map(|p| (p.x, p.y)).collect();
    assert_eq!(
        pts,
        [
            (0.0, 0.0),
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 0.0),
            (1.0, 0.5),
            (0.5, 1.0),
            (0.0, 1.0)
        ],
        "the start, a line with its ends as controls, then the curve's own controls"
    );
    assert!(path.closed);
    assert_eq!(
        path.fill.as_ref().map(|f| f.0.as_str()),
        Some("#FFFFFF26"),
        "the alpha beside the colour"
    );
    let ObjectKind::Shape { outline, .. } = &objs[1].kind else {
        panic!("a shape")
    };
    let outline = outline.as_ref().expect("a gradient line");
    assert_eq!(outline.color.0, "#FFEA00", "its first stop");
}

#[test]
fn a_question_keeps_its_prompt_box_and_reads_choices_from_their_normal_state() {
    let layout = format!(
        r#"<ph g="phg"><loc l="0" t="0" r="100" b="20" /><text>{}</text><defaults font="Montserrat ExtraBold" sz="12"><foreClr><schemeClr val="lt1" /></foreClr></defaults></ph>"#,
        doc("Question Title", 12)
    );
    let radio = |g: &str, words: &str, correct: bool| {
        format!(
            r#"<radio g="{g}" name="Radio" parentG="q"><loc l="500" t="400" r="1600" b="470" /><text></text><stateLst><radioShapeState name="Normal"><shapeLst><radio g="{g}n"><text>{}</text></radio></shapeLst><text></text></radioShapeState></stateLst><scoreData correct="{correct}" /></radio>"#,
            doc(words, 10)
        )
    };
    let slide = format!(
        r#"<textBox g="title" name="Title" autoFit="def" wrap="none"><loc l="500" t="200" r="1700" b="300" /><text>Which one?</text><ph g="phg" type="title" /><plain>Which one?</plain></textBox>
<multiChoiceIntr g="q" name="Question"><loc l="506" t="370" r="1647" b="712" /><childLst><g>a</g><g>b</g></childLst><intrProps titleBoxG="title" attempts="one" corPts="1" /></multiChoiceIntr>{}{}"#,
        radio("a", "First", false),
        radio("b", "Second", true)
    );
    let c = import_story(&themed_package_with("", "", ["", &layout, &slide]), "T")
        .unwrap()
        .course;
    let s = &c.scenes[0].slides[0];
    let q = s.question.as_ref().expect("a question");
    let texts: Vec<&str> = q.choices.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["First", "Second"]);
    assert_eq!(q.prompt, "Which one?");
    let frame = q.frame.expect("the choice list's place");
    assert_eq!(
        (frame.x, frame.y, frame.w, frame.h),
        (506.0, 370.0, 1141.0, 342.0)
    );
    let title_id = q.prompt_object.as_deref().expect("the prompt box");
    let (title, layer) = s.object(title_id).expect("on the slide");
    assert!(layer.is_none(), "on the base layer");
    let ObjectKind::Text { text, style, .. } = &title.kind else {
        panic!("a text")
    };
    assert_eq!(text, "Which one?");
    assert_eq!(style.color.0, "#FFFFFF", "the placeholder's colour");
    assert!(
        style.wrap,
        "a question title wraps although its box says wrap=none"
    );
    assert!(style.font.contains("Montserrat"), "{}", style.font);
}

#[test]
fn a_table_keeps_its_grid_cell_looks_and_merges() {
    let doc = |text: &str| {
        let d = format!(
            r##"<Document><Content><Block><Span Text="{text}"><Style FontSize="12" ForegroundColor="#FFFFFF" /></Span></Block></Content></Document>"##
        );
        d.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let edge = |side: &str| {
        format!(
            r#"<{side} dashType="Solid" weight="0.5"><themeColor><srgbClr val="D5DCE4" /></themeColor></{side}>"#
        )
    };
    let edges = format!(
        "{}{}{}{}",
        edge("bottomBorder"),
        edge("leftBorder"),
        edge("rightBorder"),
        edge("topBorder")
    );
    let cell = |text: &str, span: u8, covered: bool, fill: &str| {
        format!(
            r#"<tableCell rowSpan="1" columnSpan="{span}" verticalMerge="false" horizontalMerge="{covered}" text="{}"><style verticalAlign="Middle"><background><fillColor><srgbClr val="{fill}" /></fillColor></background>{edges}<margins l="20" t="15" r="20" b="15" /></style></tableCell>"#,
            doc(text)
        )
    };
    let shapes = format!(
        r#"<table g="tbl" name="Table 0"><tmCtxLst><txtTmCtx start="0" dur="5000" /></tmCtxLst><loc l="100" t="200" r="700" b="400" /><prstGeom><tableShapeRenderer /></prstGeom><table bandedRows="true" headerRow="false"><columns><tableColumn width="200" /><tableColumn width="400" /></columns><rows><tableRow height="75"><cells>{}{}</cells></tableRow><tableRow height="25"><cells>{}{}</cells></tableRow></rows></table></table>"#,
        cell("Compito", 2, false, "001F35"),
        cell("", 1, true, "001F35"),
        cell("A", 1, false, "FFFFFF"),
        cell("B", 1, false, "EEF1F5"),
    );
    let result = import_story(&themed_package_with("", "", ["", "", &shapes]), "T").unwrap();
    let c = result.course;
    let table = c.scenes[0].slides[0]
        .objects
        .iter()
        .find(|o| o.name == "Table 0")
        .expect("the table is imported");
    let coursecraft_course::ObjectKind::Table {
        columns,
        rows,
        banded_rows,
        header_row,
        plain_header,
        style,
        ..
    } = &table.kind
    else {
        panic!("a table");
    };
    assert_eq!(columns.len(), 2);
    assert!((columns[0] - 1.0 / 3.0).abs() < 0.001);
    assert!((rows[0].height - 0.75).abs() < 0.001);
    assert!(
        !*banded_rows && !*header_row && !*plain_header && style.is_none(),
        "the cells carry the look"
    );
    let head = &rows[0].cells[0];
    assert_eq!(head.text, "Compito");
    assert_eq!(head.col_span, 2);
    assert_eq!(head.fill.as_ref().map(|f| f.0.as_str()), Some("#001F35"));
    assert_eq!(head.valign, coursecraft_course::VAlign::Middle);
    let top = head.borders.top.as_ref().expect("own top edge");
    assert_eq!(top.color.0, "#D5DCE4");
    assert!((top.width - 0.5).abs() < 0.001);
    let m = head.margins.expect("own margins");
    assert_eq!((m.left, m.top, m.right, m.bottom), (20.0, 15.0, 20.0, 15.0));
    let covered = &rows[0].cells[1];
    assert!(covered.text.is_empty() && covered.col_span == 1);
    assert_eq!(rows[1].cells[1].text, "B");
    assert!(
        c.validate()
            .iter()
            .all(|i| i.severity != coursecraft_course::Severity::Error)
    );
}

#[test]
fn self_checks_outside_the_results_scene_are_practice_and_unlisted_slides_leave_the_menu() {
    let question = |g: &str| {
        format!(
            r#"<sld g="{g}" name=""><shapeLst><multiChoiceIntr g="q{g}"><loc l="0" t="0" r="100" b="100" /><childLst><g>a{g}</g><g>b{g}</g></childLst><intrProps attempts="one" corPts="1" /></multiChoiceIntr><radio g="a{g}" parentG="q{g}"><loc l="0" t="0" r="10" b="10" /><plain>Yes</plain><scoreData correct="true" /></radio><radio g="b{g}" parentG="q{g}"><loc l="0" t="20" r="10" b="30" /><plain>No</plain><scoreData correct="false" /></radio></shapeLst><sldLayerLst><feedBackLayer g="f{g}" name="" defaultName="Incorrect"><shapeLst /></feedBackLayer></sldLayerLst></sld>"#
        )
    };
    let story = r#"<story id="p"><sceneLst><scene g="s1" name="Module"><sldIdLst><sldId>R1</sldId></sldIdLst></scene><scene g="s2" name="Final"><sldIdLst><sldId>R2</sldId><sldId>R3</sldId></sldIdLst></scene></sceneLst>
<toc g="t"><entryLst><tocSceneEntry refG="s1"><entryLst /></tocSceneEntry><tocSceneEntry refG="s2"><entryLst><tocSlideEntry refG="r" /></entryLst></tocSceneEntry></entryLst><deleted><tocSlideEntry refG="sa" /><tocSlideEntry refG="sb" /></deleted></toc>
<quizMgr><quizLst><quiz g="qz" resultSldG="r" resultMode="qstn"><questionIdLst /><dataLst /></quiz></quizLst></quizMgr></story>"#;
    let results = r#"<sld g="r" name="Results"><shapeLst><rsltsIntr g="ri" quizG="qz"><loc l="0" t="0" r="100" b="100" /></rsltsIntr></shapeLst></sld>"#;
    let bytes = zip(&[
        ("story/story.xml", story.as_bytes().to_vec()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R0" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide1.xml" Id="R1" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="R2" /><Relationship Type="slide" Target="/story/slides/slide3.xml" Id="R3" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide1.xml", question("sa").into_bytes()),
        ("story/slides/slide2.xml", question("sb").into_bytes()),
        ("story/slides/slide3.xml", results.as_bytes().to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ]);
    let c = import_story(&bytes, "T").unwrap().course;
    let module = &c.scenes[0].slides[0];
    let final_q = &c.scenes[1].slides[0];
    let results = &c.scenes[1].slides[1];
    assert!(
        module.hide_from_menu && final_q.hide_from_menu,
        "in toc › deleted"
    );
    assert!(!results.hide_from_menu, "still in the menu");
    assert!(
        module.question.as_ref().unwrap().practice,
        "outside the results slide's scene: a self-check"
    );
    assert!(
        !final_q.question.as_ref().unwrap().practice,
        "beside the results slide: scored"
    );
    assert_eq!(
        module.layers[0].name, "Incorrect",
        "named as the feedback it was made as"
    );
}

#[test]
fn a_bank_its_draw_and_the_results_slide_import_as_a_scored_quiz() {
    let question = |g: &str| {
        format!(
            r#"<sld g="{g}" name=""><shapeLst><multiChoiceIntr g="q{g}"><loc l="0" t="0" r="100" b="100" /><childLst><g>a{g}</g><g>b{g}</g></childLst><intrProps attempts="one" corPts="1" /></multiChoiceIntr><radio g="a{g}" parentG="q{g}"><loc l="0" t="0" r="10" b="10" /><plain>Yes</plain><scoreData correct="true" /></radio><radio g="b{g}" parentG="q{g}"><loc l="0" t="20" r="10" b="30" /><plain>No</plain><scoreData correct="false" /></radio></shapeLst></sld>"#
        )
    };
    let story = r#"<story id="p"><varLst><var g="vpp" name="Quiz1.PassPoints" dataType="num" val="0" type="prop" /><var g="vsp" name="Quiz1.ScorePoints" dataType="num" val="0" type="prop" /><var g="vpc" name="Quiz1.PassPercent" dataType="num" val="0" type="prop" /></varLst>
<sceneLst><scene g="s1" name="Menu"><sldIdLst><sldId>R1</sldId></sldIdLst></scene><scene g="s2" name="Final"><sldIdLst><sldId>R2</sldId><sldId>R3</sldId></sldIdLst></scene></sceneLst>
<quizMgr trackMode="Slides, Results" slidesViewedNumber="100" slidesViewedUnit="Percentage"><bankLst><scene g="b1" name="" desc="Default Question Bank"><sldIdLst><sldId>R4</sldId><sldId>R5</sldId><sldId>R6</sldId></sldIdLst><bankProps rand="false" include="-1" /></scene></bankLst>
<quizLst><quiz g="qz" name="Quiz1" passScore="60" resultSldG="r"><questionIdLst /><dataLst /></quiz></quizLst></quizMgr></story>"#;
    let menu = r#"<sld g="m" name="Menu"><shapeLst><btn g="go" name="Go"><loc l="0" t="0" r="10" b="10" /><trigLst><trig type="user"><data event="OnClick" action="jumpToScene" actSubType="next"><slide /><scene jumpG="s2" /></data></trig></trigLst></btn></shapeLst>
<trigLst><trig type="user"><data event="OnNextButtonClick" action="jumpToScene" actSubType="next"><slide /><scene /></data></trig></trigLst></sld>"#;
    let draw = r#"<bankSld g="d" name="Draw from Question Bank 1" bankG="b1" incCnt="-1" rnd="true"><shapeLst /></bankSld>"#;
    let results = format!(
        r#"<sld g="r" name="Results"><shapeLst><rsltsIntr g="ri"><loc l="0" t="0" r="100" b="100" /></rsltsIntr><textBox g="pass" name="Pass"><loc l="0" t="0" r="100" b="20" /><text>{}</text></textBox></shapeLst>
<sldLayerLst><sldLayer g="ok" name="Success"><shapeLst><btn g="rev" name="Review"><loc l="0" t="0" r="10" b="10" /><trigLst><reviewQuizTrig type="user"><data event="OnClick" action="ReviewQuizSL" actSubType="next" /></reviewQuizTrig></trigLst></btn></shapeLst></sldLayer></sldLayerLst>
<trigLst><trig type="user"><data event="OnStart" action="showSubSlide" actSubType="next"><sldLayer showG="ok" /></data><condLst><trigCond op="gte" varG="vsp" varG2="vpp" dataType="var" andOr="and" /></condLst></trig>
<submitQuizTrig type="user"><data event="OnStart" action="SubmitQuizSL" actSubType="next" /></submitQuizTrig></trigLst></sld>"#,
        doc("Pass: %Quiz1.PassPercent%%", 12)
    );
    let rels: String = (1..=6)
        .map(|i| {
            format!(
                r#"<Relationship Type="slide" Target="/story/slides/slide{i}.xml" Id="R{i}" />"#
            )
        })
        .collect();
    let bytes = zip(&[
        ("story/story.xml", story.as_bytes().to_vec()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R0" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#).into_bytes(),
        ),
        ("story/slides/slide1.xml", menu.as_bytes().to_vec()),
        ("story/slides/slide2.xml", draw.as_bytes().to_vec()),
        ("story/slides/slide3.xml", results.into_bytes()),
        ("story/slides/slide4.xml", question("qa").into_bytes()),
        ("story/slides/slide5.xml", question("qb").into_bytes()),
        ("story/slides/slide6.xml", br#"<sld g="x" name="Intro"><shapeLst /></sld>"#.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ]);
    let imported = import_story(&bytes, "T").unwrap();
    let notes: Vec<&str> = imported
        .report
        .notes
        .iter()
        .map(|n| n.detail.as_str())
        .collect();
    assert_eq!(
        notes,
        ["bank slide without a question"],
        "nothing else is lost"
    );
    let c = serde_json::to_value(&imported.course).unwrap();
    let bank = &c["banks"][0];
    assert_eq!(bank["title"], "Default Question Bank");
    assert_eq!(
        bank["slides"].as_array().unwrap().len(),
        2,
        "questions only"
    );
    let final_scene = &c["scenes"][1]["slides"];
    assert_eq!(
        final_scene[0]["draw"],
        serde_json::json!({ "bank": "bank1", "count": 2 }),
        "draws the whole bank"
    );
    let results_id = final_scene[1]["id"].as_str().unwrap();
    assert_eq!(c["quiz"]["passing_percent"], 60);
    assert_eq!(c["tracking"]["quiz"]["slide"], results_id);
    assert_eq!(c["tracking"]["slides_viewed"]["mode"], "all");
    let menu = &c["scenes"][0]["slides"][0];
    let jumps = menu["triggers"].as_array().unwrap();
    assert_eq!(
        jumps.len(),
        1,
        "Next to the next scene is the player's own Next"
    );
    assert_eq!(
        jumps[0]["action"]["target"]["id"], final_scene[0]["id"],
        "a scene jump goes to the scene's first slide"
    );
    let r = &final_scene[1];
    let text = serde_json::to_string(&r["objects"]).unwrap();
    assert!(text.contains("%Quiz.PassingPercent%%"), "{text}");
    assert!(!text.contains("Quiz1."), "{text}");
    let actions: Vec<&str> = r["triggers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["action"]["action"].as_str())
        .collect();
    assert_eq!(actions, ["show_layer", "submit_results"]);
    assert_eq!(
        r["triggers"][0]["condition"]["compare"],
        serde_json::json!({ "variable": "Course.ScorePoints", "op": "ge", "value": { "variable": "Quiz.PassingPoints" } })
    );
    assert_eq!(
        r["layers"][0]["triggers"][0]["action"]["action"],
        "review_quiz"
    );
}

#[test]
fn a_layer_keeps_its_group_records_and_text_plays_its_placeholders_entrance() {
    let layout = r#"<ph g="pht"><loc l="0" t="0" r="100" b="20" /><animEffect><entr><wipe dur="PT0.5S" dir="none" wd="l" /></entr></animEffect><ph type="title" /></ph>"#;
    let member = |g: &str| {
        format!(
            r#"<oval g="{g}" name="{g}" parentG="gear"><loc l="0" t="0" r="72" b="72" /><animEffect /></oval>"#
        )
    };
    let slide = format!(
        r#"</shapeLst><sldLayerLst><sldLayer g="la" name="Gears"><shapeLst><group g="gear" name="Gear&#xD;&#xA;"><loc l="0" t="0" r="72" b="72" /><animEffect><entr><spinGrow dur="PT1S" amt="half" sd="clock" /></entr></animEffect></group>{}{}<textBox g="tt" name="Title"><loc l="0" t="100" r="400" b="160" /><text>{}</text><ph g="pht" type="title" /><animEffect /></textBox></shapeLst></sldLayer></sldLayerLst><shapeLst>"#,
        member("cog"),
        member("hub"),
        doc("Wrong", 12)
    );
    let c = import_story(&themed_package_with("", "", ["", layout, &slide]), "T")
        .unwrap()
        .course;
    let s = &c.scenes[0].slides[0];
    assert!(s.groups.is_empty(), "the base uses no group");
    let layer = &s.layers[0];
    let group = layer.groups.first().expect("the layer's group record");
    assert_eq!(group.name, "Gear");
    let spin = group.entrance.as_ref().expect("the group's entrance");
    assert_eq!(spin.effect.id, "spin_grow");
    assert_eq!(spin.effect.turn, Some(180), "a half turn");
    assert_eq!(spin.duration_ms, 1000);
    let title = layer.objects.iter().find(|o| o.name == "Title").unwrap();
    let wipe = title.entrance.as_ref().expect("the placeholder's entrance");
    assert_eq!(wipe.effect.id, "wipe");
    assert_eq!(wipe.effect.from, Some(Direction::Left));
}

#[test]
fn a_question_times_its_rows_gives_feedback_by_choice_and_enables_submit_on_a_pick() {
    let plain_doc =
        esc(r#"<Document><Content><Block><Span Text="Which one?" /></Block></Content></Document>"#);
    let layout = format!(
        r#"<ph g="phg"><loc l="0" t="0" r="100" b="20" /><text>{}</text><ph type="title" /><defaults font="Montserrat ExtraBold" sz="12"><foreClr><schemeClr val="lt1" /></foreClr></defaults></ph><ph g="phi"><loc l="0" t="0" r="100" b="20" /><animEffect><entr><fade dur="PT0.5S" /></entr></animEffect><ph type="text" subType="Interaction" /></ph>"#,
        doc("Question Title", 12)
    );
    let radio = |g: &str, words: &str, correct: bool, layer: &str| {
        format!(
            r#"<radio g="{g}" name="Radio" parentG="q"><tmCtxLst><txtTmCtx start="2750" dur="2250" untilEnd="true" /></tmCtxLst><loc l="500" t="400" r="1600" b="470" /><text>{}</text><scoreData correct="{correct}" feedBkG="{layer}" /></radio>"#,
            doc(words, 10)
        )
    };
    let slide = format!(
        r#"<textBox g="title" name="Title"><loc l="500" t="200" r="1700" b="300" /><text>{plain_doc}</text><ph g="phg" type="title" /><plain>Which one?</plain></textBox>
<multiChoiceIntr g="q" name="Question"><loc l="506" t="370" r="1647" b="712" /><childLst><g>a</g><g>b</g></childLst><intrProps feedbk="choice" titleBoxG="title" attempts="one" corPts="1" /></multiChoiceIntr>{}{}
<btn g="btn" name="Submit" initState="Disabled"><loc l="800" t="900" r="1000" b="960" /><trigLst><trig><data enabled="true" event="OnStateChange" action="changeShapeState"><shape setStateG="btn" setStateName="Normal" stateInclude="any" statesNot="are" stateName="Selected"><stateLst><g>a</g><g>b</g></stateLst></shape></data></trig></trigLst></btn>
</shapeLst><sldLayerLst><feedBackLayer g="fa" name="Wrong"><shapeLst /></feedBackLayer><feedBackLayer g="fb" name="Right"><shapeLst /></feedBackLayer></sldLayerLst><shapeLst>"#,
        radio("a", "First", false, "fa"),
        radio("b", "Second", true, "fb")
    );
    let c = import_story(&themed_package_with("", "", ["", &layout, &slide]), "T")
        .unwrap()
        .course;
    let s = &c.scenes[0].slides[0];
    let q = s.question.as_ref().expect("a question");
    assert_eq!(
        q.timing.start_ms, 2750,
        "the rows show with the first choice"
    );
    let entrance = q
        .entrance
        .as_ref()
        .expect("the list placeholder's entrance");
    assert_eq!(entrance.duration_ms, 500);
    let layers: Vec<Option<&str>> = q
        .choices
        .iter()
        .map(|c| c.feedback_layer.as_deref())
        .collect();
    let ids: Vec<&str> = s.layers.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(layers, [Some(ids[0]), Some(ids[1])], "feedback by choice");

    let (title, _) = s.object(q.prompt_object.as_deref().unwrap()).unwrap();
    let ObjectKind::Text { style, .. } = &title.kind else {
        panic!("a text")
    };
    assert_eq!(
        style.color.0, "#FFFFFF",
        "unstyled text takes the placeholder's look"
    );
    assert!(style.font.contains("Montserrat"), "{}", style.font);

    let pick = s
        .triggers
        .iter()
        .find(|t| matches!(t.when, Event::ChoiceSelected { choice: None }))
        .expect("watching the choices become Selected is picking a choice");
    assert!(matches!(&pick.action, Action::ChangeState { state, .. } if state == "normal"));
}

/// The test project with one slide made of `bg` and `shapes`.
pub(crate) fn one_slide(bg: &str, shapes: &str) -> Vec<u8> {
    one_slide_with(bg, shapes, &[])
}

fn one_slide_with(bg: &str, shapes: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    one_slide_media(PNG_1X1, bg, shapes, extra)
}

/// [`one_slide_with`] with `media` as the library picture's file.
fn one_slide_media(media: &[u8], bg: &str, shapes: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    one_slide_library(media, "", bg, shapes, extra)
}

/// [`one_slide_media`] with more library entries.
fn one_slide_library(
    media: &[u8],
    library: &str,
    bg: &str,
    shapes: &str,
    extra: &[(&str, Vec<u8>)],
) -> Vec<u8> {
    let hash = md5_hex(media);
    let slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="One">{bg}<shapeLst>{shapes}</shapeLst></sld>"#
    );
    let mut parts: Vec<(&str, Vec<u8>)> = vec![
        ("story/story.xml", story_xml_with(&hash, media.len(), library).into_bytes()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide.into_bytes()),
        ("story/slides/slide2.xml", slide_b().into_bytes()),
        ("story/media/R5abcdefghij.jpg", media.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ];
    parts.extend(extra.iter().map(|(name, bytes)| (*name, bytes.clone())));
    zip(&parts)
}

#[test]
fn picture_backgrounds_shadows_corner_cuts_and_flips_import() {
    use coursecraft_course::{FillStyle, ShapeKind};
    let shapes = r#"
  <snipDiagCorner g="d1" name="Card"><loc l="100" t="100" r="500" b="300" />
    <bG><solidFill><clr><srgbClr val="0070C0" /></clr></solidFill>
      <shdw sz="100" blur="7" angle="45" dist="10"><preset val="none" mode="offBr" /><clr><srgbClr val="000000" /><alpha val="30000" /></clr></shdw></bG>
    <prstGeom><snipDiagCorner vertexSet="true" l="0" r="0.075" /></prstGeom></snipDiagCorner>
  <snipSingleCorner g="d2" name="Side"><loc l="90" t="300" r="10" b="100" />
    <bG><shdw dist="-3.4028235E+38"><preset val="cstm" mode="cstm" /></shdw></bG>
    <prstGeom><snipSingleCorner vertexSet="false" corner="0.2" /></prstGeom></snipSingleCorner>
  <minus g="d3" name="Line"><loc l="10" t="10" r="60" b="20" /></minus>"#;
    let bg = format!(r#"<bg><picFill tile="false" trans="90" assetG="{ASSET}" /></bg>"#);
    let imported = import_story(&one_slide(&bg, shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let back = &s.objects[0];
    assert!((back.opacity - 0.1).abs() < 1e-6, "trans is transparency");
    assert_eq!((back.frame.w, back.frame.h), (1280.0, 720.0));
    assert!(matches!(
        &back.kind,
        ObjectKind::Shape {
            fill_style: Some(FillStyle::Picture { .. }),
            ..
        }
    ));

    let card = &s.objects[1];
    let ObjectKind::Shape { shape, adjust, .. } = &card.kind else {
        panic!("a shape")
    };
    assert_eq!(*shape, ShapeKind::SnipDiagonal);
    assert_eq!(adjust, &[0.0, 0.075], "l cuts one diagonal, r the other");
    let shadow = card.shadow.as_ref().expect("an off… mode casts a shadow");
    assert!((shadow.offset_x - 7.07).abs() < 0.01 && (shadow.offset_y - 7.07).abs() < 0.01);
    assert_eq!(shadow.blur, 7.0);
    assert_eq!(shadow.color.0, "#0000004D");

    let side = &s.objects[2];
    assert!(side.flip_h && side.flip_v, "both sides swapped");
    assert!(side.shadow.is_none(), "cstm with unset values casts none");
    let ObjectKind::Shape { adjust, .. } = &side.kind else {
        panic!("a shape")
    };
    assert_eq!(adjust, &[0.2]);

    assert!(matches!(
        &s.objects[3].kind,
        ObjectKind::Shape {
            shape: ShapeKind::MathMinus,
            ..
        }
    ));
}

#[test]
fn lines_and_arrow_connectors_import_as_paths_with_width_and_heads() {
    use coursecraft_course::LineEnd;
    let shapes = r#"
  <line g="l1" name="Rule"><loc l="100" t="50" r="300" b="50" />
    <bG><solidLine><clr><srgbClr val="333333" /></clr></solidLine>
      <lineStyle w="2" dash="sld"><arrow scale="1"><begin type="none" /><end type="none" /></arrow></lineStyle></bG></line>
  <arrow g="a1" name="Down"><loc l="200" t="60" r="200" b="120" />
    <bG><solidLine><clr><srgbClr val="333333" /></clr></solidLine>
      <lineStyle w="3" dash="sld"><arrow scale="0.5"><begin type="oval" /><end type="triangle" sz="size9" /></arrow></lineStyle></bG></arrow>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let by_name = |n: &str| s.objects.iter().find(|o| o.name == n).expect(n);

    let ObjectKind::Path { path: rule } = &by_name("Rule").kind else {
        panic!("a line is a path")
    };
    assert_eq!(rule.points.len(), 2);
    assert!((rule.points[0].y - 0.5).abs() < 1e-6 && (rule.points[1].x - 1.0).abs() < 1e-6);
    assert!(
        (rule.outline.width - 2.0).abs() < 1e-6,
        "lineStyle@w is the width"
    );
    assert_eq!(rule.outline.color.0, "#333333");
    assert_eq!(
        (rule.start_end, rule.end_end),
        (LineEnd::None, LineEnd::None)
    );

    let down = by_name("Down");
    let ObjectKind::Path { path: arrow } = &down.kind else {
        panic!("an arrow connector is a path")
    };
    assert!((arrow.points[0].x - 0.5).abs() < 1e-6 && arrow.points[1].y > arrow.points[0].y);
    assert!((arrow.outline.width - 3.0).abs() < 1e-6);
    assert_eq!(arrow.start_end, LineEnd::Dot);
    assert_eq!(arrow.end_end, LineEnd::Arrow);
    assert!((down.frame.h - 60.0).abs() < 1e-3);
    assert!(
        !format!("{:?}", imported.report.notes).contains("arrow object"),
        "arrows are no longer reported as left out"
    );
}

#[test]
fn block_arc_sweep_and_drawn_shape_text_defaults_import() {
    use coursecraft_course::{Align, ShapeKind};
    let plain = esc(
        r#"<Document><Content><Block><Span Text="Label"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"
  <blockArc g="a1" name="Band" defHorzAlign="l" horzAlign="not"><loc l="100" t="100" r="300" b="300" />
    <bG><noFill /><solidLine><clr><srgbClr val="AA0000" /></clr></solidLine></bG>
    <prstGeom><blockArc vertexSet="true" angle1="300" angle2="60" radius="0.2" /></prstGeom></blockArc>
  <rect g="r1" name="Centred" defHorzAlign="l" horzAlign="not"><loc l="10" t="10" r="200" b="40" />
    <bG><solidFill><clr><srgbClr val="AA0000" /></clr></solidFill><foreClr><srgbClr val="FFFFFF" /></foreClr></bG>
    <text>{plain}</text></rect>
  <rect g="r2" name="Left" defHorzAlign="l" horzAlign="l"><loc l="10" t="50" r="200" b="80" />
    <bG><foreClr><srgbClr val="00FF00" /></foreClr></bG>
    <text>{plain}</text></rect>
  <textBox g="t1" name="Box" defHorzAlign="l" horzAlign="not"><loc l="10" t="90" r="200" b="120" />
    <bG><noFill /><noLine /><foreClr><srgbClr val="00FF00" /></foreClr></bG>
    <text>{plain}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let by_name = |n: &str| s.objects.iter().find(|o| o.name == n).expect(n);

    let ObjectKind::Shape { shape, adjust, .. } = &by_name("Band").kind else {
        panic!("a shape")
    };
    assert_eq!(*shape, ShapeKind::BlockArc);
    assert_eq!(adjust.len(), 3);
    assert!(
        (adjust[0] - 0.2).abs() < 1e-6,
        "radius is the band's thickness"
    );
    assert!((adjust[1] - 300f32.to_radians()).abs() < 1e-4);
    assert!(
        (adjust[2] - 420f32.to_radians()).abs() < 1e-4,
        "an end before the start wraps past a full turn: {adjust:?}"
    );

    let text_of = |n: &str| match &by_name(n).kind {
        ObjectKind::Shape { text: Some(t), .. } => t.style.clone(),
        other => panic!("{n}: shape text, got {other:?}"),
    };
    let centred = text_of("Centred");
    assert_eq!(
        centred.align,
        Align::Center,
        "a drawn shape centres by default"
    );
    assert_eq!(
        centred.color.0, "#FFFFFF",
        "foreClr colours a drawn shape's text"
    );
    let left = text_of("Left");
    assert_eq!(left.align, Align::Left, "horzAlign l keeps it left");
    assert_eq!(left.color.0, "#00FF00");
    let ObjectKind::Text { style, .. } = &by_name("Box").kind else {
        panic!("a text box")
    };
    assert_eq!(style.align, Align::Left, "a text box stays left");
    assert_ne!(
        style.color.0, "#00FF00",
        "foreClr does not colour a text box"
    );
}

#[test]
fn state_icons_join_their_object_and_hover_text_changes_colour() {
    let label = |colour: &str| {
        esc(&format!(
            r##"<Document><Content><Block><Span Text="Go"><Style ForegroundColor="{colour}" /></Span></Block></Content></Document>"##
        ))
    };
    let copy = |fill: &str, colour: &str| {
        format!(
            r#"<snipSingleCorner><loc l="0" t="0" r="200" b="80" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG><text>{}</text></snipSingleCorner>"#,
            label(colour)
        )
    };
    let icon = |fill: &str| {
        format!(
            r#"<oval name="Icon"><loc l="150" t="20" r="190" b="60" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG></oval>"#
        )
    };
    let shapes = format!(
        r#"<snipSingleCorner g="b1" name="Go"><loc l="100" t="500" r="300" b="580" />
    <bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG><text>{base}</text>
    <stateLst>
      <state name="Normal"><shapeLst>{n}{ni}</shapeLst></state>
      <state name="Hover"><shapeLst>{h}{hi}</shapeLst></state>
    </stateLst></snipSingleCorner>"#,
        base = label("#4D4D4D"),
        n = copy("FFFFFF", "#4D4D4D"),
        ni = icon("4D4D4D"),
        h = copy("4D4D4D", "#FFFFFF"),
        hi = icon("FFFFFF"),
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(s.objects.len(), 2, "the button and its icon");
    let (button, icon) = (&s.objects[0], &s.objects[1]);
    let group = button.group.as_deref().expect("grouped");
    assert_eq!(icon.group.as_deref(), Some(group));
    assert!(s.groups.iter().any(|g| g.id == group && g.interactive));
    assert_eq!(
        (icon.frame.x, icon.frame.y),
        (250.0, 520.0),
        "placed inside the object"
    );
    assert_eq!(icon.states.len(), 1);
    assert_eq!(
        icon.states[0].fill.as_ref().map(|c| c.0.as_str()),
        Some("#FFFFFF")
    );
    let hover = &button.states[0];
    assert_eq!(hover.name, "hover");
    let style = hover.text_style.as_ref().expect("the label turns white");
    assert_eq!(style.color.0, "#FFFFFF");
}

#[test]
fn check_boxes_import_with_their_box_and_unlock_when_all_are_selected() {
    use coursecraft_course::{ShapeKind, StateExtraKind};
    let text = |words: &str| {
        esc(&format!(
            r#"<Document><Content><Block><Span Text="{words}" /></Block></Content></Document>"#
        ))
    };
    let check = |g: &str, top: u32, words: &str| {
        let copy = format!(
            r#"<checkBox><loc l="0" t="0" r="600" b="70" /><bG><noFill /><noLine /></bG><text>{}</text><bounds l="72" t="17" r="580" b="53" /><btnBg><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill><solidLine><clr><srgbClr val="111111" /></clr></solidLine><lineStyle w="2" /><foreClr><srgbClr val="222222" /></foreClr></btnBg></checkBox>"#,
            text(words)
        );
        format!(
            r#"<checkBox g="{g}" name="Check Box"><loc l="100" t="{top}" r="700" b="{}" /><bounds l="72" t="17" r="580" b="97" /><stateLst><checkShapeState name="Normal"><shapeLst>{copy}</shapeLst></checkShapeState><checkShapeState name="Selected"><shapeLst>{copy}</shapeLst></checkShapeState></stateLst></checkBox>"#,
            top + 70
        )
    };
    let shapes = format!(
        r#"{}{}<roundRect g="next" name="Cover"><loc l="800" t="900" r="1000" b="960" /><trigLst><trig><data enabled="true" event="OnStateChange" action="changeShapeState"><shape setStateG="next" setStateName="Hidden" stateInclude="all" statesNot="are" stateName="Selected"><stateLst><g>c1</g><g>c2</g></stateLst></shape></data></trig></trigLst></roundRect>"#,
        check("c1", 300, "First"),
        check("c2", 400, "Second")
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(s.objects.len(), 5, "two labels, two boxes and the cover");
    let (label, b) = (&s.objects[0], &s.objects[1]);
    let ObjectKind::Shape { fill, text, .. } = &label.kind else {
        panic!("a shape")
    };
    assert_eq!(fill.0, "#00000000", "the label is clear");
    let insets = text
        .as_ref()
        .and_then(|t| t.style.insets)
        .expect("the copy's text bounds");
    assert_eq!((insets.left, insets.top, insets.bottom), (72.0, 17.0, 17.0));
    assert!(label.states.iter().any(|st| st.name == "selected"));
    let group = label.group.as_deref().expect("grouped");
    assert_eq!(b.group.as_deref(), Some(group));
    let ObjectKind::Shape { fill, outline, .. } = &b.kind else {
        panic!("the box is a shape")
    };
    assert_eq!(fill.0, "#FFFFFF");
    assert_eq!(
        outline.as_ref().map(|o| o.color.0.as_str()),
        Some("#111111")
    );
    assert_eq!(b.frame.w, b.frame.h, "square");
    assert!(
        (b.frame.y + b.frame.h / 2.0 - 335.0).abs() < 0.01,
        "centred on the label"
    );
    let selected = &b.states[0];
    assert_eq!(selected.name, "selected");
    assert!(matches!(
        &selected.extras[0].kind,
        StateExtraKind::Shape { shape: ShapeKind::CheckMark, fill, .. } if fill.0 == "#222222"
    ));

    let cover = &s.objects[4];
    assert_eq!(s.triggers.len(), 2, "one trigger per watched check box");
    for t in &s.triggers {
        let Event::StateChanges { object, to } = &t.when else {
            panic!("a state change")
        };
        assert!(
            s.groups.iter().any(|g| &g.id == object),
            "watched through its group"
        );
        assert_eq!(to.as_deref(), Some("selected"));
        let Some(Condition::ObjectState {
            object: other,
            state,
            is: true,
        }) = &t.condition
        else {
            panic!("the other box must be selected already: {:?}", t.condition)
        };
        assert_eq!(state, "selected");
        assert!(
            s.objects
                .iter()
                .any(|o| &o.id == other && o.group.as_deref() != Some(object))
        );
        assert!(
            matches!(&t.action, Action::ChangeState { object, state } if *object == cover.id && state == "hidden")
        );
    }
}

#[test]
fn rotated_shadows_paragraph_ends_and_line_rules_import() {
    let body = esc(
        r#"<Document><Content><Block><Style LineSpacingRule="Exactly" LineSpacing="10" /><Span Text="One&#xA;"><Style FontSize="10" /></Span></Block><Block><Style LineSpacingRule="Multiple" LineSpacing="23" SpacingBefore="3" /><Span Text="Two"><Style FontSize="10" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<roundRect g="r" name="Card" rot="180"><loc l="100" t="100" r="500" b="400" /><bG><shdw blur="7" angle="45" dist="10"><preset val="none" mode="offBr" /><clr><srgbClr val="000000" /></clr></shdw></bG></roundRect><textBox g="t" name="Body"><loc l="100" t="500" r="900" b="700" /><text>{body}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let shadow = s.objects[0].shadow.as_ref().expect("a shadow");
    assert!(
        (shadow.offset_x + 7.07).abs() < 0.01 && (shadow.offset_y + 7.07).abs() < 0.01,
        "turned back so it still falls bottom-right: {shadow:?}"
    );
    let ObjectKind::Text {
        text, paragraphs, ..
    } = &s.objects[1].kind
    else {
        panic!("a text")
    };
    assert_eq!(
        text, "One\nTwo",
        "a paragraph's closing break draws no extra line"
    );
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(
        paragraphs[0].line_height,
        Some(coursecraft_course::LineHeight::Exactly(13.3)),
        "10 pt exactly is 13.3 slide px"
    );
    assert!(
        (paragraphs[1].line_spacing - 1.15).abs() < 0.001,
        "23 is 1.15 lines"
    );
    assert!(paragraphs[1].space_before > 0.0);
    assert_eq!(
        paragraphs[0].space_before, 0.0,
        "the first paragraph's is ignored"
    );
}

#[test]
fn a_break_ending_a_shape_paragraph_draws_an_empty_line_and_a_text_box_drops_it() {
    let body = esc(
        r#"<Document><Content><Block><Style SpacingBefore="6" SpacingAfter="6"><ListStyle ListType="Bullet" BulletChar="•" /></Style><Span Text="One&#xA;"><Style FontSize="10" /></Span></Block><Block><Style SpacingBefore="6" SpacingAfter="6"><ListStyle ListType="Bullet" BulletChar="•" /></Style><Span Text="Two"><Style FontSize="10" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<roundRect g="r" name="Card"><loc l="0" t="0" r="400" b="300" /><text>{body}</text></roundRect><textBox g="t" name="Box"><loc l="0" t="400" r="400" b="700" /><text>{body}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let objects = &c["scenes"][0]["slides"][0]["objects"];
    let card = &objects[0]["kind"]["text"];
    assert_eq!(card["text"], "One\n\nTwo");
    let p = card["paragraphs"].as_array().unwrap();
    assert_eq!(p.len(), 3, "{p:?}");
    assert_eq!(p[0]["list"], "bullet");
    assert!(
        p[0].get("space_after").is_none(),
        "the block's space after goes on its last line: {p:?}"
    );
    assert!(
        p[1].get("list").is_none() && p[1].get("space_before").is_none(),
        "the empty line has no marker and no space before: {p:?}"
    );
    assert_eq!(p[1]["space_after"].as_f64(), Some(8.0));
    assert_eq!(p[2]["list"], "bullet");
    assert_eq!(
        objects[1]["kind"]["text"], "One\nTwo",
        "a text box ends the paragraph there"
    );
}

#[test]
fn shape_line_breaks_keep_their_paragraph_look_and_plain_state_copies_keep_the_base_look() {
    // A block ending in a break of its own draws an empty line in the block's look.
    let body = esc(
        r#"<Document><Content><Block><Style LineSpacingRule="Multiple" LineSpacing="21" SpacingAfter="4" /><Span Text="Title"><Style FontSize="14" /></Span><Span Text="&#xA;"><Style FontSize="10" /></Span></Block><Block><Style /><Span Text="Body"><Style FontSize="10" /></Span></Block></Content></Document>"#,
    );
    let label = esc(
        r#"<Document><Content><Block><Span Text="Label"><Style FontFamily="Arial" FontSize="16" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<roundRect g="r" name="Card"><loc l="100" t="100" r="500" b="400" /><text>{body}</text></roundRect><roundRect g="h" name="Hovered"><loc l="100" t="500" r="500" b="600" /><text>{label}</text><stateLst><state name="Hover"><shapeLst><roundRect g="hc"><loc l="0" t="0" r="400" b="100" /><bG><solidFill><srgbClr val="FF0000" /></solidFill></bG><plain>Label</plain></roundRect></shapeLst></state></stateLst></roundRect>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let objects = &c["scenes"][0]["slides"][0]["objects"];
    let text = &objects[0]["kind"]["text"];
    assert_eq!(text["text"], "Title\n\nBody");
    let paragraphs = text["paragraphs"].as_array().unwrap();
    assert_eq!(
        paragraphs.len(),
        3,
        "one entry per drawn line: {paragraphs:?}"
    );
    assert_eq!(
        paragraphs[1]["line_spacing"], paragraphs[0]["line_spacing"],
        "the empty line keeps its block's look"
    );
    assert!(
        paragraphs[2].get("line_spacing").is_none(),
        "the body keeps single spacing"
    );
    let hover = &objects[1]["states"][0];
    assert_eq!(hover["name"], "hover");
    assert!(
        hover.get("text_style").is_none() && hover.get("runs").is_none(),
        "a copy holding plain text only keeps the base look: {hover}"
    );
}

#[test]
fn audio_started_by_triggers_waits_and_media_actions_name_their_own_target() {
    // `advMode="user"`: the audio waits for a trigger. The pause action's
    // element keeps a stale reference for play and stop; `pauseG` names its target.
    let shapes = format!(
        r#"<tts g="narration" name="Narration" assetG="{ASSET}"><loc l="-40" t="0" r="-10" b="30" /><sndProps volume="100" advMode="user" /></tts>
  <sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><sndProps volume="100" advMode="auto" /></sound>
  <oval g="mute" name="Mute"><loc l="0" t="0" r="50" b="50" /><trigLst>
    <trig type="user"><data event="OnClick" action="pauseMedia" actSubType="audio"><audio playG="gone" stopG="gone" pauseG="narration" /></data></trig>
    <trig type="user"><data event="OnClick" action="playMedia" actSubType="audio"><audio playG="music" pauseG="narration" /></data></trig>
  </trigLst></oval>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let slide = &c["scenes"][0]["slides"][0];
    let objects = slide["objects"].as_array().unwrap();
    let by_name = |n: &str| {
        objects
            .iter()
            .find(|o| o["name"] == n)
            .unwrap_or_else(|| panic!("{n}: {objects:?}"))
    };
    assert_eq!(by_name("Narration")["kind"]["autoplay"], false);
    assert_eq!(by_name("Music")["kind"]["autoplay"], true);
    let narration = by_name("Narration")["id"].clone();
    let music = by_name("Music")["id"].clone();
    let actions: Vec<_> = slide["triggers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["action"]["action"].clone(), t["action"]["object"].clone()))
        .collect();
    assert_eq!(
        actions,
        vec![
            (serde_json::json!("pause_media"), narration),
            (serde_json::json!("play_media"), music)
        ]
    );
}

#[test]
fn an_ai_voiceover_imports_as_audio_and_its_play_trigger_keeps_its_target() {
    // `aisound`: a voiceover generated with the AI voices, shaped like `sound` and `tts`.
    let shapes = format!(
        r#"<aisound g="voice" name="Voiceover" assetG="{ASSET}"><loc l="-38" t="1051" r="-8" b="1080" /><sndProps volume="50" advMode="user" /><ttsPrps st="TextToSpeech" /></aisound>
  <oval g="play" name="Play"><loc l="0" t="0" r="50" b="50" /><trigLst>
    <trig type="user"><data event="OnClick" action="playMedia" actSubType="audio"><audio playG="voice" /></data></trig>
  </trigLst></oval>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    assert!(
        imported.report.notes.is_empty(),
        "nothing left out: {:?}",
        imported.report.notes
    );
    let c = serde_json::to_value(&imported.course).unwrap();
    let slide = &c["scenes"][0]["slides"][0];
    let voice = slide["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "Voiceover")
        .unwrap();
    assert_eq!(voice["kind"]["type"], "audio");
    assert_eq!(voice["kind"]["autoplay"], false);
    assert_eq!(voice["kind"]["volume"], 0.5);
    let trigger = &slide["triggers"][0]["action"];
    assert_eq!(trigger["action"], "play_media");
    assert_eq!(trigger["object"], voice["id"]);
}

#[test]
fn audio_started_by_a_trigger_plays_to_its_end_past_its_timeline_bar() {
    // The bar of a trigger-started voiceover is as long as the clip. Kept as an
    // `end_ms`, it would stop the audio when the slide clock reached it, so a click
    // a few seconds into the slide cut the voiceover short.
    let shapes = format!(
        r#"<aisound g="voice" name="Voiceover" assetG="{ASSET}"><loc l="-38" t="1051" r="-8" b="1080" /><tmCtxLst><tmCtx start="0" dur="5840" untilEnd="false" /></tmCtxLst><sndProps volume="50" advMode="user" /></aisound>
  <sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><tmCtxLst><tmCtx start="1000" dur="3000" untilEnd="false" /></tmCtxLst><sndProps volume="100" advMode="auto" /></sound>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let objects = c["scenes"][0]["slides"][0]["objects"].as_array().unwrap();
    let by_name = |n: &str| {
        objects
            .iter()
            .find(|o| o["name"] == n)
            .unwrap_or_else(|| panic!("{n}: {objects:?}"))
    };
    let voice = by_name("Voiceover");
    assert_eq!(voice["kind"]["autoplay"], false);
    assert!(
        voice
            .get("timing")
            .is_none_or(|t| t.get("end_ms").is_none()),
        "no window end for trigger-started audio: {voice}"
    );
    // Audio that plays on its own keeps its bar.
    assert_eq!(by_name("Music")["timing"]["end_ms"], 4000);
}

#[test]
fn a_shape_paragraph_with_its_own_line_rule_or_style_ends_like_a_text_box() {
    let body = esc(
        r#"<Document><Content><Block><Style StyleKey="H2" /><Span Text="Title&#xA;"><Style FontSize="14" /></Span></Block><Block><Style LineSpacingRule="Multiple" LineSpacing="21" /><Span Text="Body&#xA;"><Style FontSize="10" /></Span></Block><Block><Span Text="End"><Style FontSize="10" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<snipDiagCorner g="r" name="Card"><loc l="0" t="0" r="400" b="300" /><text>{body}</text></snipDiagCorner>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let text = &c["scenes"][0]["slides"][0]["objects"][0]["kind"]["text"];
    assert_eq!(text["text"], "Title\nBody\nEnd");
}

#[test]
fn a_text_box_with_a_fill_draws_its_box_as_a_rectangle() {
    let body = esc(
        r#"<Document><Content><Block><Span Text="Heading"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<textBox g="b" name="Box" vertAlign="t"><bG><solidFill><clr><srgbClr val="0071BC" /></clr></solidFill><noLine /></bG><loc l="0" t="0" r="400" b="200" /><text>{body}</text></textBox><textBox g="p" name="Plain"><bG><noFill /><noLine /></bG><loc l="0" t="300" r="400" b="400" /><text>{body}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let objects = &c["scenes"][0]["slides"][0]["objects"];
    let boxed = &objects[0]["kind"];
    assert_eq!(boxed["type"], "shape");
    assert_eq!(boxed["shape"], "rectangle");
    assert_eq!(boxed["fill"], "#0071BC");
    assert_eq!(boxed["text"]["text"], "Heading");
    // Top-aligned like the text box, not centred like a shape.
    assert!(boxed["text"]["style"].get("valign").is_none());
    assert_eq!(objects[1]["kind"]["type"], "text");
}

#[test]
fn an_empty_solid_fill_colour_is_the_theme_accent() {
    // `<solidFill><clr /></solidFill>`: Storyline draws the theme's default fill,
    // `accent1` (the Office default here, as the test master has no colour list).
    let body = esc(
        r#"<Document><Content><Block><Span Text="Title"><Style FontSize="21" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<textBox g="b" name="ZoneTexte 4"><bG><solidFill><clr /></solidFill><lineStyle w="0" /></bG><loc l="121" t="427" r="640" b="597" /><text>{body}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let boxed = &c["scenes"][0]["slides"][0]["objects"][0]["kind"];
    assert_eq!(boxed["type"], "shape");
    assert_eq!(boxed["fill"], "#4F81BD");
    assert_eq!(boxed["text"]["text"], "Title");
}

#[test]
fn a_state_copy_brings_its_outline_text_area_empty_text_and_vector_extras() {
    let num = esc(
        r#"<Document><Content><Block><Style StyleKey="Button" /><Span Text="1"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let empty = esc(
        r#"<Document><Content><Block><Style StyleKey="Button" /><Span Text=""><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let look = |fill: &str, line: &str| {
        format!(
            r#"<bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill><solidLine><clr><srgbClr val="{line}" /></clr></solidLine><lineStyle w="3" /></bG>"#
        )
    };
    let normal = look("0000AA", "FFFFFF");
    let visited = look("CCCCCC", "0000AA");
    let shapes = format!(
        r#"<oval g="o" name="Dot" horzAlign="c" vertAlign="m"><bG><solidFill><clr><srgbClr val="00AAFF" /></clr></solidFill><noLine /></bG><loc l="100" t="100" r="165" b="165" /><text>{num}</text><textMargin l="10" t="5" r="10" b="5" /><bounds l="21" t="17" r="59" b="65" /><margins l="9" t="9" r="9" b="9" /><stateLst><state name="Normal"><shapeLst><oval g="n" name="Dot">{normal}<loc l="0" t="0" r="65" b="65" /><text>{num}</text><textMargin l="9" t="5" r="9" b="5" /><bounds l="18" t="14" r="47" b="51" /><margins l="9" t="9" r="9" b="9" /></oval></shapeLst></state><state name="Visited"><shapeLst><oval g="v" name="Dot">{visited}<loc l="0" t="0" r="65" b="65" /><text>{empty}</text><plain /></oval><importedVector g="t" name="Tick"><bG><solidFill><clr><srgbClr val="000000" /></clr></solidFill><noLine /></bG><loc l="15" t="16" r="51" b="49" /><points><point x="0" y="20" /><point x="5" y="15" /><point x="10" y="20" /><point x="25" y="0" /><point x="30" y="5" /><point x="10" y="30" /></points><types>AAEBAQGB</types></importedVector></shapeLst></state></stateLst></oval>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let dot = &c["scenes"][0]["slides"][0]["objects"][0];
    assert_eq!(dot["kind"]["fill"], "#0000AA");
    assert_eq!(dot["kind"]["outline"]["color"], "#FFFFFF");
    // The Normal copy's text area, centred, not the object's stale one.
    let insets = &dot["kind"]["text"]["style"]["insets"];
    assert_eq!(insets["left"], insets["right"]);
    let visited = dot["states"]
        .as_array()
        .and_then(|s| s.iter().find(|s| s["name"] == "visited"))
        .unwrap();
    assert_eq!(visited["fill"], "#CCCCCC");
    assert_eq!(visited["outline"]["color"], "#0000AA");
    assert_eq!(visited["text"], "");
    let tick = &visited["extras"][0];
    assert_eq!(tick["kind"]["type"], "path");
    assert_eq!(tick["frame"]["x"], 15.0);
    assert_eq!(tick["frame"]["w"], 36.0);
}

#[test]
fn a_bare_or_doubled_break_alone_in_the_last_span_only_ends_its_paragraph() {
    let body = esc(
        r#"<Document><Content><Block><Style StyleKey="H3" /><Span Text="Title"><Style FontSize="12" /></Span><Span Text="&#xA;" /></Block><Block><Span Text="Line&#xD;"><Style FontSize="10" /></Span><Span Text="&#xA;"><Style FontSize="10" /></Span></Block><Block><Span Text="End"><Style FontSize="10" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<textBox g="b" name="Box"><loc l="0" t="0" r="400" b="300" /><text>{body}</text></textBox>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let c = serde_json::to_value(&imported.course).unwrap();
    let text = &c["scenes"][0]["slides"][0]["objects"][0]["kind"]["text"];
    assert_eq!(text, "Title\nLine\n\nEnd");
}

#[test]
fn a_true_false_question_lists_its_rows_top_down_and_keeps_choice_clicks() {
    use coursecraft_course::{Action, QuestionKind};
    // `childLst` lists False first; True sits higher on the slide.
    let shapes = r#"<trueFalseIntr g="q"><loc l="100" t="600" r="400" b="800" /><childLst><g>f</g><g>t</g></childLst><intrProps attempts="unlimited" corPts="10" /></trueFalseIntr>
<radio g="t" name="Radio Button" parentG="q"><loc l="100" t="600" r="400" b="664" /><plain>True</plain><scoreData correct="true" pts="0" />
<trigLst><trig type="user"><data event="OnClick" action="changeShapeState"><shape setStateG="submit" setStateName="Normal" /></data></trig></trigLst></radio>
<radio g="f" name="Radio Button" parentG="q"><loc l="100" t="664" r="400" b="728" /><plain>False</plain><scoreData correct="false" pts="0" /></radio>
<roundRect g="submit" name="Submit" initState="Disabled"><loc l="100" t="900" r="300" b="960" /><stateLst><state name="Disabled"><shapeLst><roundRect><loc l="0" t="0" r="200" b="60" /></roundRect></shapeLst></state></stateLst></roundRect>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let q = s.question.as_ref().expect("a question");
    assert_eq!(q.kind, QuestionKind::TrueFalse);
    let rows: Vec<_> = q
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.correct))
        .collect();
    assert_eq!(rows, vec![("True", true), ("False", false)]);
    assert!(s.triggers.iter().any(|t| matches!(
        (&t.when, &t.action),
        (Event::ChoiceSelected { choice: Some(c) }, Action::ChangeState { state, .. })
            if *c == q.choices[0].id && state == "normal"
    )));
}

/// An item whose match is empty, or names nothing on the slide, belongs on no
/// target. One that names an object the importer left out still drops the question.
#[test]
fn a_drag_item_with_no_target_becomes_a_distractor() {
    let slide = |other: &str| {
        let shapes = format!(
            r#"<dragDropIntr g="q"><loc l="30" t="30" r="1890" b="1050" /><intrProps attempts="two" corPts="10" />
<choices><intrFreeChoice shpG="ia" matchShpG="ta" /><intrFreeChoice shpG="ib" matchShpG="00000000-0000-0000-0000-000000000000" /><intrFreeChoice shpG="ic" matchShpG="{other}" /></choices>
<dragDrop onlyOne="true" /></dragDropIntr>
<rect g="ia" name="A"><loc l="0" t="0" r="50" b="50" /></rect><rect g="ib" name="B"><loc l="60" t="0" r="110" b="50" /></rect>
<rect g="ic" name="C"><loc l="120" t="0" r="170" b="50" /></rect><rect g="ta" name="T"><loc l="0" t="200" r="50" b="250" /></rect>
<unknownThing g="gone" name="X"><loc l="0" t="300" r="50" b="350" /></unknownThing>"#
        );
        import_story(&one_slide("", &shapes), "T").unwrap().course
    };
    let course = slide("nowhere");
    let q = course.scenes[0].slides[0].question.as_ref().expect("kept");
    let has_target: Vec<bool> = q.drag_items.iter().map(|d| d.target.is_some()).collect();
    assert_eq!(has_target, vec![true, false, false]);
    assert_eq!(q.drop_targets.len(), 1);
    assert!(slide("gone").scenes[0].slides[0].question.is_none());
}

/// A question slide submits with the player's own button: it shows on the bar, its
/// own trigger needs no copy, and another action on it runs on submit.
#[test]
fn a_question_slide_shows_the_player_submit_button_and_keeps_its_triggers() {
    use coursecraft_course::Action;
    let shapes = r#"<dragDropIntr g="q"><loc l="30" t="30" r="1890" b="1050" /><intrProps attempts="two" corPts="10" subm="plyr" />
<choices><intrFreeChoice shpG="ia" matchShpG="ta" /></choices><dragDrop onlyOne="true" /></dragDropIntr>
<rect g="ia" name="A"><loc l="0" t="0" r="50" b="50" /></rect><rect g="ta" name="T"><loc l="0" t="200" r="50" b="250" /></rect>"#;
    let head = r#"<navData prev="false" next="false" submit="true" /><trigLst>
<trig type="user"><data event="OnClick" action="submitInteraction"><interaction submitG="q" /><frame actionG="ded656e9-96d2-4bb0-825c-2290fa8c4a2b" /></data></trig>
<trig type="user"><data event="OnClick" action="changeShapeState"><shape setStateG="ta" setStateName="Hidden" /><frame actionG="ded656e9-96d2-4bb0-825c-2290fa8c4a2b" /></data></trig>
</trigLst>"#;
    let imported = import_story(&one_slide(head, shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let own = s.player.as_ref().expect("player settings");
    assert_eq!((own.show_nav, own.show_submit), (Some(false), Some(true)));
    assert!(imported.course.bar_submits(s));
    assert_eq!(s.triggers.len(), 1, "{:?}", s.triggers);
    assert_eq!(s.triggers[0].when, Event::Submit);
    assert!(matches!(s.triggers[0].action, Action::ChangeState { .. }));
    // Without a question there is nothing to submit.
    let plain = import_story(&one_slide(r#"<navData submit="true" />"#, ""), "T").unwrap();
    assert!(plain.course.scenes[0].slides[0].player.is_none());
}

#[test]
fn a_drag_and_drop_question_pairs_items_with_targets_and_keeps_drop_triggers() {
    use coursecraft_course::{Action, QuestionKind};
    let item = |g: &str, top: u32| {
        format!(
            r#"<snipDiagCorner g="{g}" name="Item {g}"><loc l="1400" t="{top}" r="1700" b="{}" /><plain>{g}</plain>
<trigLst><trig type="user"><data event="OnDrop" action="changeShapeState"><shape setStateG="submit" setStateName="Normal"><dropLst><g>ta</g><g>tb</g></dropLst></shape></data></trig></trigLst>
<stateLst><state name="Drop Correct"><shapeLst><snipDiagCorner><loc l="0" t="0" r="300" b="60" /></snipDiagCorner></shapeLst></state></stateLst></snipDiagCorner>"#,
            top + 60
        )
    };
    let target = |g: &str, top: u32| {
        format!(
            r#"<rect g="{g}" name="Target {g}"><loc l="800" t="{top}" r="1100" b="{}" /><bG><solidLine><clr><srgbClr val="000000" /></clr></solidLine><lineStyle w="4" dash="sqDot" /></bG><plain>Drop here</plain></rect>"#,
            top + 60
        )
    };
    let shapes = format!(
        r#"<dragDropIntr g="q"><loc l="30" t="30" r="1890" b="1050" /><intrProps attempts="unlimited" corPts="10" />
<choices><intrFreeChoice shpG="ia" matchShpG="ta"><scoringData correct="false" /></intrFreeChoice><intrFreeChoice shpG="ib" matchShpG="tb"><scoringData correct="false" /></intrFreeChoice></choices>
<dragDrop snapTarget="true" onlyOne="true" delay="true" /></dragDropIntr>
{}{}{}{}
<roundRect g="submit" name="Submit" initState="Disabled"><loc l="100" t="900" r="300" b="960" /><stateLst><state name="Disabled"><shapeLst><roundRect><loc l="0" t="0" r="200" b="60" /></roundRect></shapeLst></state></stateLst></roundRect>"#,
        item("ia", 200),
        item("ib", 300),
        target("ta", 200),
        target("tb", 300)
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let id = |name: &str| {
        s.objects
            .iter()
            .find(|o| o.name == name)
            .map(|o| o.id.clone())
            .expect("object")
    };
    let q = s.question.as_ref().expect("a question");
    assert_eq!(q.kind, QuestionKind::DragDrop);
    let pairs: Vec<_> = q
        .drag_items
        .iter()
        .map(|d| (d.item.clone(), d.target.clone()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            (id("Item ia"), Some(id("Target ta"))),
            (id("Item ib"), Some(id("Target tb")))
        ]
    );
    assert_eq!(q.drop_targets, vec![id("Target ta"), id("Target tb")]);
    assert!(q.drop_states_on_submit && q.snap_to_center && q.one_per_target);
    let item_a = s
        .objects
        .iter()
        .find(|o| o.name == "Item ia")
        .expect("item");
    assert!(item_a.has_state("drop_correct"));
    // One `dropped_on` trigger per item and target.
    let drops = s
        .triggers
        .iter()
        .filter(|t| {
            matches!(
                (&t.when, &t.action),
                (Event::DroppedOn { .. }, Action::ChangeState { state, .. }) if state == "normal"
            )
        })
        .count();
    assert_eq!(drops, 4);
    let outline = serde_json::to_value(
        &s.objects
            .iter()
            .find(|o| o.name == "Target ta")
            .expect("target")
            .kind,
    )
    .expect("json");
    assert_eq!(outline["outline"]["dash"], "dot");
}

#[test]
fn a_question_title_box_draws_on_the_slide_as_the_prompt() {
    let shapes = r#"<multiChoiceIntr g="q"><loc l="100" t="400" r="900" b="800" /><childLst><g>a</g><g>b</g></childLst><intrProps titleBoxG="title" /></multiChoiceIntr>
<intrTitleTextBox g="title" name="Slide Title"><loc l="100" t="300" r="900" b="380" /><plain>Pick one</plain></intrTitleTextBox>
<radio g="a" name="Radio Button" parentG="q"><loc l="100" t="400" r="900" b="464" /><plain>A</plain><scoreData correct="true" pts="0" /></radio>
<radio g="b" name="Radio Button" parentG="q"><loc l="100" t="464" r="900" b="528" /><plain>B</plain><scoreData correct="false" pts="0" /></radio>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let title = s
        .objects
        .iter()
        .find(|o| o.name == "Slide Title")
        .expect("the title box is an object");
    let q = s.question.as_ref().expect("a question");
    assert_eq!(q.prompt_object.as_deref(), Some(title.id.as_str()));
}

#[test]
fn a_group_with_a_click_trigger_is_one_button() {
    use coursecraft_course::Action;
    let shapes = r#"<group g="grp" name="Tile"><loc l="0" t="0" r="300" b="300" /><childLst><g>lbl</g><g>pic</g></childLst>
<trigLst><trig type="user"><data event="OnClick" action="showSubSlide" actSubType="spec"><sldLayer showG="la" /></data></trig></trigLst></group>
<textBox g="lbl" name="Label" parentG="grp"><loc l="0" t="200" r="300" b="260" /><plain>Tile</plain></textBox>
<roundRect g="pic" name="Icon" parentG="grp"><loc l="50" t="0" r="250" b="200" /><stateLst><state name="Visited"><shapeLst><roundRect><loc l="0" t="0" r="200" b="200" /><bG><solidFill><clr><srgbClr val="BFBFBF" /></clr></solidFill></bG></roundRect></shapeLst></state></stateLst></roundRect>"#;
    let layers =
        r#"<sldLayerLst><sldLayer g="la" name="Callout"><shapeLst /></sldLayer></sldLayerLst>"#;
    let imported = import_story(&one_slide(layers, shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let group = s.groups.first().expect("a group record");
    assert!(group.interactive, "a clicked group is a button");
    assert!(
        s.objects
            .iter()
            .all(|o| o.group.as_deref() == Some(group.id.as_str()))
    );
    assert!(s.triggers.iter().any(|t| matches!(
        (&t.when, &t.action),
        (Event::Click { object }, Action::ShowLayer { layer, .. })
            if *object == group.id && *layer == s.layers[0].id
    )));
}

#[test]
fn a_freeform_pick_one_grades_its_radio_buttons_and_finds_its_feedback_layers() {
    use coursecraft_course::{Action, QuestionKind, ShapeKind};
    let radio = |g: &str, top: u32| {
        format!(
            r#"<radio g="{g}" name="Radio Button" grpId="Pick One"><loc l="100" t="{top}" r="700" b="{}" /><textMargin l="39" t="10" r="19" b="10" /><bounds l="72" t="17" r="580" b="53" /><plain>Choice {g}</plain><stateLst><radioShapeState name="Selected"><shapeLst><radio><loc l="0" t="0" r="600" b="70" /></radio></shapeLst></radioShapeState></stateLst></radio>"#,
            top + 70
        )
    };
    // `corFbG` names no layer any more: the layer made as Correct stands for it.
    let shapes = format!(
        r#"<freePickOneIntr g="q"><loc l="30" t="30" r="1890" b="1050" /><intrProps attempts="unlimited" corPts="10" corFbG="gone" /><choices><intrFreeChoice shpG="r1"><scoringData correct="false" /></intrFreeChoice><intrFreeChoice shpG="r2"><scoringData correct="true" /></intrFreeChoice></choices></freePickOneIntr>{}{}<roundRect g="submit" name="Submit"><loc l="800" t="900" r="1000" b="960" /><trigLst><trig><data enabled="true" event="OnClick" action="submitInteraction" /></trig></trigLst></roundRect><textBox g="t" name="Prompt"><loc l="0" t="0" r="500" b="55" /><bounds l="51" t="1" r="450" b="56" /><plain>Pick</plain></textBox>"#,
        radio("r1", 300),
        radio("r2", 400)
    );
    let layers = r#"<sldLayerLst><feedBackLayer g="fb" name="" defaultName="Correct"><shapeLst /></feedBackLayer></sldLayerLst>"#;
    let imported = import_story(&one_slide(layers, &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(
        s.objects.len(),
        6,
        "two labels, two boxes, the button, the text"
    );
    let b = &s.objects[1];
    assert!(matches!(
        &b.kind,
        ObjectKind::Shape {
            shape: ShapeKind::Ellipse,
            ..
        }
    ));
    let (g1, g2) = (
        s.objects[0].group.clone().expect("grouped"),
        s.objects[2].group.clone().expect("grouped"),
    );
    let q = s.question.as_ref().expect("a question");
    assert_eq!(q.kind, QuestionKind::Freeform);
    assert_eq!(q.attempts, 0, "unlimited");
    assert_eq!(q.correct_layer, Some(s.layers[0].id.clone()));
    assert!(matches!(
        &q.correct_when,
        Some(Condition::ObjectState { object, state, is: true }) if *object == g2 && state == "selected"
    ));
    // Selecting one radio button clears the other; the button submits.
    let clears: Vec<_> = s
        .triggers
        .iter()
        .filter_map(|t| match (&t.when, &t.action) {
            (
                Event::Click { object },
                Action::ChangeState {
                    object: other,
                    state,
                },
            ) => {
                assert_eq!(state, "normal");
                Some((object.clone(), other.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(clears, vec![(g1.clone(), g2.clone()), (g2, g1)]);
    assert!(
        s.triggers
            .iter()
            .any(|t| matches!(t.action, Action::SubmitQuestion))
    );
    // Text measured a pixel past its box keeps its margins.
    let ObjectKind::Text { style, .. } = &s.objects[5].kind else {
        panic!("text")
    };
    let insets = style.insets.expect("insets");
    assert_eq!((insets.left, insets.top, insets.bottom), (51.0, 1.0, 0.0));
}

#[test]
fn gallery_variants_of_scheme_colours_are_decoded() {
    let shapes = r#"<roundRect g="b" name="Button"><loc l="0" t="0" r="200" b="60" /><bG><solidFill><clr><schemeClr val="lt1" /><grad val="8" /></clr></solidFill></bG></roundRect>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let ObjectKind::Shape { fill, .. } = &imported.course.scenes[0].slides[0].objects[0].kind
    else {
        panic!("a shape")
    };
    assert_eq!(fill.0, "#BFBFBF", "white, darker 25%");
}

#[test]
fn a_timeline_action_keeps_the_timeline_it_names() {
    use coursecraft_course::{Action, TimelineTarget};
    let button = |g: &str, act: &str, attr: &str, target: &str| {
        format!(
            r#"<roundRect g="{g}" name="Button"><loc l="0" t="0" r="100" b="40" /><trigLst><trig type="user"><data event="OnClick" action="{act}"><other {attr}="{target}" /></data></trig></trigLst></roundRect>"#
        )
    };
    let layers = format!(
        r#"<sldLayerLst><sldLayer g="la" name="Popup"><shapeLst>{}{}{}</shapeLst></sldLayer></sldLayerLst>"#,
        button("b1", "ResumeTimeline", "resumeG", SLIDE_A),
        button("b2", "PauseTimeline", "pauseG", "la"),
        button(
            "b3",
            "ResumeTimeline",
            "resumeG",
            "00000000-0000-0000-0000-000000000000"
        ),
    );
    let imported = import_story(&one_slide(&layers, ""), "T").unwrap();
    let layer = &imported.course.scenes[0].slides[0].layers[0];
    let actions: Vec<&Action> = layer.triggers.iter().map(|t| &t.action).collect();
    assert_eq!(
        actions,
        [
            &Action::ResumeTimeline {
                timeline: Some(TimelineTarget::Slide)
            },
            &Action::PauseTimeline {
                timeline: Some(TimelineTarget::Layer(layer.id.clone()))
            },
            &Action::ResumeTimeline { timeline: None },
        ]
    );
}

#[test]
fn a_group_inside_a_state_binds_its_icon_shapes_without_a_note() {
    let copy = |fill: &str| {
        format!(
            r#"<snipSingleCorner><loc l="0" t="0" r="200" b="80" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG></snipSingleCorner>"#
        )
    };
    let icon = |g: &str, fill: &str| {
        format!(
            r#"<oval name="Icon" parentG="{g}"><loc l="150" t="20" r="190" b="60" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG></oval>"#
        )
    };
    let group = |g: &str| {
        format!(r#"<group g="{g}" name="Group"><loc l="150" t="20" r="190" b="60" /></group>"#)
    };
    // The group is stored after its member in Normal and before it in Hover.
    let shapes = format!(
        r#"<snipSingleCorner g="b1" name="Go"><loc l="100" t="500" r="300" b="580" />
    <bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG>
    <stateLst>
      <state name="Normal"><shapeLst>{n}{ni}{ng}</shapeLst></state>
      <state name="Hover"><shapeLst>{h}{hg}{hi}</shapeLst></state>
    </stateLst></snipSingleCorner>"#,
        n = copy("FFFFFF"),
        ni = icon("gn", "4D4D4D"),
        ng = group("gn"),
        h = copy("4D4D4D"),
        hg = group("gh"),
        hi = icon("gh", "FFFFFF"),
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    assert!(
        imported.report.notes.is_empty(),
        "{:?}",
        imported.report.notes
    );
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(s.objects.len(), 2, "the button and its icon");
    let icon = &s.objects[1];
    assert_eq!(
        icon.states
            .first()
            .and_then(|st| st.fill.as_ref())
            .map(|c| c.0.as_str()),
        Some("#FFFFFF"),
        "the icon's hover colour lines up with its Normal shape"
    );
}

#[test]
fn a_state_watch_ignores_an_object_deleted_from_the_slide() {
    let check = |g: &str, top: u32| {
        format!(
            r#"<roundRect g="{g}" name="Box"><loc l="100" t="{top}" r="200" b="{}" /><stateLst><state name="Selected"><shapeLst><roundRect><loc l="0" t="0" r="100" b="50" /></roundRect></shapeLst></state></stateLst></roundRect>"#,
            top + 50
        )
    };
    let shapes = format!(
        r#"{}{}<roundRect g="next" name="Cover"><loc l="800" t="900" r="1000" b="960" /><trigLst><trig><data enabled="true" event="OnStateChange" action="changeShapeState"><shape setStateG="next" setStateName="Hidden" stateInclude="all" statesNot="are" stateName="Selected"><stateLst><g>c1</g><g>c2</g><g>gone</g></stateLst></shape></data></trig></trigLst></roundRect>"#,
        check("c1", 300),
        check("c2", 400)
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    assert!(
        imported.report.notes.is_empty(),
        "{:?}",
        imported.report.notes
    );
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(
        s.triggers.len(),
        2,
        "one trigger per box still on the slide"
    );
}

#[test]
fn nav_data_hides_previous_next_and_menu_but_keeps_the_seekbar() {
    let nav = r#"<navData prev="false" prevGesture="false" next="false" nextGesture="false" submit="true" default="true" menu="false" res="true" seek="false" replay="true" play="true" />"#;
    let c = import_story(&one_slide(nav, ""), "T").unwrap().course;
    let player = c.scenes[0].slides[0].player.as_ref().expect("overrides");
    assert_eq!(player.show_nav, Some(false));
    assert_eq!(
        player.show_seekbar, None,
        "seek=false is published with the seekbar on"
    );
    assert_eq!(player.show_menu, Some(false));
    assert_eq!(player.show_bar, None);

    let one_way = r#"<navData prev="false" next="true" menu="true" seek="true" />"#;
    let c = import_story(&one_slide(one_way, ""), "T").unwrap().course;
    assert!(
        c.scenes[0].slides[0].player.is_none(),
        "Next still shows, so the shared switch stays on"
    );
}

#[test]
fn player_props_import_layout_menu_flow_controls_and_the_light_preset() {
    let props = r#"<?xml version="1.0" encoding="utf-8"?><player name="P"><control_options><optiongroups>
<optiongroup name="sidebaroptions"><options><option name="sidebar_enabled" value="true"><options><option name="sidebarpos" value="left"><options /></option><option name="closed" value="false"><options /></option></options></option><optionlist name="tabs"><listitems><listitem name="outline" value="true" group="sidebar" /></listitems></optionlist></options></optiongroup>
<optiongroup name="menuoptions"><options><option name="flow" value="restricted"><options /></option></options></optiongroup>
<optiongroup name="controls"><options><option name="volume" value="false"><options /></option><option name="seekbar" value="true"><options><option name="readonly" value="true"><options /></option><option name="readonlyOnce" value="true"><options /></option></options></option><option name="closed_captions" value="true"><options /></option><option name="playbackSpeedControl" value="false"><options /></option><option name="fullScreenToggle" value="false"><options /></option></options></optiongroup>
<optiongroup name="bottombaroptions"><options><option name="bottombar_enabled" value="true"><options /></option></options></optiongroup>
</optiongroups></control_options><themeKind>light</themeKind></player>"#;
    let bytes = one_slide_with(
        "",
        "",
        &[("story/playerProps.xml", props.as_bytes().to_vec())],
    );
    let c = import_story(&bytes, "T").unwrap().course;
    let p = &c.player;
    assert_eq!(p.layout, coursecraft_course::PlayerLayout::Sidebar);
    assert_eq!(p.navigation, coursecraft_course::NavMode::Restricted);
    assert_eq!(
        p.seekbar,
        coursecraft_course::SeekbarBehaviour::UntilTimelineEnds
    );
    assert!(!p.show_volume && !p.show_speed && !p.show_fullscreen);
    assert!(p.show_bar && p.show_menu && p.show_seekbar && p.show_captions);
    let chrome = &c.theme.player;
    assert_eq!(chrome.mode, coursecraft_course::ChromeMode::Light);
    assert_eq!(chrome.bar.0, coursecraft_course::LIGHT_BAR_COLOR);
}

#[test]
fn a_project_without_player_props_keeps_the_default_player() {
    let c = import_story(&one_slide("", ""), "T").unwrap().course;
    assert_eq!(c.player, coursecraft_course::PlayerSettings::default());
    assert_eq!(c.theme.player, coursecraft_course::PlayerTheme::default());
}

#[test]
fn the_most_used_master_gives_the_course_theme_colours_and_palette() {
    let c = import_story(&themed_package("", ""), "T").unwrap().course;
    let theme = &c.theme;
    assert_eq!(theme.background.0, "#FFFFFF", "lt1, the Office default");
    let dark2 = theme
        .palette
        .iter()
        .find(|p| p.id == "dk2")
        .expect("dk2 in the palette");
    assert_eq!(dark2.color.0, "#001F35", "the master's own slot");
    assert_eq!(theme.palette.len(), 10);
    assert_eq!(theme.player, coursecraft_course::PlayerTheme::default());
}

/// A box at (100, 200) and one motion path element on it, imported.
fn path_on_a_box(path: &str) -> crate::Imported {
    let shapes = format!(
        r#"<roundRect g="o1" name="Box"><loc l="100" t="200" r="200" b="260" /></roundRect>{path}"#
    );
    import_story(&one_slide("", &shapes), "T").unwrap()
}

fn path_notes(imported: &crate::Imported) -> Vec<String> {
    imported
        .report
        .notes
        .iter()
        .filter(|n| n.kind == NoteKind::MotionPath)
        .map(|n| n.detail.clone())
        .collect()
}

fn no_errors(c: &coursecraft_course::Course) {
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

fn close(p: coursecraft_course::Point, x: f32, y: f32) -> bool {
    (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01
}

#[test]
fn custom_curve_path_becomes_a_smooth_curve() {
    let imported = path_on_a_box(
        r#"<customPath g="p1" shapeG="o1" rot="-1" aniDur="PT2S" relativeStart="true" pathType="curve"><loc l="0" t="0" r="300" b="100" /><pts><pt x="0" y="0" /><pt x="0.5" y="1" /><pt x="1" y="0" /></pts></customPath>"#,
    );
    let c = &imported.course;
    let path = &c.scenes[0].slides[0].objects[0].motion_paths[0];
    assert!(path.relative);
    assert_eq!(path.duration_ms, 2000);
    assert_eq!(path.points.len(), 3);
    assert!(close(path.points[0], 0.0, 0.0));
    assert!(close(path.points[1], 150.0, 100.0));
    assert!(close(path.points[2], 300.0, 0.0));
    assert_eq!(path.controls.len(), 2);
    let [c1, c2] = path.controls[0].expect("a curve");
    assert!(close(c1, 25.0, 100.0 / 6.0), "{c1:?}");
    assert!(close(c2, 100.0, 100.0), "{c2:?}");
    assert!(path.controls[1].is_some());
    assert!(path_notes(&imported).is_empty());
    no_errors(c);
}

#[test]
fn custom_free_path_is_a_polyline() {
    let imported = path_on_a_box(
        r#"<customPath g="p1" shapeG="o1" rot="-1" relativeStart="true" pathType="free"><loc l="10" t="10" r="110" b="60" /><pts><pt x="0" y="0" /><pt x="1" y="0" /><pt x="1" y="1" /></pts></customPath>"#,
    );
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert_eq!(path.points.len(), 3);
    assert!(close(path.points[2], 100.0, 50.0));
    assert!(path.controls.is_empty());
    no_errors(&imported.course);
}

#[test]
fn custom_path_with_500_points_keeps_100() {
    let pts: String = (0..500)
        .map(|i| format!(r#"<pt x="{}" y="0" />"#, f64::from(i) / 499.0))
        .collect();
    let imported = path_on_a_box(&format!(
        r#"<customPath g="p1" shapeG="o1" relativeStart="true" pathType="curve"><loc l="0" t="0" r="499" b="10" /><pts>{pts}</pts></customPath>"#
    ));
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert_eq!(path.points.len(), 100);
    assert!(close(path.points[0], 0.0, 0.0));
    assert!(close(path.points[99], 499.0, 0.0));
    assert_eq!(path.controls.len(), 99);
    no_errors(&imported.course);
}

#[test]
fn turn_path_down_leaves_horizontally() {
    let imported = path_on_a_box(
        r#"<turnPath g="p1" shapeG="o1" rot="-1" relativeStart="true" dir="d"><loc l="0" t="0" r="-31" b="47" /></turnPath>"#,
    );
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert_eq!(path.points.len(), 2);
    assert!(close(path.points[0], 0.0, 0.0));
    assert!(close(path.points[1], -31.0, 47.0));
    let [c1, c2] = path.controls[0].expect("a curve");
    assert!(c1.y.abs() < 0.01 && c1.x < 0.0, "{c1:?}");
    assert!((c2.x + 31.0).abs() < 0.01 && c2.y > 0.0, "{c2:?}");
    no_errors(&imported.course);
}

#[test]
fn circle_shape_path_is_four_curves_from_the_top() {
    let imported = path_on_a_box(
        r#"<shapePath g="p1" shapeG="o1" rot="-1" relativeStart="true" shapeType="cir"><loc l="-17.5" t="0" r="17.5" b="35" /></shapePath>"#,
    );
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert_eq!(path.points.len(), 5);
    assert!(close(path.points[0], 0.0, 0.0));
    assert!(close(path.points[1], 17.5, 17.5), "clockwise: right next");
    assert!(close(path.points[2], 0.0, 35.0));
    assert!(close(path.points[4], 0.0, 0.0));
    assert_eq!(path.controls.len(), 4);
    assert!(path.controls.iter().all(Option::is_some));
    no_errors(&imported.course);
}

#[test]
fn arc_path_is_still_reported() {
    let imported = path_on_a_box(
        r#"<arcPath g="p1" shapeG="o1" rot="-1" dir="d"><loc l="0" t="0" r="50" b="50" /></arcPath><shapePath g="p2" shapeG="o1" rot="-1" shapeType="sq"><loc l="0" t="0" r="5" b="5" /></shapePath><turnPath g="p3" shapeG="o1" rot="30" dir="d"><loc l="0" t="0" r="5" b="5" /></turnPath>"#,
    );
    assert!(
        imported.course.scenes[0].slides[0].objects[0]
            .motion_paths
            .is_empty()
    );
    let notes = path_notes(&imported);
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("arcPath")), "{notes:?}");
}

#[test]
fn orient_reverse_auto_reverse_and_relative_start_map() {
    let imported = path_on_a_box(
        r#"<customPath g="p1" shapeG="o1" rot="-1" orientShape="true" reverse="true" autoReverse="true" relativeStart="false" pathType="free"><loc l="50" t="60" r="150" b="160" /><pts><pt x="0" y="0" /><pt x="1" y="1" /></pts></customPath>"#,
    );
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert!(path.orient && path.reverse && path.auto_reverse);
    assert!(!path.relative);
    assert!(close(path.points[0], 100.0, 200.0), "{:?}", path.points);
    assert!(close(path.points[1], 200.0, 300.0));
    no_errors(&imported.course);
}

#[test]
fn line_path_keeps_relative_start_orient_and_auto_reverse() {
    let imported = path_on_a_box(
        r#"<linePath g="p1" shapeG="o1" rot="-1" orientShape="true" autoReverse="true" relativeStart="false"><loc l="0" t="0" r="40" b="-30" /></linePath>"#,
    );
    let path = &imported.course.scenes[0].slides[0].objects[0].motion_paths[0];
    assert!(!path.relative);
    assert!(path.orient && path.auto_reverse && !path.reverse);
    // The first play lands where a relative path did: the object's origin plus the offsets.
    assert!(close(path.points[0], 100.0, 200.0), "{:?}", path.points);
    assert!(close(path.points[1], 140.0, 170.0));
    no_errors(&imported.course);
}

#[test]
fn reversed_absolute_line_path_swaps_its_points_and_a_returning_one_does_not_fold() {
    let shapes = r#"<roundRect g="o1" name="Box"><loc l="100" t="200" r="200" b="260" /><trigLst><trig type="user"><data event="OnStart" action="Move"><other moveG="o1" motionPathG="p1" time="PT0S" /></data><condLst /></trig></trigLst></roundRect><linePath g="p1" shapeG="o1" reverse="true" autoReverse="true" relativeStart="false"><loc l="0" t="0" r="0" b="90" /></linePath>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let obj = &imported.course.scenes[0].slides[0].objects[0];
    assert!(
        obj.entrance.is_none(),
        "a path that comes back stays a path"
    );
    let path = &obj.motion_paths[0];
    assert!(!path.relative && path.auto_reverse && !path.reverse);
    assert!(close(path.points[0], 100.0, 290.0), "{:?}", path.points);
    assert!(close(path.points[1], 100.0, 200.0));
    no_errors(&imported.course);
}

#[test]
fn restart_project_maps_to_restart_course() {
    let restart_slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_B}" name="End"><shapeLst>
  <btn g="again" name="Again"><loc l="0" t="0" r="100" b="40" />
    <trigLst><trig type="user"><data event="OnClick" action="restartProject" actSubType="next" /></trig></trigLst></btn>
</shapeLst></sld>"#
    );
    let hash = md5_hex(PNG_1X1);
    let bytes = zip(&[
        ("story/story.xml", story_xml(&hash, PNG_1X1.len()).into_bytes()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide_a().into_bytes()),
        ("story/slides/slide2.xml", restart_slide.into_bytes()),
        ("story/media/R5abcdefghij.jpg", PNG_1X1.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ]);
    let imported = import_story(&bytes, "T").unwrap();
    let slide = &imported.course.scenes[0].slides[1];
    assert_eq!(slide.triggers.len(), 1, "{:#?}", slide.triggers);
    assert_eq!(slide.triggers[0].action, Action::RestartCourse);
    assert!(
        matches!(&slide.triggers[0].when, Event::Click { object } if object == &slide.objects[0].id)
    );
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("restartProject")),
        "no longer reported"
    );
}

#[test]
fn oval_hotspot_is_a_clear_ellipse_that_takes_clicks() {
    let shapes = r#"<clkAreaOval g="hot" name="Zone"><loc l="0" t="0" r="100" b="60" /><trigLst><trig type="user"><data event="OnClick" action="jumpToSlide" actSubType="next" /><condLst /></trig></trigLst></clkAreaOval>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let slide = &imported.course.scenes[0].slides[0];
    assert_eq!(slide.objects.len(), 1);
    let kind = serde_json::to_value(&slide.objects[0].kind).unwrap();
    assert_eq!(kind["type"], "shape");
    assert_eq!(kind["shape"], "ellipse");
    assert_eq!(kind["fill"], "#00000000");
    assert_eq!(slide.triggers.len(), 1, "the click trigger is kept");
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.kind == NoteKind::Object),
        "no object note"
    );
}

/// A `gradFill` with `stops` as (`pos`, RGB hex), written in the order given.
fn grad_fill(kind: &str, angle: &str, stops: &[(u32, &str)]) -> String {
    let stops: String = stops
        .iter()
        .map(|(pos, hex)| {
            format!(r#"<stop g="s{pos}" pos="{pos}"><clr><srgbClr val="{hex}" /></clr></stop>"#)
        })
        .collect();
    format!(
        r#"<gradFill type="{kind}" style="def" rot="true" angle="{angle}"><centerPt x="0.5" y="0.5" /><stops>{stops}</stops></gradFill>"#
    )
}

/// A rectangle filled with `fill`, with `states` in its `stateLst`.
fn filled_rect(fill: &str, states: &str) -> String {
    format!(
        r#"<rect g="r1" name="Box"><loc l="10" t="10" r="210" b="110" /><bG>{fill}</bG>{states}</rect>"#
    )
}

fn linear(style: Option<&coursecraft_course::FillStyle>) -> (f32, Vec<(f32, String)>) {
    match style {
        Some(coursecraft_course::FillStyle::Linear { angle, stops }) => (
            *angle,
            stops
                .iter()
                .map(|s| (s.position, s.color.0.clone()))
                .collect(),
        ),
        other => panic!("a linear gradient, found {other:?}"),
    }
}

fn no_repairs(imported: &crate::Imported) {
    let repaired: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.kind == NoteKind::Repaired)
        .collect();
    assert!(repaired.is_empty(), "{repaired:?}");
}

fn first_shape(bytes: &[u8]) -> (coursecraft_course::Object, crate::Imported) {
    let imported = import_story(bytes, "T").unwrap();
    let o = imported.course.scenes[0].slides[0].objects[0].clone();
    (o, imported)
}

#[test]
fn gradient_fill_keeps_every_stop_and_angle() {
    let g = grad_fill(
        "lin",
        "0",
        &[(100, "00FF00"), (0, "FF0000"), (50, "FFFF00")],
    );
    let (o, _) = first_shape(&one_slide("", &filled_rect(&g, "")));
    let ObjectKind::Shape {
        fill, fill_style, ..
    } = &o.kind
    else {
        panic!("a shape")
    };
    assert_eq!(fill.0, "#FF0000", "the first stop is the solid fallback");
    let (angle, stops) = linear(fill_style.as_ref());
    assert_eq!(angle, 0.0);
    assert_eq!(
        stops,
        [
            (0.0, "#FF0000".to_string()),
            (0.5, "#FFFF00".to_string()),
            (1.0, "#00FF00".to_string())
        ],
        "sorted by position"
    );
}

#[test]
fn unset_gradient_angle_is_90() {
    for unset in ["3.40282347E+38", "-3.4028235E+38"] {
        let g = grad_fill("lin", unset, &[(0, "FF0000"), (100, "0000FF")]);
        let (o, _) = first_shape(&one_slide("", &filled_rect(&g, "")));
        let ObjectKind::Shape { fill_style, .. } = &o.kind else {
            panic!("a shape")
        };
        assert_eq!(linear(fill_style.as_ref()).0, 90.0, "{unset}");
    }
}

#[test]
fn twelve_stops_are_thinned_to_ten() {
    let stops: Vec<(u32, String)> = (0..12u32)
        .map(|i| (i * 100 / 11, format!("{:02X}0000", i * 20)))
        .collect();
    let refs: Vec<(u32, &str)> = stops.iter().map(|(p, h)| (*p, h.as_str())).collect();
    let g = grad_fill("lin", "45", &refs);
    let (o, imported) = first_shape(&one_slide("", &filled_rect(&g, "")));
    let ObjectKind::Shape { fill_style, .. } = &o.kind else {
        panic!("a shape")
    };
    let (angle, kept) = linear(fill_style.as_ref());
    assert_eq!(angle, 45.0);
    assert_eq!(kept.len(), coursecraft_course::MAX_GRADIENT_STOPS);
    assert_eq!(kept.first().unwrap(), &(0.0, "#000000".to_string()));
    assert_eq!(kept.last().unwrap(), &(1.0, "#DC0000".to_string()));
    assert!(kept.windows(2).all(|w| w[0].0 < w[1].0), "{kept:?}");
    no_repairs(&imported);
}

#[test]
fn radial_type_is_linear_with_a_note() {
    let g = grad_fill("rad", "90", &[(0, "FF0000"), (100, "0000FF")]);
    let (o, imported) = first_shape(&one_slide("", &filled_rect(&g, "")));
    let ObjectKind::Shape { fill_style, .. } = &o.kind else {
        panic!("a shape")
    };
    assert_eq!(linear(fill_style.as_ref()).0, 90.0);
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("gradient") && n.detail.contains("rad")),
        "{:?}",
        imported.report.notes
    );
}

#[test]
fn hover_state_gradient_becomes_state_fill_style() {
    let solid = r#"<solidFill><clr><srgbClr val="112233" /></clr></solidFill>"#;
    let g = grad_fill("lin", "90", &[(0, "FF0000"), (100, "0000FF")]);
    let states = format!(
        r#"<stateLst><state name="Normal" /><state name="Hover"><shapeLst><rect><bG>{g}</bG></rect></shapeLst></state></stateLst>"#
    );
    let (o, _) = first_shape(&one_slide("", &filled_rect(solid, &states)));
    let hover = o.states.iter().find(|s| s.name == "hover").expect("hover");
    let (angle, stops) = linear(hover.fill_style.as_ref());
    assert_eq!(angle, 90.0);
    assert_eq!(stops.len(), 2);
    assert_eq!(hover.fill.as_ref().unwrap().0, "#FF0000");

    // And back: a solid hover over a gradient base drops the gradient.
    let states = format!(
        r#"<stateLst><state name="Hover"><shapeLst><rect><bG>{solid}</bG></rect></shapeLst></state></stateLst>"#
    );
    let (o, _) = first_shape(&one_slide("", &filled_rect(&g, &states)));
    let hover = o.states.iter().find(|s| s.name == "hover").expect("hover");
    assert!(hover.clear_fill_style && hover.fill_style.is_none());
    assert_eq!(hover.fill.as_ref().unwrap().0, "#112233");
}

#[test]
fn slide_gradient_background_becomes_background_fill() {
    let g = grad_fill("lin", "90", &[(0, "102030"), (100, "405060")]);
    let imported = import_story(&one_slide(&format!("<bg>{g}</bg>"), ""), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    assert_eq!(s.background.as_ref().unwrap().0, "#102030", "first stop");
    let (angle, stops) = linear(s.background_fill.as_ref());
    assert_eq!(angle, 90.0);
    assert_eq!(stops.len(), 2);
    assert!(s.objects.is_empty(), "no background rectangle");
    no_repairs(&imported);
}

#[test]
fn master_gradient_background_reaches_its_slides() {
    let g = grad_fill("lin", "180", &[(0, "AA0000"), (100, "00AA00")]);
    let master_shape = r#"<rect g="m-r" name="Bar"><loc l="0" t="0" r="100" b="10" /></rect>"#;
    let c = import_story(
        &themed_package_master("", "", &g, [master_shape, "", ""]),
        "T",
    )
    .unwrap()
    .course;
    let s = &c.scenes[0].slides[0];
    assert_eq!(s.background.as_ref().unwrap().0, "#AA0000");
    assert_eq!(linear(s.background_fill.as_ref()).0, 180.0);
    let master = c.masters.first().expect("a master for the bar");
    assert_eq!(linear(master.background_fill.as_ref()).0, 180.0);

    // The slide's own colour wins over its master's gradient.
    let own = r#"<solidFill><clr><srgbClr val="445566" /></clr></solidFill>"#;
    let c = import_story(&themed_package_master(own, "", &g, ["", "", ""]), "T")
        .unwrap()
        .course;
    let s = &c.scenes[0].slides[0];
    assert_eq!(s.background.as_ref().unwrap().0, "#445566");
    assert!(s.background_fill.is_none());
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![0u8; (w * h * 4) as usize];
    coursecraft_media::encode_png_rgba(w, h, &pixels).unwrap()
}

/// A picture of the library asset with a `crop` of `scale` and `rect` (l, t, r, b).
fn cropped_pic(scale: (&str, &str), rect: (f32, f32, f32, f32)) -> String {
    let (l, t, r, b) = rect;
    format!(
        r#"<pic g="p1" name="Picture" assetG="{ASSET}"><loc l="0" t="0" r="300" b="200" /><crop scaleX="{}" scaleY="{}"><rect l="{l}" t="{t}" r="{r}" b="{b}" /></crop></pic>"#,
        scale.0, scale.1
    )
}

fn crop_of(media: &[u8], pic: &str) -> (Option<coursecraft_course::CropRect>, bool, bool) {
    let (o, _) = first_shape(&one_slide_media(media, "", pic, &[]));
    let ObjectKind::Image { crop, .. } = &o.kind else {
        panic!("an image")
    };
    (*crop, o.flip_h, o.flip_v)
}

#[test]
fn crop_inside_the_picture_becomes_crop() {
    let pic = cropped_pic(("0.5", "0.5"), (100.0, 50.0, 600.0, 450.0));
    let (crop, h, v) = crop_of(&png(1000, 800), &pic);
    let c = crop.expect("a crop");
    assert!((c.x - 0.1).abs() < 1e-4, "{c:?}");
    assert!((c.y - 0.0625).abs() < 1e-4, "{c:?}");
    assert!((c.w - 0.5).abs() < 1e-4, "{c:?}");
    assert!((c.h - 0.5).abs() < 1e-4, "{c:?}");
    assert!(!h && !v);
}

#[test]
fn crop_that_does_not_fit_means_already_cropped() {
    let pic = cropped_pic(("0.5", "0.5"), (0.0, 0.0, 721.3, 999.2));
    assert_eq!(crop_of(&png(400, 300), &pic).0, None);
}

#[test]
fn crop_of_the_whole_picture_is_no_crop() {
    let pic = cropped_pic(("0.5", "0.5"), (0.0, 0.0, 400.9, 299.4));
    assert_eq!(crop_of(&png(400, 300), &pic).0, None);
    // Non-finite or negative rects are ignored too.
    let pic = cropped_pic(("0.5", "0.5"), (-5.0, 0.0, 100.0, 100.0));
    assert_eq!(crop_of(&png(400, 300), &pic).0, None);
}

#[test]
fn negative_scale_mirrors() {
    let pic = cropped_pic(("-0.5", "0.5"), (0.0, 0.0, 400.0, 300.0));
    let (crop, h, v) = crop_of(&png(400, 300), &pic);
    assert_eq!(crop, None);
    assert!(h && !v);
    let pic = cropped_pic(("0.5", "-0.5"), (0.0, 0.0, 400.0, 300.0));
    let (_, h, v) = crop_of(&png(400, 300), &pic);
    assert!(!h && v);
}

const CAPTIONS: &str = "66666666-0000-0000-0000-000000000001";

/// A slide with one sound, text-to-speech voice or video whose caption entry is a
/// `Vtt` or `Srt`-bodied file.
fn captions_story(shapes: &str, caption_bytes: &[u8]) -> Vec<u8> {
    let library = format!(
        r#"<media g="{CAPTIONS}" type="Vtt" bytes="{}"><md5Checksum><stream>{}</stream></md5Checksum></media>"#,
        caption_bytes.len(),
        md5_hex(caption_bytes)
    );
    one_slide_library(
        PNG_1X1,
        &library,
        "",
        shapes,
        &[("story/media/R6captions.vtt", caption_bytes.to_vec())],
    )
}

fn caption_of(imported: &crate::Imported, name: &str) -> serde_json::Value {
    let c = serde_json::to_value(&imported.course).unwrap();
    let objects = c["scenes"][0]["slides"][0]["objects"]
        .as_array()
        .unwrap()
        .clone();
    let o = objects
        .iter()
        .find(|o| o["name"] == name)
        .unwrap_or_else(|| panic!("{name}: {objects:?}"));
    o["kind"]["captions"].clone()
}

#[test]
fn sound_captions_link_to_their_vtt() {
    let vtt = b"\xef\xbb\xbfWEBVTT\r\n\r\n00:00:00.000 --> 00:00:01.000\r\nHi\r\n";
    let shapes = format!(
        r#"<sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><sndProps volume="100" advMode="auto" ccG="{CAPTIONS}" /></sound>"#
    );
    let imported = import_story(&captions_story(&shapes, vtt), "T").unwrap();
    let captions = caption_of(&imported, "Music");
    let name = captions.as_str().expect("captions linked");
    assert!(name.ends_with(".vtt"), "{name}");
    assert!(imported.media.iter().any(|(p, b)| p == name && b == vtt));
}

#[test]
fn tts_captions_link_through_dacc() {
    let vtt = b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHi\n";
    let shapes = format!(
        r#"<tts g="voice" name="Voice" assetG="{ASSET}"><loc l="-40" t="0" r="-10" b="30" /><sndProps volume="100" advMode="user" /><ttsPrps st="TextToSpeech" daccG="{CAPTIONS}" /></tts>"#
    );
    let imported = import_story(&captions_story(&shapes, vtt), "T").unwrap();
    assert!(
        caption_of(&imported, "Voice")
            .as_str()
            .is_some_and(|n| n.ends_with(".vtt"))
    );
}

#[test]
fn an_srt_library_entry_is_converted_to_vtt() {
    let srt = b"1\r\n00:00:00,000 --> 00:00:01,000\r\nHi\r\n";
    let shapes = format!(
        r#"<sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><sndProps volume="100" advMode="auto" ccG="{CAPTIONS}" /></sound>"#
    );
    let imported = import_story(&captions_story(&shapes, srt), "T").unwrap();
    let captions = caption_of(&imported, "Music");
    let name = captions.as_str().expect("captions linked");
    let (_, bytes) = imported.media.iter().find(|(p, _)| p == name).unwrap();
    assert!(bytes.starts_with(b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHi"));
}

#[test]
fn missing_captions_entry_is_noted_once() {
    let shapes = format!(
        r#"<sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><sndProps volume="100" advMode="auto" ccG="77777777-0000-0000-0000-000000000009" /><ttsPrps daccG="77777777-0000-0000-0000-000000000009" /></sound>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    assert!(caption_of(&imported, "Music").is_null());
    let notes: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("captions"))
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
}

#[test]
fn a_captions_link_to_a_picture_is_noted_and_copies_nothing() {
    let shapes = format!(
        r#"<sound g="music" name="Music" assetG="{ASSET}"><loc l="-40" t="40" r="-10" b="70" /><sndProps volume="100" advMode="auto" ccG="{ASSET}" /></sound>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    assert!(caption_of(&imported, "Music").is_null());
    // Only the sound's own file (the same part, reused as its audio); no second copy.
    assert_eq!(imported.media.len(), 1);
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("not a caption file"))
    );
}

#[test]
fn story_report_lists_the_fonts_section() {
    let mut report = crate::ImportReport {
        slides: 1,
        scenes: 1,
        ..crate::ImportReport::default()
    };
    let plain = report.summary_text();
    report.fonts = Some(coursecraft_open_fonts::FontsAdded::default());
    assert_eq!(
        report.summary_text(),
        plain,
        "an empty fonts result adds nothing"
    );
    report.fonts = Some(coursecraft_open_fonts::FontsAdded {
        stand_ins: vec![coursecraft_open_fonts::StandIn {
            family: "Calibri".into(),
            open_family: "Carlito",
        }],
        without: vec!["Brush Script MT".into()],
        ..coursecraft_open_fonts::FontsAdded::default()
    });
    assert_eq!(
        report.summary_text(),
        format!(
            "{plain}\nFonts: Calibri stands in as Carlito (open-licence fonts, added under the \
             names the file uses).\nNo open font stands in for: Brush Script MT (shown as Inter)."
        )
    );
}

#[test]
fn same_side_rounded_corners_import_as_round_same_side() {
    use coursecraft_course::ShapeKind;
    // `r` rounds the top pair and `l` the bottom: `r="0.5" l="0"` is an arch.
    let shapes = r#"
  <roundSameSideCorner g="a1" name="Arch"><loc l="100" t="100" r="300" b="400" />
    <bG><solidFill><clr><srgbClr val="007A86" /></clr></solidFill></bG>
    <prstGeom><roundSameSideCorner vertexSet="true" l="0" r="0.5" /></prstGeom></roundSameSideCorner>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let arch = &imported.course.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape { shape, adjust, .. } = &arch.kind else {
        panic!("a shape")
    };
    assert_eq!(*shape, ShapeKind::RoundSameSide);
    assert_eq!(adjust, &[0.5]);
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("roundSameSideCorner")),
        "no longer reported as not imported"
    );
}

#[test]
fn a_member_left_behind_by_a_group_resize_draws_at_its_state_copy_size() {
    // The group (and the card's state copies) were scaled to 75%; the card's own
    // `loc` and text margins still give the old size. The player draws the copy.
    let card = |g: &str, x: f32, own_r: f32, own_b: f32| {
        format!(
            r#"<roundRect g="{g}" name="Card {g}" parentG="grp" zOrder="0"><loc l="{x}" t="100" r="{own_r}" b="{own_b}" />
    <bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG>
    <text>{text}</text><textMargin l="15" t="230" r="15" b="10" /><bounds l="15" t="230" r="{br}" b="{bb}" /><margins l="0" t="0" r="0" b="0" />
    <stateLst><state name="Normal"><shapeLst><roundRect g="{g}n"><loc l="0" t="0" r="280.8" b="270" />
      <bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG>
      <text>{text}</text><textMargin l="11" t="172" r="11" b="7" /><bounds l="11" t="172" r="269.8" b="263" /><margins l="0" t="0" r="0" b="0" /></roundRect></shapeLst></state></stateLst></roundRect>"#,
            text = doc("Words", 12),
            br = own_r - x - 15.0,
            bb = own_b - 100.0 - 10.0,
        )
    };
    let shapes = format!(
        r#"{stale}{fresh}
  <group g="grp" name="Cards" zOrder="0"><loc l="40" t="100" r="320.8" b="370" /></group>
  {outside}"#,
        stale = card("c1", 40.0, 414.4, 460.0),
        // Agrees with its group: keeps its own size.
        fresh = card("c2", 40.0, 320.8, 370.0),
        // Not in a group: keeps its own size whatever its copy says.
        outside = card("c3", 400.0, 774.4, 460.0).replace(r#" parentG="grp""#, ""),
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let by_name = |n: &str| s.objects.iter().find(|o| o.name == n).unwrap();
    let size = |o: &coursecraft_course::Object| {
        (
            (o.frame.w * 10.0).round() / 10.0,
            (o.frame.h * 10.0).round() / 10.0,
        )
    };
    let stale = by_name("Card c1");
    assert_eq!(size(stale), (280.8, 270.0));
    let ObjectKind::Shape { text: Some(t), .. } = &stale.kind else {
        panic!("a shape with text")
    };
    let insets = t.style.insets.expect("text margins");
    assert_eq!((insets.left, insets.top, insets.bottom), (11.0, 172.0, 7.0));
    let fresh = by_name("Card c2");
    assert_eq!(size(fresh), (280.8, 270.0));
    let outside = by_name("Card c3");
    assert_eq!(size(outside), (374.4, 360.0));
}

#[test]
fn a_by_paragraph_entrance_keeps_each_paragraphs_start() {
    let c = import_story(&styled_package(), "T").unwrap().course;
    let paras = c.scenes[0].slides[0]
        .objects
        .iter()
        .find(|o| o.name == "Paras")
        .unwrap();
    assert_eq!(paras.timing.start_ms, 1500, "the first paragraph's start");
    let entrance = paras.entrance.as_ref().unwrap();
    assert_eq!(entrance.sequence, coursecraft_course::Sequence::ByParagraph);
    assert_eq!(
        entrance.paragraph_starts_ms.as_deref(),
        Some([0, 1000].as_slice()),
        "in reading order, from the object's start"
    );
}

/// A one-slide package whose slide names no layout, with one master and layout
/// that a feedback layer can name by the layout's `internalG`.
fn feedback_layout_package(master: &str, layout: &str, slide: &str) -> Vec<u8> {
    let rels = |body: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        )
        .into_bytes()
    };
    zip(&[
        (
            "_rels/.rels",
            rels(r#"<Relationship Type="main" Target="/story/story.xml" Id="R1" />"#),
        ),
        (
            "story/story.xml",
            br#"<story id="p"><sceneLst><scene g="s1" name="S"><sldIdLst><sldId>Rs</sldId></sldIdLst></scene></sceneLst></story>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            rels(
                r#"<Relationship Type="slide" Target="/story/slides/slide.xml" Id="Rs" /><Relationship Type="theme" Target="/story/theme/theme.xml" Id="Rt" />"#,
            ),
        ),
        ("story/theme/theme.xml", b"<theme />".to_vec()),
        (
            "story/theme/_rels/theme.xml.rels",
            rels(r#"<Relationship Type="slideMaster" Target="/story/slideMasters/slideMaster.xml" Id="Rm" />"#),
        ),
        ("story/slideMasters/slideMaster.xml", master.as_bytes().to_vec()),
        (
            "story/slideMasters/_rels/slideMaster.xml.rels",
            rels(r#"<Relationship Type="slideLayout" Target="/story/slideLayouts/slideLayout.xml" Id="Rl" />"#),
        ),
        ("story/slideLayouts/slideLayout.xml", layout.as_bytes().to_vec()),
        ("story/slides/slide.xml", slide.as_bytes().to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ])
}

#[test]
fn a_pick_one_with_feedback_by_choice_shows_each_choices_layer_on_its_feedback_master() {
    use coursecraft_course::{LineJoin, QuestionKind};
    let master = r#"<master g="m1" name="Feedback" role="Feedback"><bg><solidFill><clr><srgbClr val="FFFFFF" /><alpha val="71000" /></clr></solidFill></bg><shapeLst><rect g="box" name="Box"><loc l="100" t="80" r="600" b="320" /><bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG></rect></shapeLst></master>"#;
    let layout = r#"<layout g="66666666-0000-0000-0000-000000000001" internalG="66666666-0000-0000-0000-000000000002" name="Correct Feedback"><shapeLst><freeForm g="tick" name="Tick"><loc l="340" t="110" r="380" b="140" /><bG><noFill /><solidLine><clr><srgbClr val="FFFFFF" /></clr></solidLine><lineStyle w="5" join="rnd" /></bG><pts><pt x="0" y="0.5" /><pt x="0.3" y="1" /><pt x="1" y="0" /></pts></freeForm></shapeLst></layout>"#;
    let choice = |g: &str, left: u32| {
        format!(
            r#"<rect g="{g}" name="Choice {g}"><loc l="{left}" t="100" r="{}" b="200" /><bG><solidFill><clr><srgbClr val="D31145" /></clr></solidFill></bG><plain>Choice {g}</plain><stateLst><state name="Selected"><shapeLst><rect><loc l="0" t="0" r="100" b="100" /><bG><solidFill><clr><srgbClr val="333D47" /></clr></solidFill></bG></rect></shapeLst></state></stateLst></rect>"#,
            left + 100
        )
    };
    let slide = format!(
        r#"<sld g="{SLIDE_A}" name="Test"><shapeLst><freePickOneIntr g="q"><loc l="0" t="0" r="10" b="10" /><intrProps feedbk="choice" attempts="unlimited" corPts="1" /><choices><intrFreeChoice shpG="c1"><scoringData correct="false" feedBkG="fbA" /></intrFreeChoice><intrFreeChoice shpG="c2"><scoringData correct="true" feedBkG="fbB" /></intrFreeChoice></choices></freePickOneIntr>{}{}</shapeLst><sldLayerLst><feedBackLayer g="fbA" layoutG="66666666-0000-0000-0000-000000000002" defaultName="Incorrect"><shapeLst><btn g="b1" name="Button" style="def"><loc l="0" t="0" r="185" b="30" /><plain>PLEASE TRY AGAIN!</plain></btn></shapeLst></feedBackLayer><feedBackLayer g="fbB" defaultName="Correct"><shapeLst /></feedBackLayer></sldLayerLst></sld>"#,
        choice("c1", 30),
        choice("c2", 200)
    );
    let imported = import_story(&feedback_layout_package(master, layout, &slide), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let q = s.question.as_ref().expect("a question");
    assert_eq!(q.kind, QuestionKind::Freeform);
    let by_name = |n: &str| s.objects.iter().find(|o| o.name == n).expect(n);
    let feedback: Vec<(&str, &str)> = q
        .object_feedback
        .iter()
        .map(|f| (f.object.as_str(), f.layer.as_str()))
        .collect();
    assert_eq!(
        feedback,
        vec![
            (by_name("Choice c1").id.as_str(), s.layers[0].id.as_str()),
            (by_name("Choice c2").id.as_str(), s.layers[1].id.as_str()),
        ]
    );

    // The layer on the feedback layout: the master's wash and box, the layout's
    // tick, then its own button at the published 11 pt.
    let names: Vec<&str> = s.layers[0]
        .objects
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Layer background", "Box", "Tick", "Button"]);
    let ObjectKind::Shape { fill, .. } = &s.layers[0].objects[0].kind else {
        panic!("the wash is a rectangle")
    };
    assert_eq!(fill.0, "#FFFFFFB5");
    let ObjectKind::Path { path: tick } = &s.layers[0].objects[2].kind else {
        panic!("the tick is a path")
    };
    assert_eq!(tick.points.len(), 3);
    assert!(!tick.closed);
    assert!((tick.outline.width - 5.0).abs() < 1e-6);
    assert_eq!(tick.outline.join, LineJoin::Round);
    let ObjectKind::Shape {
        text: Some(label), ..
    } = &s.layers[0].objects[3].kind
    else {
        panic!("the button carries its label")
    };
    assert!(
        (label.style.size - 14.7).abs() < 0.05,
        "{}",
        label.style.size
    );
    // A layer without a layout of its own draws only its own objects.
    assert!(s.layers[1].objects.is_empty());
    assert!(
        !format!("{:?}", imported.report.notes).contains("freeform shape"),
        "a straight-segment freeform is imported"
    );
}

#[test]
fn a_state_copy_of_a_stale_size_keeps_the_objects_text_area() {
    // The object's own `bounds` are left from an earlier 150 x 150 size; its
    // Normal copy (the current size) gives the real text area, and the Selected
    // copy (stale size) must not shrink the text to the old bounds.
    let doc = |size: u32| {
        esc(&format!(
            r#"<Document><Content><Block><Span Text="The BU Business Continuity Coordinator."><Style FontSize="{size}" /></Span></Block></Content></Document>"#
        ))
    };
    let shapes = format!(
        r#"<rect g="r1" name="Choice"><loc l="30" t="131" r="190" b="307" /><textMargin l="-1" t="-1" r="-1" b="-1" /><bounds l="10" t="5" r="140" b="145" /><margins l="0" t="0" r="0" b="0" /><text>{n}</text><stateLst><state name="Normal"><shapeLst><rect><loc l="0" t="0" r="160" b="176" /><textMargin l="4" t="-1" r="4" b="-1" /><bounds l="4" t="5" r="156" b="171" /><margins l="0" t="0" r="0" b="0" /><text>{n}</text></rect></shapeLst></state><state name="Selected"><shapeLst><rect><loc l="0" t="0" r="159" b="159" /><textMargin l="-1" t="-1" r="-1" b="-1" /><bounds l="4" t="5" r="156" b="171" /><margins l="0" t="0" r="0" b="0" /><bG><solidFill><clr><srgbClr val="333D47" /></clr></solidFill></bG><text>{s}</text></rect></shapeLst></state></stateLst></rect>"#,
        n = doc(11),
        s = doc(12)
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let o = &imported.course.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape {
        text: Some(base), ..
    } = &o.kind
    else {
        panic!("a shape with text")
    };
    let base_insets = base.style.insets;
    let selected = o
        .states
        .iter()
        .find(|st| st.name == "selected")
        .expect("selected");
    let style = selected.text_style.as_ref().expect("its own text look");
    assert_eq!(
        style.insets, base_insets,
        "the text area stays the object's"
    );
}

#[test]
fn a_layer_on_a_feedback_masters_blank_layout_draws_neither_the_master_nor_its_wash() {
    // The Blank layout of a feedback master sets `showMasterSp="true"` and a
    // `noFill` background: the published layer (a music track) shows nothing of
    // the master's box or its white wash.
    let master = r#"<master g="m1" name="Feedback" role="Feedback"><bg><solidFill><clr><srgbClr val="FFFFFF" /><alpha val="71000" /></clr></solidFill></bg><shapeLst><rect g="box" name="Box"><loc l="100" t="80" r="600" b="320" /><bG><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bG></rect></shapeLst></master>"#;
    let layout = r#"<layout g="66666666-0000-0000-0000-000000000001" internalG="66666666-0000-0000-0000-000000000002" name="Blank" role="Blank" showMasterSp="true"><bg><noFill /></bg><shapeLst /></layout>"#;
    let slide = format!(
        r#"<sld g="{SLIDE_A}" name="Test"><shapeLst><rect g="r1" name="Base"><loc l="0" t="0" r="100" b="100" /></rect></shapeLst><sldLayerLst><sldLayer g="mus" name="music" layoutG="66666666-0000-0000-0000-000000000002"><shapeLst><rect g="r2" name="Own"><loc l="0" t="0" r="10" b="10" /></rect></shapeLst></sldLayer></sldLayerLst></sld>"#
    );
    let imported = import_story(&feedback_layout_package(master, layout, &slide), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let names: Vec<&str> = s.layers[0]
        .objects
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Own"]);
}

#[test]
fn a_layer_hides_the_others_unless_its_stop_flag_is_off() {
    let head = r#"</shapeLst><sldLayerLst><sldLayer g="la" name="A" stop="true"><shapeLst /></sldLayer><sldLayer g="lb" name="B" stop="false"><shapeLst /></sldLayer><sldLayer g="lc" name="C"><shapeLst /></sldLayer></sldLayerLst><shapeLst>"#;
    let imported = import_story(&one_slide("", head), "T").unwrap();
    let hides: Vec<bool> = imported.course.scenes[0].slides[0]
        .layers
        .iter()
        .map(|l| l.hide_other_layers)
        .collect();
    assert_eq!(hides, [true, false, true]);
}

/// A line path's `loc` holds its two ends measured from the object's place: one that
/// ends at zero brings the object home, forwards or reversed.
#[test]
fn a_line_path_runs_between_the_ends_its_loc_names() {
    let ends = |attrs: &str, loc: &str| {
        let shapes = format!(
            r#"<rect g="o1" name="Card"><loc l="100" t="500" r="200" b="540" /><trigLst><trig type="user"><data event="OnClick" action="Move"><other moveG="p1" /></data></trig></trigLst></rect><linePath g="p1" shapeG="o1" aniDur="PT0.1S" relativeStart="false" {attrs}><loc {loc} /></linePath>"#
        );
        let imported = import_story(&one_slide("", &shapes), "T").unwrap();
        let object = &imported.course.scenes[0].slides[0].objects[0];
        let points = &object.motion_paths[0].points;
        [(points[0].x, points[0].y), (points[1].x, points[1].y)]
    };
    let home = (100.0, 500.0);
    assert_eq!(
        ends("", r#"l="0" t="-135" r="0" b="0""#),
        [(100.0, 365.0), home]
    );
    assert_eq!(
        ends("", r#"l="0" t="0" r="40" b="-30""#),
        [home, (140.0, 470.0)]
    );
    assert_eq!(
        ends(r#"reverse="true""#, r#"l="0" t="-135" r="0" b="0""#),
        [home, (100.0, 365.0)]
    );
}

/// A feedback title takes its master placeholder's place until the author moves or
/// resizes it (`@state` bits `0x100` and `0x200`); its paragraphs end like a text
/// box's, with no empty line between them.
#[test]
fn a_moved_feedback_title_keeps_its_own_place() {
    let master = r#"<master g="m1" name="Feedback" role="Feedback"><bg><noFill /></bg><shapeLst><ph g="mt" name="Title"><loc l="160" t="226" r="560" b="264" /><ph g="x" type="title" /></ph></shapeLst></master>"#;
    let layout = r#"<layout g="66666666-0000-0000-0000-000000000001" internalG="66666666-0000-0000-0000-000000000002" name="Correct Feedback"><shapeLst /></layout>"#;
    let text = r#"<Document><Content><Block><Style LineSpacing="18" /><Span Text="Well &#xA;"><Style FontSize="12" /></Span></Block><Block><Style LineSpacing="18" /><Span Text="done"><Style FontSize="12" /></Span></Block></Content></Document>"#
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let title = |state: u32| {
        let slide = format!(
            r#"<sld g="{SLIDE_A}" name="Test"><shapeLst /><sldLayerLst><feedBackLayer g="fb" name="Right" layoutG="66666666-0000-0000-0000-000000000002"><shapeLst><feedbackTextBox g="ft" name="Title" state="{state}"><loc l="1000" t="140" r="1280" b="240" /><text>{text}</text><ph g="mt" type="title" /></feedbackTextBox></shapeLst></feedBackLayer></sldLayerLst></sld>"#
        );
        let imported = import_story(&feedback_layout_package(master, layout, &slide), "T").unwrap();
        imported.course.scenes[0].slides[0].layers[0].objects[0].clone()
    };
    assert_eq!(title(0x18007).frame.x, 160.0);
    for state in [0x18107, 0x18207, 0x1A307] {
        let moved = title(state);
        assert_eq!((moved.frame.x, moved.frame.w), (1000.0, 280.0));
        let ObjectKind::Text { text, .. } = &moved.kind else {
            panic!("a text, got {:?}", moved.kind)
        };
        assert_eq!(text, "Well \ndone");
    }
}

#[test]
fn an_oval_callout_is_a_bubble_path_whose_frame_holds_its_pointer() {
    let shapes = r#"<origOvalCallout g="c1" name="Bubble"><loc l="100" t="100" r="200" b="150" /><bG><noFill /><solidLine><clr><srgbClr val="D31145" /></clr></solidLine><lineStyle w="2" /></bG><prstGeom><legacyOvalCallout vertexSet="false" showV="true"><v x="0.8" y="1.5" /></legacyOvalCallout></prstGeom><plain></plain></origOvalCallout>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let o = &imported.course.scenes[0].slides[0].objects[0];
    let ObjectKind::Path { path } = &o.kind else {
        panic!("a bubble path, got {:?}", o.kind)
    };
    assert!(path.closed);
    assert!((path.outline.width - 2.0).abs() < 1e-6);
    // The pointer at (0.8, 1.5) of the loc stretches the frame down by 25 px.
    assert!((o.frame.x - 100.0).abs() < 0.01 && (o.frame.y - 100.0).abs() < 0.01);
    assert!((o.frame.w - 100.0).abs() < 0.01 && (o.frame.h - 75.0).abs() < 0.01);
    let tip = path.points.last().expect("points");
    assert!((tip.x - 0.8).abs() < 1e-3 && (tip.y - 1.0).abs() < 1e-3);
    assert!(
        !format!("{:?}", imported.report.notes).contains("Callout"),
        "{:?}",
        imported.report.notes
    );
}

#[test]
fn an_oval_callout_turned_keeps_turning_about_its_loc_centre() {
    let shapes = r#"<origOvalCallout g="c1" name="Bubble" rot="90"><loc l="100" t="100" r="200" b="150" /><bG><noFill /></bG><prstGeom><legacyOvalCallout><v x="0.5" y="1.5" /></legacyOvalCallout></prstGeom><plain></plain></origOvalCallout>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let o = &imported.course.scenes[0].slides[0].objects[0];
    // The frame's centre sits 12.5 px below the loc's centre before the turn;
    // turned 90° clockwise that offset points left.
    let (cx, cy) = (o.frame.x + o.frame.w / 2.0, o.frame.y + o.frame.h / 2.0);
    assert!(
        (cx - 137.5).abs() < 0.02 && (cy - 125.0).abs() < 0.02,
        "{cx} {cy}"
    );
}

#[test]
fn a_fade_with_a_direction_enters_as_a_fly_in_from_that_side() {
    let shapes = r#"<textBox g="t1" name="Slides in"><loc l="0" t="0" r="100" b="30" /><animEffect><entr><fade dur="PT0.5S" lvl="none" easingDir="none" easingType="lin" dir="r" /></entr></animEffect><plain>Hi</plain></textBox><textBox g="t2" name="Fades"><loc l="0" t="40" r="100" b="70" /><animEffect><entr><fade dur="PT0.5S" lvl="none" easingDir="none" easingType="lin" dir="none" /></entr></animEffect><plain>Hi</plain></textBox>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let entrance = |n: &str| {
        let o = s.objects.iter().find(|o| o.name == n).expect(n);
        serde_json::to_value(o.entrance.as_ref().expect("entrance")).unwrap()
    };
    let fly = entrance("Slides in");
    assert_eq!(fly["effect"]["type"], "fly_in");
    assert_eq!(fly["effect"]["from"], "right");
    assert_eq!(fly["easing"], "ease_out");
    assert_eq!(entrance("Fades")["effect"]["type"], "fade");
}

#[test]
fn a_mirrored_and_turned_shape_turns_the_other_way_and_a_line_only_shape_is_unfilled() {
    // `loc` with its top and bottom swapped mirrors the arrow in its own axes,
    // then `rot` turns it: a right arrow turned 270° points up. The model turns
    // first and mirrors on screen, so one mirror needs the opposite turn.
    let shapes = r#"<stripedRightArrow g="a1" name="Up" rot="270"><loc l="100" t="300" r="200" b="100" /><bG><solidLine><clr><srgbClr val="D22049" /></clr></solidLine><lineStyle w="1.5" /></bG><prstGeom><stripedRightArrow /></prstGeom><plain></plain></stripedRightArrow><rect g="r1" name="Filled" rot="30"><loc l="10" t="10" r="50" b="50" /></rect>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let up = s.objects.iter().find(|o| o.name == "Up").expect("arrow");
    assert!(up.flip_v && !up.flip_h);
    assert!((up.rotation - 90.0).abs() < 1e-3, "{}", up.rotation);
    let ObjectKind::Shape { fill, .. } = &up.kind else {
        panic!("a shape")
    };
    assert_eq!(
        fill.0, "#00000000",
        "a line and no fill draws as an outline"
    );
    let plain = s.objects.iter().find(|o| o.name == "Filled").expect("rect");
    assert!((plain.rotation - 30.0).abs() < 1e-3);
    let ObjectKind::Shape { fill, .. } = &plain.kind else {
        panic!("a shape")
    };
    assert_ne!(fill.0, "#00000000", "no bG keeps the default fill");
}

#[test]
fn a_shape_that_only_turns_its_line_off_and_sets_no_fill_is_unfilled() {
    // A rectangle holding text, `bG` with `<noLine />` and no fill element: the
    // published player draws no box.
    let shapes = r#"<rect g="r1" name="Holder"><loc l="10" t="10" r="300" b="200" /><bG><noLine /></bG><plain>Text</plain></rect>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let rect = s.objects.iter().find(|o| o.name == "Holder").expect("rect");
    let ObjectKind::Shape { fill, .. } = &rect.kind else {
        panic!("a shape")
    };
    assert_eq!(fill.0, "#00000000");
}

#[test]
fn a_title_sets_no_fill_takes_its_layout_placeholders_box() {
    // The layout's title placeholder fills its box with the theme default
    // (`<clr />`); the slide's title sets no fill of its own and keeps the box.
    let layout = r#"<ph g="pht"><bG><solidFill><clr /></solidFill></bG><loc l="0" t="0" r="100" b="20" /><ph type="title" /></ph>"#;
    let slide = r#"<textBox g="title" name="Title"><bG><lineStyle w="0" /></bG><loc l="64" t="43" r="183" b="92" /><text>Contents</text><ph g="pht" type="title" /><plain>Contents</plain></textBox>"#;
    let c = import_story(&themed_package_with("", "", ["", layout, slide]), "T")
        .unwrap()
        .course;
    let title = &c.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape { fill, text, .. } = &title.kind else {
        panic!("a boxed text: {:?}", title.kind)
    };
    assert_eq!(fill.0, "#4F81BD", "the theme accent");
    assert_eq!(text.as_ref().map(|t| t.text.as_str()), Some("Contents"));
}

#[test]
fn text_without_a_justification_takes_its_layout_placeholders_alignment() {
    // The layout's body placeholder centres its sample text; the slide's text
    // sets no justification and no text style, so it centres too. Text with a
    // justification of its own keeps it.
    let layout = format!(
        r#"<ph g="phb"><loc l="0" t="0" r="500" b="100" /><text>{}</text><ph type="body" /></ph>"#,
        doc("Sample", 20)
    );
    let own = |j: &str| {
        esc(&format!(
            r#"<Document><Content><Block><Style{j} /><Span Text="Title"><Style FontSize="20" /></Span></Block></Content></Document>"#
        ))
    };
    let slide = format!(
        r#"<textBox g="a" name="A"><loc l="0" t="0" r="500" b="100" /><text>{}</text><ph g="phb" type="body" /></textBox><textBox g="b" name="B"><loc l="0" t="200" r="500" b="300" /><text>{}</text><ph g="phb" type="body" /></textBox>"#,
        own(""),
        own(r#" Justification="Left""#)
    );
    let c = import_story(&themed_package_with("", "", ["", &layout, &slide]), "T")
        .unwrap()
        .course;
    let align = |name: &str| {
        let o = c.scenes[0].slides[0]
            .objects
            .iter()
            .find(|o| o.name == name)
            .expect("text");
        let ObjectKind::Text { style, .. } = &o.kind else {
            panic!("a text: {:?}", o.kind)
        };
        style.align
    };
    assert_eq!(align("A"), coursecraft_course::Align::Center);
    assert_eq!(align("B"), coursecraft_course::Align::Left);
}

#[test]
fn a_radio_with_a_blank_text_ignores_its_stale_formatted_label_and_draws_the_default_ring() {
    // The Normal copy's `text` is blank and its `fmtText` still holds an old
    // label: the player draws no label. Its ring left at `w="0"` is the
    // player's 3 px ring on a 1280-wide slide.
    let blank = r#"&lt;Document&gt;&lt;Content&gt;&lt;Block&gt;&lt;Span Text="" /&gt;&lt;/Block&gt;&lt;/Content&gt;&lt;/Document&gt;"#;
    let stale = r#"&lt;Document&gt;&lt;Content&gt;&lt;Block&gt;&lt;Span Text="Stale " /&gt;&lt;/Block&gt;&lt;/Content&gt;&lt;/Document&gt;"#;
    let shapes = format!(
        r#"<radio g="r" name="Radio Button 2" grpId="Button Set 1"><loc l="500" t="400" r="540" b="440" /><fmtText></fmtText><stateLst><radioShapeState name="Normal"><shapeLst><radio g="rn"><loc l="500" t="400" r="540" b="440" /><btnBg><solidFill><clr><srgbClr val="F0F0F0" /></clr></solidFill><solidLine><clr><srgbClr val="D70064" /></clr></solidLine><lineStyle w="0" /></btnBg><text>{blank}</text><fmtText>{stale}</fmtText><plain></plain></radio></shapeLst></radioShapeState></stateLst></radio>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let json = serde_json::to_string(&imported.course).unwrap();
    assert!(!json.contains("Stale"), "no stale label: {json}");
    assert!(
        json.contains(r##""outline":{"color":"#D70064","width":3.0"##),
        "the default ring: {json}"
    );
}

#[test]
fn a_table_cell_with_an_empty_fill_and_custom_edges_draws_only_its_solid_rules() {
    // An empty `fillColor` is no fill, and `Custom` edges draw nothing in the
    // published player: only the solid bottom rule shows.
    let custom = |side: &str| {
        format!(
            r#"<{side} dashType="Custom" weight="1"><themeColor><srgbClr val="000000" /></themeColor></{side}>"#
        )
    };
    let cell = format!(
        r#"<tableCell rowSpan="1" columnSpan="1" verticalMerge="false" horizontalMerge="false" text=""><style verticalAlign="Bottom"><background isUserAppliedStyle="false"><fillColor /></background><bottomBorder dashType="Solid" weight="1"><themeColor><srgbClr val="000000" /></themeColor></bottomBorder>{}{}{}</style></tableCell>"#,
        custom("leftBorder"),
        custom("rightBorder"),
        custom("topBorder")
    );
    let shapes = format!(
        r#"<table g="tbl" name="Table 0"><loc l="100" t="200" r="700" b="300" /><table bandedRows="true" headerRow="true"><columns><tableColumn width="600" /></columns><rows><tableRow height="100"><cells>{cell}</cells></tableRow></rows></table></table>"#
    );
    let c = import_story(&one_slide("", &shapes), "T").unwrap().course;
    let ObjectKind::Table {
        rows,
        header_row,
        plain_header,
        banded_rows,
        ..
    } = &c.scenes[0].slides[0].objects[0].kind
    else {
        panic!("a table");
    };
    // The header row keeps its meaning; the cells carry their look, so the
    // header stays plain (no default bold text or wash) and bands are dropped.
    assert!(*header_row && *plain_header && !*banded_rows);
    let cell = &rows[0].cells[0];
    assert_eq!(cell.fill.as_ref().map(|f| f.0.as_str()), Some("#00000000"));
    assert!(cell.borders.top.is_none() && cell.borders.left.is_none());
    assert!(cell.borders.right.is_none());
    assert_eq!(
        cell.borders.bottom.as_ref().map(|b| b.color.0.as_str()),
        Some("#000000")
    );
}

// ---------------- hunt0191 probes ----------------

#[test]
fn hunt0191_e_oval_callout_with_text_is_a_callout_shape() {
    use coursecraft_course::ShapeKind;
    let text = esc(
        r#"<Document><Content><Block><Span Text="Hello"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<origOvalCallout g="c1" name="Bubble"><loc l="100" t="100" r="200" b="150" /><bG><solidFill><clr><srgbClr val="D31145" /></clr></solidFill></bG><prstGeom><legacyOvalCallout><v x="0.5" y="1.5" /></legacyOvalCallout></prstGeom><text>{text}</text><plain>Hello</plain></origOvalCallout>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    assert!(
        imported
            .report
            .notes
            .iter()
            .all(|n| !n.detail.contains("origOvalCallout")),
        "{:?}",
        imported.report.notes
    );
    let o = s
        .objects
        .iter()
        .find(|o| o.name == "Bubble")
        .expect("callout imported");
    let ObjectKind::Shape { shape, .. } = &o.kind else {
        panic!("callout is a shape, got {:?}", o.kind)
    };
    assert_eq!(*shape, ShapeKind::CalloutOval);
}

#[test]
fn hunt0191_e_state_blank_text_with_stale_fmtext_clears_state_text() {
    let base = esc(
        r#"<Document><Content><Block><Span Text="Base"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let stale = esc(
        r#"<Document><Content><Block><Span Text="Stale"><Style FontSize="12" /></Span></Block></Content></Document>"#,
    );
    let shapes = format!(
        r#"<rect g="r1" name="Box"><loc l="10" t="10" r="210" b="110" /><text>{base}</text><plain>Base</plain><stateLst><state name="Selected"><shapeLst><rect><loc l="10" t="10" r="210" b="110" /><text></text><fmtText>{stale}</fmtText><plain></plain></rect></shapeLst></state></stateLst></rect>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let o = &imported.course.scenes[0].slides[0].objects[0];
    let state = o
        .states
        .iter()
        .find(|st| st.name == "selected")
        .expect("selected");
    assert_eq!(
        state.text.as_deref(),
        Some(""),
        "blank text beside stale fmtText draws no text, so the state clears the base text: {state:?}"
    );
}

#[test]
fn hunt0191_e_mc_choice_blank_text_ignores_stale_fmtext() {
    let blank = esc(r#"<Document><Content><Block><Span Text="" /></Block></Content></Document>"#);
    let stale =
        esc(r#"<Document><Content><Block><Span Text="Old label" /></Block></Content></Document>"#);
    let shapes = format!(
        r#"<multiChoiceIntr g="q1" name="Q"><loc l="100" t="100" r="700" b="400" /><intrProps corPts="1" attempts="one" /><childLst><g>r1</g><g>r2</g></childLst></multiChoiceIntr><radio g="r1" parentG="q1" name="A"><loc l="100" t="150" r="600" b="190" /><text>{blank}</text><fmtText>{stale}</fmtText><plain></plain><scoreData correct="true" /></radio><radio g="r2" parentG="q1" name="B"><loc l="100" t="210" r="600" b="250" /><text>{blank}</text><fmtText>{stale}</fmtText><plain></plain><scoreData correct="false" /></radio>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let q = imported.course.scenes[0].slides[0]
        .question
        .as_ref()
        .expect("question");
    assert!(
        q.choices.iter().all(|c| c.text != "Old label"),
        "choice text should not come from stale fmtText: {:?}",
        q.choices.iter().map(|c| &c.text).collect::<Vec<_>>()
    );
}

#[test]
fn hunt0191_e_master_object_trigger_on_a_layer_targets_its_own_layers_copy() {
    use coursecraft_course::Action;
    let master = r#"<master g="m1" name="Feedback" role="Feedback"><bg><noFill /></bg><shapeLst><rect g="mbox" name="Master Box"><loc l="100" t="80" r="600" b="320" /></rect></shapeLst></master>"#;
    let layout = r#"<layout g="66666666-0000-0000-0000-000000000001" internalG="66666666-0000-0000-0000-000000000002" name="Shared Feedback"><shapeLst /></layout>"#;
    let slide = format!(
        r#"<sld g="{SLIDE_A}" name="Test"><shapeLst /><sldLayerLst><feedBackLayer g="fb1" name="One" layoutG="66666666-0000-0000-0000-000000000002"><shapeLst><btn g="b1" name="Go"><loc l="0" t="0" r="80" b="30" /><plain>Go</plain><trigLst><trig type="user"><data event="OnClick" action="changeShapeState"><shape setStateG="mbox" setStateName="Normal" /></data></trig></trigLst></btn></shapeLst></feedBackLayer><feedBackLayer g="fb2" name="Two" layoutG="66666666-0000-0000-0000-000000000002"><shapeLst /></feedBackLayer></sldLayerLst></sld>"#
    );
    let imported = import_story(&feedback_layout_package(master, layout, &slide), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let box_id = |layer: usize| {
        s.layers[layer]
            .objects
            .iter()
            .find(|o| o.name == "Master Box")
            .map(|o| o.id.clone())
            .expect("master box")
    };
    let trig = s.layers[0]
        .triggers
        .iter()
        .find(|t| matches!(t.action, Action::ChangeState { .. }))
        .expect("layer trigger");
    let Action::ChangeState { object, .. } = &trig.action else {
        panic!("layer trigger is not a state change")
    };
    assert_eq!(
        object,
        &box_id(0),
        "a layer's trigger naming the master object acts on that layer's own copy, not layer two's copy ({})",
        box_id(1)
    );
}

#[test]
fn hunt0191_e_state_no_fill_and_no_line_override_the_base_look() {
    let shapes = r#"<rect g="r1" name="Box"><loc l="10" t="10" r="210" b="110" /><bG><solidFill><clr><srgbClr val="FF0000" /></clr></solidFill><solidLine><clr><srgbClr val="0000FF" /></clr></solidLine></bG><stateLst><state name="Hover"><shapeLst><rect><loc l="0" t="0" r="200" b="100" /><bG><noFill /><noLine /></bG></rect></shapeLst></state></stateLst></rect>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let o = &imported.course.scenes[0].slides[0].objects[0];
    let hover = o.states.iter().find(|s| s.name == "hover").expect("hover");
    assert_eq!(
        hover.fill.as_ref().map(|f| f.0.as_str()),
        Some("#00000000"),
        "a state's noFill makes the shape transparent: {hover:?}"
    );
    assert!(
        hover.clear_outline || hover.outline.is_none(),
        "a state's noLine removes the base outline: {hover:?}"
    );
}

#[test]
fn hunt0191_e_rect_callout_keeps_its_tail_tip() {
    use coursecraft_course::ShapeKind;
    let shapes = r#"<rectCallout g="c1" name="Note"><loc l="100" t="100" r="300" b="200" /><prstGeom><rectCallout><v x="0.8" y="1.12" /></rectCallout></prstGeom><plain>Hi</plain></rectCallout><roundRectCallout g="c2" name="Rounded"><loc l="100" t="250" r="300" b="350" /><prstGeom><roundRectCallout><v x="0.1" y="1.4" /></roundRectCallout></prstGeom><plain>Hi</plain></roundRectCallout>"#;
    let imported = import_story(&one_slide("", shapes), "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    for (name, expected, kind) in [
        ("Note", [0.8f32, 1.12], ShapeKind::CalloutRectangle),
        ("Rounded", [0.1, 1.4], ShapeKind::CalloutRounded),
    ] {
        let o = s.objects.iter().find(|o| o.name == name).expect(name);
        let ObjectKind::Shape { shape, adjust, .. } = &o.kind else {
            panic!("{name}: a shape")
        };
        assert_eq!(*shape, kind);
        let a = adjust.as_slice();
        assert!(
            a.len() >= 2 && (a[0] - expected[0]).abs() < 1e-4 && (a[1] - expected[1]).abs() < 1e-4,
            "{name}: tail tip from prstGeom v: got {a:?}, expected {expected:?}"
        );
    }
}

#[test]
fn hunt0191_e_placeholder_by_paragraph_entrance_keeps_sequence_and_starts() {
    use coursecraft_course::Sequence;
    let layout = r#"<ph g="phb"><loc l="0" t="0" r="500" b="200" /><animEffect><entr><fade dur="PT0.5S" lvl="txt1" dir="none" /></entr></animEffect><ph type="body" /></ph>"#;
    let text = esc(
        r#"<Document><Content><Block><Span Text="First" /><Span Text="&#xA;" /></Block><Block><Span Text="Second" /></Block></Content></Document>"#,
    );
    let slide = format!(
        r#"<textBox g="t1" name="Body"><loc l="10" t="10" r="510" b="110" /><text>{text}</text><parLst><p start="0"><tmCtxLst><paraTmCtx start="1500" /></tmCtxLst></p><p start="6"><tmCtxLst><paraTmCtx start="2500" /></tmCtxLst></p></parLst><ph g="phb" type="body" /></textBox>"#
    );
    let c = import_story(&themed_package_with("", "", ["", layout, &slide]), "T")
        .unwrap()
        .course;
    let o = &c.scenes[0].slides[0].objects[0];
    let entrance = o.entrance.as_ref().expect("inherited entrance");
    assert_eq!(entrance.effect.id, "fade");
    assert_eq!(
        entrance.sequence,
        Sequence::ByParagraph,
        "a by-paragraph entrance inherited from the layout placeholder stays by paragraph"
    );
    assert_eq!(
        entrance.paragraph_starts_ms.as_deref(),
        Some([0, 1000].as_slice())
    );
}

#[test]
fn hunt0191_e_placeholder_text_box_wrap_none_stays_unwrapped() {
    let layout = r#"<ph g="phb"><loc l="0" t="0" r="500" b="100" /><ph type="body" /></ph>"#;
    let slide = r#"<ph g="t1" name="Body" wrap="none" autoFit="def"><loc l="0" t="0" r="500" b="100" /><plain>A long line kept on one line</plain><ph g="phb" type="body" /></ph>"#;
    let c = import_story(&themed_package_with("", "", ["", layout, slide]), "T")
        .unwrap()
        .course;
    let o = &c.scenes[0].slides[0].objects[0];
    let ObjectKind::Text { style, .. } = &o.kind else {
        panic!("a text: {:?}", o.kind)
    };
    assert!(
        !style.wrap,
        "wrap=none without autoFit=resize keeps a placeholder text box on one line"
    );
}

fn hunt0191_e_broken_master_package(master: &str, layout: &str, slide: &str) -> Vec<u8> {
    let rels = |body: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        )
        .into_bytes()
    };
    zip(&[
        (
            "_rels/.rels",
            rels(r#"<Relationship Type="main" Target="/story/story.xml" Id="R1" />"#),
        ),
        (
            "story/story.xml",
            br#"<story id="p"><sceneLst><scene g="s1" name="S"><sldIdLst><sldId>Rs</sldId></sldIdLst></scene></sceneLst></story>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            rels(
                r#"<Relationship Type="slide" Target="/story/slides/slide.xml" Id="Rs" /><Relationship Type="theme" Target="/story/theme/theme.xml" Id="Rt" />"#,
            ),
        ),
        ("story/theme/theme.xml", b"<theme />".to_vec()),
        (
            "story/theme/_rels/theme.xml.rels",
            rels(r#"<Relationship Type="slideMaster" Target="/story/slideMasters/slideMaster.xml" Id="Rm" />"#),
        ),
        ("story/slideMasters/slideMaster.xml", master.as_bytes().to_vec()),
        (
            "story/slideMasters/_rels/slideMaster.xml.rels",
            rels(r#"<Relationship Type="slideLayout" Target="/story/slideLayouts/slideLayout.xml" Id="Rl" />"#),
        ),
        ("story/slideLayouts/slideLayout.xml", layout.as_bytes().to_vec()),
        ("story/slides/slide.xml", slide.as_bytes().to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ])
}

#[test]
fn hunt0191_e_unreadable_master_or_layout_is_reported() {
    let good_master = r#"<master g="m1"><shapeLst><rect g="mb" name="Master Box"><loc l="10" t="10" r="110" b="60" /></rect></shapeLst></master>"#;
    let layout = r#"<layout g="l1" internalG="l2" name="L"><shapeLst /></layout>"#;
    let slide = format!(
        r#"<sld g="{SLIDE_A}" layoutG="l2" name="S"><shapeLst><rect g="r1" name="Own"><loc l="0" t="0" r="50" b="50" /></rect></shapeLst></sld>"#
    );
    let good = import_story(
        &hunt0191_e_broken_master_package(good_master, layout, &slide),
        "T",
    )
    .unwrap();
    assert!(
        good.course
            .masters
            .iter()
            .any(|m| m.objects.iter().any(|o| o.name == "Master Box")),
        "baseline: master object on the slide's master"
    );
    let broken = import_story(
        &hunt0191_e_broken_master_package("<master g=\"m1\"><shapeLst><rect", layout, &slide),
        "T",
    )
    .unwrap();
    assert!(
        !broken
            .course
            .masters
            .iter()
            .any(|m| m.objects.iter().any(|o| o.name == "Master Box")),
        "the damaged master drops its objects"
    );
    assert!(
        broken.report.notes.iter().any(|n| {
            let d = n.detail.to_ascii_lowercase();
            d.contains("master") || d.contains("layout") || d.contains("theme")
        }),
        "dropping the master's objects must be noted in the report: {:?}",
        broken.report.notes
    );
}

#[test]
fn hunt0191_e_checkbox_multiple_response_keeps_choice_triggers() {
    use coursecraft_course::{Action, Event};
    let shapes = r#"<multiRespIntr g="q" name="Q"><loc l="100" t="100" r="700" b="400" /><intrProps corPts="1" attempts="two" /><childLst><g>a</g><g>b</g></childLst></multiRespIntr>
<checkBox g="a" parentG="q" name="A"><loc l="100" t="150" r="600" b="190" /><plain>Yes</plain><scoreData correct="true" /><trigLst><trig type="user"><data event="OnClick" action="adjustVar"><other varG="22222222-0000-0000-0000-000000000001" op="add" dblVal="1" /></data><condLst /></trig></trigLst></checkBox>
<checkBox g="b" parentG="q" name="B"><loc l="100" t="210" r="600" b="250" /><plain>No</plain><scoreData correct="false" /></checkBox>"#;
    // Use a user variable so the trigger converts.
    let hash = md5_hex(PNG_1X1);
    let story = r#"<?xml version="1.0" encoding="utf-8"?><story id="p">
<varLst><var g="11111111-0000-0000-0000-000000000001" name="Score" dataType="num" val="0" type="user" /></varLst>
<mediaLst><mediaLst><media g="55555555-0000-0000-0000-000000000001" type="Png" bytes="68"><md5Checksum><stream>HASH</stream></md5Checksum></media></mediaLst></mediaLst>
<sceneLst><scene g="s1" name="Intro"><sldIdLst><sldId>RslideA</sldId><sldId>RslideB</sldId></sldIdLst></scene></sceneLst>
<propLst><prop id="15"><sz w="1280" h="720" /></prop></propLst>
</story>"#.replace("HASH", &hash);
    let slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="Q"><shapeLst>{shapes}</shapeLst></sld>"#
    );
    let bytes = zip(&[
        ("story/story.xml", story.into_bytes()),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec()),
        ("story/_rels/story.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec()),
        ("story/slides/slide.xml", slide.into_bytes()),
        ("story/slides/slide2.xml", slide_b().into_bytes()),
        ("story/media/R5abcdefghij.jpg", PNG_1X1.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ]);
    let imported = import_story(&bytes, "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let q = s.question.as_ref().expect("question");
    assert_eq!(q.kind, coursecraft_course::QuestionKind::MultipleResponse);
    let trigger_lost = !s.triggers.iter().any(|t| {
        matches!(t.when, Event::ChoiceSelected { .. })
            && matches!(t.action, Action::SetVariable { .. })
    });
    if trigger_lost {
        assert!(
            imported
                .report
                .notes
                .iter()
                .any(|n| n.kind == NoteKind::Trigger),
            "a choice trigger that was not converted must be reported"
        );
    }
}

#[test]
fn m108_b8_checkbox_choice_trigger_becomes_a_choice_trigger() {
    use coursecraft_course::{Action, Event};
    let shapes = r#"<multiRespIntr g="q" name="Q"><loc l="100" t="100" r="700" b="400" /><intrProps corPts="1" attempts="two" /><childLst><g>a</g><g>b</g></childLst></multiRespIntr>
<checkBox g="a" parentG="q" name="A"><loc l="100" t="150" r="600" b="190" /><plain>Yes</plain><scoreData correct="true" /><trigLst><trig type="user"><data event="OnClick" action="adjustVar"><other varG="11111111-0000-0000-0000-000000000001" op="add" dblVal="1" /></data><condLst /></trig></trigLst></checkBox>
<checkBox g="b" parentG="q" name="B"><loc l="100" t="210" r="600" b="250" /><plain>No</plain><scoreData correct="false" /></checkBox>"#;
    let hash = md5_hex(PNG_1X1);
    let story = r#"<?xml version="1.0" encoding="utf-8"?><story id="p">
<varLst><var g="11111111-0000-0000-0000-000000000001" name="Score" dataType="num" val="0" type="user" /></varLst>
<mediaLst><mediaLst><media g="55555555-0000-0000-0000-000000000001" type="Png" bytes="68"><md5Checksum><stream>HASH</stream></md5Checksum></media></mediaLst></mediaLst>
<sceneLst><scene g="s1" name="Intro"><sldIdLst><sldId>RslideA</sldId><sldId>RslideB</sldId></sldIdLst></scene></sceneLst>
<propLst><prop id="15"><sz w="1280" h="720" /></prop></propLst>
</story>"#.replace("HASH", &hash);
    let slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="Q"><shapeLst>{shapes}</shapeLst></sld>"#
    );
    let bytes = zip(&[
        ("story/story.xml", story.into_bytes()),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec()),
        ("story/_rels/story.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec()),
        ("story/slides/slide.xml", slide.into_bytes()),
        ("story/slides/slide2.xml", slide_b().into_bytes()),
        ("story/media/R5abcdefghij.jpg", PNG_1X1.to_vec()),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ]);
    let imported = import_story(&bytes, "T").unwrap();
    let s = &imported.course.scenes[0].slides[0];
    let t = s
        .triggers
        .iter()
        .find(|t| matches!(t.action, Action::SetVariable { .. }))
        .expect("the check box's trigger converts");
    assert_eq!(
        t.when,
        Event::ChoiceSelected {
            choice: Some("c1".to_string())
        },
        "clicking the first check box is selecting its choice"
    );
}

#[test]
fn hunt0191_e_missing_slide_part_is_reported_not_silently_skipped() {
    let hash = md5_hex(PNG_1X1);
    let only_slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="{SLIDE_A}" name="One"><shapeLst><rect g="r1" name="Box"><loc l="0" t="0" r="50" b="50" /></rect></shapeLst></sld>"#
    );
    let bytes = zip(&[
        (
            "story/story.xml",
            story_xml(&hash, PNG_1X1.len()).into_bytes(),
        ),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /><Relationship Type="slide" Target="/story/slides/slide2.xml" Id="RslideB" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", only_slide.into_bytes()),
        ("story/media/R5abcdefghij.jpg", PNG_1X1.to_vec()),
        (
            "[Content_Types].xml",
            b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec(),
        ),
    ]);
    let imported = import_story(&bytes, "T").unwrap();
    assert_eq!(imported.course.scenes[0].slides.len(), 1);
    assert!(
        imported.report.notes.iter().any(|n| {
            let d = n.detail.to_ascii_lowercase();
            d.contains("slide") || d.contains("missing") || d.contains("part")
        }),
        "the scene lists two slides but the second part is missing; the report must say so: {:?}",
        imported.report.notes
    );
}

#[test]
fn m108_b7_long_polyline_is_thinned_keeping_its_ends() {
    let mut pts = String::new();
    for i in 0..=3_000u32 {
        let y = if i % 2 == 0 { 0.2 } else { 0.8 };
        pts.push_str(&format!(r#"<pt x="{}" y="{y}" />"#, i as f32 / 3_000.0));
    }
    let shapes = format!(
        r#"<freeForm g="f1" name="Squiggle"><loc l="0" t="0" r="300" b="100" /><bG><noFill /><solidLine><clr><srgbClr val="000000" /></clr></solidLine><lineStyle w="2" /></bG><pts>{pts}</pts></freeForm>"#
    );
    let imported = import_story(&one_slide("", &shapes), "T").unwrap();
    let o = imported.course.scenes[0].slides[0]
        .objects
        .iter()
        .find(|o| o.name == "Squiggle")
        .expect("the long freeform is imported, thinned, not dropped");
    let ObjectKind::Path { path } = &o.kind else {
        panic!("a path, got {:?}", o.kind)
    };
    assert_eq!(
        path.points.len(),
        2_000,
        "thinned to the model's point limit"
    );
    let (first, last) = (
        path.points.first().expect("first point"),
        path.points.last().expect("last point"),
    );
    assert!(
        (first.x).abs() < 1e-6 && (first.y - 0.2).abs() < 1e-6,
        "{first:?}"
    );
    assert!(
        (last.x - 1.0).abs() < 1e-6 && (last.y - 0.2).abs() < 1e-6,
        "{last:?}"
    );
    assert!(
        path.points.iter().any(|p| p.y > 0.7),
        "the zigzag shape survives the thinning"
    );
}
