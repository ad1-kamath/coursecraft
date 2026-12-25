//! M111 s1d: in-memory removal of `bng2` `vatu` lookups from the interface
//! fallback font to work around `harfrust 0.12.0`'s `zero_context` fault.

use crate::font::{find_bng2_vatu_patch, sfnt_table_entry, without_bng2_vatu};

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// Build a minimal valid single-font SFNT containing only a `GSUB` table (and
/// optionally a minimal `head` table) for testing bounds and sharing checks.
fn build_sfnt_with_gsub(gsub: &[u8], include_head: bool) -> Vec<u8> {
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    if include_head {
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        tables.push((b"head", head));
    }
    tables.push((b"GSUB", gsub.to_vec()));

    let mut out = Vec::new();
    push_u32(&mut out, 0x0001_0000);
    push_u16(&mut out, tables.len() as u16);
    push_u16(&mut out, 16);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);

    let mut next_off = 12 + tables.len() * 16;
    for (tag, data) in &tables {
        out.extend_from_slice(*tag);
        push_u32(&mut out, 0);
        push_u32(&mut out, next_off as u32);
        push_u32(&mut out, data.len() as u32);
        next_off += (data.len() + 3) & !3;
    }
    for (_, data) in &tables {
        out.extend_from_slice(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    out
}

struct SyntheticGsub {
    include_bng2: bool,
    include_vatu: bool,
    vatu_lookup_count: u16,
    share_index_with_other_script: bool,
    share_table_with_other_feature: bool,
    mark_vatu_required: bool,
    minor_version: u16,
    feature_variations_off: u32,
}

impl Default for SyntheticGsub {
    fn default() -> Self {
        Self {
            include_bng2: true,
            include_vatu: true,
            vatu_lookup_count: 1,
            share_index_with_other_script: false,
            share_table_with_other_feature: false,
            mark_vatu_required: false,
            minor_version: 0,
            feature_variations_off: 0,
        }
    }
}

/// Build a minimal GSUB table with configurable scripts, features, and
/// optional sharing/required-feature flags.
fn build_synthetic_gsub(spec: SyntheticGsub) -> Vec<u8> {
    let SyntheticGsub {
        include_bng2,
        include_vatu,
        vatu_lookup_count,
        share_index_with_other_script,
        share_table_with_other_feature,
        mark_vatu_required,
        minor_version,
        feature_variations_off,
    } = spec;
    let header_len: u16 = if minor_version == 1 { 14 } else { 10 };

    // Scripts: optionally "bng2" and optionally "beng" (when sharing).
    let mut script_tags: Vec<&[u8; 4]> = Vec::new();
    if include_bng2 {
        script_tags.push(b"bng2");
    }
    if share_index_with_other_script || !include_bng2 {
        script_tags.push(b"beng");
    }

    // Build ScriptList.
    let mut sl = Vec::new();
    push_u16(&mut sl, script_tags.len() as u16);
    let script_tbls_start = 2 + script_tags.len() * 6;
    let mut script_bodies = Vec::new();
    for &stag in &script_tags {
        let s_off = script_tbls_start + script_bodies.len();
        sl.extend_from_slice(stag);
        push_u16(&mut sl, s_off as u16);

        // Script table with defaultLangSysOffset = 4, langSysCount = 0.
        push_u16(&mut script_bodies, 4);
        push_u16(&mut script_bodies, 0);
        // LangSys table.
        let uses_vatu = (stag == b"bng2" && include_vatu)
            || (stag == b"beng" && share_index_with_other_script && include_vatu);
        push_u16(&mut script_bodies, 0); // lookupOrderOffset
        if uses_vatu && mark_vatu_required {
            push_u16(&mut script_bodies, 0); // requiredFeatureIndex = feature 0 (vatu)
            push_u16(&mut script_bodies, 0); // featureIndexCount
        } else if uses_vatu {
            push_u16(&mut script_bodies, 0xFFFF);
            push_u16(&mut script_bodies, 1);
            push_u16(&mut script_bodies, 0); // feature 0
        } else {
            push_u16(&mut script_bodies, 0xFFFF);
            push_u16(&mut script_bodies, 0);
        }
    }
    sl.extend_from_slice(&script_bodies);

    // Build FeatureList: feature 0 is vatu (if included) or blwf; optional feature 1 shares table.
    let feat_count: usize = if share_table_with_other_feature { 2 } else { 1 };
    let mut fl = Vec::new();
    push_u16(&mut fl, feat_count as u16);
    let feat_tbls_start = 2 + feat_count * 6;
    fl.extend_from_slice(if include_vatu { b"vatu" } else { b"blwf" });
    push_u16(&mut fl, feat_tbls_start as u16);
    if share_table_with_other_feature {
        fl.extend_from_slice(b"blwf");
        push_u16(&mut fl, feat_tbls_start as u16);
    }
    // FeatureTable for feature 0.
    push_u16(&mut fl, 0); // featureParamsOffset
    push_u16(&mut fl, vatu_lookup_count);
    for idx in 0..vatu_lookup_count {
        push_u16(&mut fl, idx);
    }

    // Assemble GSUB.
    let script_list_off = header_len;
    let feature_list_off = script_list_off + sl.len() as u16;
    let lookup_list_off = feature_list_off + fl.len() as u16;

    let mut gsub = Vec::new();
    push_u16(&mut gsub, 1);
    push_u16(&mut gsub, minor_version);
    push_u16(&mut gsub, script_list_off);
    push_u16(&mut gsub, feature_list_off);
    push_u16(&mut gsub, lookup_list_off);
    if minor_version == 1 {
        push_u32(&mut gsub, feature_variations_off);
    }
    gsub.extend_from_slice(&sl);
    gsub.extend_from_slice(&fl);
    push_u16(&mut gsub, 0); // empty LookupList
    gsub
}

#[test]
fn m111_s1d_synthetic_unshared_zeros_lookup_count() {
    let gsub = build_synthetic_gsub(SyntheticGsub::default());
    let font = build_sfnt_with_gsub(&gsub, true);
    let patch = find_bng2_vatu_patch(&font).expect("should find unique unshared bng2 vatu");
    assert_eq!(
        &font[patch.lookup_count_off..patch.lookup_count_off + 2],
        &1u16.to_be_bytes()
    );

    let patched = without_bng2_vatu(&font);
    assert_eq!(patched.len(), font.len());
    assert_eq!(
        &patched[patch.lookup_count_off..patch.lookup_count_off + 2],
        &0u16.to_be_bytes()
    );
    // Applying twice is a no-op.
    assert_eq!(without_bng2_vatu(&patched), patched);
    assert!(find_bng2_vatu_patch(&patched).is_none());

    // GSUB directory checksum matches the patched table bytes.
    let (entry, off, len) = sfnt_table_entry(&patched, b"GSUB").expect("GSUB table");
    let stored = u32::from_be_bytes(
        patched[entry + 4..entry + 8]
            .try_into()
            .expect("4-byte checksum"),
    );
    let expected = crate::font::sfnt_checksum(&patched[off..off + len]);
    assert_eq!(stored, expected);
}

#[test]
fn m111_s1d_shared_and_unexpected_gsub_return_unchanged() {
    // No bng2 script.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            include_bng2: false,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // bng2 present, no vatu feature.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            include_vatu: false,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // LookupCount already 0.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            vatu_lookup_count: 0,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // Feature index shared with another script (beng).
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            share_index_with_other_script: true,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // FeatureTable offset shared with another feature record.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            share_table_with_other_feature: true,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // vatu marked as requiredFeatureIndex.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            mark_vatu_required: true,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // GSUB v1.1 with active FeatureVariationsOffset.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            minor_version: 1,
            feature_variations_off: 20,
            ..Default::default()
        }),
        true,
    );
    assert_eq!(without_bng2_vatu(&f), f);

    // GSUB v1.1 with zero FeatureVariationsOffset is safe.
    let f = build_sfnt_with_gsub(
        &build_synthetic_gsub(SyntheticGsub {
            minor_version: 1,
            ..Default::default()
        }),
        true,
    );
    assert!(find_bng2_vatu_patch(&f).is_some());
}

