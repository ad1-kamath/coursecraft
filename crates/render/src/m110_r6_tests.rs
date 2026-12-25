//! M110 r6: two-font script fallback rendering tests.
//!
//! Covers the root cause where `set_fonts_and_track` / `fonts_pending_apply`
//! checked `Arc::as_ptr` on an existing `font_data` entry, missing chain-only
//! updates and allowing `TextLayoutCache` to cache stale old-atlas galleys
//! under the new `font_epoch`.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_course::{Align, Autofit, Baseline, Course, Paragraph, VAlign};
use coursecraft_logic::{Input, Player};
use egui::{Color32, Pos2, Rect, vec2};

use crate::compose::ResolvedTextRun;
use crate::font::{
    IndexFontProvider, SystemFontProvider, font_epoch, fonts_pending_apply, install_course_fonts,
    install_fonts, set_system_font_provider,
};
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{
    OffscreenRenderer, RenderMode, RenderOptions, RgbaImage, encode_png,
    render_player_rgba_with_provider, render_slide_rgba_with_provider,
};
use crate::text_layout::{layout_text, set_text_language};

struct FontMap(HashMap<String, Arc<[u8]>>);

impl MediaSource for FontMap {
    fn get(&self, src: &str) -> MediaFetch {
        self.0
            .get(src)
            .cloned()
            .map_or(MediaFetch::Missing, MediaFetch::Ready)
    }
}

