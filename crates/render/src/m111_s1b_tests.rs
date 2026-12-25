//! M111 s1b: large installed font loading (regular + bold CJK UI fonts),
//! regional CJK slide preference, s1b sample sheet redraw, and CJK slide PNG.

use std::sync::Arc;

use coursecraft_course::{Course, FontStyle};
use egui::FontFamily;

use crate::font::{
    CoveringFace, SystemFontData, SystemFontProvider, UiLocaleFontStatus, active_font_defs,
    install_course_fonts, install_fonts, install_ui_locale_font_with_provider,
};
use crate::media::{MediaFetch, MediaSource};

struct EmptyMedia;

impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn family_chain(ctx: &egui::Context, family: &FontFamily) -> Vec<String> {
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();
    active_font_defs(ctx)
        .and_then(|defs| defs.families.get(family).cloned())
        .unwrap_or_default()
}

type SeenPrefers = Arc<std::sync::Mutex<Vec<(String, Option<String>, u16)>>>;

struct StyledCjkProvider {
    has_bold: bool,
    seen_prefers: SeenPrefers,
}

impl SystemFontProvider for StyledCjkProvider {
    fn load_face(&self, _family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        None
    }

    fn face_covering_all_weighted_for_lang(
        &self,
        _chars: &[char],
        prefer: Option<&str>,
        lang: Option<&str>,
        weight: u16,
        _italic: bool,
    ) -> Option<CoveringFace> {
        if let Ok(mut seen) = self.seen_prefers.lock() {
            seen.push((
                prefer.unwrap_or("").to_owned(),
                lang.map(str::to_owned),
                weight,
            ));
        }
        if weight >= 600 {
            if !self.has_bold {
                return None;
            }
            return Some(CoveringFace {
                family: "Fake CJK Bold".to_owned(),
                weight: 700,
                italic: false,
                data: SystemFontData {
                    bytes: Arc::from(coursecraft_media::text_metrics::INTER_BOLD),
                    face_index: 0,
                },
            });
        }
        Some(CoveringFace {
            family: "Fake CJK Regular".to_owned(),
            weight: 400,
            italic: false,
            data: SystemFontData {
                bytes: Arc::from(coursecraft_media::text_metrics::INTER_REGULAR),
                face_index: 0,
            },
        })
    }
}

#[test]
fn m111_s1b_ui_locale_font_loads_regular_and_bold() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let provider = StyledCjkProvider {
        has_bold: true,
        seen_prefers: Arc::clone(&seen),
    };
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "zh-HK", Some(&provider)),
        UiLocaleFontStatus::Loaded("Fake CJK Regular".to_owned())
    );
    // Both regular (400) and bold (700) were queried with zh-HK preference.
    let calls = seen.lock().expect("lock").clone();
    assert!(
        calls
            .iter()
            .any(|(_, lang, w)| lang.as_deref() == Some("zh-HK") && *w == 400),
        "expected regular zh-HK lookup: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|(_, lang, w)| lang.as_deref() == Some("zh-HK") && *w == 700),
        "expected bold zh-HK lookup: {calls:?}"
    );
    for fam in ["ui", "ui-medium", "ui-italic"] {
        let chain = family_chain(&ctx, &FontFamily::Name(fam.into()));
        assert!(
            chain.iter().any(|k| k == "ui_locale_cjk"),
            "{fam} must include regular CJK font: {chain:?}"
        );
        assert!(
            !chain.iter().any(|k| k == "ui_locale_cjk_bold"),
            "{fam} must not include bold CJK font: {chain:?}"
        );
    }
    for fam in ["ui-semibold", "ui-bold", "ui-bold-italic"] {
        let chain = family_chain(&ctx, &FontFamily::Name(fam.into()));
        assert!(
            chain.iter().any(|k| k == "ui_locale_cjk_bold"),
            "{fam} must include bold CJK font: {chain:?}"
        );
    }
    // Slide chains stay isolated from both regular and bold UI locale fonts.
    for slide_fam in ["inter", "inter-bold"] {
        let chain = family_chain(&ctx, &FontFamily::Name(slide_fam.into()));
        assert!(
            !chain
                .iter()
                .any(|k| k == "ui_locale_cjk" || k == "ui_locale_cjk_bold"),
            "{slide_fam} must stay free of UI locale fonts: {chain:?}"
        );
    }

    // When no bold face is installed, bold UI families fall back to regular.
    let reg_only_provider = StyledCjkProvider {
        has_bold: false,
        seen_prefers: Arc::new(std::sync::Mutex::new(Vec::new())),
    };
    assert_eq!(
        install_ui_locale_font_with_provider(&ctx, "ko", Some(&reg_only_provider)),
        UiLocaleFontStatus::Loaded("Fake CJK Regular".to_owned())
    );
    let bold_chain = family_chain(&ctx, &FontFamily::Name("ui-bold".into()));
    assert!(bold_chain.iter().any(|k| k == "ui_locale_cjk"));
    assert!(!bold_chain.iter().any(|k| k == "ui_locale_cjk_bold"));
}

