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
            weight: 700,
            italic: false,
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
            weight: 700,
            italic: false,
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

/// Every weighted coverage ask: the preferred family, weight and slant.
type CoverageAsks = Arc<std::sync::Mutex<Vec<(Option<String>, u16, bool)>>>;

/// Records every weighted coverage ask and answers Cyrillic from a fake
/// sans family with regular, semibold and bold faces (or regular only).
struct WeightedFakeProvider {
    asks: CoverageAsks,
    only_regular: bool,
}

fn is_cyrillic(ch: char) -> bool {
    ('\u{0400}'..='\u{052f}').contains(&ch)
}

impl SystemFontProvider for WeightedFakeProvider {
    fn load_face(&self, _family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        None
    }

    fn face_covering(&self, ch: char, prefer: Option<&str>) -> Option<CoveringFace> {
        self.face_covering_weighted(ch, prefer, 400, false)
    }

    fn face_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        if let Ok(mut asks) = self.asks.lock() {
            asks.push((prefer.map(ToOwned::to_owned), weight, italic));
        }
        if !is_cyrillic(ch) {
            return None;
        }
        let weights: &[u16] = if self.only_regular {
            &[400]
        } else {
            &[400, 600, 700]
        };
        let nearest =
            coursecraft_course::nearest_weight(weights.iter().copied(), weight).unwrap_or(400);
        let bytes: Arc<[u8]> = Arc::from(if nearest >= 600 {
            coursecraft_media::text_metrics::INTER_BOLD
        } else {
            coursecraft_media::text_metrics::INTER_REGULAR
        });
        Some(CoveringFace {
            family: "SansFake".to_owned(),
            weight: nearest,
            italic,
            data: SystemFontData {
                bytes,
                face_index: 0,
            },
        })
    }

    fn face_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> Option<CoveringFace> {
        let mut face: Option<CoveringFace> = None;
        for &ch in chars {
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let found = self.face_covering_weighted(ch, prefer, weight, italic)?;
            match &face {
                None => face = Some(found),
                Some(current) => {
                    if current.family != found.family || current.weight != found.weight {
                        return None;
                    }
                }
            }
        }
        face
    }
}

fn weighted_ctx(only_regular: bool) -> (egui::Context, CoverageAsks) {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    let asks = Arc::new(std::sync::Mutex::new(Vec::new()));
    crate::set_system_font_provider(
        &ctx,
        Some(Arc::new(WeightedFakeProvider {
            asks: Arc::clone(&asks),
            only_regular,
        })),
    );
    (ctx, asks)
}

fn named_family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

#[test]
fn m108_b11_bold_cyrillic_asks_for_bold_and_installs_the_bold_face() {
    let (ctx, asks) = weighted_ctx(false);
    ensure_family_coverage(&ctx, &named_family("inter-bold"), "ЖЖЖ");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1, "one covering face for the bold run");
    assert_eq!(faces[0].family, "SansFake");
    assert_eq!(faces[0].weight, 700, "the bold face really drawn");
    assert!(
        asks.lock()
            .is_ok_and(|asks| asks.iter().any(|(prefer, weight, italic)| {
                prefer.as_deref() == Some("Inter") && *weight == 700 && !*italic
            })),
        "asked for Inter at weight 700, got {:?}",
        asks.lock().map(|asks| asks.clone())
    );
    let chain = family_chain(&ctx, &named_family("inter-bold"));
    assert!(
        chain.contains(&faces[0].data_key),
        "the bold face is in the bold family's chain: {chain:?}"
    );
}

#[test]
fn m108_b11_semibold_cyrillic_asks_for_weight_600() {
    let (ctx, asks) = weighted_ctx(false);
    ensure_family_coverage(&ctx, &named_family("inter-semibold"), "Д");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].weight, 600);
    assert!(
        asks.lock().is_ok_and(|asks| asks
            .iter()
            .any(|(prefer, weight, _)| { prefer.as_deref() == Some("Inter") && *weight == 600 })),
        "asked at weight 600: {:?}",
        asks.lock().map(|asks| asks.clone())
    );
}

#[test]
fn m108_b11_regular_cyrillic_is_unchanged() {
    let (ctx, asks) = weighted_ctx(false);
    ensure_family_coverage(&ctx, &named_family("inter"), "Ж");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].weight, 400);
    assert!(
        asks.lock().is_ok_and(|asks| asks
            .iter()
            .any(|(_, weight, italic)| *weight == 400 && !*italic)),
        "regular text still asks at regular: {:?}",
        asks.lock().map(|asks| asks.clone())
    );
}