type BundledFamily = (
    &'static str,
    Option<(&'static str, &'static [u8], &'static [u8])>,
);

/// The 11 bundled open-font families (Inter is built into `coursecraft-render`;
/// the other 10 come from `crates/open-fonts`).
const ALL_11_FAMILIES: &[BundledFamily] = &[
    ("Inter", None),
    (
        "Carlito",
        Some((
            "carlito",
            include_bytes!("../../open-fonts/fonts/carlito/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/carlito/bold.ttf"),
        )),
    ),
    (
        "Gelasio",
        Some((
            "gelasio",
            include_bytes!("../../open-fonts/fonts/gelasio/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/gelasio/bold.ttf"),
        )),
    ),
    (
        "Lato",
        Some((
            "lato",
            include_bytes!("../../open-fonts/fonts/lato/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/lato/bold.ttf"),
        )),
    ),
    (
        "Liberation Sans",
        Some((
            "liberation-sans",
            include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/liberation-sans/bold.ttf"),
        )),
    ),
    (
        "Merriweather",
        Some((
            "merriweather",
            include_bytes!("../../open-fonts/fonts/merriweather/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/merriweather/bold.ttf"),
        )),
    ),
    (
        "Montserrat",
        Some((
            "montserrat",
            include_bytes!("../../open-fonts/fonts/montserrat/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/montserrat/bold.ttf"),
        )),
    ),
    (
        "Nunito",
        Some((
            "nunito",
            include_bytes!("../../open-fonts/fonts/nunito/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/nunito/bold.ttf"),
        )),
    ),
    (
        "Poppins",
        Some((
            "poppins",
            include_bytes!("../../open-fonts/fonts/poppins/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/poppins/bold.ttf"),
        )),
    ),
    (
        "Raleway",
        Some((
            "raleway",
            include_bytes!("../../open-fonts/fonts/raleway/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/raleway/bold.ttf"),
        )),
    ),
    (
        "Source Sans 3",
        Some((
            "source-sans-3",
            include_bytes!("../../open-fonts/fonts/source-sans-3/regular.ttf"),
            include_bytes!("../../open-fonts/fonts/source-sans-3/bold.ttf"),
        )),
    ),
];

const SCRIPT_SAMPLES: &[(&str, &str, &str, &str)] = &[
    (
        "latin",
        "en",
        "Safe work at height",
        "Check the ladder before use.",
    ),
    (
        "greek",
        "el",
        "Ασφαλής εργασία",
        "Ελέγξτε τη σκάλα πριν τη χρήση.",
    ),
    (
        "cyrillic",
        "ru",
        "Безопасная работа",
        "Проверьте лестницу перед работой.",
    ),
    (
        "arabic",
        "ar",
        "العمل الآمن على ارتفاع",
        "افحص السلم قبل استخدامه وثبته.",
    ),
    (
        "hebrew",
        "he",
        "עבודה בטוחה בגובה",
        "בדוק את הסולם לפני השימוש.",
    ),
    (
        "hindi",
        "hi",
        "ऊँचाई पर सुरक्षित कार्य",
        "उपयोग करने से पहले सीढ़ी की जाँच करें।",
    ),
    (
        "thai",
        "th",
        "การทำงานอย่างปลอดภัย",
        "ตรวจสอบบันไดก่อนใช้งานทุกครั้ง",
    ),
    (
        "japanese",
        "ja",
        "高所での安全な作業",
        "使用する前にはしごを点検してください。",
    ),
    (
        "korean",
        "ko",
        "고소 안전 작업",
        "사용하기 전에 사다리를 점검하세요.",
    ),
    (
        "chinese",
        "zh",
        "高空安全作业",
        "使用前请检查梯子并固定好。",
    ),
];

fn all_11_media_and_fonts_json() -> (FontMap, String) {
    let mut map: HashMap<String, Arc<[u8]>> = HashMap::new();
    let mut entries: Vec<String> = Vec::new();
    for &(family, files) in ALL_11_FAMILIES {
        if let Some((slug, reg, bold)) = files {
            let reg_src = format!("fonts/{slug}-regular.ttf");
            let bold_src = format!("fonts/{slug}-bold.ttf");
            map.insert(reg_src.clone(), Arc::from(reg));
            map.insert(bold_src.clone(), Arc::from(bold));
            entries.push(format!(
                r#"{{"family":{fam},"style":"regular","weight":400,"src":{src}}}"#,
                fam = serde_json::to_string(family).unwrap(),
                src = serde_json::to_string(&reg_src).unwrap(),
            ));
            entries.push(format!(
                r#"{{"family":{fam},"style":"bold","weight":700,"src":{src}}}"#,
                fam = serde_json::to_string(family).unwrap(),
                src = serde_json::to_string(&bold_src).unwrap(),
            ));
        }
    }
    (FontMap(map), format!("[{}]", entries.join(",")))
}

#[allow(clippy::too_many_arguments)]
fn two_font_course(
    fonts_json: &str,
    heading_family: &str,
    heading_weight: u16,
    body_family: &str,
    body_weight: u16,
    heading_text: &str,
    body1_text: &str,
    body2_text: Option<&str>,
    language: &str,
) -> Course {
    let body2_json = match body2_text {
        Some(t) => format!(
            r##",{{
              "id":"body2",
              "kind":{{"type":"text","text":{t_json},"runs":[{{"text":{t_json},"size":28,"color":"#111111","font":{bf_json},"weight":{body_weight}}}]}},
              "frame":{{"x":60,"y":360,"w":840,"h":120}}
            }}"##,
            t_json = serde_json::to_string(t).unwrap(),
            bf_json = serde_json::to_string(body_family).unwrap(),
        ),
        None => String::new(),
    };
    let json = format!(
        r##"{{
          "schema_version":1,"id":"c","title":"T","language":{lang_json},
          "slide_size":{{"w":960,"h":540}},
          "theme":{{"font":{bf_json},"heading_font":{hf_json},"background":"#ffffff","text":"#111111"}},
          "fonts":{fonts_json},
          "scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"S","objects":[
            {{
              "id":"heading",
              "kind":{{"type":"text","text":{h_json},"runs":[{{"text":{h_json},"size":44,"color":"#111111","font":{hf_json},"weight":{heading_weight}}}]}},
              "frame":{{"x":60,"y":40,"w":840,"h":100}}
            }},
            {{
              "id":"body1",
              "kind":{{"type":"text","text":{b1_json},"runs":[{{"text":{b1_json},"size":28,"color":"#111111","font":{bf_json},"weight":{body_weight}}}]}},
              "frame":{{"x":60,"y":180,"w":840,"h":140}}
            }}{body2_json}
          ]}}]}}]
        }}"##,
        lang_json = serde_json::to_string(language).unwrap(),
        hf_json = serde_json::to_string(heading_family).unwrap(),
        bf_json = serde_json::to_string(body_family).unwrap(),
        h_json = serde_json::to_string(heading_text).unwrap(),
        b1_json = serde_json::to_string(body1_text).unwrap(),
    );
    Course::from_json(&json).expect("course json parses")
}

fn dark_ink_pixels(img: &RgbaImage, y0: u32, y1: u32) -> usize {
    let mut count = 0usize;
    let y1 = y1.min(img.height);
    for y in y0.min(y1)..y1 {
        for x in 0..img.width {
            let idx = ((y * img.width + x) * 4) as usize;
            if img.pixels[idx] < 180 || img.pixels[idx + 1] < 180 || img.pixels[idx + 2] < 180 {
                count += 1;
            }
        }
    }
    count
}

/// Count pixels in `y0..y1` whose RGB channels differ by more than `tol`
/// (allowing ±2 for 1-LSB atlas UV bilinear interpolation differences when
/// glyphs pack at different coordinates in the font atlas).
fn diff_band(a: &RgbaImage, b: &RgbaImage, y0: u32, y1: u32, tol: u8) -> usize {
    let mut diff = 0usize;
    for y in y0..y1.min(a.height).min(b.height) {
        for x in 0..a.width.min(b.width) {
            let i = ((y * a.width + x) * 4) as usize;
            let j = ((y * b.width + x) * 4) as usize;
            if (0..4).any(|c| a.pixels[i + c].abs_diff(b.pixels[j + c]) > tol) {
                diff += 1;
            }
        }
    }
    diff
}

