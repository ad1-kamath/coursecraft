//! M111 s1c: glyph-level shaping checks for Google Sans across the ten Indian
//! languages using `harfrust 0.12.0` with the same options as `epaint`.
//!
//! Each expected glyph sequence matches macOS CoreText on the same font and
//! weight (`wght=400`). For Bengali (`bn`), the ten words cover conjuncts
//! shaped through `cjct`/`half`/`pstf` that `harfrust 0.12.0` already matches
//! CoreText on; the 122 words broken by `harfrust 0.12.0`'s contextual `vatu` /
//! `zero_context` bug (such as `প্রকাশ`) are documented in
//! `target/m111/shapecheck/REPORT.md`.

use std::sync::OnceLock;

fn google_sans_bytes() -> &'static [u8] {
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

fn shape_gids(text: &str, weight: f32) -> Vec<u32> {
    let bytes = google_sans_bytes();
    assert!(!bytes.is_empty(), "GoogleSans.ttf must be readable");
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
    buf.set_direction(harfrust::Direction::LeftToRight);
    buf.guess_segment_properties();
    shaper
        .shape(buf, harfrust::ShapeOptions::new())
        .glyph_infos()
        .iter()
        .map(|g| g.glyph_id)
        .collect()
}

fn assert_joined(locale: &str, cases: &[(&str, &[u32])]) {
    assert_eq!(cases.len(), 10, "{locale}: expected 10 words");
    for &(word, expected) in cases {
        let got = shape_gids(word, 400.0);
        assert!(
            !got.contains(&0),
            "{locale}: {word} produced .notdef glyph: {got:?}"
        );
        assert_eq!(got.as_slice(), expected, "{locale}: {word}");
        let bold = shape_gids(word, 700.0);
        assert_eq!(bold.as_slice(), expected, "{locale} bold: {word}");
    }
}

#[test]
fn m111_s1c_hi_joined_glyphs() {
    assert_joined(
        "hi",
        &[
            ("अन्य", &[2542, 2730, 2593]),
            ("उच्च", &[2546, 2695, 2572]),
            ("कर्व", &[2567, 2599, 2664]),
            ("क्या", &[2683, 2593, 2625]),
            ("क्रम", &[2567, 2666, 2592]),
            ("खत्म", &[2568, 2718, 2592]),
            ("गर्म", &[2569, 2592, 2664]),
            ("ग्रे", &[2569, 7502, 2636]),
            ("ग्लो", &[2691, 2596, 2640]),
            ("डस्क", &[2579, 2783, 2567]),
        ],
    );
}

#[test]
fn m111_s1c_mr_joined_glyphs() {
    assert_joined(
        "mr",
        &[
            ("उच्च", &[2546, 2695, 2572]),
            ("ऑल्ट", &[2556, 2766, 2577]),
            ("क्यू", &[2683, 2593, 2629]),
            ("क्रम", &[2567, 2666, 2592]),
            ("घट्ट", &[2570, 2818]),
            ("घ्या", &[2692, 2593, 2625]),
            ("च्या", &[2695, 2593, 2625]),
            ("ज्या", &[2702, 2593, 2625]),
            ("ड्रॉ", &[2579, 2665, 2638]),
            ("त्या", &[2719, 2593, 2625]),
        ],
    );
}

#[test]
fn m111_s1c_bn_joined_glyphs() {
    assert_joined(
        "bn",
        &[
            ("অন্য", &[4546, 4579, 4928]),
            ("অর্থ", &[4546, 4576, 4824]),
            ("অল্ট", &[4546, 4880, 4829]),
            ("উচ্চ", &[4550, 4643]),
            ("উষ্ণ", &[4550, 4716]),
            ("কণ্ঠ", &[4560, 4666]),
            ("ক্রপ", &[4634, 4580]),
            ("খণ্ড", &[4561, 4667]),
            ("চক্র", &[4565, 4634]),
            ("জন্য", &[4567, 4579, 4928]),
        ],
    );
}

#[test]
fn m111_s1c_gu_joined_glyphs() {
    assert_joined(
        "gu",
        &[
            ("ઑલ્ટ", &[6432, 6647]),
            ("ક્યૂ", &[6580, 6710, 6697]),
            ("ક્રમ", &[6542, 6459, 6707]),
            ("ચક્ર", &[6440, 6707, 6542]),
            ("ડ્રૉ", &[6552, 6481]),
            ("ફક્ત", &[6456, 6577, 6707]),
            ("ફ્રી", &[6560, 6473]),
            ("વક્ર", &[6464, 6707, 6542]),
            ("અક્ષર", &[6421, 6574, 6707, 6461]),
            ("અન્ડૂ", &[6421, 6715, 6447, 6475]),
        ],
    );
}

