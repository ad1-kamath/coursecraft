//! M104 s3: line breaking for every script through the installed breaker.
//!
//! The bundled fonts cover Latin only, so the script tests assert on break
//! offsets and on the row texts egui lays out (tofu glyphs still take the
//! width of the font's `.notdef` glyph), never on pixels.

use std::collections::HashSet;
use std::sync::Arc;

use coursecraft_course::{Align, Autofit, Baseline, Paragraph, VAlign};
use egui::epaint::text::{LineBreaker, SimpleLineBreaker};
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::ResolvedTextRun;
use crate::line_breaking::CourseLineBreaker;
use crate::media::{MediaFetch, MediaSource};

struct EmptyMedia;

impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

const THAI: &str = "สวัสดีชาวโลกนี่คือการทดสอบการตัดคำ";
const JAPANESE: &str = "こんにちは、世界。";
const KOREAN: &str = "안녕하세요 세계 이것은 한국어 문장입니다 테스트입니다";
const HINDI: &str = "क्षत्रिय नमस्ते दुनिया यह एक परीक्षण है";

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

/// A context with the fonts and breaker installed by [`crate::install_fonts`],
/// after one pass so egui has applied them.
fn text_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

/// A context on the old default breaker, for the no-regression comparison.
fn simple_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.set_line_breaker(Arc::new(SimpleLineBreaker));
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

/// The text of each laid-out row of the first paragraph, at `width` points.
fn laid_rows(ctx: &egui::Context, text: &str, language: Option<&str>, width: f32) -> Vec<String> {
    crate::text_layout::set_text_language(ctx, language);
    let laid = crate::text_layout::layout_text(
        ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 1000.0)),
        1.0,
        &[plain_run(text)],
        &[Paragraph::default()],
        Align::Left,
        VAlign::Top,
        Autofit::None,
    );
    let paragraph = laid.paragraphs.first().expect("one paragraph");
    paragraph
        .galley
        .rows
        .iter()
        .map(|row| row.glyphs.iter().map(|g| g.chr).collect())
        .collect()
}

/// Break offsets our breaker offers inside `text` (the end offset excluded).
fn break_offsets(text: &str, language: Option<&str>) -> Vec<usize> {
    let mut out = Vec::new();
    CourseLineBreaker.line_breaks(text, language, &mut out);
    out.into_iter()
        .map(|b| b.offset)
        .filter(|&o| o > 0 && o < text.len())
        .collect()
}

/// Every grapheme-cluster boundary of `text`, from craft-text's emergency
/// breaks (egui breaks over-wide words at the same boundaries).
fn grapheme_boundaries(text: &str) -> HashSet<usize> {
    let mut set: HashSet<usize> = craft_text::segment::emergency_breaks(text, 0..text.len())
        .into_iter()
        .collect();
    set.insert(0);
    set.insert(text.len());
    set
}

/// Cumulative byte offset where each row after the first starts in `text`,
/// reconstructed from the row texts.
fn row_start_offsets(rows: &[String]) -> Vec<usize> {
    let mut at = 0;
    let mut offsets = Vec::new();
    for row in rows.iter().take(rows.len().saturating_sub(1)) {
        at += row.len();
        offsets.push(at);
    }
    offsets
}

#[test]
fn m104_s3_latin_wrapping_matches_the_simple_breaker_at_many_widths() {
    let cases: &[(&str, &str)] = &[
        (
            "en",
            "Hello world, this is a well-known example at \
             https://example.com/a-long-path?x=1&y=2 for 1,000.50 dollars.",
        ),
        (
            "fr",
            "Bonjour le monde, ceci est un exemple — avec des parenthèses \
             (comme ça) et des « guillemets » à 12,50 €.",
        ),
        (
            "de",
            "Hallo Welt, dies ist ein gut-bekanntes Beispiel mit der Adresse \
             https://beispiel.example.de/ein-langer-pfad und 1.000,50 Euro.",
        ),
        (
            "en",
            "The price is (see page 3) \"quoted\" text; don't break numbers \
             12345 or email someone+tag@example.co.uk please now.",
        ),
        (
            "en",
            "Wait — what? Really! Ranges 3–5 and x/y/z, plus \"quotes\" and \
             (brackets) in one ordinary paragraph that has to wrap somewhere.",
        ),
    ];
    let new_ctx = text_ctx();
    let old_ctx = simple_ctx();
    for (language, text) in cases {
        // The new breaker must agree with the old one break for break here:
        // it delegates Latin paragraphs to it unchanged.
        let mut new_breaks = Vec::new();
        CourseLineBreaker.line_breaks(text, Some(language), &mut new_breaks);
        let mut old_breaks = Vec::new();
        SimpleLineBreaker.line_breaks(text, Some(language), &mut old_breaks);
        assert_eq!(new_breaks, old_breaks, "{language}: {text}");
        for width in [70.0_f32, 110.0, 160.0, 230.0, 320.0] {
            let new_rows = laid_rows(&new_ctx, text, Some(language), width);
            let old_rows = laid_rows(&old_ctx, text, Some(language), width);
            assert_eq!(new_rows, old_rows, "{language} at {width}pt: {text:?}");
            assert!(
                new_rows.len() > 1,
                "{language} at {width}pt should wrap: {new_rows:?}"
            );
        }
    }
}

