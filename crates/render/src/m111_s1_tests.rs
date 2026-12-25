//! M111 s1: interface-only fallback font (Google Sans behind Inter), lazy CJK
//! locale font loading, slide isolation, shaping verification, and sample pictures.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coursecraft_course::{Course, FontStyle};
use egui::FontFamily;

use crate::font::{
    CoveringFace, SystemFontData, SystemFontProvider, UiLocaleFontStatus, active_font_defs,
    font_epoch, install_course_fonts, install_fonts, install_ui_fallback_font,
    install_ui_locale_font_with_provider, undrawable_chars,
};
use crate::media::{MediaFetch, MediaSource};

fn family_chain(ctx: &egui::Context, family: &FontFamily) -> Vec<String> {
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    active_font_defs(ctx)
        .and_then(|defs| defs.families.get(family).cloned())
        .unwrap_or_default()
}

struct CountingCjkProvider {
    probes: Arc<AtomicUsize>,
    has_font: bool,
}

impl SystemFontProvider for CountingCjkProvider {
    fn load_face(&self, _family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        None
    }

    fn face_covering(&self, _ch: char, _prefer: Option<&str>) -> Option<CoveringFace> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        None
    }

    fn face_covering_all_weighted(
        &self,
        _chars: &[char],
        _prefer: Option<&str>,
        _weight: u16,
        _italic: bool,
    ) -> Option<CoveringFace> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        if !self.has_font {
            return None;
        }
        // Return a real drawable font face for wiring tests (does not depend on host fonts).
        Some(CoveringFace {
            family: "Fake CJK UI".to_owned(),
            weight: 400,
            italic: false,
            data: SystemFontData {
                bytes: Arc::from(coursecraft_media::text_metrics::INTER_REGULAR),
                face_index: 0,
            },
        })
    }
}

struct StaticMedia;

impl MediaSource for StaticMedia {
    fn get(&self, src: &str) -> MediaFetch {
        if src == "fonts/custom.ttf" {
            MediaFetch::Ready(Arc::from(coursecraft_media::text_metrics::INTER_REGULAR))
        } else {
            MediaFetch::Missing
        }
    }
}

#[test]
fn m111_s1_default_build_leaves_slide_chains_without_ui_fonts() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    for slide_name in [
        "inter",
        "inter-medium",
        "inter-semibold",
        "inter-bold",
        "inter-italic",
        "inter-bold-italic",
    ] {
        let chain = family_chain(&ctx, &FontFamily::Name(slide_name.into()));
        assert!(
            !chain
                .iter()
                .any(|k| k.starts_with("ui_fallback_") || k == "ui_locale_cjk"),
            "slide family {slide_name} must never carry interface-only fonts: {chain:?}"
        );
    }
    let course = Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
          "fonts":[{"family":"Custom","style":"regular","weight":400,"src":"fonts/custom.ttf"}],
          "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[
            {"id":"t0","kind":{"type":"button","label":"नमस्ते مرحبا ಕನ್ನಡ"},"frame":{"x":0,"y":0,"w":200,"h":40}}
          ]}]}]}"#,
    )
    .expect("course parses");
    install_course_fonts(&ctx, &course, &StaticMedia);
    let custom = family_chain(
        &ctx,
        &crate::font::course_weight_family("Custom", 400, false),
    );
    assert!(
        !custom
            .iter()
            .any(|k| k.starts_with("ui_fallback_") || k == "ui_locale_cjk"),
        "course font chain must never carry interface-only fonts: {custom:?}"
    );
    let missing = undrawable_chars(&course);
    assert!(missing.iter().any(|u| u.ch == '\u{0928}'));
    assert!(missing.iter().any(|u| u.ch == '\u{0645}'));
    assert!(missing.iter().any(|u| u.ch == '\u{0C95}'));
}