fn make_run(text: &str, font: &str, weight: u16, size: f32) -> ResolvedTextRun {
    ResolvedTextRun {
        text: text.to_owned(),
        size,
        color: Color32::BLACK,
        bold: weight >= 600,
        weight: Some(weight),
        italic: false,
        underline: false,
        font: Some(font.to_owned()),
        link: None,
        strikethrough: false,
        baseline: Baseline::Normal,
        letter_spacing: 0.0,
        highlight: None,
        shadow: false,
        caps: coursecraft_course::TextCaps::None,
        underline_style: None,
        underline_color: None,
    }
}

/// Core reproduction: regular-weight Gelasio headings over Source Sans 3 body
/// in Arabic, Japanese, Hindi and Thai (no theme pack), plus Poppins bold
/// headings over Inter body in Hindi (Kite two-cards/compare).
#[test]
fn m110_r6_two_fonts_fallback_pixels_match_reference() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());
    let opts = RenderOptions {
        width: 960,
        mode: RenderMode::Authoring,
        layers: Vec::new(),
        at_ms: None,
    };

    type ReproCase = (
        &'static str,
        &'static str,
        u16,
        &'static str,
        u16,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );
    let cases: &[ReproCase] = &[
        (
            "arabic",
            "Gelasio",
            400,
            "Source Sans 3",
            400,
            "العمل الآمن على ارتفاع",
            "افحص السلم قبل استخدامه وثبته على أرض مستوية.",
            "تأكد من ثبات الدرجات قبل الصعود.",
            "ar",
        ),
        (
            "japanese",
            "Gelasio",
            400,
            "Source Sans 3",
            400,
            "高所での安全な作業",
            "使用する前にはしごを点検し、平らな地面に固定してください。",
            "三点支持を守って登り降りしてください。",
            "ja",
        ),
        (
            "hindi",
            "Gelasio",
            400,
            "Source Sans 3",
            400,
            "ऊँचाई पर सुरक्षित कार्य",
            "उपयोग करने से पहले सीढ़ी की जाँच करें और समतल ज़मीन पर रखें।",
            "चढ़ते समय तीन बिंदुओं का संपर्क बनाए रखें।",
            "hi",
        ),
        (
            "thai",
            "Gelasio",
            400,
            "Source Sans 3",
            400,
            "การทำงานอย่างปลอดภัยบนที่สูง",
            "ตรวจสอบบันไดก่อนใช้งานและวางบนพื้นที่เรียบและมั่นคง",
            "รักษาจุดสัมผัสสามจุดขณะปีนขึ้นลงเสมอ",
            "th",
        ),
        (
            "kite-hindi",
            "Poppins",
            700,
            "Inter",
            400,
            "ऊँचाई पर सुरक्षित कार्य",
            "उपयोग करने से पहले सीढ़ी की जाँच करें और समतल ज़मीन पर रखें।",
            "चढ़ते समय तीन बिंदुओं का संपर्क बनाए रखें।",
            "hi",
        ),
    ];

    let save_dir = std::env::var("COURSECRAFT_R6_SAVE").ok();
    for &(name, hf, hw, bf, bw, h_text, b1_text, b2_text, lang) in cases {
        let c1 = two_font_course(&fonts_json, hf, hw, bf, bw, h_text, b1_text, None, lang);
        let img1 =
            render_slide_rgba_with_provider(&c1, "s0", &opts, &media, Some(provider.clone()))
                .expect("render 1");

        let c2 = two_font_course(
            &fonts_json,
            hf,
            hw,
            bf,
            bw,
            h_text,
            b1_text,
            Some(b2_text),
            lang,
        );
        let img2 =
            render_slide_rgba_with_provider(&c2, "s0", &opts, &media, Some(provider.clone()))
                .expect("render 2");

        let c_ref = two_font_course(
            &fonts_json,
            bf,
            bw,
            bf,
            bw,
            b2_text,
            b1_text,
            Some(b2_text),
            lang,
        );
        let img_ref =
            render_slide_rgba_with_provider(&c_ref, "s0", &opts, &media, Some(provider.clone()))
                .expect("render ref");

        assert!(
            dark_ink_pixels(&img2, 40, 140) > 500,
            "{name}: heading blank"
        );
        assert!(
            dark_ink_pixels(&img2, 180, 320) > 500,
            "{name}: body1 blank"
        );
        assert!(
            dark_ink_pixels(&img2, 360, 480) > 500,
            "{name}: body2 blank"
        );

        assert_eq!(
            diff_band(&img1, &img_ref, 180, 320, 2),
            0,
            "{name}: 1-box body1 pixels differ from single-font reference"
        );
        assert_eq!(
            diff_band(&img2, &img_ref, 180, 320, 2),
            0,
            "{name}: 2-box body1 pixels differ from single-font reference"
        );
        assert_eq!(
            diff_band(&img2, &img_ref, 360, 480, 2),
            0,
            "{name}: 2-box body2 pixels differ from single-font reference (garbled/blank text bug)"
        );

        if let Some(dir) = &save_dir {
            let dir = std::path::Path::new(dir);
            std::fs::create_dir_all(dir).expect("mkdir");
            std::fs::write(
                dir.join(format!("{name}-2box.png")),
                encode_png(&img2).expect("png"),
            )
            .expect("write");
            std::fs::write(
                dir.join(format!("{name}-ref.png")),
                encode_png(&img_ref).expect("png"),
            )
            .expect("write");
        }
    }
}

