use coursecraft_media::system_fonts::SystemFontIndex;
use coursecraft_media::{FontFileStyle, MAX_FONT_BYTES, MAX_SYSTEM_FONT_BYTES};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "coursecraft-m111-s1b-{name}-{}-{stamp}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Build a tiny valid 2-face TTC collection from two standalone SFNT byte slices.
fn build_ttc(fonts: &[&[u8]]) -> Vec<u8> {
    let header_len = 12 + fonts.len() * 4;
    let mut offsets = Vec::with_capacity(fonts.len());
    let mut cursor = header_len;
    for f in fonts {
        offsets.push(cursor as u32);
        let n = u16::from_be_bytes([f[4], f[5]]) as usize;
        cursor += 12 + n * 16;
        cursor = (cursor + 3) & !3;
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
    for off in &offsets {
        out.extend_from_slice(&off.to_be_bytes());
    }
    let mut table_dirs = Vec::new();
    let payload_cursor = cursor;
    for f in fonts {
        let n = u16::from_be_bytes([f[4], f[5]]) as usize;
        let dir = f[..12 + n * 16].to_vec();
        table_dirs.push((f, n, dir));
    }
    let mut payload = Vec::new();
    for (f, n, dir) in &mut table_dirs {
        for i in 0..*n {
            let rec = 12 + i * 16;
            let old_off =
                u32::from_be_bytes([dir[rec + 8], dir[rec + 9], dir[rec + 10], dir[rec + 11]])
                    as usize;
            let len =
                u32::from_be_bytes([dir[rec + 12], dir[rec + 13], dir[rec + 14], dir[rec + 15]])
                    as usize;
            let new_off = payload_cursor + payload.len();
            payload.extend_from_slice(&f[old_off..old_off + len]);
            while !payload.len().is_multiple_of(4) {
                payload.push(0);
            }
            dir[rec + 8..rec + 12].copy_from_slice(&(new_off as u32).to_be_bytes());
        }
    }
    for (_, _, dir) in table_dirs {
        out.extend_from_slice(&dir);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    out.extend_from_slice(&payload);
    out
}

/// Build a tiny SFNT with `head`, `name`, and `sbix` (bitmap-only emoji, no outline).
fn build_bitmap_only_sfnt(family: &str) -> Vec<u8> {
    let mut name_buf = Vec::new();
    let fam_utf16: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
    name_buf.extend_from_slice(&0u16.to_be_bytes()); // format
    name_buf.extend_from_slice(&1u16.to_be_bytes()); // count
    name_buf.extend_from_slice(&18u16.to_be_bytes()); // stringOffset
    name_buf.extend_from_slice(&3u16.to_be_bytes()); // platformID
    name_buf.extend_from_slice(&1u16.to_be_bytes()); // encodingID
    name_buf.extend_from_slice(&0x0409u16.to_be_bytes()); // languageID
    name_buf.extend_from_slice(&1u16.to_be_bytes()); // nameID 1
    name_buf.extend_from_slice(&(fam_utf16.len() as u16).to_be_bytes());
    name_buf.extend_from_slice(&0u16.to_be_bytes());
    name_buf.extend_from_slice(&fam_utf16);

    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());

    let sbix = vec![0u8; 16];
    let tables: &[(&[u8; 4], &[u8])] = &[(b"head", &head), (b"name", &name_buf), (b"sbix", &sbix)];
    let mut out = vec![0u8; 12 + tables.len() * 16];
    out[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    out[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    for (i, (tag, data)) in tables.iter().enumerate() {
        let off = out.len() as u32;
        out.extend_from_slice(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        let rec = 12 + i * 16;
        out[rec..rec + 4].copy_from_slice(*tag);
        out[rec + 8..rec + 12].copy_from_slice(&off.to_be_bytes());
        out[rec + 12..rec + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
    }
    out
}

#[test]
fn m111_s1b_large_system_font_limit_distinct_from_course_limit() {
    assert_eq!(MAX_FONT_BYTES, 15 * 1024 * 1024);
    assert_eq!(MAX_SYSTEM_FONT_BYTES, 128 * 1024 * 1024);
    // A buffer just over MAX_FONT_BYTES is still rejected by course-font APIs.
    let mut over_course = coursecraft_media::text_metrics::INTER_REGULAR.to_vec();
    over_course.resize(MAX_FONT_BYTES + 1, 0);
    assert!(matches!(
        coursecraft_media::font_info_at(&over_course, 0),
        Err(coursecraft_media::MediaError::FontTooLarge { .. })
    ));
    assert!(!coursecraft_media::font_face_drawable(&over_course, 0));
    // System-font helpers accept the exact same buffer above 15 MiB.
    assert!(coursecraft_media::system_font_info_at(&over_course, 0).is_ok());
    assert!(coursecraft_media::system_font_face_drawable(
        &over_course,
        0
    ));
    assert!(coursecraft_media::system_font_covers_chars(&over_course, 0, &['A'])[0]);
}

#[test]
fn m111_s1b_seek_index_rejects_hostile_truncated_and_oversized_declarations() {
    let dir = temp_dir("hostile");
    // 1. TTC declaring 900,000 fonts in a 16-byte file.
    let mut huge_ttc = Vec::new();
    huge_ttc.extend_from_slice(b"ttcf");
    huge_ttc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    huge_ttc.extend_from_slice(&900_000u32.to_be_bytes());
    huge_ttc.extend_from_slice(&0u32.to_be_bytes());
    std::fs::write(dir.join("huge_ttc.ttc"), &huge_ttc).expect("write");

    // 2. SFNT declaring 500 tables (above cap) in a tiny file.
    let mut huge_tables = vec![0u8; 32];
    huge_tables[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    huge_tables[4..6].copy_from_slice(&500u16.to_be_bytes());
    std::fs::write(dir.join("huge_tables.ttf"), &huge_tables).expect("write");

    // 3. SFNT with name table claiming 120 MiB inside a 40-byte file.
    let mut huge_name = vec![0u8; 44];
    huge_name[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    huge_name[4..6].copy_from_slice(&2u16.to_be_bytes());
    huge_name[12..16].copy_from_slice(b"name");
    huge_name[20..24].copy_from_slice(&44u32.to_be_bytes());
    huge_name[24..28].copy_from_slice(&(120u32 * 1024 * 1024).to_be_bytes());
    huge_name[28..32].copy_from_slice(b"head");
    huge_name[36..40].copy_from_slice(&44u32.to_be_bytes());
    huge_name[40..44].copy_from_slice(&54u32.to_be_bytes());
    std::fs::write(dir.join("huge_name.ttf"), &huge_name).expect("write");

    // 4. Truncated TTC offset table pointing past EOF.
    let mut trunc_ttc = Vec::new();
    trunc_ttc.extend_from_slice(b"ttcf");
    trunc_ttc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    trunc_ttc.extend_from_slice(&1u32.to_be_bytes());
    trunc_ttc.extend_from_slice(&0x7FFF_0000u32.to_be_bytes());
    std::fs::write(dir.join("trunc_ttc.ttc"), &trunc_ttc).expect("write");

    // 5. Empty and garbage files.
    std::fs::write(dir.join("empty.ttf"), []).expect("write");
    std::fs::write(dir.join("garbage.otf"), b"not a font at all").expect("write");

    let index = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    assert!(
        index.families().is_empty(),
        "hostile files must all be skipped without panicking: {:?}",
        index.families()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m111_s1b_seek_index_skips_bitmap_only_color_emoji_faces() {
    let dir = temp_dir("emoji");
    let emoji = build_bitmap_only_sfnt("Fake Color Emoji");
    std::fs::write(dir.join("emoji.ttf"), &emoji).expect("write");
    let index = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    assert!(
        !index.has_family("Fake Color Emoji"),
        "bitmap-only colour emoji face must be skipped"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m111_s1b_extract_single_face_from_collection_and_rejects_hostile() {
    let ttc = build_ttc(&[
        coursecraft_media::text_metrics::INTER_REGULAR,
        coursecraft_media::text_metrics::INTER_BOLD,
    ]);
    let f0 = coursecraft_media::extract_single_face(&ttc, 0).expect("extract face 0");
    let f1 = coursecraft_media::extract_single_face(&ttc, 1).expect("extract face 1");
    assert!(!f0.starts_with(b"ttcf"));
    assert!(!f1.starts_with(b"ttcf"));
    let i0 = coursecraft_media::font_info_at(&f0, 0).expect("info face 0");
    let i1 = coursecraft_media::font_info_at(&f1, 0).expect("info face 1");
    assert_eq!(i0.style, FontFileStyle::Regular);
    assert_eq!(i1.style, FontFileStyle::Bold);
    assert!(coursecraft_media::extract_single_face(&ttc, 2).is_err());
    assert!(coursecraft_media::extract_single_face(&[], 0).is_err());
    assert!(coursecraft_media::extract_single_face(b"not a font", 0).is_err());
    // Truncated TTC table pointing past EOF must fail cleanly.
    let mut bad = ttc[..24].to_vec();
    bad[12..16].copy_from_slice(&0x00FF_0000u32.to_be_bytes());
    assert!(coursecraft_media::extract_single_face(&bad, 0).is_err());
}

#[test]
fn m111_s1b_preferred_cjk_families_cover_all_cjk_locales() {
    for locale in ["ja", "zh-Hans", "zh-Hant", "zh-HK", "ko"] {
        let names = coursecraft_media::system_fonts::preferred_cjk_families_for_locale(locale);
        assert!(
            !names.is_empty(),
            "expected preferred CJK families for {locale}"
        );
    }
    assert!(coursecraft_media::system_fonts::preferred_cjk_families_for_locale("en").is_empty());
    assert!(coursecraft_media::system_fonts::preferred_cjk_families_for_locale("hi").is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn m111_s1b_macos_scan_covers_cjk_and_prefers_locale_faces() {
    let index = SystemFontIndex::scan_default();
    for (label, text, lang) in [
        ("Simplified", "保存并发布您的课程设置打开", Some("zh-Hans")),
        ("Traditional", "儲存並發布您的課程設定開啟", Some("zh-Hant")),
        ("HongKong", "儲存並發布您的課程設定開啟", Some("zh-HK")),
        ("Japanese", "コースを保存して公開します。", Some("ja")),
        ("Korean", "코스를 저장하고 게시합니다.", Some("ko")),
    ] {
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let found = index.face_covering_chars_styled_with_lang(&chars, None, lang, 400, false);
        assert!(
            found.is_some(),
            "{label} ({lang:?}) must be covered by an installed font"
        );
    }
}

#[test]
fn m111_f5_vertical_align_metrics_rejects_hostile_input() {
    assert!(coursecraft_media::font_vertical_align_metrics(&[], 0, &['H']).is_none());
    assert!(coursecraft_media::font_vertical_align_metrics(b"not a font", 0, &['H']).is_none());
    assert!(
        coursecraft_media::system_font_vertical_align_metrics(b"\x00\x01\x00\x00", 0, &['中'])
            .is_none()
    );
    let oversized = vec![0u8; coursecraft_media::MAX_FONT_BYTES + 1];
    assert!(coursecraft_media::font_vertical_align_metrics(&oversized, 0, &['H']).is_none());
}