#[test]
fn m111_s1_cjk_loader_lazy_and_reports_missing() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();

    // Non-CJK and hostile locales never query the provider.
    let probes = Arc::new(AtomicUsize::new(0));
    let provider = CountingCjkProvider {
        probes: Arc::clone(&probes),
        has_font: true,
    };
    for locale in [
        "en",
        "hi",
        "kn",
        "ta",
        "ar",
        "de",
        "auto",
        "",
        "   ",
        "../../etc/passwd",
        "ja\0",
        "zh/hans",
    ] {
        assert_eq!(
            install_ui_locale_font_with_provider(&ctx, locale, Some(&provider)),
            UiLocaleFontStatus::NotNeeded,
            "locale {locale:?} should not request a CJK font"
        );
    }
    let long = "ja-".repeat(20);
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, &long, Some(&provider)),
        UiLocaleFontStatus::NotNeeded
    );
    assert_eq!(probes.load(Ordering::SeqCst), 0);

    // When no suitable font is installed, it reports Missing and does not panic.
    let missing_provider = CountingCjkProvider {
        probes: Arc::clone(&probes),
        has_font: false,
    };
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "ja", Some(&missing_provider)),
        UiLocaleFontStatus::Missing
    );
    assert!(probes.load(Ordering::SeqCst) > 0);
    assert!(
        !family_chain(&ctx, &FontFamily::Name("ui".into()))
            .iter()
            .any(|k| k == "ui_locale_cjk")
    );

    // When a font is found, it installs ONLY into UI chains and Proportional.
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "ja", Some(&provider)),
        UiLocaleFontStatus::Loaded("Fake CJK UI".to_owned())
    );
    let epoch_after_ja = font_epoch(&ctx);
    for ui_name in [
        "ui",
        "ui-medium",
        "ui-semibold",
        "ui-bold",
        "ui-italic",
        "ui-bold-italic",
    ] {
        let chain = family_chain(&ctx, &FontFamily::Name(ui_name.into()));
        assert!(
            chain.iter().any(|k| k == "ui_locale_cjk"),
            "{ui_name} must contain ui_locale_cjk: {chain:?}"
        );
    }
    assert!(
        family_chain(&ctx, &FontFamily::Proportional)
            .iter()
            .any(|k| k == "ui_locale_cjk")
    );
    for slide_name in ["inter", "inter-bold", "inter-medium", "inter-semibold"] {
        let chain = family_chain(&ctx, &FontFamily::Name(slide_name.into()));
        assert!(
            !chain.iter().any(|k| k == "ui_locale_cjk"),
            "{slide_name} must not contain ui_locale_cjk: {chain:?}"
        );
    }

    // Repeated call with the same script does not rebuild fonts or bump epoch.
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "ja-JP", Some(&provider)),
        UiLocaleFontStatus::Loaded("Fake CJK UI".to_owned())
    );
    assert_eq!(font_epoch(&ctx), epoch_after_ja);

    // Switching back to English removes the locale font from UI chains.
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "en", Some(&provider)),
        UiLocaleFontStatus::NotNeeded
    );
    assert!(
        !family_chain(&ctx, &FontFamily::Name("ui".into()))
            .iter()
            .any(|k| k == "ui_locale_cjk")
    );
}

#[test]
fn m111_s1_runtime_ui_fallback_font_rejects_hostile_bytes() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    assert!(!install_ui_fallback_font(&ctx, Arc::from(&[][..])));
    assert!(!install_ui_fallback_font(
        &ctx,
        Arc::from(&b"not a valid font file"[..])
    ));
}

#[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
mod bundled {
    use super::*;
    use coursecraft_course::FontFace;
    use egui::{Color32, FontId, Rect, epaint::text::LayoutJob, pos2, vec2};

    use crate::font::{install_ui_locale_font, slide_font_named, ui_fallback_font_installed};
    use crate::offscreen::{encode_png, render_ui};

    /// All 26 non-English interface locales from M111, each with a representative sample sentence.
    const LOCALE_SAMPLES: &[(&str, &str)] = &[
        ("hi", "क्षत्रिय और स्क्रिप्ट: अपना कोर्स सहेजें और प्रकाशित करें।"),
        ("kn", "ಪ್ರಿಂಟ್ ಮಾಡಿ: ನಿಮ್ಮ ಕೋರ್ಸ್ ಉಳಿಸಿ ಮತ್ತು ಪ್ರಕಟಿಸಿ."),
        ("ta", "கொடுக்கப்பட்ட பாடத்தைச் சேமித்து வெளியிடவும்."),
        ("te", "మీ కోర్సును సేవ్ చేసి ప్రచురించండి."),
        ("ml", "ക്ഷമയോടെ നിങ്ങളുടെ കോഴ്‌സ് സേവ് ചെയ്ത് പ്രസിദ്ധീകരിക്കുക."),
        ("bn", "ক্ষমা করুন, আপনার কোর্স সংরক্ষণ ও প্রকাশ করুন।"),
        ("gu", "તમારો કોર્સ સાચવો અને પ્રકાશિત કરો."),
        ("pa", "ਆਪਣਾ ਕੋਰਸ ਸੇਵ ਕਰੋ ਅਤੇ ਪ੍ਰਕਾਸ਼ਿਤ ਕਰੋ।"),
        ("mr", "तुमचा कोर्स जतन करा आणि प्रकाशित करा."),
        ("or", "ଆପଣଙ୍କ କୋର୍ସ ସେଭ୍ କରନ୍ତୁ ଏବଂ ପ୍ରକାଶ କରନ୍ତୁ।"),
        ("ur", "اپنا کورس محفوظ کریں اور شائع کریں۔"),
        ("it", "Salva e pubblica il tuo corso."),
        ("es", "Guarda y publica tu curso."),
        ("pt-br", "Salve e publique o seu curso."),
        ("de", "Speichern und veröffentlichen Sie Ihren Kurs."),
        ("fr", "Enregistrez et publiez votre cours."),
        ("pl", "Zapisz i opublikuj swój kurs."),
        ("nl", "Sla je cursus op en publiceer deze."),
        ("tr", "Kursunuzu kaydedin ve yayınlayın."),
        ("ru", "Сохраните и опубликуйте ваш курс."),
        ("id", "Simpan dan terbitkan kursus Anda."),
        ("ar", "احفظ دورتك التدريبية وانشرها."),
        ("ja", "コースを保存して公開します。"),
        ("zh-hans", "保存并发布您的课程。"),
        ("zh-hant", "儲存並發布您的課程。"),
        ("ko", "코스를 저장하고 게시합니다."),
    ];