/// Every pair of the 11 bundled families (heading x body, regular and bold)
/// across all 10 scripts where a desktop fallback exists: verifies that
/// `fonts_pending_apply` never falsely reports applied on chain-only updates,
/// and that settled body galleys have identical glyph metrics and non-empty
/// atlas UV rects matching the single-font reference.
#[test]
fn m110_r6_all_eleven_bundled_families_all_pairs_and_scripts() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());

    // Combine all 10 scripts into one heading string and one body string so
    // every script with an installed fallback on this machine is exercised for
    // every single (heading, body, hw, bw) pair.
    let active_scripts: Vec<(&str, &str, &str, &str)> = SCRIPT_SAMPLES
        .iter()
        .copied()
        .filter(|(_, _, h, _)| {
            h.chars()
                .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
                .all(|c| {
                    coursecraft_media::text_metrics::bundled_fonts_can_draw(c)
                        || provider.covers_char(c, None)
                })
        })
        .collect();
    // A Mac always has fonts for most scripts; a bare Linux or Windows runner may
    // have little beyond what is bundled.
    let expected = if cfg!(target_os = "macos") { 8 } else { 3 };
    assert!(
        active_scripts.len() >= expected,
        "expected at least {expected} scripts covered, got {}",
        active_scripts.len()
    );

    let all_scripts_h: String = active_scripts
        .iter()
        .map(|(_, _, h, _)| *h)
        .collect::<Vec<_>>()
        .join(" ");
    let all_scripts_b1: String = active_scripts
        .iter()
        .map(|(_, _, _, b)| *b)
        .collect::<Vec<_>>()
        .join(" ");
    let all_scripts_b2: String = active_scripts
        .iter()
        .rev()
        .map(|(_, _, _, b)| *b)
        .collect::<Vec<_>>()
        .join(" ");

    let course_json = format!(
        r#"{{"schema_version":1,"id":"all11","title":"T","slide_size":{{"w":1280,"h":720}},
          "fonts":{fonts_json},
          "scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"S","objects":[]}}]}}]}}"#
    );
    let course = Course::from_json(&course_json).expect("course parses");
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 400.0));
    let raw = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };

    // Build single-font reference metrics for each (body_family, body_weight)
    // in the same body1 -> body2 script discovery order.
    let mut ref_metrics: HashMap<(&str, u16), (usize, f32)> = HashMap::new();
    let ref_ctx = egui::Context::default();
    install_fonts(&ref_ctx);
    set_system_font_provider(&ref_ctx, Some(provider.clone()));
    install_course_fonts(&ref_ctx, &course, &media);
    ref_ctx
        .run_pass(raw.clone(), |_| {})
        .drop_without_applying_deltas();
    for &(bf, _) in ALL_11_FAMILIES {
        for bw in [400u16, 700u16] {
            let run_b1 = [make_run(&all_scripts_b1, bf, bw, 20.0)];
            let run_b2 = [make_run(&all_scripts_b2, bf, bw, 20.0)];
            // Pass 1: discover coverage (body1 then body2); Pass 2+: settled layout.
            for _ in 0..4 {
                let mut settled = false;
                let mut info = (0usize, 0.0f32);
                ref_ctx
                    .run_pass(raw.clone(), |ctx| {
                        let _ = layout_text(
                            ctx,
                            rect,
                            1.0,
                            &run_b1,
                            &[Paragraph::default()],
                            Align::Left,
                            VAlign::Top,
                            Autofit::None,
                        );
                        let laid = layout_text(
                            ctx,
                            rect,
                            1.0,
                            &run_b2,
                            &[Paragraph::default()],
                            Align::Left,
                            VAlign::Top,
                            Autofit::None,
                        );
                        let glyphs: usize = laid
                            .paragraphs
                            .iter()
                            .flat_map(|p| p.galley.rows.iter())
                            .map(|r| r.glyphs.len())
                            .sum();
                        info = (glyphs, laid.width);
                        settled = !fonts_pending_apply(ctx);
                    })
                    .drop_without_applying_deltas();
                if settled {
                    ref_metrics.insert((bf, bw), info);
                    break;
                }
            }
        }
    }

    // Now test ALL 11x11 family pairs (including regular/regular, bold/regular,
    // regular/bold, bold/bold) on fresh contexts so heading always installs the
    // coverage face first and body reuses its font_data key on the same pass!
    let mut checked_pairs = 0usize;
    for &(hf, _) in ALL_11_FAMILIES {
        for &(bf, _) in ALL_11_FAMILIES {
            if hf == bf {
                continue;
            }
            // Test all 4 weight combinations for the first 3 families, and
            // (400,400) + (700,400) for all 110 pairs to keep runtime fast.
            let weight_combos: &[(u16, u16)] = if matches!(hf, "Inter" | "Gelasio" | "Poppins") {
                &[(400, 400), (700, 400), (400, 700), (700, 700)]
            } else {
                &[(400, 400), (700, 400)]
            };
            for &(hw, bw) in weight_combos {
                let ctx = egui::Context::default();
                install_fonts(&ctx);
                set_system_font_provider(&ctx, Some(provider.clone()));
                install_course_fonts(&ctx, &course, &media);
                ctx.run_pass(raw.clone(), |_| {})
                    .drop_without_applying_deltas();

                let run_h = [make_run(&all_scripts_h, hf, hw, 28.0)];
                let run_b1 = [make_run(&all_scripts_b1, bf, bw, 20.0)];
                let run_b2 = [make_run(&all_scripts_b2, bf, bw, 20.0)];

                // Pass 1: heading lays out (sets used_since_begin_pass), then body1
                // triggers coverage reuse, then body2 lays out in the same pass.
                ctx.run_pass(raw.clone(), |ctx| {
                    let _ = layout_text(
                        ctx,
                        rect,
                        1.0,
                        &run_h,
                        &[Paragraph::default()],
                        Align::Left,
                        VAlign::Top,
                        Autofit::None,
                    );
                    let _ = layout_text(
                        ctx,
                        rect,
                        1.0,
                        &run_b1,
                        &[Paragraph::default()],
                        Align::Left,
                        VAlign::Top,
                        Autofit::None,
                    );
                    let _ = layout_text(
                        ctx,
                        rect,
                        1.0,
                        &run_b2,
                        &[Paragraph::default()],
                        Align::Left,
                        VAlign::Top,
                        Autofit::None,
                    );
                })
                .drop_without_applying_deltas();

                // Pass 2: fonts are applied; body2 must NOT return a stale cached galley.
                let mut b2_info = (0usize, 0.0f32);
                let mut b2_has_visible_uv = false;
                ctx.run_pass(raw.clone(), |ctx| {
                    let laid = layout_text(
                        ctx,
                        rect,
                        1.0,
                        &run_b2,
                        &[Paragraph::default()],
                        Align::Left,
                        VAlign::Top,
                        Autofit::None,
                    );
                    let glyphs: usize = laid
                        .paragraphs
                        .iter()
                        .flat_map(|p| p.galley.rows.iter())
                        .map(|r| r.glyphs.len())
                        .sum();
                    b2_has_visible_uv = laid
                        .paragraphs
                        .iter()
                        .flat_map(|p| p.galley.rows.iter())
                        .flat_map(|r| r.glyphs.iter())
                        .any(|g| !g.uv_rect.is_nothing());
                    b2_info = (glyphs, laid.width);
                })
                .drop_without_applying_deltas();

                let expected = ref_metrics[&(bf, bw)];
                assert!(
                    b2_has_visible_uv,
                    "pair ({hf}:{hw}, {bf}:{bw}): body2 has no visible glyph UVs"
                );
                assert_eq!(
                    b2_info.0, expected.0,
                    "pair ({hf}:{hw}, {bf}:{bw}): body2 glyph count mismatch ({} vs {})",
                    b2_info.0, expected.0
                );
                assert!(
                    (b2_info.1 - expected.1).abs() < 0.5,
                    "pair ({hf}:{hw}, {bf}:{bw}): body2 width mismatch ({} vs {})",
                    b2_info.1,
                    expected.1
                );
                checked_pairs += 1;
            }
        }
    }
    assert!(checked_pairs >= 280, "checked {checked_pairs} pairs");

    // Also verify pixel-exact rendering across every active script individually
    // for Gelasio 400 + Source Sans 3 400.
    let opts = RenderOptions {
        width: 960,
        mode: RenderMode::Authoring,
        layers: Vec::new(),
        at_ms: None,
    };
    for &(script, lang, h_text, b_text) in &active_scripts {
        let c = two_font_course(
            &fonts_json,
            "Gelasio",
            400,
            "Source Sans 3",
            400,
            h_text,
            b_text,
            Some(b_text),
            lang,
        );
        let img = render_slide_rgba_with_provider(&c, "s0", &opts, &media, Some(provider.clone()))
            .expect("render script");
        let c_ref = two_font_course(
            &fonts_json,
            "Source Sans 3",
            400,
            "Source Sans 3",
            400,
            b_text,
            b_text,
            Some(b_text),
            lang,
        );
        let img_ref =
            render_slide_rgba_with_provider(&c_ref, "s0", &opts, &media, Some(provider.clone()))
                .expect("render ref");
        assert_eq!(
            diff_band(&img, &img_ref, 360, 480, 2),
            0,
            "script {script}: body2 pixels differ from reference"
        );
    }
}

