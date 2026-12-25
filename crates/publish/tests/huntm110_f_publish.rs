//! Break-it hunt (Area F): publishing review copies with commented unused masters.

use std::sync::Arc;

use coursecraft_course::{Course, FontStyle};
use coursecraft_publish::{
    PackageFile, PackageInput, PublishFontLookup, PublishFontProvider, ReviewOptions,
    auto_embed_fonts_with_media, build_review_files,
};

const LATO_TTF: &[u8] =
    include_bytes!("../../../examples/slide-designs/media/fonts/lato/regular.ttf");

struct FakeLatoProvider;
impl PublishFontProvider for FakeLatoProvider {
    fn lookup_font(&self, family: &str, _style: FontStyle) -> PublishFontLookup {
        if family.eq_ignore_ascii_case("Lato") {
            PublishFontLookup::Found {
                bytes: LATO_TTF.to_vec(),
                style: FontStyle::Regular,
                weight: Some(400),
                extension: "ttf",
            }
        } else {
            PublishFontLookup::Missing
        }
    }
}

/// A review copy keeps an unused master when a comment is pinned on it (`published_view`),
/// yet `auto_embed_fonts_with_media` prunes with `without_unused_masters(&[])` (ignoring
/// comments), so a font used only on that commented master is never auto-embedded.
#[test]
fn huntm110_f_publish_review_commented_master_font_not_auto_embedded() {
    let raw = r##"{
      "schema_version": 1,
      "id": "review-font-test",
      "title": "Review Font",
      "scenes": [{
        "id": "sc1",
        "title": "Scene 1",
        "slides": [{ "id": "s1", "title": "Slide 1", "duration_ms": 5000 }]
      }],
      "masters": [{
        "id": "m_unused_commented",
        "title": "Commented Master",
        "duration_ms": 5000,
        "objects": [{
          "id": "t1",
          "name": "Note",
          "kind": {
            "type": "text",
            "text": "Review this master in Lato",
            "style": { "font": "Lato", "size": 24.0, "color": "#111111" }
          },
          "frame": { "x": 40, "y": 40, "w": 400, "h": 80 }
        }]
      }],
      "comments": [{
        "id": "c1",
        "slide_id": "m_unused_commented",
        "reviewer": "Reviewer",
        "text": "Check this master layout",
        "date": "2026-12-25T00:00:00Z"
      }]
    }"##;
    let course = Course::from_json(raw).expect("parse course");
    let course_json = course.to_json_compact().expect("serialize");
    let player = [
        PackageFile {
            path: "index.html".to_owned(),
            bytes: Arc::from(&b"<!doctype html><html><head></head><body></body></html>"[..]),
        },
        PackageFile {
            path: "player.wasm".to_owned(),
            bytes: Arc::from(&b"\0asm\x01\0\0\0"[..]),
        },
        PackageFile {
            path: "player.js".to_owned(),
            bytes: Arc::from(&b"export function start() {}"[..]),
        },
    ];
    let no_media = |_: &str| None;
    let review = build_review_files(
        &PackageInput {
            course: &course,
            course_json: &course_json,
            player_files: &player,
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        &|_| None,
        &ReviewOptions::default(),
    )
    .expect("build_review_files");
    let review_text: String = review
        .files
        .iter()
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        review_text.contains("m_unused_commented"),
        "expected review copy to keep commented master"
    );

    let embed = auto_embed_fonts_with_media(&course, &[], Some(&FakeLatoProvider));
    let embedded_lato = embed
        .course
        .fonts
        .iter()
        .any(|f| f.family.eq_ignore_ascii_case("Lato"));
    assert!(
        embedded_lato,
        "review copy keeps m_unused_commented (with Lato text), yet auto_embed_fonts_with_media skipped Lato (embedded fonts: {:?}, missing: {:?})",
        embed.course.fonts, embed.warnings
    );
}