#[test]
fn m104_s3_thai_breaks_at_word_boundaries() {
    // สวัสดี | ชาว | โลก | นี่ | คือ | การ | ทดสอบ | การ | ตัด | คำ
    let offsets = break_offsets(THAI, Some("th"));
    assert_eq!(offsets, [18, 27, 36, 45, 54, 63, 78, 87, 96]);
    let boundaries = grapheme_boundaries(THAI);
    for offset in &offsets {
        assert!(
            boundaries.contains(offset),
            "Thai break at {offset} is inside a grapheme cluster"
        );
    }
    // The old breaker offered no break at all in this text.
    let mut old = Vec::new();
    SimpleLineBreaker.line_breaks(THAI, Some("th"), &mut old);
    assert!(old.is_empty(), "probe assumption changed: {old:?}");
    // Laid out narrow, the installed breaker wraps at those word boundaries.
    let ctx = text_ctx();
    let rows = laid_rows(&ctx, THAI, Some("th"), 90.0);
    assert!(rows.len() > 1, "Thai text should wrap: {rows:?}");
    assert_eq!(rows.concat(), THAI);
    for offset in row_start_offsets(&rows) {
        assert!(
            offsets.contains(&offset) || THAI[..offset].ends_with(' '),
            "row starts mid-word at byte {offset} of {THAI:?}"
        );
    }
}

#[test]
fn m104_s3_japanese_rows_never_start_with_forbidden_punctuation() {
    let forbidden_start = [
        '、', '。', '・', '？', '！', '：', '；', '）', '」', '』', '】', 'ー', 'ぁ', 'ぃ', 'ぅ',
        'ぇ', 'ぉ', 'っ', 'ゃ', 'ゅ', 'ょ', 'ゎ',
    ];
    for text in [
        JAPANESE,
        "こんにちは、世界。これは日本語のテストです。よろしくお願いします。",
        "こんにちは（世界）これは（テストです）日本語の文章です",
    ] {
        for offset in break_offsets(text, Some("ja")) {
            let first = text[offset..].chars().next().expect("inside text");
            assert!(
                !forbidden_start.contains(&first),
                "{text:?} may break before {first:?} at byte {offset}"
            );
        }
    }
    // An opening bracket must not end a row either (kinsoku): no break after
    // （, which the simple breaker allowed.
    let bracketed = "こんにちは（世界）これはテストです";
    let after_open = bracketed.find('（').expect("bracket") + '（'.len_utf8();
    assert!(
        !break_offsets(bracketed, Some("ja")).contains(&after_open),
        "break after opening bracket must be suppressed"
    );
    // Laid out, no row starts with the forbidden punctuation either.
    let ctx = text_ctx();
    let rows = laid_rows(
        &ctx,
        "こんにちは、世界。これは日本語のテストです。よろしくお願いします。",
        Some("ja"),
        80.0,
    );
    assert!(rows.len() > 1, "Japanese text should wrap: {rows:?}");
    for row in &rows {
        let first = row.chars().next().expect("non-empty row");
        assert!(
            !forbidden_start.contains(&first),
            "row {row:?} starts with {first:?}"
        );
    }
}