/// Text runs that mix multiple scripts within the same text box across two fonts.
#[test]
fn m110_r6_mixed_script_runs_two_fonts() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());
    let opts = RenderOptions {
        width: 960,
        mode: RenderMode::Authoring,
        layers: Vec::new(),
        at_ms: None,
    };
    let mixed_h = "Safety العمل 安全 सुरक्षा ปลอดภัย";
    let mixed_b1 = "Step 1: افحص السلم • はしご点検 • सीढ़ी जाँच";
    let mixed_b2 = "Step 2: تأكد من الثبات • 三点支持 • ตรวจสอบ";

    let c = two_font_course(
        &fonts_json,
        "Gelasio",
        400,
        "Source Sans 3",
        400,
        mixed_h,
        mixed_b1,
        Some(mixed_b2),
        "en",
    );
    let img = render_slide_rgba_with_provider(&c, "s0", &opts, &media, Some(provider.clone()))
        .expect("render mixed");
    let c_ref = two_font_course(
        &fonts_json,
        "Source Sans 3",
        400,
        "Source Sans 3",
        400,
        "Reference",
        mixed_b1,
        Some(mixed_b2),
        "en",
    );
    let img_ref =
        render_slide_rgba_with_provider(&c_ref, "s0", &opts, &media, Some(provider.clone()))
            .expect("render mixed ref");

    assert!(dark_ink_pixels(&img, 360, 480) > 400);
    assert_eq!(diff_band(&img, &img_ref, 180, 320, 2), 0);
    assert_eq!(diff_band(&img, &img_ref, 360, 480, 2), 0);
}