#[test]
fn m111_s1d_hostile_inputs_return_unchanged() {
    let cases: &[&[u8]] = &[
        b"",
        b"\x00\x01\x00\x00",
        b"not a font at all",
        b"ttcf\x00\x01\x00\x00\x00\x00\x00\x01\x00\x00\x00\x10",
        coursecraft_media::text_metrics::INTER_REGULAR,
    ];
    for &bytes in cases {
        assert_eq!(without_bng2_vatu(bytes), bytes);
    }

    // Truncate a valid patchable font at every boundary before the GSUB end.
    let valid = build_sfnt_with_gsub(&build_synthetic_gsub(SyntheticGsub::default()), true);
    let (_, gsub_off, gsub_len) = sfnt_table_entry(&valid, b"GSUB").expect("GSUB");
    let gsub_end = gsub_off + gsub_len;
    for len in 0..gsub_end {
        let slice = &valid[..len];
        assert_eq!(without_bng2_vatu(slice), slice, "len={len}");
    }

    // Claim lookupCount = 99 exceeding the GSUB table length.
    let mut bad_count = build_synthetic_gsub(SyntheticGsub::default());
    let len = bad_count.len();
    // Trailing bytes: lookupCount (2), lookupIndex[0] (2), LookupList count (2).
    bad_count[len - 6..len - 4].copy_from_slice(&99u16.to_be_bytes());
    let bad_font = build_sfnt_with_gsub(&bad_count, true);
    assert_eq!(without_bng2_vatu(&bad_font), bad_font);
}

