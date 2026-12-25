#[cfg(target_os = "macos")]
#[test]
fn m111_s1b_publish_subsets_large_chinese_collection_and_prefers_lang() {
    use coursecraft_course::{Course, FontStyle};
    use coursecraft_media::FontFileStyle;
    use coursecraft_media::system_fonts::{SystemFontFace, SystemFontFamily, SystemFontIndex};
    use coursecraft_publish::{
        PublishCoveringFont, PublishCoveringLookup, PublishFontLookup, PublishFontProvider,
        auto_embed_fonts,
    };

    struct RealIndexProvider(SystemFontIndex);

    fn to_found(
        index: &SystemFontIndex,
        family: &SystemFontFamily,
        face: &SystemFontFace,
    ) -> PublishCoveringLookup {
        if face.embedding_restricted {
            return PublishCoveringLookup::Restricted {
                family: family.name.clone(),
            };
        }
        let Some(bytes) = index.load_face_bytes(face) else {
            return PublishCoveringLookup::Unreadable {
                family: family.name.clone(),
            };
        };
        let style = match face.style {
            FontFileStyle::Regular => FontStyle::Regular,
            FontFileStyle::Bold => FontStyle::Bold,
            FontFileStyle::Italic => FontStyle::Italic,
            FontFileStyle::BoldItalic => FontStyle::BoldItalic,
        };
        let ext = if bytes.starts_with(b"OTTO") {
            "otf"
        } else if bytes.starts_with(b"ttcf") {
            "ttc"
        } else {
            "ttf"
        };
        PublishCoveringLookup::Found(PublishCoveringFont {
            family: family.name.clone(),
            style,
            weight: Some(face.weight),
            bytes,
            extension: ext,
            face_index: face.face_index,
        })
    }

    impl PublishFontProvider for RealIndexProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }
        fn lookup_covering(&self, ch: char, prefer: Option<&str>) -> PublishCoveringLookup {
            self.lookup_covering_weighted(ch, prefer, 400, false)
        }
        fn lookup_covering_weighted(
            &self,
            ch: char,
            prefer: Option<&str>,
            weight: u16,
            italic: bool,
        ) -> PublishCoveringLookup {
            let Some((fam, face)) = self.0.covering_face_styled(ch, prefer, weight, italic) else {
                return PublishCoveringLookup::Missing;
            };
            to_found(&self.0, fam, face)
        }
        fn lookup_covering_all_weighted_for_lang(
            &self,
            chars: &[char],
            prefer: Option<&str>,
            lang: Option<&str>,
            weight: u16,
            italic: bool,
        ) -> PublishCoveringLookup {
            let Some((fam, face)) = self
                .0
                .face_covering_chars_styled_with_lang(chars, prefer, lang, weight, italic)
            else {
                return PublishCoveringLookup::Missing;
            };
            to_found(&self.0, fam, face)
        }
    }

    let provider = RealIndexProvider(SystemFontIndex::scan_default());
    for (lang, text) in [
        ("zh-Hans", "保存并发布您的课程设置打开"),
        ("zh-Hant", "儲存並發布您的課程設定開啟"),
    ] {
        let course_json = format!(
            r#"{{"schema_version":1,"id":"cjk-{lang}","title":"T","language":"{lang}","slide_size":{{"w":1280,"h":720}},
              "scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"S","objects":[
                {{"id":"t0","kind":{{"type":"text","text":"{text}","style":{{"size":28}}}},"frame":{{"x":40,"y":40,"w":800,"h":80}}}}
              ]}}]}}]}}"#
        );
        let course = Course::from_json(&course_json).expect("course parses");
        let out = auto_embed_fonts(&course, Some(&provider));
        assert!(
            !out.fallback_files.is_empty(),
            "{lang}: expected a subset fallback font to be embedded"
        );
        for (face, bytes) in &out.fallback_files {
            eprintln!(
                "PUBLISH_CJK lang={lang} family={} weight={:?} bytes={}",
                face.family,
                face.weight,
                bytes.len()
            );
            assert!(
                bytes.len() <= coursecraft_media::MAX_FONT_BYTES,
                "{lang}: fallback {} must be <= MAX_FONT_BYTES, got {}",
                face.family,
                bytes.len()
            );
            assert!(
                bytes.len() < 1024 * 1024,
                "{lang}: subset {} should be tiny (<1 MB), got {} bytes",
                face.family,
                bytes.len()
            );
            let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
            let covered = coursecraft_media::font_covers_chars(bytes, 0, &chars);
            assert!(
                covered.iter().all(|ok| *ok),
                "{lang}: published subset {} missed chars: {:?}",
                face.family,
                chars
                    .iter()
                    .zip(covered.iter())
                    .filter(|(_, ok)| !**ok)
                    .map(|(c, _)| *c)
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn m111_s1b_bengali_harfrust_comparison() {
    use harfrust::{ShaperData, UnicodeBuffer};
    use skrifa::raw::TableProvider as _;

    let gs_bytes = std::fs::read("../render/fonts/GoogleSans.ttf").expect("read GoogleSans");
    let font = skrifa::FontRef::from_index(&gs_bytes, 0).expect("parse GoogleSans");
    let shaper_data = ShaperData::new(&font);
    let shaper = shaper_data.shaper(&font).build();
    let post = font.post().ok();
    let glyph_names = |word: &str| -> Vec<String> {
        let mut buf = UnicodeBuffer::new();
        buf.push_str(word);
        buf.guess_segment_properties();
        let out = shaper.shape(buf, Default::default());
        out.glyph_infos()
            .iter()
            .map(|info| {
                post.as_ref()
                    .and_then(|p| {
                        u16::try_from(info.glyph_id)
                            .ok()
                            .and_then(|g| p.glyph_name(skrifa::GlyphId16::new(g)))
                    })
                    .map_or_else(|| format!("gid{}", info.glyph_id), str::to_owned)
            })
            .collect()
    };

    assert_eq!(glyph_names("ক্র"), vec!["uni099509CD09B0"]);
    assert_eq!(glyph_names("ত্র"), vec!["uni09A409CD09B0"]);
    assert_eq!(glyph_names("র্ম"), vec!["uni09AE", "uni09B009CD"]);
    assert_eq!(
        glyph_names("স্ট"),
        vec!["uni09B809CD.half5", "uni099F.half1"]
    );
    // Google Sans v14.000's Bengali bng2 table has no blwf feature or cjct
    // ligature for pa+virama+ra, so harfrust itself leaves প্র unjoined.
    assert_eq!(glyph_names("প্র"), vec!["uni09AA", "uni09CD", "uni09B0"]);
    assert_eq!(
        glyph_names("প্রকাশ"),
        vec![
            "uni09AA", "uni09CD", "uni09B0", "uni0995", "uni09BE", "uni09B6"
        ]
    );
}
