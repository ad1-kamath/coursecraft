//! M111 s1d: verify `coursecraft_render::without_bng2_vatu` fixes Bengali
//! conjunct joining under `harfrust 0.12.0` without altering any other script,
//! and fail loudly when a future `harfrust` release makes the workaround
//! unnecessary.

use std::sync::OnceLock;

fn raw_google_sans() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES
        .get_or_init(|| {
            let path = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../render/fonts/GoogleSans.ttf"
            );
            std::fs::read(path).unwrap_or_default()
        })
        .as_slice()
}

fn patched_google_sans() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES
        .get_or_init(|| coursecraft_render::without_bng2_vatu(raw_google_sans()))
        .as_slice()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Shaped {
    gid: u32,
    cluster: u32,
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn shape_with_bytes(bytes: &[u8], text: &str, weight: f32, rtl: bool) -> Vec<Shaped> {
    let Ok(font) = harfrust::FontRef::from_index(bytes, 0) else {
        return Vec::new();
    };
    let data = harfrust::ShaperData::new(&font);
    let instance = harfrust::ShaperInstance::from_variations(
        &font,
        [harfrust::Variation {
            tag: harfrust::Tag::new(b"wght"),
            value: weight,
        }],
    );
    let shaper = data.shaper(&font).instance(Some(&instance)).build();
    let mut buf = harfrust::UnicodeBuffer::new();
    buf.set_flags(harfrust::BufferFlags::BEGINNING_OF_TEXT | harfrust::BufferFlags::END_OF_TEXT);
    buf.push_str(text);
    buf.set_direction(if rtl {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    });
    buf.guess_segment_properties();
    let out = shaper.shape(buf, harfrust::ShapeOptions::new());
    out.glyph_infos()
        .iter()
        .zip(out.glyph_positions().iter())
        .map(|(info, pos)| Shaped {
            gid: info.glyph_id,
            cluster: info.cluster,
            x_adv: pos.x_advance,
            y_adv: pos.y_advance,
            x_off: pos.x_offset,
            y_off: pos.y_offset,
        })
        .collect()
}

#[test]
fn m111_s1d_harfrust_workaround_still_needed() {
    // Shape the UNMODIFIED font. As long as harfrust fails to join "প্র"
    // (producing the three unjoined glyphs uni09AA, uni09CD, uni09B0), the
    // without_bng2_vatu workaround in crates/render/src/font.rs is still needed.
    // Once a fixed harfrust joins "প্র", remove the workaround and update
    // m111_s1b_bengali_harfrust_comparison.
    let gids: Vec<u32> = shape_with_bytes(raw_google_sans(), "প্র", 400.0, false)
        .into_iter()
        .map(|g| g.gid)
        .collect();
    assert_eq!(
        gids,
        vec![4580, 4545, 4586],
        "harfrust now joins প্র on the unmodified GoogleSans.ttf (got {gids:?}); \
         remove the without_bng2_vatu workaround in crates/render/src/font.rs!"
    );
}

#[test]
fn m111_s1d_bn_joined_words() {
    // Glyph IDs match macOS CoreText on GoogleSans.ttf for both 400 and 700.
    let cases: &[(&str, &[u32])] = &[
        ("প্রকাশ", &[4868, 4920, 4560, 4598, 4588]),
        ("প্রিভিউ", &[4599, 4868, 4920, 4599, 4583, 4550]),
        ("গ্রুপ", &[4843, 4920, 4808, 4580]),
        ("ড্র্যাগ", &[4852, 4915, 4928, 4598, 4562]),
        ("বাটন", &[4582, 4598, 4570, 4579]),
        ("নম্বর", &[4579, 4874, 4910, 4586]),
        ("স্বয়ংক্রিয়", &[4890, 4910, 4595, 4541, 4599, 4634, 4595]),
        ("অগ্রগতি", &[4546, 4843, 4920, 4562, 4599, 4575]),
        ("অস্বচ্ছতা", &[4546, 4890, 4910, 4644, 4575, 4598]),
        ("বিশ্বাস", &[4599, 4582, 4882, 4908, 4598, 4590]),
        ("জ্বলে", &[4848, 4908, 4603, 4587]),
        (
            "বিভ্রান্তিকর",
            &[4599, 4582, 4873, 4914, 4598, 4785, 4865, 4924, 4560, 4586],
        ),
        ("সমন্বয়", &[4590, 4584, 4862, 4908, 4595]),
    ];
    for weight in [400.0, 700.0] {
        for &(word, expected) in cases {
            let shaped = shape_with_bytes(patched_google_sans(), word, weight, false);
            let gids: Vec<u32> = shaped.iter().map(|g| g.gid).collect();
            assert!(
                !gids.contains(&0),
                "bn ({weight}): {word} produced .notdef: {gids:?}"
            );
            assert_eq!(gids.as_slice(), expected, "bn ({weight}): {word}");
        }
        // ZWNJ word র‌্যাপ keeps ra + zero-width space + ya-phala (no stray virama).
        let zw = shape_with_bytes(patched_google_sans(), "র\u{200C}্যাপ", weight, false);
        let zw_gids: Vec<u32> = zw.iter().map(|g| g.gid).collect();
        assert_eq!(zw_gids, vec![4586, 1866, 4928, 4598, 4580]);
        assert_eq!(zw[1].x_adv, 0);
    }
}

#[test]
fn m111_s1d_workaround_changes_only_bng2_vatu_and_checksums() {
    let raw = raw_google_sans();
    let patched = patched_google_sans();
    assert_eq!(raw.len(), patched.len());
    let diffs: Vec<usize> = raw
        .iter()
        .zip(patched.iter())
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    // Only: GSUB directory checksum (4 bytes), head.checkSumAdjustment (4 bytes),
    // and bng2 vatu lookupIndexCount (2 bytes).
    assert!(
        diffs.len() <= 10 && !diffs.is_empty(),
        "unexpected changed byte count: {}",
        diffs.len()
    );
    assert_eq!(coursecraft_render::without_bng2_vatu(patched), patched);

    // Verify SFNT table checksum and head.checkSumAdjustment stay exact.
    let sfnt_checksum = |data: &[u8]| -> u32 {
        let mut sum = 0u32;
        let (chunks, rem) = data.as_chunks::<4>();
        for &c in chunks {
            sum = sum.wrapping_add(u32::from_be_bytes(c));
        }
        if !rem.is_empty() {
            let mut pad = [0u8; 4];
            pad[..rem.len()].copy_from_slice(rem);
            sum = sum.wrapping_add(u32::from_be_bytes(pad));
        }
        sum
    };
    let num_tables = usize::from(u16::from_be_bytes(patched[4..6].try_into().expect("u16")));
    let mut head_adj_off = None;
    for i in 0..num_tables {
        let e = 12 + i * 16;
        let tag = &patched[e..e + 4];
        let stored = u32::from_be_bytes(patched[e + 4..e + 8].try_into().expect("u32"));
        let off = u32::from_be_bytes(patched[e + 8..e + 12].try_into().expect("u32")) as usize;
        let len = u32::from_be_bytes(patched[e + 12..e + 16].try_into().expect("u32")) as usize;
        if tag == b"GSUB" {
            assert_eq!(stored, sfnt_checksum(&patched[off..off + len]));
        } else if tag == b"head" {
            head_adj_off = Some(off + 8);
        }
    }
    let adj_off = head_adj_off.expect("head table");
    let stored_adj = u32::from_be_bytes(patched[adj_off..adj_off + 4].try_into().expect("u32"));
    let whole_without_adj = sfnt_checksum(patched).wrapping_sub(stored_adj);
    assert_eq!(stored_adj, 0xB1B0_AFBAu32.wrapping_sub(whole_without_adj));

    // Sinhala vatu feature still works untouched (different FeatureTable).
    assert_eq!(
        shape_with_bytes(raw, "ශ්‍රී", 400.0, false),
        shape_with_bytes(patched, "ශ්‍රී", 400.0, false)
    );
}

#[test]
fn m111_s1d_other_scripts_and_non_bengali_unchanged() {
    let samples: &[(&str, bool)] = &[
        ("क्षत्रिय स्क्रिप्ट क्रम गर्म", false),
        ("उच्च ऑल्ट क्यू घट्ट ड्रॉ", false),
        ("ઑલ્ટ ક્યૂ ક્રમ ફ્રી અન્ડૂ", false),
        ("ਕ੍ਰਮ ਪ੍ਰੋ ਪੜ੍ਹ ਗ੍ਰਿਡ ਫ੍ਰੇਮ", false),
        ("ଙ୍କ ଡ୍ର ଅନ୍ୟ ଅର୍ଥ କ୍ରପ", false),
        ("க்கு க்யூ டிக் முன் அதில்", false),
        ("అప్ ఆన్ ఆఫ్ కట్ రన్", false),
        ("ಅಡ್ಡ ಅರ್ಥ ಅಲ್ಲ ಕ್ಯೂ ಕ್ರಮ", false),
        ("അത് ആണ് അല്ല ആദ്യ ആൻഡ്", false),
        ("احفظ دورتك التدريبية وانشرها", true),
        ("اپنا کورس محفوظ کریں اور شائع کریں", true),
        ("Сохраните и опубликуйте ваш курс", false),
        ("CourseCraft: Save, Preview & Publish", false),
    ];
    for weight in [400.0, 700.0] {
        for &(text, rtl) in samples {
            assert_eq!(
                shape_with_bytes(raw_google_sans(), text, weight, rtl),
                shape_with_bytes(patched_google_sans(), text, weight, rtl),
                "weight={weight} text={text:?}"
            );
        }
    }
}