#[test]
fn m111_f2_bng2_vatu_aliased_tables_bounded() {
    // Craft a GSUB where 400 scripts all alias one ScriptTable with 400 LangSys
    // records all aliasing one LangSys table listing 400 feature indices (64M
    // un-deduplicated visits in a ~5 KB font). Must finish fast and leave the
    // font unpatched.
    let script_count: u16 = 400;
    let ls_count: u16 = 400;
    let f_count: u16 = 400;
    let s_off = 2 + 6 * usize::from(script_count);
    let ls_off = 4 + 6 * usize::from(ls_count);
    let ls_len = 6 + 2 * usize::from(f_count);
    let sl_len = s_off + ls_off + ls_len;
    let fl_off = 10 + sl_len;
    // FeatureList: 1 feature "vatu" at offset 8 with lookupCount = 1.
    let fl_len = 2 + 6 + 4 + 2;
    let ll_off = fl_off + fl_len;
    let mut gsub = vec![0u8; ll_off + 2];
    gsub[0..2].copy_from_slice(&1u16.to_be_bytes());
    gsub[2..4].copy_from_slice(&0u16.to_be_bytes());
    gsub[4..6].copy_from_slice(&10u16.to_be_bytes());
    gsub[6..8].copy_from_slice(&(fl_off as u16).to_be_bytes());
    gsub[8..10].copy_from_slice(&(ll_off as u16).to_be_bytes());

    let sl = 10;
    gsub[sl..sl + 2].copy_from_slice(&script_count.to_be_bytes());
    for i in 0..usize::from(script_count) {
        let rec = sl + 2 + i * 6;
        gsub[rec..rec + 4].copy_from_slice(b"bng2");
        gsub[rec + 4..rec + 6].copy_from_slice(&(s_off as u16).to_be_bytes());
    }
    let st = sl + s_off;
    gsub[st..st + 2].copy_from_slice(&(ls_off as u16).to_be_bytes());
    gsub[st + 2..st + 4].copy_from_slice(&ls_count.to_be_bytes());
    for k in 0..usize::from(ls_count) {
        let rec = st + 4 + k * 6;
        gsub[rec..rec + 4].copy_from_slice(b"TEST");
        gsub[rec + 4..rec + 6].copy_from_slice(&(ls_off as u16).to_be_bytes());
    }
    let ls = st + ls_off;
    gsub[ls + 2..ls + 4].copy_from_slice(&0xFFFFu16.to_be_bytes());
    gsub[ls + 4..ls + 6].copy_from_slice(&f_count.to_be_bytes());
    // Feature index 0 is "vatu".
    gsub[fl_off..fl_off + 2].copy_from_slice(&1u16.to_be_bytes());
    gsub[fl_off + 2..fl_off + 6].copy_from_slice(b"vatu");
    gsub[fl_off + 6..fl_off + 8].copy_from_slice(&8u16.to_be_bytes());
    gsub[fl_off + 10..fl_off + 12].copy_from_slice(&1u16.to_be_bytes());

    let font = build_sfnt_with_gsub(&gsub, true);
    let start = std::time::Instant::now();
    let out = without_bng2_vatu(&font);
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(200),
        "aliased GSUB took {elapsed:?}"
    );
    // Dedup skips duplicates quickly; all 400 indices are 0 which is valid and
    // unshared, so make a second variant with an out-of-range alias to ensure
    // bounded rejection without panicking.
    assert_eq!(out.len(), font.len());

    let mut aliased_noop = gsub;
    // Set one script to non-bng2 so it shares the same LangSys/feature cleanly.
    aliased_noop[sl + 2..sl + 6].copy_from_slice(b"DFLT");
    let shared_font = build_sfnt_with_gsub(&aliased_noop, true);
    let start2 = std::time::Instant::now();
    let out2 = without_bng2_vatu(&shared_font);
    assert!(
        start2.elapsed() < std::time::Duration::from_millis(200),
        "shared aliased GSUB took {:?}",
        start2.elapsed()
    );
    assert_eq!(out2, shared_font, "shared feature must stay unpatched");
}