#[test]
fn m108_b11_only_regular_available_uses_the_regular_preferred_face() {
    let (ctx, _) = weighted_ctx(true);
    ensure_family_coverage(&ctx, &named_family("inter-bold"), "Ж");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1);
    assert_eq!(
        (faces[0].family.as_str(), faces[0].weight),
        ("SansFake", 400),
        "only a regular face covers: it is used, at its real weight"
    );
}

#[test]
fn m108_b11_cached_decisions_do_not_mix_weights() {
    let (ctx, asks) = weighted_ctx(false);
    ensure_family_coverage(&ctx, &named_family("inter"), "Ж");
    ensure_family_coverage(&ctx, &named_family("inter-bold"), "Ж");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 2, "regular and bold each got their own face");
    let mut weights: Vec<u16> = faces.iter().map(|face| face.weight).collect();
    weights.sort_unstable();
    assert_eq!(weights, [400, 700]);
    // Repeating both asks neither re-probes nor adds faces.
    let asks_after = asks.lock().map_or(0, |asks| asks.len());
    ensure_family_coverage(&ctx, &named_family("inter"), "Ж");
    ensure_family_coverage(&ctx, &named_family("inter-bold"), "Ж");
    assert_eq!(asks.lock().map_or(0, |asks| asks.len()), asks_after);
    assert_eq!(coverage_faces(&ctx).len(), 2);
}

#[test]
fn m108_b11_course_family_asks_for_its_own_name_at_its_weight() {
    struct AnyFontMedia;
    impl crate::MediaSource for AnyFontMedia {
        fn get(&self, _src: &str) -> crate::MediaFetch {
            crate::MediaFetch::Ready(Arc::from(coursecraft_media::text_metrics::INTER_BOLD))
        }
    }
    let (ctx, asks) = weighted_ctx(false);
    let course = coursecraft_course::Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":400,"h":300},
          "fonts":[{"family":"Brand","style":"bold","weight":700,"src":"fonts/brand.ttf"}],
          "scenes":[{"id":"sc","title":"S","slides":[{"id":"s","title":"T","objects":[]}]}]}"#,
    )
    .expect("course parses");
    crate::font::install_course_fonts(&ctx, &course, &AnyFontMedia);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    let family = crate::font::course_weight_family("Brand", 700, false);
    ensure_family_coverage(&ctx, &family, "Ж");
    let faces = coverage_faces(&ctx);
    assert_eq!(faces.len(), 1, "the course family's bold gap is covered");
    assert_eq!(faces[0].weight, 700);
    assert!(
        asks.lock()
            .is_ok_and(|asks| asks.iter().any(|(prefer, weight, _)| {
                prefer
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case("Brand"))
                    && *weight == 700
            })),
        "asked for the course family itself at 700: {:?}",
        asks.lock().map(|asks| asks.clone())
    );
    let chain = family_chain(&ctx, &family);
    assert!(chain.contains(&faces[0].data_key), "{chain:?}");
}