    fn is_cjk_locale(code: &str) -> bool {
        matches!(code, "ja" | "zh-hans" | "zh-hant" | "ko")
    }

    fn chain_covers_all(ctx: &egui::Context, family: &FontFamily, text: &str) -> Vec<char> {
        let Some(defs) = active_font_defs(ctx) else {
            return text.chars().filter(|c| !c.is_whitespace()).collect();
        };
        let Some(chain) = defs.families.get(family) else {
            return text.chars().filter(|c| !c.is_whitespace()).collect();
        };
        let chars: Vec<char> = text
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .collect();
        let mut covered = vec![false; chars.len()];
        for key in chain {
            let Some(data) = defs.font_data.get(key) else {
                continue;
            };
            let flags = if key == "ui_locale_cjk" || key == "ui_locale_cjk_bold" {
                coursecraft_media::system_font_covers_chars(data.bytes(), data.index, &chars)
            } else {
                coursecraft_media::font_covers_chars(data.bytes(), data.index, &chars)
            };
            for (slot, ok) in covered.iter_mut().zip(flags) {
                *slot |= ok;
            }
        }
        chars
            .into_iter()
            .zip(covered)
            .filter_map(|(ch, ok)| (!ok).then_some(ch))
            .collect()
    }

    fn ui_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        crate::design::apply_style(&ctx, crate::design::ThemeMode::Light);
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();
        ctx
    }

    #[test]
    fn m111_s1_google_sans_bundled_and_isolated_from_slides() {
        let ctx = ui_ctx();
        assert!(ui_fallback_font_installed(&ctx));
        for (ui_name, expected_key) in [
            ("ui", "ui_fallback_regular"),
            ("ui-medium", "ui_fallback_medium"),
            ("ui-semibold", "ui_fallback_semibold"),
            ("ui-bold", "ui_fallback_bold"),
            ("ui-italic", "ui_fallback_regular"),
            ("ui-bold-italic", "ui_fallback_bold"),
        ] {
            let chain = family_chain(&ctx, &FontFamily::Name(ui_name.into()));
            let inter_pos = chain
                .iter()
                .position(|k| k.starts_with("inter_"))
                .expect("Inter primary");
            let gs_pos = chain
                .iter()
                .position(|k| k == expected_key)
                .unwrap_or_else(|| panic!("{ui_name} missing {expected_key}: {chain:?}"));
            assert!(
                inter_pos < gs_pos,
                "{ui_name} must keep Inter ahead of {expected_key}: {chain:?}"
            );
        }

        // Slide fonts stay completely free of Google Sans.
        let slide = slide_font_named(&ctx, None, false, false, 16.0);
        let slide_chain = family_chain(&ctx, &slide.family);
        assert!(
            !slide_chain.iter().any(|k| k.starts_with("ui_fallback_")),
            "slide font chain must not include Google Sans: {slide_chain:?}"
        );
        // Without a system font provider, slide layout of Hindi still uses .notdef.
        let has_zero_glyph = ctx.fonts_mut(|fonts| {
            let galley = fonts.layout_no_wrap("नमस्ते".to_owned(), slide, Color32::BLACK);
            galley
                .rows
                .iter()
                .flat_map(|row| row.glyphs.iter())
                .any(|g| g.uv_rect.is_nothing())
                || !chain_covers_all(
                    &ctx,
                    &slide_font_named(&ctx, None, false, false, 16.0).family,
                    "नमस्ते",
                )
                .is_empty()
        });
        assert!(has_zero_glyph, "slide inter font must not cover Devanagari");

        // Opening a course with a fallback face preserves Google Sans in UI chains
        // and does not inject the course fallback face into UI chains.
        let course = Course::from_json(
            r#"{"schema_version":1,"id":"fb","title":"FB","slide_size":{"w":1280,"h":720},
              "fonts":[{"family":"FallbackTest","style":"regular","weight":400,"src":"fonts/custom.ttf","fallback":true}],
              "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
        )
        .expect("course parses");
        install_course_fonts(&ctx, &course, &StaticMedia);
        let ui_chain = family_chain(&ctx, &FontFamily::Name("ui".into()));
        assert!(ui_chain.iter().any(|k| k == "ui_fallback_regular"));
        assert!(!ui_chain.iter().any(|k| k == "course-font-0"));
        assert_eq!(course.fonts.len(), 1);
        let _ = FontFace {
            family: "FallbackTest".into(),
            style: FontStyle::Regular,
            weight: Some(400),
            src: "fonts/custom.ttf".into(),
            fallback: true,
        };
    }

    #[test]
    fn m111_s1_all_26_locales_covered() {
        assert_eq!(LOCALE_SAMPLES.len(), 26);
        let ctx = ui_ctx();
        for &(locale, sample) in LOCALE_SAMPLES {
            let status = install_ui_locale_font(&ctx, locale);
            if is_cjk_locale(locale) {
                match status {
                    UiLocaleFontStatus::Loaded(ref family) => {
                        let missing =
                            chain_covers_all(&ctx, &FontFamily::Name("ui".into()), sample);
                        assert!(
                            missing.is_empty(),
                            "locale {locale} loaded {family} but missed {missing:?}"
                        );
                    }
                    UiLocaleFontStatus::Missing => {
                        // Acceptable on machines without a suitable indexed font for this locale.
                        eprintln!("note: no indexed CJK font for {locale} on this machine");
                    }
                    UiLocaleFontStatus::NotNeeded => {
                        panic!("CJK locale {locale} must not report NotNeeded");
                    }
                }
            } else {
                assert_eq!(status, UiLocaleFontStatus::NotNeeded);
                for ui_name in [
                    "ui",
                    "ui-medium",
                    "ui-semibold",
                    "ui-bold",
                    "ui-italic",
                    "ui-bold-italic",
                ] {
                    let missing = chain_covers_all(&ctx, &FontFamily::Name(ui_name.into()), sample);
                    assert!(
                        missing.is_empty(),
                        "locale {locale} in {ui_name} has uncovered chars: {missing:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn m111_s1_shaping_indic_and_arabic() {
        let ctx = ui_ctx();
        let ui_regular = FontId::new(24.0, FontFamily::Name("ui".into()));
        let cases = [
            ("Hindi kshatriya", "क्षत्रिय"),
            ("Hindi script", "स्क्रिप्ट"),
            ("Kannada print", "ಪ್ರಿಂಟ್"),
            ("Tamil ko", "கொ"),
            ("Malayalam ksha", "ക്ഷ"),
            ("Bengali ksha", "ক্ষ"),
            ("Arabic joined", "العربية مرحبا"),
        ];
        for (label, text) in cases {
            let missing = chain_covers_all(&ctx, &ui_regular.family, text);
            assert!(
                missing.is_empty(),
                "{label} has uncovered chars: {missing:?}"
            );
            let (glyph_count, char_count, has_zero_width_or_offset, total_w) =
                ctx.fonts_mut(|fonts| {
                    let galley =
                        fonts.layout_no_wrap(text.to_owned(), ui_regular.clone(), Color32::BLACK);
                    let glyphs: Vec<_> = galley.rows.iter().flat_map(|r| r.glyphs.iter()).collect();
                    let char_count = text.chars().count();
                    let shaped_signal = glyphs.len() != char_count
                        || glyphs
                            .iter()
                            .any(|g| g.advance_width == 0.0 || g.uv_rect.size[0] == 0.0);
                    (glyphs.len(), char_count, shaped_signal, galley.size().x)
                });
            assert!(total_w > 0.0, "{label} must have positive laid-out width");
            assert!(
                glyph_count != char_count || has_zero_width_or_offset,
                "{label} ({text:?}) did not show shaping signal: glyphs={glyph_count}, chars={char_count}"
            );
        }
    }

    fn ink_sum(img: &crate::offscreen::RgbaImage) -> u64 {
        let mut total = 0u64;
        for px in img.pixels.as_chunks::<4>().0 {
            // Light background is white (255,255,255); darker pixels carry more ink.
            let darkness = 255u64.saturating_sub(u64::from(px[0]));
            total = total.saturating_add(darkness);
        }
        total
    }

    #[test]
    fn m111_s1_english_text_pixel_identical() {
        let sample = "CourseCraft: Save, Preview & Publish — 100% €50 ₹500";
        for (ui_fam, slide_fam) in [
            ("ui", "inter"),
            ("ui-medium", "inter-medium"),
            ("ui-semibold", "inter-semibold"),
            ("ui-bold", "inter-bold"),
        ] {
            let render_with = |fam: &'static str| {
                render_ui(
                    520,
                    60,
                    2.0,
                    |ctx| {
                        install_fonts(ctx);
                        crate::design::apply_style(ctx, crate::design::ThemeMode::Light);
                    },
                    |ctx| {
                        let painter = ctx.layer_painter(egui::LayerId::background());
                        painter.rect_filled(
                            Rect::from_min_size(pos2(0.0, 0.0), vec2(520.0, 60.0)),
                            0.0,
                            Color32::WHITE,
                        );
                        painter.text(
                            pos2(8.0, 30.0),
                            egui::Align2::LEFT_CENTER,
                            sample,
                            FontId::new(16.0, FontFamily::Name(fam.into())),
                            Color32::BLACK,
                        );
                    },
                )
                .expect("render")
            };
            let ui_img = render_with(ui_fam);
            let slide_img = render_with(slide_fam);
            assert_eq!(ui_img.width, slide_img.width);
            assert_eq!(ui_img.height, slide_img.height);
            let diffs = ui_img
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(slide_img.pixels.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                diffs, 0,
                "English text in {ui_fam} must match {slide_fam} pixel for pixel ({diffs} pixels differ)"
            );
        }
    }

    #[test]
    fn m111_s1_variable_weights_differ_for_ui_fallback() {
        let scripts = [
            ("Hindi", "क्षत्रिय और स्क्रिप्ट"),
            ("Arabic", "احفظ دورتك وانشرها"),
            ("Cyrillic", "Сохраните и опубликуйте"),
        ];
        for (name, text) in scripts {
            let render_weight = |fam: &'static str| {
                render_ui(
                    360,
                    48,
                    2.0,
                    |ctx| {
                        install_fonts(ctx);
                        crate::design::apply_style(ctx, crate::design::ThemeMode::Light);
                    },
                    |ctx| {
                        let painter = ctx.layer_painter(egui::LayerId::background());
                        painter.rect_filled(
                            Rect::from_min_size(pos2(0.0, 0.0), vec2(360.0, 48.0)),
                            0.0,
                            Color32::WHITE,
                        );
                        painter.text(
                            pos2(8.0, 24.0),
                            egui::Align2::LEFT_CENTER,
                            text,
                            FontId::new(20.0, FontFamily::Name(fam.into())),
                            Color32::BLACK,
                        );
                    },
                )
                .expect("render")
            };
            let w400 = ink_sum(&render_weight("ui"));
            let w500 = ink_sum(&render_weight("ui-medium"));
            let w600 = ink_sum(&render_weight("ui-semibold"));
            let w700 = ink_sum(&render_weight("ui-bold"));
            assert!(
                w400 < w500 && w500 < w600 && w600 < w700,
                "{name} variable weights must increase stroke ink monotonically: 400={w400}, 500={w500}, 600={w600}, 700={w700}"
            );
        }
    }

    fn write_sample_sheet(dark: bool, out_path: &std::path::Path) {
        let mode = if dark {
            crate::design::ThemeMode::Dark
        } else {
            crate::design::ThemeMode::Light
        };
        let bg = if dark {
            Color32::from_rgb(0x1E, 0x1E, 0x22)
        } else {
            Color32::from_rgb(0xFC, 0xFC, 0xFD)
        };
        let fg = if dark {
            Color32::from_rgb(0xF0, 0xF0, 0xF4)
        } else {
            Color32::from_rgb(0x18, 0x18, 0x1B)
        };
        let muted = if dark {
            Color32::from_rgb(0x9A, 0x9A, 0xA6)
        } else {
            Color32::from_rgb(0x52, 0x52, 0x5B)
        };
        let scale = 1.5f32;
        let width_pt = 1240u32;
        let header_pt = 36u32;
        let row_pt = 34u32;
        let total_height_pt = header_pt + (LOCALE_SAMPLES.len() as u32) * row_pt + 12;

        let header = render_ui(
            width_pt,
            header_pt,
            scale,
            |ctx| {
                install_fonts(ctx);
                crate::design::apply_style(ctx, mode);
            },
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                painter.rect_filled(
                    Rect::from_min_size(pos2(0.0, 0.0), vec2(width_pt as f32, header_pt as f32)),
                    0.0,
                    bg,
                );
                painter.text(
                    egui::pos2(16.0, 20.0),
                    egui::Align2::LEFT_CENTER,
                    "Locale",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    egui::pos2(178.0, 20.0),
                    egui::Align2::LEFT_CENTER,
                    "Regular (400)",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    egui::pos2(695.0, 20.0),
                    egui::Align2::LEFT_CENTER,
                    "Bold (700)",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
            },
        )
        .expect("render header");

        let px_w = header.width;
        let header_px_h = header.height;
        let row_px_h = (row_pt as f32 * scale).round() as u32;
        let total_px_h = (total_height_pt as f32 * scale).round() as u32;
        let mut sheet = crate::offscreen::RgbaImage {
            width: px_w,
            height: total_px_h,
            pixels: vec![0u8; (px_w as usize) * (total_px_h as usize) * 4],
        };
        for chunk in sheet.pixels.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&[bg.r(), bg.g(), bg.b(), 255]);
        }
        let copy_strip = |dst: &mut crate::offscreen::RgbaImage,
                          src: &crate::offscreen::RgbaImage,
                          y_off: u32| {
            let rows = src.height.min(dst.height.saturating_sub(y_off));
            let row_bytes = (src.width.min(dst.width) as usize) * 4;
            for r in 0..rows {
                let s0 = (r as usize) * (src.width as usize) * 4;
                let d0 = ((y_off + r) as usize) * (dst.width as usize) * 4;
                dst.pixels[d0..d0 + row_bytes].copy_from_slice(&src.pixels[s0..s0 + row_bytes]);
            }
        };
        copy_strip(&mut sheet, &header, 0);

        for (i, &(code, sample)) in LOCALE_SAMPLES.iter().enumerate() {
            let is_cjk = is_cjk_locale(code);
            let status = std::cell::RefCell::new(UiLocaleFontStatus::NotNeeded);
            let row_img = render_ui(
                width_pt,
                row_pt,
                scale,
                |ctx| {
                    install_fonts(ctx);
                    crate::design::apply_style(ctx, mode);
                    if is_cjk {
                        *status.borrow_mut() = install_ui_locale_font(ctx, code);
                    }
                },
                |ctx| {
                    let note = match &*status.borrow() {
                        UiLocaleFontStatus::Missing => format!("{code} (missing)"),
                        UiLocaleFontStatus::Loaded(fam) => format!("{code} [{fam}]"),
                        UiLocaleFontStatus::NotNeeded => code.to_owned(),
                    };
                    let painter = ctx.layer_painter(egui::LayerId::background());
                    painter.rect_filled(
                        Rect::from_min_size(pos2(0.0, 0.0), vec2(width_pt as f32, row_pt as f32)),
                        0.0,
                        bg,
                    );
                    let y = row_pt as f32 * 0.5;
                    painter.text(
                        egui::pos2(16.0, y),
                        egui::Align2::LEFT_CENTER,
                        note,
                        FontId::new(11.0, FontFamily::Name("ui-medium".into())),
                        muted,
                    );
                    let mut reg_job = LayoutJob::single_section(
                        sample.to_owned(),
                        egui::TextFormat::simple(
                            FontId::new(15.0, FontFamily::Name("ui".into())),
                            fg,
                        ),
                    );
                    reg_job.wrap.max_width = 490.0;
                    let reg_galley = painter.layout_job(reg_job);
                    painter.galley(
                        egui::pos2(178.0, y - reg_galley.size().y * 0.5),
                        reg_galley,
                        fg,
                    );

                    let mut bold_job = LayoutJob::single_section(
                        sample.to_owned(),
                        egui::TextFormat::simple(
                            FontId::new(15.0, FontFamily::Name("ui-bold".into())),
                            fg,
                        ),
                    );
                    bold_job.wrap.max_width = 510.0;
                    let bold_galley = painter.layout_job(bold_job);
                    painter.galley(
                        egui::pos2(695.0, y - bold_galley.size().y * 0.5),
                        bold_galley,
                        fg,
                    );
                },
            )
            .expect("render sample row");
            copy_strip(&mut sheet, &row_img, header_px_h + (i as u32) * row_px_h);
        }

        let png = encode_png(&sheet).expect("encode png");
        std::fs::write(out_path, png).expect("write sample png");
    }

    fn write_shaping_detail(dark: bool, out_path: &std::path::Path) {
        let cases = [
            ("hi  kshatriya", "क्षत्रिय"),
            ("hi  script", "स्क्रिप्ट"),
            ("kn  print", "ಪ್ರಿಂಟ್"),
            ("ta  ko", "கொ"),
            ("ml  ksha", "ക്ഷ"),
            ("bn  ksha", "ক্ষ"),
            ("ar  joined", "العربية مرحبا"),
            ("ur  sample", "اپنا کورس محفوظ کریں"),
        ];
        let mode = if dark {
            crate::design::ThemeMode::Dark
        } else {
            crate::design::ThemeMode::Light
        };
        let bg = if dark {
            Color32::from_rgb(0x1E, 0x1E, 0x22)
        } else {
            Color32::from_rgb(0xFC, 0xFC, 0xFD)
        };
        let fg = if dark {
            Color32::from_rgb(0xF0, 0xF0, 0xF4)
        } else {
            Color32::from_rgb(0x18, 0x18, 0x1B)
        };
        let muted = if dark {
            Color32::from_rgb(0x9A, 0x9A, 0xA6)
        } else {
            Color32::from_rgb(0x52, 0x52, 0x5B)
        };
        let row_h = 54.0;
        let width = 920u32;
        let height = (48.0 + cases.len() as f32 * row_h) as u32;
        let img = render_ui(
            width,
            height,
            2.0,
            |ctx| {
                install_fonts(ctx);
                crate::design::apply_style(ctx, mode);
            },
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                painter.rect_filled(
                    Rect::from_min_size(pos2(0.0, 0.0), vec2(width as f32, height as f32)),
                    0.0,
                    bg,
                );
                for (i, (label, text)) in cases.iter().enumerate() {
                    let y = 44.0 + i as f32 * row_h;
                    painter.text(
                        egui::pos2(16.0, y),
                        egui::Align2::LEFT_CENTER,
                        *label,
                        FontId::new(13.0, FontFamily::Name("ui-medium".into())),
                        muted,
                    );
                    painter.text(
                        egui::pos2(180.0, y),
                        egui::Align2::LEFT_CENTER,
                        *text,
                        FontId::new(26.0, FontFamily::Name("ui".into())),
                        fg,
                    );
                    painter.text(
                        egui::pos2(540.0, y),
                        egui::Align2::LEFT_CENTER,
                        *text,
                        FontId::new(26.0, FontFamily::Name("ui-bold".into())),
                        fg,
                    );
                }
            },
        )
        .expect("render shaping detail");
        let png = encode_png(&img).expect("encode png");
        std::fs::write(out_path, png).expect("write shaping png");
    }

    #[test]
    fn m111_s1_render_26_locale_samples_pngs() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s1");
        std::fs::create_dir_all(&dir).expect("create pics dir");
        write_sample_sheet(false, &dir.join("samples_light.png"));
        write_sample_sheet(true, &dir.join("samples_dark.png"));
        write_shaping_detail(false, &dir.join("shaping_detail_light.png"));
        write_shaping_detail(true, &dir.join("shaping_detail_dark.png"));
        for name in [
            "samples_light.png",
            "samples_dark.png",
            "shaping_detail_light.png",
            "shaping_detail_dark.png",
        ] {
            let meta = std::fs::metadata(dir.join(name)).expect("png exists");
            assert!(meta.len() > 1000, "{name} should be a non-trivial PNG");
        }
    }
}