#[cfg(all(feature = "ui-fonts", not(target_arch = "wasm32")))]
mod bundled {
    use super::*;
    use crate::font::{
        active_font_defs, bundled_ui_fallback_blob, install_fonts, install_ui_fallback_font,
        runtime_ui_fallback_blob,
    };
    use crate::offscreen::{encode_png, render_ui};
    use egui::{Color32, FontFamily, FontId, Rect, pos2, vec2};
    use std::sync::Arc;

    const RAW_GOOGLE_SANS: &[u8] = include_bytes!("../fonts/GoogleSans.ttf");

    #[test]
    fn m111_s1d_bundled_and_runtime_ui_fallback_share_patched_font() {
        // Raw bundled file stays untouched (still has bng2 vatu lookupCount = 1).
        let raw_patch =
            find_bng2_vatu_patch(RAW_GOOGLE_SANS).expect("raw GoogleSans must have bng2 vatu");
        assert_eq!(
            &RAW_GOOGLE_SANS[raw_patch.lookup_count_off..raw_patch.lookup_count_off + 2],
            &1u16.to_be_bytes()
        );

        // Bundled blob is patched once and shared across repeated calls.
        let t0 = std::time::Instant::now();
        let b1 = bundled_ui_fallback_blob().expect("bundled blob");
        let elapsed = t0.elapsed();
        let b2 = bundled_ui_fallback_blob().expect("bundled blob again");
        eprintln!(
            "m111_s1d: first bundled_ui_fallback_blob() took {:.2} ms, {} bytes",
            elapsed.as_secs_f64() * 1000.0,
            b1.as_ref().as_ref().len()
        );
        assert!(Arc::ptr_eq(&b1, &b2));
        let patched_bytes = b1.as_ref().as_ref();
        assert_eq!(patched_bytes.len(), RAW_GOOGLE_SANS.len());
        assert_eq!(
            &patched_bytes[raw_patch.lookup_count_off..raw_patch.lookup_count_off + 2],
            &0u16.to_be_bytes()
        );
        assert!(find_bng2_vatu_patch(patched_bytes).is_none());

        // All four interface fallback weights share the exact same patched blob.
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();
        let defs = active_font_defs(&ctx).expect("font defs");
        for key in [
            "ui_fallback_regular",
            "ui_fallback_medium",
            "ui_fallback_semibold",
            "ui_fallback_bold",
        ] {
            let data = defs.font_data.get(key).expect(key);
            assert_eq!(
                &data.bytes()[raw_patch.lookup_count_off..raw_patch.lookup_count_off + 2],
                &0u16.to_be_bytes(),
                "{key} must use patched bng2 vatu = 0 bytes"
            );
        }

        // Runtime / web editor path patches fetched bytes and shares the result
        // when the same Arc is supplied again.
        let fetched: Arc<[u8]> = Arc::from(RAW_GOOGLE_SANS);
        let r1 = runtime_ui_fallback_blob(Arc::clone(&fetched));
        let r2 = runtime_ui_fallback_blob(Arc::clone(&fetched));
        assert!(Arc::ptr_eq(&r1, &r2));
        assert_eq!(
            &r1.as_ref().as_ref()[raw_patch.lookup_count_off..raw_patch.lookup_count_off + 2],
            &0u16.to_be_bytes()
        );

        let web_ctx = egui::Context::default();
        install_fonts(&web_ctx);
        assert!(install_ui_fallback_font(&web_ctx, Arc::clone(&fetched)));
        web_ctx
            .run_ui(egui::RawInput::default(), |_ui| {})
            .drop_without_applying_deltas();
        let web_defs = active_font_defs(&web_ctx).expect("web font defs");
        for key in [
            "ui_fallback_regular",
            "ui_fallback_medium",
            "ui_fallback_semibold",
            "ui_fallback_bold",
        ] {
            let data = web_defs.font_data.get(key).expect(key);
            assert_eq!(
                &data.bytes()[raw_patch.lookup_count_off..raw_patch.lookup_count_off + 2],
                &0u16.to_be_bytes(),
                "web {key} must use patched bng2 vatu = 0 bytes"
            );
        }
    }