/// Text that changes on screen via a variable in the player (Latin -> Arabic ->
/// Hindi -> Japanese -> Thai) using two course fonts on a persistent context.
#[test]
fn m110_r6_variable_text_changes_on_screen() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());

    let course_json = format!(
        r##"{{
          "schema_version":1,"id":"vars","title":"T","slide_size":{{"w":960,"h":540}},
          "theme":{{"font":"Source Sans 3","heading_font":"Gelasio","background":"#ffffff","text":"#111111"}},
          "fonts":{fonts_json},
          "variables":[
            {{"name":"h","value":"Initial Title"}},
            {{"name":"b","value":"Initial Body"}}
          ],
          "scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"S","objects":[
            {{"id":"heading","kind":{{"type":"text","text":"%h%","runs":[{{"text":"%h%","size":44,"color":"#111111","font":"Gelasio","weight":400}}]}},"frame":{{"x":60,"y":40,"w":840,"h":100}}}},
            {{"id":"body1","kind":{{"type":"text","text":"%b%","runs":[{{"text":"%b%","size":28,"color":"#111111","font":"Source Sans 3","weight":400}}]}},"frame":{{"x":60,"y":180,"w":840,"h":140}}}},
            {{"id":"body2","kind":{{"type":"text","text":"%b%","runs":[{{"text":"%b%","size":28,"color":"#111111","font":"Source Sans 3","weight":400}}]}},"frame":{{"x":60,"y":360,"w":840,"h":120}}}}
          ],"triggers":[
            {{"when":{{"event":"click","object":"btn_ar"}},"action":{{"action":"set_variable","variable":"h","value":"العمل الآمن"}}}},
            {{"when":{{"event":"click","object":"btn_ar"}},"action":{{"action":"set_variable","variable":"b","value":"افحص السلم قبل استخدامه"}}}},
            {{"when":{{"event":"click","object":"btn_hi"}},"action":{{"action":"set_variable","variable":"h","value":"ऊँचाई पर कार्य"}}}},
            {{"when":{{"event":"click","object":"btn_hi"}},"action":{{"action":"set_variable","variable":"b","value":"उपयोग से पहले जाँच करें"}}}}
          ]}}]}}]
        }}"##
    );
    let mut course = Course::from_json(&course_json).expect("var course parses");
    // Add invisible click targets for the two variable transitions.
    course.scenes[0].slides[0].objects.push(
        serde_json::from_str(
            r#"{"id":"btn_ar","kind":{"type":"hotspot"},"frame":{"x":0,"y":0,"w":10,"h":10}}"#,
        )
        .unwrap(),
    );
    course.scenes[0].slides[0].objects.push(
        serde_json::from_str(
            r#"{"id":"btn_hi","kind":{"type":"hotspot"},"frame":{"x":10,"y":0,"w":10,"h":10}}"#,
        )
        .unwrap(),
    );

    let play = course.for_play();
    let mut player = Player::new(&play).expect("playable");
    player.handle(&Input::Start);

    // Persistent OffscreenRenderer simulates live player frames sharing one egui::Context.
    let mut renderer = OffscreenRenderer::new();
    renderer.set_system_font_provider(Some(provider.clone()));

    let _ = renderer
        .render_player(&player, 960, &[], &media, Some(0.0))
        .expect("initial frame");

    for (btn, b_text) in [
        ("btn_ar", "افحص السلم قبل استخدامه"),
        ("btn_hi", "उपयोग से पहले जाँच करें"),
    ] {
        player.handle(&Input::Click {
            object: btn.to_owned(),
        });
        let img = renderer
            .render_player(&player, 960, &[], &media, Some(0.0))
            .expect("after var change");
        let img_fresh = render_player_rgba_with_provider(
            &player,
            960,
            &[],
            &media,
            Some(0.0),
            Some(provider.clone()),
        )
        .expect("fresh player render");
        assert!(dark_ink_pixels(img, 360, 480) > 300, "{btn}: body2 blank");
        assert_eq!(
            diff_band(img, &img_fresh, 180, 480, 2),
            0,
            "{btn}: persistent renderer differs from fresh render after variable change to {b_text}"
        );
    }
}