#[cfg(test)]
mod m111_s6c_tests {
    use crate::{install_fonts, set_ui_vertical_metrics, with_vertical_metrics};
    use egui::{FontFamily, FontId};

    #[test]
    fn m111_s6c_with_vertical_metrics_rejects_hostile_and_noop_inputs() {
        let inter = coursecraft_media::text_metrics::INTER_REGULAR;
        assert!(with_vertical_metrics(&[], 1.2, 0.8).is_none());
        assert!(with_vertical_metrics(&[0u8; 32], 1.2, 0.8).is_none());
        assert!(with_vertical_metrics(inter, f32::NAN, 0.5).is_none());
        assert!(with_vertical_metrics(inter, 1.0, f32::INFINITY).is_none());
        assert!(with_vertical_metrics(inter, -1.0, -0.5).is_none());
        assert!(with_vertical_metrics(inter, 0.0, 0.0).is_none());
        // Bounds already satisfied by Inter return None (unchanged bytes).
        assert!(with_vertical_metrics(inter, 0.5, 0.1).is_none());
        // Larger bounds return a valid SFNT font that parses and raises row height.
        let patched = with_vertical_metrics(inter, 1.2, 0.8).expect("patched font");
        assert!(coursecraft_media::font_face_drawable(&patched, 0));
    }