    fn write_bengali_rows(dark: bool, out_path: &std::path::Path) {
        let rows: &[(&str, &str)] = &[
            ("sentence", "ক্ষমা করুন, আপনার কোর্স সংরক্ষণ ও প্রকাশ করুন।"),
            ("প্রকাশ", "প্রকাশ"),
            ("প্রিভিউ", "প্রিভিউ"),
            ("গ্রুপ", "গ্রুপ"),
            ("ড্র্যাগ", "ড্র্যাগ"),
            ("বাটন", "বাটন"),
            ("নম্বর", "নম্বর"),
            ("স্বয়ংক্রিয়", "স্বয়ংক্রিয়"),
            ("অগ্রগতি", "অগ্রগতি"),
            ("অস্বচ্ছতা", "অস্বচ্ছতা"),
            ("বিশ্বাস", "বিশ্বাস"),
            ("জ্বলে", "জ্বলে"),
            ("বিভ্রান্তিকর", "বিভ্রান্তিকর"),
            ("সমন্বয়", "সমন্বয়"),
            ("র\u{200C}্যাপ (ZWNJ)", "র\u{200C}্যাপ"),
            ("clusters", "ক্র ত্র গ্র দ্র ব্র ভ্র শ্র হ্র ফ্র ড্র"),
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
        let row_h = 46.0;
        let width = 1240u32;
        let height = (48.0 + rows.len() as f32 * row_h) as u32;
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
                painter.text(
                    pos2(16.0, 22.0),
                    egui::Align2::LEFT_CENTER,
                    "Label",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    pos2(210.0, 22.0),
                    egui::Align2::LEFT_CENTER,
                    "Regular (400) — patched bng2 vatu=0",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                painter.text(
                    pos2(720.0, 22.0),
                    egui::Align2::LEFT_CENTER,
                    "Bold (700) — patched bng2 vatu=0",
                    FontId::new(13.0, FontFamily::Name("ui-bold".into())),
                    muted,
                );
                for (i, (label, text)) in rows.iter().enumerate() {
                    let y = 62.0 + i as f32 * row_h;
                    painter.text(
                        pos2(16.0, y),
                        egui::Align2::LEFT_CENTER,
                        *label,
                        FontId::new(12.0, FontFamily::Name("ui-medium".into())),
                        muted,
                    );
                    painter.text(
                        pos2(210.0, y),
                        egui::Align2::LEFT_CENTER,
                        *text,
                        FontId::new(22.0, FontFamily::Name("ui".into())),
                        fg,
                    );
                    painter.text(
                        pos2(720.0, y),
                        egui::Align2::LEFT_CENTER,
                        *text,
                        FontId::new(22.0, FontFamily::Name("ui-bold".into())),
                        fg,
                    );
                }
            },
        )
        .expect("render bengali rows");
        let png = encode_png(&img).expect("encode png");
        std::fs::write(out_path, png).expect("write png");
    }

    #[test]
    fn m111_s1d_render_bengali_rows_pngs() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s1d");
        std::fs::create_dir_all(&dir).expect("create pics dir");
        write_bengali_rows(false, &dir.join("bengali_rows_light.png"));
        write_bengali_rows(true, &dir.join("bengali_rows_dark.png"));
        for name in ["bengali_rows_light.png", "bengali_rows_dark.png"] {
            let meta = std::fs::metadata(dir.join(name)).expect("png exists");
            assert!(meta.len() > 1000, "{name} should be a non-trivial PNG");
        }
    }
}