/// Embedded course fonts with NO system font provider (the exact web/wasm player
/// configuration): Gelasio + Poppins (neither covers Cyrillic) paired with
/// Source Sans 3 (embedded, covers Cyrillic). `reuse_course_faces` adds
/// `course-font-*` to both Latin-only families without inserting any new
/// `font_data` entry; previously `marker_key` fell back to `"inter_regular"`
/// with an unchanged `Arc` pointer, poisoning `TextLayoutCache`.
#[test]
fn m110_r6_embedded_course_fonts_reuse_no_provider_wasm_path() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let opts = RenderOptions {
        width: 960,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(0),
    };

    // Heading: Gelasio (no Cyrillic), Body: Poppins (no Cyrillic), plus
    // Source Sans 3 embedded in the course (has Cyrillic). No SystemFontProvider!
    let c = two_font_course(
        &fonts_json,
        "Gelasio",
        400,
        "Poppins",
        400,
        "Безопасная работа на высоте",
        "Проверьте лестницу перед использованием.",
        Some("Держите три точки опоры при подъёме."),
        "ru",
    );
    let img = render_slide_rgba_with_provider(&c, "s0", &opts, &media, None).expect("wasm render");

    let c_ref = two_font_course(
        &fonts_json,
        "Poppins",
        400,
        "Poppins",
        400,
        "Держите три точки опоры при подъёме.",
        "Проверьте лестницу перед использованием.",
        Some("Держите три точки опоры при подъёме."),
        "ru",
    );
    let img_ref =
        render_slide_rgba_with_provider(&c_ref, "s0", &opts, &media, None).expect("ref render");

    assert!(dark_ink_pixels(&img, 40, 140) > 400);
    assert!(dark_ink_pixels(&img, 180, 320) > 400);
    assert!(dark_ink_pixels(&img, 360, 480) > 400);
    assert_eq!(
        diff_band(&img, &img_ref, 360, 480, 2),
        0,
        "wasm/no-provider course-font reuse must match single-font reference"
    );
}