#[test]
fn m111_s1c_pa_joined_glyphs() {
    assert_joined(
        "pa",
        &[
            ("ਕ੍ਰਮ", &[2939, 3008, 2963]),
            ("ਪ੍ਰੋ", &[2959, 3008, 2980]),
            ("ਪੜ੍ਹ", &[2959, 2987, 3010]),
            ("ਖੋਲ੍ਹ", &[2940, 2980, 2966, 3010]),
            ("ਖੜ੍ਹੀ", &[2940, 2987, 3010, 2975]),
            ("ਗ੍ਰਿਡ", &[2974, 2941, 3008, 2951]),
            ("ਟ੍ਰਿਮ", &[2974, 2949, 3008, 2963]),
            ("ਡ੍ਰਾਅ", &[2951, 3008, 2973, 2929]),
            ("ਫੇਲ੍ਹ", &[2960, 2978, 2966, 3010]),
            ("ਫ੍ਰੇਮ", &[2960, 3008, 2978, 2963]),
        ],
    );
}

#[test]
fn m111_s1c_or_joined_glyphs() {
    assert_joined(
        "or",
        &[
            ("ଙ୍କ", &[5763]),
            ("ଡ୍ର", &[5639, 5736]),
            ("ଅନ୍ୟ", &[5613, 5646, 5744]),
            ("ଅର୍ଥ", &[5613, 5643, 5707]),
            ("ଅଲ୍ଟ", &[5613, 5654, 5720]),
            ("ଆଣ୍ଡ", &[5614, 5785]),
            ("ଉଚ୍ଚ", &[5617, 5770]),
            ("ଉତ୍ସ", &[5617, 5798]),
            ("କର୍ଭ", &[5627, 5650, 5707]),
            ("କ୍ରପ", &[5627, 5736, 5647]),
        ],
    );
}

#[test]
fn m111_s1c_ta_joined_glyphs() {
    assert_joined(
        "ta",
        &[
            ("க்கு", &[3288, 3322, 3374]),
            ("க்யூ", &[3288, 3322, 3407]),
            ("டிக்", &[3353, 3288, 3322]),
            ("மில்", &[3356, 3303, 3322]),
            ("முன்", &[3384, 3297, 3322]),
            ("லூப்", &[3410, 3298, 3322]),
            ("அதில்", &[3276, 3354, 3303, 3322]),
            ("அந்தி", &[3276, 3296, 3322, 3354]),
            ("அமிழ்", &[3276, 3356, 3305, 3322]),
            ("அம்பு", &[3276, 3299, 3322, 3383]),
        ],
    );
}

#[test]
fn m111_s1c_te_joined_glyphs() {
    assert_joined(
        "te",
        &[
            ("అప్", &[4955, 5152]),
            ("ఆన్", &[4956, 5151]),
            ("ఆఫ్", &[4956, 5153]),
            ("ఇన్", &[4957, 5151]),
            ("ఎన్", &[4965, 5151]),
            ("ఎమ్", &[4965, 5157]),
            ("కట్", &[4971, 5141]),
            ("డచ్", &[4986, 5135]),
            ("బగ్", &[4998, 5131]),
            ("రన్", &[5002, 5151]),
        ],
    );
}

#[test]
fn m111_s1c_kn_joined_glyphs() {
    assert_joined(
        "kn",
        &[
            ("ಅಡ್ಡ", &[6750, 6778, 6848]),
            ("ಅರ್ಥ", &[6750, 6782, 6834]),
            ("ಅಲ್ಲ", &[6750, 6794, 6865]),
            ("ಇದ್ದ", &[6752, 6783, 6853]),
            ("ಇಲ್ಲ", &[6752, 6794, 6865]),
            ("ಉದ್ದ", &[6754, 6783, 6853]),
            ("ಒಬ್ಬ", &[6763, 6788, 6858]),
            ("ಕಾಲ್", &[6873, 7104, 1870]),
            ("ಕ್ಯೂ", &[6876, 6861]),
            ("ಕ್ರಮ", &[6766, 6862, 6790]),
        ],
    );
}

#[test]
fn m111_s1c_ml_joined_glyphs() {
    assert_joined(
        "ml",
        &[
            ("അത്", &[7200, 7331]),
            ("ആണ്", &[7201, 7330]),
            ("ആറ്", &[7201, 7343]),
            ("ഇത്", &[7202, 7331]),
            ("ഏത്", &[7209, 7331]),
            ("ഓഫ്", &[7212, 7337]),
            ("ബഗ്", &[7237, 7318]),
            ("അല്ല", &[7200, 7413]),
            ("ആദ്യ", &[7201, 7231, 7313]),
            ("ആൻഡ്", &[7201, 7308, 7328]),
        ],
    );
}

#[test]
fn m111_s1c_empty_and_hostile_virama_do_not_panic() {
    assert!(shape_gids("", 400.0).is_empty());
    assert!(!shape_gids("\u{09CD}\u{09CD}\u{09CD}", 400.0).is_empty());
}
