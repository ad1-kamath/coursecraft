//! M104 s4: installed fonts found by character coverage (desktop editor).
//!
//! The provider is fake: it claims to cover Arabic and returns a real
//! bundled font's bytes, so these tests check the fallback-chain wiring
//! (probes, epoch, recorded faces) rather than pixels, and never depend on
//! fonts installed on the test machine.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coursecraft_course::{Align, Autofit, Baseline, FontStyle, Paragraph, VAlign};
use egui::{Color32, FontFamily, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;
use crate::font::{
    CoveringFace, SystemFontData, SystemFontProvider, coverage_faces, ensure_family_coverage,
    font_epoch, undrawable_chars, undrawable_chars_with_provider,
};
use coursecraft_media::text_metrics::INTER_BOLD as FAKE_FACE_BYTES;

/// Counts coverage probes and claims every Arabic character.
struct FakeCoveringProvider {
    probes: Arc<AtomicUsize>,
    garbage: bool,
}

impl FakeCoveringProvider {
    fn new(probes: Arc<AtomicUsize>) -> Self {
        Self {
            probes,
            garbage: false,
        }
    }
}

fn is_arabic(ch: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&ch)
}

impl SystemFontProvider for FakeCoveringProvider {
    fn load_face(&self, _family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        None
    }

    fn face_covering(&self, ch: char, _prefer: Option<&str>) -> Option<CoveringFace> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        if !is_arabic(ch) && !('\u{0900}'..='\u{097f}').contains(&ch) {
            return None;
        }
        let bytes: Arc<[u8]> = if self.garbage {
            Arc::from(&b"not a font at all"[..])
        } else {
            Arc::from(FAKE_FACE_BYTES)
        };
        Some(CoveringFace {
            family: "Fake Arabic".to_owned(),
            data: SystemFontData {
                bytes,
                face_index: 0,
            },
        })
    }

    fn covers_char(&self, ch: char, _prefer: Option<&str>) -> bool {
        is_arabic(ch)
    }
}

fn fake_ctx() -> (egui::Context, Arc<AtomicUsize>) {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    let probes = Arc::new(AtomicUsize::new(0));
    crate::set_system_font_provider(
        &ctx,
        Some(Arc::new(FakeCoveringProvider::new(Arc::clone(&probes)))),
    );
    (ctx, probes)
}

fn inter_family() -> FontFamily {
    FontFamily::Name("inter".into())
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

#[test]
fn m104_s4_plain_controls_request_coverage() {
    for prompt in [false, true] {
        let (ctx, probes) = fake_ctx();
        let course = coursecraft_course::Course::from_json(r#"{
            "schema_version":1,"id":"c","title":"T","slide_size":{"w":400,"h":300},
            "scenes":[{"id":"sc","title":"S","slides":[{"id":"s","title":"T","objects":[
                {"id":"b","kind":{"type":"button","label":"مرحبا"},"frame":{"x":0,"y":0,"w":300,"h":80}}
            ]}]}]}"#).unwrap();
        let mut items =
            crate::compose::compose_authoring(&course, &course.scenes[0].slides[0], None);
        if prompt {
            items[0].visual = crate::compose::Visual::Prompt {
                text: "नमस्ते".into(),
                style: None,
            };
        }
        let transform = crate::layout::SlideTransform::fit(
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0)),
            course.slide_size,
        )
        .unwrap();
        ctx.run_ui(Default::default(), |_| {
            crate::paint::paint_items(
                &ctx.layer_painter(egui::LayerId::background()),
                &transform,
                &items,
                Default::default(),
                None,
                None,
                None,
                (0.0, 0.0),
            );
        })
        .drop_without_applying_deltas();
        assert!(probes.load(Ordering::SeqCst) > 0);
        let family = crate::font::slide_font(&ctx, prompt, false, 20.0).family;
        assert!(family_chain(&ctx, &family).contains(&coverage_faces(&ctx)[0].data_key));
    }
}

#[test]
fn m104_s4_arabic_run_appends_covering_face_and_bumps_epoch_once() {
    let (ctx, probes) = fake_ctx();
    let before = font_epoch(&ctx);
    ensure_family_coverage(&ctx, &inter_family(), "مرحبا بالعالم");
    assert_eq!(font_epoch(&ctx), before + 1, "one install, one epoch bump");
    assert!(probes.load(Ordering::SeqCst) >= 1, "the provider was asked");

    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1, "one covering face for the whole run");
    assert_eq!(faces[0].family, "Fake Arabic");
    assert_eq!(faces[0].bytes.as_ref(), FAKE_FACE_BYTES);

    let chain = family_chain(&ctx, &inter_family());
    let at = chain
        .iter()
        .position(|key| key == &faces[0].data_key)
        .expect("covering face is in the chain");
    let phosphor = chain
        .iter()
        .position(|key| key == "phosphor_regular")
        .expect("phosphor fallback");
    assert!(
        at < phosphor,
        "covering face sits before the Phosphor icons"
    );

    // Baseline-aligned, so Arabic glyphs share the main font's baseline.
    let tweak = ctx.fonts(|fonts| {
        fonts
            .definitions()
            .font_data
            .get(&faces[0].data_key)
            .map(|data| data.tweak.fallback_align)
    });
    assert_eq!(tweak, Some(egui::epaint::text::FallbackAlign::Baseline));

    // Asking again neither re-probes nor bumps the epoch.
    let probes_after_first = probes.load(Ordering::SeqCst);
    ensure_family_coverage(&ctx, &inter_family(), "مرحبا بالعالم");
    ensure_family_coverage(&ctx, &inter_family(), "بالعالم مرحبا");
    assert_eq!(probes.load(Ordering::SeqCst), probes_after_first);
    assert_eq!(font_epoch(&ctx), before + 1);
    assert_eq!(coverage_faces(&ctx).len(), 1);
}