/// Opening slides in either order (Slide 1 heading-only -> Slide 2 two body
/// boxes, or Slide 2 -> Slide 1) on one persistent renderer produces identical
/// pixels, matching editor canvas, thumbnails, preview, and player navigation.
#[test]
fn m110_r6_slide_open_order_persistent_context() {
    let (media, fonts_json) = all_11_media_and_fonts_json();
    let provider: Arc<dyn SystemFontProvider> = Arc::new(IndexFontProvider::desktop().clone());

    let json = format!(
        r##"{{
          "schema_version":1,"id":"order","title":"T","language":"ar",
          "slide_size":{{"w":960,"h":540}},
          "theme":{{"font":"Source Sans 3","heading_font":"Gelasio","background":"#ffffff","text":"#111111"}},
          "fonts":{fonts_json},
          "scenes":[{{"id":"sc0","title":"S","slides":[
            {{"id":"s1","title":"S1","objects":[
              {{"id":"h","kind":{{"type":"text","text":"العمل الآمن على ارتفاع","runs":[{{"text":"العمل الآمن على ارتفاع","size":44,"color":"#111111","font":"Gelasio","weight":400}}]}},"frame":{{"x":60,"y":40,"w":840,"h":100}}}}
            ]}},
            {{"id":"s2","title":"S2","objects":[
              {{"id":"b1","kind":{{"type":"text","text":"افحص السلم قبل استخدامه.","runs":[{{"text":"افحص السلم قبل استخدامه.","size":28,"color":"#111111","font":"Source Sans 3","weight":400}}]}},"frame":{{"x":60,"y":180,"w":840,"h":120}}}},
              {{"id":"b2","kind":{{"type":"text","text":"تأكد من ثبات الدرجات قبل الصعود.","runs":[{{"text":"تأكد من ثبات الدرجات قبل الصعود.","size":28,"color":"#111111","font":"Source Sans 3","weight":400}}]}},"frame":{{"x":60,"y":340,"w":840,"h":120}}}}
            ]}}
          ]}}]
        }}"##
    );
    let course = Course::from_json(&json).expect("course parses");
    let play = course.for_play();

    // Order A: s1 first, then s2.
    let mut p_ab = Player::new(&play).expect("playable");
    p_ab.handle(&Input::Start);
    p_ab.handle(&Input::Jump {
        slide: "s1".to_owned(),
    });
    let mut r_ab = OffscreenRenderer::new();
    r_ab.set_system_font_provider(Some(provider.clone()));
    let s1_ab = r_ab
        .render_player(&p_ab, 960, &[], &media, Some(0.0))
        .unwrap()
        .clone();
    p_ab.handle(&Input::Jump {
        slide: "s2".to_owned(),
    });
    let s2_ab = r_ab
        .render_player(&p_ab, 960, &[], &media, Some(0.0))
        .unwrap()
        .clone();

    // Order B: s2 first, then s1.
    let mut p_ba = Player::new(&play).expect("playable");
    p_ba.handle(&Input::Start);
    p_ba.handle(&Input::Jump {
        slide: "s2".to_owned(),
    });
    let mut r_ba = OffscreenRenderer::new();
    r_ba.set_system_font_provider(Some(provider.clone()));
    let s2_ba = r_ba
        .render_player(&p_ba, 960, &[], &media, Some(0.0))
        .unwrap()
        .clone();
    p_ba.handle(&Input::Jump {
        slide: "s1".to_owned(),
    });
    let s1_ba = r_ba
        .render_player(&p_ba, 960, &[], &media, Some(0.0))
        .unwrap()
        .clone();

    assert_eq!(
        diff_band(&s1_ab, &s1_ba, 0, 540, 2),
        0,
        "s1 differs by open order"
    );
    assert_eq!(
        diff_band(&s2_ab, &s2_ba, 0, 540, 2),
        0,
        "s2 differs by open order"
    );
    assert!(dark_ink_pixels(&s2_ab, 340, 460) > 400);

    // Direct unit check: chain-only update still reports `fonts_pending_apply == true`
    // within the same pass after text has already been laid out.
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    set_system_font_provider(&ctx, Some(provider));
    set_text_language(&ctx, Some("ar"));
    install_course_fonts(&ctx, &course, &media);
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0));
    let raw = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };
    ctx.run_pass(raw.clone(), |_| {})
        .drop_without_applying_deltas();
    let mut pending_after_second_family = false;
    let mut epoch_after_second = 0;
    ctx.run_pass(raw, |ctx| {
        let _ = layout_text(
            ctx,
            rect,
            1.0,
            &[make_run("العمل", "Gelasio", 400, 24.0)],
            &[Paragraph::default()],
            Align::Left,
            VAlign::Top,
            Autofit::None,
        );
        let before = font_epoch(ctx);
        let _ = layout_text(
            ctx,
            rect,
            1.0,
            &[make_run("افحص", "Source Sans 3", 400, 24.0)],
            &[Paragraph::default()],
            Align::Left,
            VAlign::Top,
            Autofit::None,
        );
        epoch_after_second = font_epoch(ctx);
        assert!(epoch_after_second > before);
        pending_after_second_family = fonts_pending_apply(ctx);
    })
    .drop_without_applying_deltas();
    assert!(
        pending_after_second_family,
        "chain-only coverage update deferred to next pass must report fonts_pending_apply == true"
    );
}