#[test]
fn m104_s3_korean_with_language_ko_breaks_only_at_spaces() {
    let offsets = break_offsets(KOREAN, Some("ko"));
    assert!(!offsets.is_empty());
    for offset in &offsets {
        assert!(
            KOREAN[..*offset].ends_with(' '),
            "ko break at {offset} is not at a space: {:?} | {:?}",
            &KOREAN[..*offset],
            &KOREAN[*offset..]
        );
    }
    // Without spaces there is nowhere to break for Korean-set text.
    let unspaced = "안녕하세요세계이것은한국어문장입니다";
    assert_eq!(break_offsets(unspaced, Some("ko")), Vec::<usize>::new());
}

#[test]
fn m104_s3_hindi_never_splits_a_conjunct() {
    let boundaries = grapheme_boundaries(HINDI);
    for offset in break_offsets(HINDI, Some("hi")) {
        assert!(
            boundaries.contains(&offset),
            "Hindi break at {offset} splits a cluster in {HINDI:?}"
        );
    }
    // क्ष is क + ् + ष: bytes 3 and 6 of the first word are inside it.
    let first_cluster_end = "क्ष".len();
    assert!(
        [3, 6]
            .iter()
            .all(|inside| !break_offsets(HINDI, Some("hi")).contains(inside)),
        "a break falls inside the conjunct क्ष"
    );
    assert!(boundaries.contains(&first_cluster_end));
    // A single conjunct word wider than the box still wraps between
    // clusters (egui's emergency break), never inside one.
    let word = "क्षत्रियक्षत्रियक्षत्रिय";
    let ctx = text_ctx();
    let rows = laid_rows(&ctx, word, Some("hi"), 45.0);
    assert!(rows.len() > 1, "long Hindi word should wrap: {rows:?}");
    assert_eq!(rows.concat(), word);
    let word_boundaries = grapheme_boundaries(word);
    for offset in row_start_offsets(&rows) {
        assert!(
            word_boundaries.contains(&offset),
            "row starts inside a cluster at byte {offset} of {word:?}"
        );
    }
}

#[test]
fn m104_s3_emergency_breaks_fall_between_grapheme_clusters() {
    // One long Latin word in a narrow box: egui has no soft break in it, so
    // it must break between grapheme clusters and lose no characters.
    let word = "Supercalifragilisticexpialidociousandmorewordsjoined";
    let ctx = text_ctx();
    let rows = laid_rows(&ctx, word, Some("en"), 70.0);
    assert!(rows.len() > 1, "over-wide word should wrap: {rows:?}");
    assert_eq!(rows.concat(), word);
    let boundaries = grapheme_boundaries(word);
    for offset in row_start_offsets(&rows) {
        assert!(
            boundaries.contains(&offset),
            "row starts mid-cluster at byte {offset} of {word:?}"
        );
    }
}

#[test]
fn m104_s3_install_fonts_installs_the_craft_breaker() {
    // Behavioural, through layout: with the installed breaker Thai wraps at
    // word boundaries; with the simple breaker it can only fall back to
    // grapheme clusters, so the rows differ.
    let ctx = text_ctx();
    let installed_rows = laid_rows(&ctx, THAI, Some("th"), 90.0);
    let word_offsets = [18, 27, 36, 45, 54, 63, 78, 87, 96];
    assert!(
        installed_rows.len() > 1,
        "Thai should wrap: {installed_rows:?}"
    );
    assert_eq!(installed_rows.concat(), THAI);
    for offset in row_start_offsets(&installed_rows) {
        assert!(
            word_offsets.contains(&offset),
            "installed breaker broke mid-word at byte {offset}: {installed_rows:?}"
        );
    }
    let simple_rows = laid_rows(&simple_ctx(), THAI, Some("th"), 90.0);
    assert_ne!(
        installed_rows, simple_rows,
        "the installed breaker must not be the simple one"
    );
    // Installing again (as hosts do every frame) keeps it working.
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    let again = laid_rows(&ctx, THAI, Some("th"), 90.0);
    assert_eq!(again, installed_rows);
    // A context that only ever installs course fonts gets the breaker too.
    let course_ctx = egui::Context::default();
    let course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("valid course");
    crate::install_course_fonts(&course_ctx, &course, &EmptyMedia);
    let output = course_ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    let from_course_install = laid_rows(&course_ctx, THAI, Some("th"), 90.0);
    assert_eq!(from_course_install, installed_rows);
}