    #[test]
    fn m111_s6c_vertical_metrics_leave_slide_chains_untouched() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.drop_without_applying_deltas();
        let base_slide_h =
            ctx.fonts_mut(|f| f.row_height(&FontId::new(16.0, FontFamily::Name("inter".into()))));
        let base_ui_h =
            ctx.fonts_mut(|f| f.row_height(&FontId::new(16.0, FontFamily::Name("ui".into()))));
        assert!(set_ui_vertical_metrics(&ctx, Some((1.2, 0.8))));
        // Advance one pass so egui applies the queued `set_fonts`.
        let out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.drop_without_applying_deltas();
        let new_slide_h =
            ctx.fonts_mut(|f| f.row_height(&FontId::new(16.0, FontFamily::Name("inter".into()))));
        let new_ui_h =
            ctx.fonts_mut(|f| f.row_height(&FontId::new(16.0, FontFamily::Name("ui".into()))));
        assert_eq!(
            new_slide_h, base_slide_h,
            "slide font row height must not change"
        );
        assert!(
            new_ui_h > base_ui_h + 6.0,
            "UI font row height must grow ({base_ui_h} -> {new_ui_h})"
        );
        // Clearing restores UI font row height to Inter's exact default.
        assert!(set_ui_vertical_metrics(&ctx, None));
        let out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.drop_without_applying_deltas();
        let restored_ui_h =
            ctx.fonts_mut(|f| f.row_height(&FontId::new(16.0, FontFamily::Name("ui".into()))));
        assert_eq!(restored_ui_h, base_ui_h);
    }

    #[test]
    fn m111_f1_language_names_subset_covers_non_cjk_names() {
        let bytes = include_bytes!("../fonts/GoogleSans-LanguageNames.ttf");
        assert!(
            bytes.len() < 128 * 1024,
            "subset font should stay compact (<128 KiB), got {} bytes",
            bytes.len()
        );
        assert!(
            coursecraft_media::font_face_drawable(bytes, 0),
            "GoogleSans-LanguageNames.ttf must parse as a drawable font face"
        );
        let subset_text = [
            "العربية",
            "বাংলা",
            "ગુજરાતી",
            "हिन्दी",
            "ಕನ್ನಡ",
            "മലയാളം",
            "मराठी",
            "ଓଡ଼ିଆ",
            "ਪੰਜਾਬੀ",
            "Русский",
            "தமிழ்",
            "తెలుగు",
            "اردو",
        ]
        .join("");
        let mut missing = Vec::new();
        for ch in subset_text.chars() {
            if !ch.is_whitespace() && !coursecraft_media::font_covers_char(bytes, 0, ch) {
                missing.push(ch);
            }
        }
        assert!(
            missing.is_empty(),
            "GoogleSans-LanguageNames.ttf missing glyphs: {missing:?}"
        );
    }

    #[test]
    fn m111_f5_cjk_fallback_vertical_center_agrees_with_latin() {
        use crate::{UiLocaleFontStatus, install_fonts, install_ui_locale_font};
        use egui::{Color32, FontFamily, FontId, epaint::text::LayoutJob};

        let samples: &[(&str, &str)] = &[
            ("ja", "タ"),
            ("zh-hans", "中"),
            ("zh-hant", "繁"),
            ("ko", "한"),
        ];
        let mut failures: Vec<String> = Vec::new();

        for &(locale, cjk) in samples {
            let ctx = egui::Context::default();
            install_fonts(&ctx);
            let status = install_ui_locale_font(&ctx, locale);
            let family_name = match status {
                UiLocaleFontStatus::Loaded(name) => name,
                UiLocaleFontStatus::Missing | UiLocaleFontStatus::NotNeeded => {
                    eprintln!("skipping {locale}: no installed CJK system font ({status:?})");
                    continue;
                }
            };
            ctx.set_pixels_per_point(2.0);
            let out = ctx.run_ui(egui::RawInput::default(), |_| {});
            out.drop_without_applying_deltas();

            // Verify slide font family never receives the CJK UI locale font.
            let slide_chain = ctx.fonts_mut(|f| {
                f.definitions()
                    .families
                    .get(&FontFamily::Name("slide-inter".into()))
                    .cloned()
            });
            if let Some(chain) = slide_chain {
                assert!(
                    !chain.iter().any(|k| k.starts_with("ui_locale_cjk")),
                    "{locale}: slide family must not contain ui_locale_cjk"
                );
            }

            for size in [11.0_f32, 13.0, 16.0] {
                let font_id = FontId::new(size, FontFamily::Proportional);
                let (cjk_center, latin_center, mixed_row_h, latin_row_h) = ctx.fonts_mut(|f| {
                    let g_latin = f.layout_job(LayoutJob::simple_singleline(
                        "H".to_owned(),
                        font_id.clone(),
                        Color32::WHITE,
                    ));
                    let g_cjk = f.layout_job(LayoutJob::simple_singleline(
                        cjk.to_owned(),
                        font_id.clone(),
                        Color32::WHITE,
                    ));
                    let g_mixed = f.layout_job(LayoutJob::simple_singleline(
                        format!("{cjk}H"),
                        font_id.clone(),
                        Color32::WHITE,
                    ));
                    let mut cjk_bounds = egui::Rect::NOTHING;
                    let mut latin_bounds = egui::Rect::NOTHING;
                    let mut cursor = 0usize;
                    if let Some(placed) = g_mixed.rows.first() {
                        for glyph in &placed.row.glyphs {
                            let y0 = placed.pos.y + glyph.pos.y + glyph.uv_rect.offset.y;
                            let h = glyph.uv_rect.size.y;
                            let r = egui::Rect::from_min_max(
                                egui::pos2(0.0, y0),
                                egui::pos2(1.0, y0 + h),
                            );
                            if cursor == 0 {
                                cjk_bounds = r;
                            } else {
                                latin_bounds = r;
                            }
                            cursor += 1;
                        }
                    }
                    let cc = if cjk_bounds.is_positive() {
                        cjk_bounds.center().y
                    } else {
                        g_cjk.mesh_bounds.center().y
                    };
                    let lc = if latin_bounds.is_positive() {
                        latin_bounds.center().y
                    } else {
                        g_latin.mesh_bounds.center().y
                    };
                    (cc, lc, g_mixed.size().y, g_latin.size().y)
                });
                let diff = (cjk_center - latin_center).abs();
                if diff > 0.75 || (mixed_row_h - latin_row_h).abs() > 0.5 {
                    failures.push(format!(
                        "{locale} ({family_name}) at {size}px: CJK centre {cjk_center:.2} vs Latin 'H' centre {latin_center:.2} diff={diff:.2}px; row_h mixed={mixed_row_h:.2} latin={latin_row_h:.2}"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "CJK vertical alignment failures:\n{}",
            failures.join("\n")
        );
    }
}