#[test]
fn m104_s4_latin_only_text_adds_nothing() {
    let (ctx, probes) = fake_ctx();
    let before = font_epoch(&ctx);
    ensure_family_coverage(&ctx, &inter_family(), "Hello world, 123!");
    ensure_family_coverage(&ctx, &inter_family(), "Hello world, 123!");
    assert_eq!(
        probes.load(Ordering::SeqCst),
        0,
        "bundled coverage: no probes"
    );
    assert_eq!(font_epoch(&ctx), before);
    assert!(coverage_faces(&ctx).is_empty());
}

#[test]
fn m104_s4_garbage_covering_bytes_are_not_installed() {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    let probes = Arc::new(AtomicUsize::new(0));
    crate::set_system_font_provider(
        &ctx,
        Some(Arc::new(FakeCoveringProvider {
            probes: Arc::clone(&probes),
            garbage: true,
        })),
    );
    let before = font_epoch(&ctx);
    ensure_family_coverage(&ctx, &inter_family(), "مرحبا بالعالم");
    assert!(probes.load(Ordering::SeqCst) >= 1);
    assert!(
        coverage_faces(&ctx).is_empty(),
        "garbage bytes never install"
    );
    assert_eq!(font_epoch(&ctx), before);
    let probes_after_first = probes.load(Ordering::SeqCst);
    ensure_family_coverage(&ctx, &inter_family(), "مرحبا بالعالم");
    assert_eq!(probes.load(Ordering::SeqCst), probes_after_first);
}

fn plain_run(text: &str) -> ResolvedTextRun {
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

#[test]
fn m104_s4_layout_text_installs_the_covering_face_for_an_inter_run() {
    let (ctx, probes) = fake_ctx();
    let laid_out = |ctx: &egui::Context| {
        crate::text_layout::layout_text(
            ctx,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0)),
            1.0,
            &[plain_run("مرحبا بالعالم")],
            &[Paragraph::default()],
            Align::Left,
            VAlign::Top,
            Autofit::None,
        )
    };
    let _ = laid_out(&ctx);
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1, "layout found and installed the face");
    let epoch_after_first = font_epoch(&ctx);
    let probes_after_first = probes.load(Ordering::SeqCst);
    let _ = laid_out(&ctx);
    assert_eq!(font_epoch(&ctx), epoch_after_first, "no second install");
    assert_eq!(probes.load(Ordering::SeqCst), probes_after_first);
    assert_eq!(coverage_faces(&ctx).len(), 1);
}

/// Answers per character with a different family per script, so the default
/// batch lookup can only succeed within one script.
struct SplitScriptProvider;

impl SystemFontProvider for SplitScriptProvider {
    fn load_face(&self, _family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        None
    }

    fn face_covering(&self, ch: char, _prefer: Option<&str>) -> Option<CoveringFace> {
        let family = if is_arabic(ch) {
            "Fake Arabic"
        } else if ('\u{0900}'..='\u{097f}').contains(&ch) {
            "Fake Devanagari"
        } else {
            return None;
        };
        Some(CoveringFace {
            family: family.to_owned(),
            data: SystemFontData {
                bytes: Arc::from(FAKE_FACE_BYTES),
                face_index: 0,
            },
        })
    }
}

#[test]
fn m104_s10_batch_covering_needs_one_face_for_the_whole_run() {
    let provider = SplitScriptProvider;
    let arabic = provider.face_covering_all(&['\u{0645}', '\u{0631}', '\u{062d}'], None);
    assert_eq!(
        arabic.as_ref().map(|face| face.family.as_str()),
        Some("Fake Arabic"),
        "one script, one face"
    );
    let mixed = provider.face_covering_all(&['\u{0645}', '\u{0928}'], None);
    assert!(
        mixed.is_none(),
        "two scripts wanting two faces is not one covering face"
    );
    assert!(provider.face_covering_all(&[], None).is_none());
    assert!(provider.face_covering_all(&[' '], None).is_none());
}

#[test]
fn m104_s4_undrawable_with_provider_omits_characters_installed_fonts_cover() {
    let course = coursecraft_course::Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},"scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[
              {"id":"bad","kind":{"type":"button","label":"مرحبا بالعالم"},"frame":{"x":0,"y":50,"w":100,"h":40}}
            ]}]}]}"#,
    )
    .expect("course parses");
    let bundled_only = undrawable_chars(&course);
    assert!(
        bundled_only.iter().any(|u| u.ch == '\u{0645}'),
        "bundled fonts alone cannot draw Arabic"
    );
    let probes = Arc::new(AtomicUsize::new(0));
    let provider = FakeCoveringProvider::new(probes);
    let with_provider = undrawable_chars_with_provider(&course, Some(&provider));
    assert!(
        !with_provider.iter().any(|u| is_arabic(u.ch)),
        "an installed covering font clears the warning: {with_provider:?}"
    );
    let with_none = undrawable_chars_with_provider(&course, None);
    assert_eq!(with_none, bundled_only);
}
