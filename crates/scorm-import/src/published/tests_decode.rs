#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use super::decode::{provide_captions, provide_data, provide_svg};
use super::limits::Caps;
use super::{Published, read, read_with};
use crate::Limits;
use crate::package::Package;
use crate::tests::zip;

fn data(arg: &str) -> String {
    format!("window.globalProvideData('slide', '{arg}');")
}

fn json_of(arg: &str) -> Option<serde_json::Value> {
    provide_data(&data(arg)).map(|(_, v)| v)
}

#[test]
fn kind_and_json_are_returned() {
    let (kind, v) = provide_data("window.globalProvideData('data', '{\"a\":[1,2]}');").unwrap();
    assert_eq!(kind, "data");
    assert_eq!(v, json!({"a": [1, 2]}));
}

#[test]
fn quote_escapes_unescape() {
    // \' and \" and \\ and \/
    assert_eq!(
        json_of(r#"{\"a\":\"it\'s \\\\ \/\"}"#).unwrap(),
        json!({"a": "it's \\ /"})
    );
}

#[test]
fn control_escapes_unescape() {
    // Inside a JSON string the unescaped \n would be a raw newline, which JSON refuses, so the
    // JS escape produces the JSON escape through a doubled backslash.
    assert_eq!(
        json_of(r#"{\"a\":\"x\\ny\\tz\\r\\b\\f\"}"#).unwrap(),
        json!({"a": "x\ny\tz\r\u{8}\u{c}"})
    );
    // Between tokens, the whitespace escapes are plain whitespace.
    assert_eq!(json_of(r#"[1,\n\r\t2]"#).unwrap(), json!([1, 2]));
    // \b and \f are U+0008 / U+000C, which JSON also forbids raw: a decoder that handled them
    // wrongly would fail here or produce something else.
    assert!(json_of(r#"[1,\b2]"#).is_none());
    assert!(json_of(r#"[1,\f2]"#).is_none());
}

#[test]
fn unicode_and_hex_escapes_unescape() {
    assert_eq!(
        json_of(r#"{\"a\":\"è\x41\"}"#).unwrap(),
        json!({"a": "\u{e8}A"})
    );
    assert_eq!(json_of(r#"[\x31]"#).unwrap(), json!([1]));
}

#[test]
fn surrogate_pairs_combine_and_lone_surrogates_are_replaced() {
    assert_eq!(
        json_of(r#"{\"a\":\"😀\"}"#).unwrap(),
        json!({"a": "\u{1F600}"})
    );
    assert_eq!(
        json_of(r#"{\"a\":\"\uD83Dx\"}"#).unwrap(),
        json!({"a": "\u{fffd}x"})
    );
    assert_eq!(
        json_of(r#"{\"a\":\"\uDE00\"}"#).unwrap(),
        json!({"a": "\u{fffd}"})
    );
    // A high surrogate followed by a non-low \u escape stays lone.
    assert_eq!(
        json_of(r#"{\"a\":\"\uD83DA\"}"#).unwrap(),
        json!({"a": "\u{fffd}A"})
    );
}

#[test]
fn backslash_before_any_other_character_stands_for_it() {
    assert_eq!(json_of(r#"{\"a\":\"\q\é\"}"#).unwrap(), json!({"a": "qé"}));
}

#[test]
fn malformed_escapes_are_not_data() {
    assert!(json_of(r#"{\u12}"#).is_none());
    assert!(json_of(r#"{\xZZ}"#).is_none());
    assert!(json_of(r#"{\u+123}"#).is_none());
    assert!(provide_data("window.globalProvideData('slide', '{\\").is_none());
}

#[test]
fn bom_missing_semicolon_and_whitespace_are_accepted() {
    let body = "window.globalProvideData('slide', '{\"a\":1}')";
    for text in [
        format!("\u{feff}{body};"),
        body.to_string(),
        format!("  \r\n{body} ;\r\n"),
        format!("\u{feff}\n{body}\n"),
    ] {
        assert_eq!(provide_data(&text).unwrap().1, json!({"a": 1}), "{text:?}");
    }
    // Without the window prefix and with spaces around the arguments.
    assert!(provide_data("globalProvideData( 'slide' , '{}' )").is_some());
    // Double-quoted arguments work too.
    assert!(provide_data("window.globalProvideData(\"slide\", \"{}\");").is_some());
}

#[test]
fn a_non_matching_wrapper_is_not_data() {
    for text in [
        "",
        "{}",
        "window.other('slide', '{}');",
        "window.globalProvideData('slide');",
        "window.globalProvideData('slide', {});",
        "window.globalProvideData('slide', '{}');window.x();",
        "window.globalProvideData('slide', '{}') extra",
        "window.globalProvideData('slide', '{}'",
        "window.globalProvideData('slide', '{\"a\":1');",
        "window.globalProvideData('slide', 'not json');",
        "window.globalProvideData('slide', '{}' + 'x');",
        "function f(){ return 1; }",
    ] {
        assert!(provide_data(text).is_none(), "{text:?}");
    }
    // The wrapper of another kind of file is not data either.
    assert!(provide_data("window.globalProvideSvgData('svg-x', \"<svg/>\");").is_none());
}

#[test]
fn deeply_nested_json_is_refused() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    assert!(json_of(&deep).is_none());
}

#[test]
fn svg_wrapper_decodes_a_double_quoted_literal() {
    let text =
        "window.globalProvideSvgData('svg-abc', \"<svg xmlns=\\\"u\\\" a='1'>\\u00e8</svg>\");";
    let (id, svg) = provide_svg(text).unwrap();
    assert_eq!(id, "svg-abc");
    assert_eq!(svg, "<svg xmlns=\"u\" a='1'>\u{e8}</svg>");
    assert!(provide_svg("window.globalProvideSvgData('x', 5);").is_none());
}

#[test]
fn captions_wrapper_decodes_a_json_object() {
    let text = "window.globalLoadJsAsset('story_content/x_captions.js', {\"captions\":[{\"langCode\":\"en\",\"data\":\"a%20b\"}]})";
    let (path, v) = provide_captions(text).unwrap();
    assert_eq!(path, "story_content/x_captions.js");
    assert_eq!(v["captions"][0]["langCode"], "en");
    assert!(provide_captions("window.globalLoadJsAsset('p', [1])").is_none());
    assert!(provide_captions("window.globalLoadJsAsset('p', {)").is_none());
}

fn encode(kind: &str, json: &str) -> Vec<u8> {
    let escaped = json.replace('\\', "\\\\").replace('\'', "\\'");
    format!("window.globalProvideData('{kind}', '{escaped}');").into_bytes()
}

fn package(files: &[(&str, Vec<u8>)]) -> Package {
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (*n, d.as_slice())).collect();
    Package::open(&zip(&refs), &Limits::default()).unwrap()
}

/// A `data.js` whose one scene names the slides `ids` and whose `assetLib` names `assets`.
fn data_with(ids: &[&str], assets: serde_json::Value) -> String {
    let slides: Vec<_> = ids.iter().map(|id| json!({ "id": id })).collect();
    json!({ "scenes": [{ "slides": slides }], "assetLib": assets }).to_string()
}

#[test]
fn read_collects_the_data_files() {
    let d = json!({
        "scenes": [{ "slides": [{ "id": "5kQwInvent9" }] }],
        "assetLib": [
            { "id": 1, "url": "story_content/6abc.js", "captions": "story_content/6abc_captions.js" },
            { "id": 2, "url": "./story_content/user.js" }
        ],
        "it": "it's"
    })
    .to_string();
    let pkg = package(&[
        ("html5/data/js/data.js", encode("data", &d)),
        ("html5/data/js/frame.js", encode("frame", "{}")),
        ("html5/data/js/paths.js", encode("paths", r#"{"Lib":{}}"#)),
        (
            "html5/data/js/5kQwInvent9.js",
            encode("slide", r#"{"title":"t"}"#),
        ),
        (
            "story_content/6abc.js",
            b"window.globalProvideSvgData('svg-6abc', \"<svg/>\");".to_vec(),
        ),
        (
            "story_content/6abc_captions.js",
            b"window.globalLoadJsAsset('story_content/6abc_captions.js', {\"captions\":[]})"
                .to_vec(),
        ),
        ("story_content/user.js", b"function f(){}".to_vec()),
        ("html5/lib/scripts/player.js", b"not read".to_vec()),
    ]);
    let mut notes = Vec::new();
    let p: Published = read(&pkg, &mut notes).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(p.data["it"], "it's");
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["5kQwInvent9"]);
    assert_eq!(p.slides["5kQwInvent9"]["title"], "t");
    assert_eq!(p.paths.unwrap()["Lib"], json!({}));
    assert_eq!(p.svg["story_content/6abc.js"], "<svg/>");
    assert!(p.captions.contains_key("story_content/6abc_captions.js"));
}

#[test]
fn files_data_js_does_not_name_are_not_decoded() {
    let d = json!({
        "scenes": [
            { "slides": [{ "id": "a1" }, { "id": "x9", "html5url": "html5/data/js/b2.js" }] },
            { "isMessageScene": true, "slides": [{ "id": "m1" }] }
        ],
        "slideBank": { "slides": [{ "id": "q3" }] },
        "assetLib": [{ "id": 1, "url": "story_content/used.js" }]
    })
    .to_string();
    let svg = |id: &str| format!("window.globalProvideSvgData('{id}', \"<svg/>\");").into_bytes();
    let pkg = package(&[
        ("html5/data/js/data.js", encode("data", &d)),
        ("html5/data/js/a1.js", encode("slide", "{}")),
        ("html5/data/js/b2.js", encode("slide", "{}")),
        ("html5/data/js/q3.js", encode("slide", "{}")),
        ("html5/data/js/m1.js", encode("slide", "{}")),
        // Not named anywhere: never decoded, so its junk is not even counted.
        ("html5/data/js/stray.js", b"junk".to_vec()),
        ("html5/data/js/other.js", encode("slide", "{}")),
        ("story_content/used.js", svg("u")),
        ("story_content/unused.js", svg("n")),
        ("story_content/unused_captions.js", b"junk".to_vec()),
    ]);
    let mut notes = Vec::new();
    let p = read(&pkg, &mut notes).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["a1", "b2", "q3"]);
    assert_eq!(p.svg.keys().collect::<Vec<_>>(), ["story_content/used.js"]);
    assert!(p.captions.is_empty());
    // Only the first `slides` records have their files decoded.
    let caps = Caps {
        slides: 2,
        ..Caps::default()
    };
    let p = read_with(&pkg, &mut notes, &caps).unwrap();
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["a1", "b2"]);
}

#[test]
fn the_decoded_bytes_cap_leaves_files_out_with_one_note() {
    let d = data_with(
        &["s1", "s2", "s3"],
        json!([{ "id": 1, "url": "story_content/p.js" }]),
    );
    let slide = encode("slide", r#"{"title":"0123456789"}"#);
    let pkg = package(&[
        ("html5/data/js/data.js", encode("data", &d)),
        ("html5/data/js/s1.js", slide.clone()),
        ("html5/data/js/s2.js", slide.clone()),
        ("html5/data/js/s3.js", slide.clone()),
        (
            "story_content/p.js",
            b"window.globalProvideSvgData('p', \"<svg/>\");".to_vec(),
        ),
    ]);
    let caps = Caps {
        total: slide.len() as u64 * 2,
        ..Caps::default()
    };
    let mut notes = Vec::new();
    let p = read_with(&pkg, &mut notes, &caps).unwrap();
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["s1", "s2"]);
    assert!(p.svg.is_empty());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0]
            .detail
            .contains("limit of 0 MiB per import; 2 slide, picture or caption files"),
        "{notes:?}"
    );
}

#[test]
fn read_is_none_without_scenes_or_data() {
    let mut notes = Vec::new();
    let no_data = package(&[("story.html", b"x".to_vec())]);
    assert!(read(&no_data, &mut notes).is_none());
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].detail.contains("html5/data/js/data.js"),
        "{notes:?}"
    );
    for body in [
        encode("data", "{}"),
        encode("data", r#"{"scenes":{}}"#),
        encode("data", "[]"),
        encode("slide", r#"{"scenes":[]}"#),
        b"garbage".to_vec(),
    ] {
        let pkg = package(&[("html5/data/js/data.js", body)]);
        let mut notes = Vec::new();
        assert!(read(&pkg, &mut notes).is_none());
        assert_eq!(notes.len(), 1, "{notes:?}");
    }
}

#[test]
fn over_limit_sizes_are_left_out() {
    let d = data_with(&["big", "ok"], json!([]));
    let pkg = package(&[
        ("html5/data/js/data.js", encode("data", &d)),
        (
            "html5/data/js/big.js",
            encode("slide", r#"{"title":"padding padding"}"#),
        ),
        ("html5/data/js/ok.js", encode("slide", "{}")),
        (
            "html5/data/js/paths.js",
            encode("paths", r#"{"Lib":{"padding":1}}"#),
        ),
    ]);
    let caps = Caps {
        data: 1 << 20,
        slide: 50,
        paths: 30,
        ..Caps::default()
    };
    let mut notes = Vec::new();
    let p = read_with(&pkg, &mut notes, &caps).unwrap();
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["ok"]);
    assert!(p.paths.is_none());
    assert_eq!(notes.len(), 2, "{notes:?}");
    // data.js over its cap: the package is not rebuilt.
    let tiny = Caps { data: 10, ..caps };
    let mut notes = Vec::new();
    assert!(read_with(&pkg, &mut notes, &tiny).is_none());
    assert_eq!(notes.len(), 1);
}

#[test]
fn slide_files_of_the_wrong_kind_or_shape_are_counted() {
    let d = data_with(&["a", "b", "c", "sub/d", "data"], json!([]));
    let pkg = package(&[
        ("html5/data/js/data.js", encode("data", &d)),
        ("html5/data/js/a.js", encode("data", "{}")),
        ("html5/data/js/b.js", b"junk".to_vec()),
        ("html5/data/js/c.js", encode("slide", "{}")),
        ("html5/data/js/sub/d.js", encode("slide", "{}")),
    ]);
    let mut notes = Vec::new();
    let p = read(&pkg, &mut notes).unwrap();
    assert_eq!(p.slides.keys().collect::<Vec<_>>(), ["c"]);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].detail.starts_with("2 slide data files"));
}
