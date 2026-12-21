//! M104 s5: published fallback faces install after Inter in the fallback
//! chain, without becoming a named family the author picked.
//!
//! The media source is fake and returns a real bundled font's bytes for any
//! path, so the test checks chain wiring, never pixels or installed fonts.

use std::sync::Arc;

use coursecraft_course::{FontFace, FontStyle};
use egui::FontFamily;

use crate::font::{
    course_face_family, course_has_font_weight, course_weight_family, install_course_fonts,
};
use crate::media::{MediaFetch, MediaSource};
use coursecraft_media::text_metrics::INTER_REGULAR;

struct AnyFontMedia;

impl MediaSource for AnyFontMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Ready(Arc::from(INTER_REGULAR))
    }
}

fn course_with_fonts(fonts: Vec<FontFace>) -> coursecraft_course::Course {
    let mut course = coursecraft_course::Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
              {"id":"t","kind":{"type":"text","text":"مرحبا بالعالم"},"frame":{"x":0,"y":50,"w":300,"h":40}}
            ]}]}]}"#,
    )
    .expect("course parses");
    course.fonts = fonts;
    course
}

fn family_chain(ctx: &egui::Context, family: &FontFamily) -> Vec<String> {
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    ctx.fonts(|fonts| {
        fonts
            .definitions()
            .families
            .get(family)
            .cloned()
            .unwrap_or_default()
    })
}

fn fallback_face() -> FontFace {
    FontFace {
        family: "Fallback Co".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/fallback-co-fallback.ttf".into(),
        fallback: true,
    }
}

#[test]
fn m104_s5_fallback_face_installs_after_inter_without_a_named_family() {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let course = course_with_fonts(vec![fallback_face()]);
    install_course_fonts(&ctx, &course, &AnyFontMedia);

    for family in [FontFamily::Proportional, FontFamily::Name("inter".into())] {
        let chain = family_chain(&ctx, &family);
        let at = chain
            .iter()
            .position(|key| key == "course-font-0")
            .unwrap_or_else(|| panic!("fallback key in {family:?} chain: {chain:?}"));
        let inter = chain
            .iter()
            .position(|key| key == "inter_regular")
            .expect("Inter in chain");
        let phosphor = chain
            .iter()
            .position(|key| key == "phosphor_regular")
            .expect("phosphor in chain");
        assert!(
            inter < at && at < phosphor,
            "after Inter, before icons: {chain:?}"
        );
    }

    // Not a family the author picked: no named or weighted family, and the
    // weight registry does not claim it.
    let named = course_face_family("Fallback Co", FontStyle::Regular);
    let weighted = course_weight_family("Fallback Co", 400, false);
    assert!(
        family_chain(&ctx, &named).is_empty(),
        "no style family for a fallback face"
    );
    assert!(
        family_chain(&ctx, &weighted).is_empty(),
        "no weight family for a fallback face"
    );
    assert!(!course_has_font_weight(&ctx, "Fallback Co", 400));
}

#[test]
fn m104_s5_fallback_face_joins_regular_course_family_chains() {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let course = course_with_fonts(vec![
        FontFace {
            family: "Brand".into(),
            style: FontStyle::Regular,
            weight: None,
            src: "fonts/brand-regular.ttf".into(),
            fallback: false,
        },
        fallback_face(),
    ]);
    install_course_fonts(&ctx, &course, &AnyFontMedia);

    // The author's own face keeps its named family...
    let brand = course_weight_family("Brand", 400, false);
    let chain = family_chain(&ctx, &brand);
    assert_eq!(chain.first().map(String::as_str), Some("course-font-0"));
    // ...and the fallback face (index 1) sits in its chain after Inter.
    let at = chain
        .iter()
        .position(|key| key == "course-font-1")
        .unwrap_or_else(|| panic!("fallback in Brand chain: {chain:?}"));
    let inter = chain
        .iter()
        .position(|key| key == "inter_regular")
        .expect("Inter in chain");
    assert!(inter < at, "fallback after Inter in Brand chain: {chain:?}");
}

#[test]
fn m104_s5_no_fallback_faces_leaves_chains_unchanged() {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let course = course_with_fonts(vec![FontFace {
        family: "Brand".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/brand-regular.ttf".into(),
        fallback: false,
    }]);
    install_course_fonts(&ctx, &course, &AnyFontMedia);
    let chain = family_chain(&ctx, &FontFamily::Proportional);
    assert!(
        !chain.iter().any(|key| key.starts_with("course-font-")),
        "no course keys in Proportional without fallback faces: {chain:?}"
    );
}