#[test]
fn m108_b11_bold_installed_font_does_not_inherit_proportional_regular_coverage() {
    const CYRILLIC_REGULAR: &[u8] =
        include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf");
    const CYRILLIC_BOLD: &[u8] = include_bytes!("../../open-fonts/fonts/liberation-sans/bold.ttf");

    struct LatinAndCyrillicProvider;

    impl SystemFontProvider for LatinAndCyrillicProvider {
        fn load_face(&self, family: &str, style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
            if !family.eq_ignore_ascii_case("LatinOnly") {
                return None;
            }
            let bytes = if style.is_bold() {
                coursecraft_media::text_metrics::INTER_BOLD
            } else {
                coursecraft_media::text_metrics::INTER_REGULAR
            };
            Some((
                style,
                SystemFontData {
                    bytes: Arc::from(bytes),
                    face_index: 0,
                },
            ))
        }

        fn face_covering(&self, ch: char, prefer: Option<&str>) -> Option<CoveringFace> {
            self.face_covering_weighted(ch, prefer, 400, false)
        }

        fn face_covering_weighted(
            &self,
            ch: char,
            _prefer: Option<&str>,
            weight: u16,
            italic: bool,
        ) -> Option<CoveringFace> {
            if !is_cyrillic(ch) {
                return None;
            }
            let (chosen_weight, bytes): (u16, &[u8]) = if weight >= 600 {
                (700, CYRILLIC_BOLD)
            } else {
                (400, CYRILLIC_REGULAR)
            };
            Some(CoveringFace {
                family: "CyrSans".to_owned(),
                weight: chosen_weight,
                italic,
                data: SystemFontData {
                    bytes: Arc::from(bytes),
                    face_index: 0,
                },
            })
        }
    }

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    crate::set_system_font_provider(&ctx, Some(Arc::new(LatinAndCyrillicProvider)));

    // Use a Cyrillic codepoint covered by both Liberation Sans faces but absent
    // from Google Sans (bundled into Proportional when `ui-fonts` is enabled) so
    // step 1 always installs a regular covering face onto Proportional.
    const TEST_CHAR: &str = "Ѡ";

    // 1. Probe Proportional first, installing a 400 Cyrillic coverage face.
    ensure_family_coverage(&ctx, &FontFamily::Proportional, TEST_CHAR);
    let after_prop = coverage_faces(&ctx);
    assert_eq!(after_prop.len(), 1);
    assert_eq!(after_prop[0].weight, 400);
    let regular_key = after_prop[0].data_key.clone();

    // 2. Lazily install a bold Latin-only system font and ensure Cyrillic coverage.
    let bold_font = crate::font::slide_font_weighted(&ctx, Some("LatinOnly"), 700, false, 16.0);
    ensure_family_coverage(&ctx, &bold_font.family, TEST_CHAR);
    let faces = coverage_faces(&ctx);
    let bold_key = faces
        .iter()
        .find(|face| face.weight == 700)
        .map(|face| face.data_key.clone())
        .expect("bold installed font must query and install a 700 covering face");
    let bold_chain = family_chain(&ctx, &bold_font.family);
    assert!(
        bold_chain.contains(&bold_key),
        "bold installed font chain must include the 700 covering face: {bold_chain:?}"
    );
    assert!(
        !bold_chain.contains(&regular_key),
        "bold installed font must not inherit Proportional's 400 coverage face: {bold_chain:?}"
    );

    // 3. Published package fallback order: a bold installed system font must
    // order inherited `fallback: true` bold faces ahead of regular ones.
    struct FallbackMedia;
    impl crate::MediaSource for FallbackMedia {
        fn get(&self, src: &str) -> crate::MediaFetch {
            let bytes = if src.contains("bold") {
                CYRILLIC_BOLD
            } else {
                CYRILLIC_REGULAR
            };
            crate::MediaFetch::Ready(Arc::from(bytes))
        }
    }
    let course = coursecraft_course::Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":400,"h":300},
          "fonts":[
            {"family":"CyrSans","style":"regular","src":"fonts/reg.ttf","fallback":true},
            {"family":"CyrSans","style":"bold","src":"fonts/bold.ttf","fallback":true}
          ],
          "scenes":[{"id":"sc","title":"S","slides":[{"id":"s","title":"T","objects":[]}]}]}"#,
    )
    .expect("course parses");
    crate::font::install_course_fonts(&ctx, &course, &FallbackMedia);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    let bold_pkg_font = crate::font::slide_font_weighted(&ctx, Some("LatinOnly"), 700, false, 16.0);
    let pkg_chain = family_chain(&ctx, &bold_pkg_font.family);
    let reg_pos = pkg_chain
        .iter()
        .position(|k| k == "course-font-0")
        .expect("regular fallback present");
    let bold_pos = pkg_chain
        .iter()
        .position(|k| k == "course-font-1")
        .expect("bold fallback present");
    assert!(
        bold_pos < reg_pos,
        "bold installed font must order bold package fallback before regular: {pkg_chain:?}"
    );
}

/// The light builtin face covers Cyrillic and Greek at one weight only, so it
/// never stands in for them; the fixed-width interface font keeps its face.
#[test]
fn m108_builtin_light_face_never_draws_course_text() {
    let defs = crate::font::base_definitions();
    for (family, chain) in &defs.families {
        assert!(!chain.iter().any(|key| key == "Ubuntu-Light"), "{family:?}");
    }
    let builtin = egui::FontDefinitions::default();
    if builtin.font_data.contains_key("Hack") {
        let mono = &defs.families[&egui::FontFamily::Monospace];
        assert_eq!(mono.first().map(String::as_str), Some("Hack"));
    }
}