#[test]
fn m111_s1b_course_language_forwarded_to_provider() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let course = Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"T","language":"zh-Hant","slide_size":{"w":1280,"h":720},
          "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
    )
    .expect("course parses");
    install_course_fonts(&ctx, &course, &EmptyMedia);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let provider = Arc::new(StyledCjkProvider {
        has_bold: true,
        seen_prefers: Arc::clone(&seen),
    });
    crate::font::set_system_font_provider(&ctx, Some(provider));
    crate::font::ensure_family_coverage(&ctx, &FontFamily::Name("inter".into()), "儲存並發布");
    let calls = seen.lock().expect("lock").clone();
    assert!(
        calls
            .iter()
            .any(|(_, lang, _)| lang.as_deref() == Some("zh-Hant")),
        "expected course language zh-Hant passed to provider: {calls:?}"
    );
}

#[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
mod pics {
    use super::*;
    use egui::{Color32, FontId, Rect, epaint::text::LayoutJob, pos2, vec2};

    use crate::font::{IndexFontProvider, install_ui_locale_font};
    use crate::offscreen::{
        RenderMode, RenderOptions, encode_png, render_slide_rgba_with_provider, render_ui,
    };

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
                    pos2(16.0, 20.0),
                    egui::Align2::LEFT_CENTER,
                    "Locale",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    pos2(220.0, 20.0),
                    egui::Align2::LEFT_CENTER,
                    "Regular (400)",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    pos2(720.0, 20.0),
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
                        pos2(16.0, y),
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
                    reg_job.wrap.max_width = 480.0;
                    let reg_galley = painter.layout_job(reg_job);
                    painter.galley(pos2(220.0, y - reg_galley.size().y * 0.5), reg_galley, fg);

                    let mut bold_job = LayoutJob::single_section(
                        sample.to_owned(),
                        egui::TextFormat::simple(
                            FontId::new(15.0, FontFamily::Name("ui-bold".into())),
                            fg,
                        ),
                    );
                    bold_job.wrap.max_width = 490.0;
                    let bold_galley = painter.layout_job(bold_job);
                    painter.galley(pos2(720.0, y - bold_galley.size().y * 0.5), bold_galley, fg);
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
            ("bn  prokash", "প্র ক্র ত্র র্ম স্ট প্রকাশ"),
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
        let width = 1040u32;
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
                        pos2(16.0, y),
                        egui::Align2::LEFT_CENTER,
                        *label,
                        FontId::new(13.0, FontFamily::Name("ui-medium".into())),
                        muted,
                    );
                    painter.text(
                        pos2(180.0, y),
                        egui::Align2::LEFT_CENTER,
                        *text,
                        FontId::new(26.0, FontFamily::Name("ui".into())),
                        fg,
                    );
                    painter.text(
                        pos2(600.0, y),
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

    fn write_cjk_slide(out_path: &std::path::Path) {
        let course = Course::from_json(
            r##"{
              "schema_version": 1,
              "id": "m111-s1b-cjk-slide",
              "title": "CJK Slide",
              "slide_size": {"w": 1280, "h": 720},
              "scenes": [{
                "id": "sc0",
                "title": "Scene 1",
                "slides": [{
                  "id": "s0",
                  "title": "CJK Fonts",
                  "background": "#FFFFFF",
                  "objects": [
                    {"id":"title","kind":{"type":"text","text":"Slide text — Simplified & Traditional Chinese, Japanese, Korean","style":{"size":24,"bold":true,"color":"#18181B"}},"frame":{"x":48,"y":36,"w":1184,"h":48}},
                    {"id":"zh-s-lbl","kind":{"type":"text","text":"zh-Hans (Simplified Chinese)","style":{"size":16,"color":"#52525B"}},"frame":{"x":48,"y":116,"w":420,"h":30}},
                    {"id":"zh-s-reg","kind":{"type":"text","text":"保存并发布您的课程设置打开","style":{"size":32,"bold":false,"color":"#18181B"}},"frame":{"x":48,"y":152,"w":560,"h":56}},
                    {"id":"zh-s-bld","kind":{"type":"text","text":"保存并发布您的课程设置打开","style":{"size":32,"bold":true,"color":"#18181B"}},"frame":{"x":648,"y":152,"w":560,"h":56}},

                    {"id":"zh-t-lbl","kind":{"type":"text","text":"zh-Hant (Traditional Chinese)","style":{"size":16,"color":"#52525B"}},"frame":{"x":48,"y":256,"w":420,"h":30}},
                    {"id":"zh-t-reg","kind":{"type":"text","text":"儲存並發布您的課程設定開啟","style":{"size":32,"bold":false,"color":"#18181B"}},"frame":{"x":48,"y":292,"w":560,"h":56}},
                    {"id":"zh-t-bld","kind":{"type":"text","text":"儲存並發布您的課程設定開啟","style":{"size":32,"bold":true,"color":"#18181B"}},"frame":{"x":648,"y":292,"w":560,"h":56}},

                    {"id":"ja-lbl","kind":{"type":"text","text":"ja (Japanese)","style":{"size":16,"color":"#52525B"}},"frame":{"x":48,"y":396,"w":420,"h":30}},
                    {"id":"ja-reg","kind":{"type":"text","text":"コースを保存して公開します。","style":{"size":32,"bold":false,"color":"#18181B"}},"frame":{"x":48,"y":432,"w":560,"h":56}},
                    {"id":"ja-bld","kind":{"type":"text","text":"コースを保存して公開します。","style":{"size":32,"bold":true,"color":"#18181B"}},"frame":{"x":648,"y":432,"w":560,"h":56}},

                    {"id":"ko-lbl","kind":{"type":"text","text":"ko (Korean)","style":{"size":16,"color":"#52525B"}},"frame":{"x":48,"y":536,"w":420,"h":30}},
                    {"id":"ko-reg","kind":{"type":"text","text":"코스를 저장하고 게시합니다.","style":{"size":32,"bold":false,"color":"#18181B"}},"frame":{"x":48,"y":572,"w":560,"h":56}},
                    {"id":"ko-bld","kind":{"type":"text","text":"코스를 저장하고 게시합니다.","style":{"size":32,"bold":true,"color":"#18181B"}},"frame":{"x":648,"y":572,"w":560,"h":56}}
                  ]
                }]
              }]
            }"##,
        )
        .expect("course parses");
        let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());
        let opts = RenderOptions {
            width: 1280,
            mode: RenderMode::Authoring,
            layers: Vec::new(),
            at_ms: None,
        };
        let img =
            render_slide_rgba_with_provider(&course, "s0", &opts, &EmptyMedia, Some(provider))
                .expect("render cjk slide");
        let png = encode_png(&img).expect("encode slide png");
        std::fs::write(out_path, png).expect("write slide png");
    }

    #[test]
    fn m111_s1b_render_pics_and_cjk_slide() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s1b");
        std::fs::create_dir_all(&dir).expect("create s1b pics dir");
        write_sample_sheet(false, &dir.join("samples_light.png"));
        write_sample_sheet(true, &dir.join("samples_dark.png"));
        write_shaping_detail(false, &dir.join("shaping_detail_light.png"));
        write_shaping_detail(true, &dir.join("shaping_detail_dark.png"));
        write_cjk_slide(&dir.join("slide_cjk_light.png"));
        for name in [
            "samples_light.png",
            "samples_dark.png",
            "shaping_detail_light.png",
            "shaping_detail_dark.png",
            "slide_cjk_light.png",
        ] {
            let meta = std::fs::metadata(dir.join(name)).expect("png exists");
            assert!(meta.len() > 1000, "{name} should be a non-trivial PNG");
        }
    }
}
