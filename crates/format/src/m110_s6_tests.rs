//! M110 s6: reading and writing theme packs, hostile files included.

use std::io::Cursor;

use coursecraft_course::{Course, PackDescription, Severity};
use serde_json::{Value, json};

use super::*;

fn course_value() -> Value {
    json!({
        "schema_version": 1, "id": "pack", "title": "Pack", "scenes": [],
        "masters": [
            { "id": "m1", "title": "Master", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 10, "y": 10, "w": 300, "h": 40 } },
                { "id": "p", "kind": { "type": "image", "src": "a.png", "alt": "A" },
                  "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } } ] },
            { "id": "l1", "title": "Title", "master": "m1" }
        ]
    })
}

fn description() -> PackDescription {
    serde_json::from_value(json!({ "format_version": 1, "id": "pack-1", "name": "Plain" }))
        .expect("description")
}

fn pack() -> ThemePack {
    ThemePack {
        description: description(),
        course: Course::from_json(&course_value().to_string()).expect("course"),
        media: vec![
            ("unused.png".to_owned(), b"no".to_vec()),
            ("a.png".to_owned(), b"picture".to_vec()),
        ],
    }
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut writer = zip::ZipWriter::new(Cursor::new(&mut out));
    for (name, bytes) in entries {
        writer
            .start_file(*name, zip_options_for(name))
            .expect("start");
        writer.write_all(bytes).expect("write");
    }
    writer.finish().expect("finish");
    out
}

fn with_theme(theme: &[u8]) -> Vec<u8> {
    let course = course_value().to_string();
    zip_of(&[("theme.json", theme), ("course.json", course.as_bytes())])
}

fn refused(bytes: &[u8]) -> PackError {
    read_theme_pack(bytes).expect_err("refused")
}

const THEME: &[u8] = br#"{ "format_version": 1, "id": "p", "name": "Plain" }"#;

#[test]
fn m110_s6_a_pack_is_written_deterministically_with_only_used_media() {
    let first = write_theme_pack(&pack()).expect("write");
    let read = read_theme_pack(&first).expect("read");
    assert_eq!(read.description, description());
    assert_eq!(read.media, [("a.png".to_owned(), b"picture".to_vec())]);
    assert_eq!(write_theme_pack(&read).expect("again"), first);
}

#[test]
fn m110_s6_the_writer_refuses_a_pack_with_errors() {
    let mut bad = pack();
    bad.media.clear();
    assert!(matches!(
        write_theme_pack(&bad),
        Err(PackError::Refused(issues)) if !issues.is_empty()
    ));
}

#[test]
fn m110_s6_a_course_file_renamed_is_not_a_theme_pack() {
    let course = Course::from_json(&course_value().to_string()).expect("course");
    let bytes = save_project::<Vec<u8>>(&course, &[]).expect("save");
    assert!(matches!(refused(&bytes), PackError::NotAThemePack));
}

#[test]
fn m110_s6_a_theme_pack_is_not_opened_as_a_course() {
    let bytes = write_theme_pack(&pack()).expect("write");
    assert_eq!(open_project(&bytes), Err(FormatError::ThemePack));
    assert_eq!(
        read_course(Cursor::new(&bytes)),
        Err(FormatError::ThemePack)
    );
    assert_eq!(
        verify_project(Cursor::new(&bytes)),
        Err(FormatError::ThemePack)
    );
    assert!(FormatError::ThemePack.to_string().contains("theme pack"));
}

#[test]
fn m110_s6_a_newer_pack_says_so_even_when_its_course_has_changed_shape() {
    let bytes = zip_of(&[
        ("theme.json", br#"{ "format_version": 7 }"#),
        ("course.json", br#"{ "something": "new" }"#),
    ]);
    assert!(matches!(refused(&bytes), PackError::NewerVersion(7)));
}

#[test]
fn m110_s6_a_description_that_is_not_an_object_of_text_is_refused() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let long = format!(
        r#"{{ "format_version": 1, "id": "p", "name": "{}" }}"#,
        "n".repeat(1000)
    );
    for theme in [
        br#"[1, "p", "Plain"]"#.as_slice(),
        deep.as_bytes(),
        long.as_bytes(),
        b"\xff\xfe{}",
        br#"{ "format_version": 1e99, "id": "p", "name": "n" }"#,
        br#"{ "format_version": 1, "id": "p", "id": "q", "name": "n", "credits": 3 }"#,
        br#"{ "format_version": 1, "id": "p", "name": "n", "variants": [["v", {}]] }"#,
    ] {
        assert!(
            matches!(refused(&with_theme(theme)), PackError::Description(_)),
            "{}",
            String::from_utf8_lossy(theme)
        );
    }
}

#[test]
fn m110_s6_unknown_description_fields_are_ignored_and_hidden_characters_removed() {
    let theme =
        "{ \"format_version\": 1, \"id\": \"p\", \"name\": \"Pla\u{202e}in\", \"later\": 1 }";
    let pack = read_theme_pack(&with_theme(theme.as_bytes())).expect("read");
    assert_eq!(pack.description.name, "Plain");
}

#[test]
fn m110_s6_unsafe_paths_and_bombs_are_refused() {
    let course = course_value().to_string();
    let path = zip_of(&[
        ("theme.json", THEME),
        ("course.json", course.as_bytes()),
        ("media/../x", b"x"),
    ]);
    assert!(matches!(
        refused(&path),
        PackError::Format(FormatError::UnsafePath(_))
    ));
    let zeros = vec![0u8; usize::try_from(PACK_LIMITS.max_entry_bytes + 1).expect("size")];
    let bomb = zip_of(&[("theme.json", THEME), ("media/a.bin", &zeros)]);
    assert!(matches!(
        refused(&bomb),
        PackError::Format(FormatError::EntryTooLarge(_))
    ));
    let mut names: Vec<String> = (0..PACK_LIMITS.max_entries)
        .map(|n| format!("media/{n}"))
        .collect();
    names.push("theme.json".to_owned());
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), THEME)).collect();
    assert!(matches!(
        refused(&zip_of(&entries)),
        PackError::Format(FormatError::TooManyEntries)
    ));
    let huge = format!("{}{}", " ".repeat(MAX_PACK_DESCRIPTION_BYTES), "{}");
    assert!(matches!(
        refused(&with_theme(huge.as_bytes())),
        PackError::Format(FormatError::EntryTooLarge(_))
    ));
}

#[test]
fn m110_s6_thousands_of_designs_are_refused() {
    let mut course = course_value();
    course["masters"] = Value::Array(
        (0..3000)
            .map(|n| json!({ "id": format!("m{n}"), "title": "M" }))
            .collect(),
    );
    let course = course.to_string();
    let bytes = zip_of(&[("theme.json", THEME), ("course.json", course.as_bytes())]);
    assert!(matches!(refused(&bytes), PackError::TooMany(_)));
}

#[test]
fn m110_s6_new_pack_ids_are_valid_and_differ() {
    let a = new_pack_id().expect("id");
    assert_ne!(a, new_pack_id().expect("id"));
    let mut d = description();
    d.id = a;
    assert!(d.problems().is_empty());
}

#[test]
fn m110_s6_a_repeated_entry_is_refused() {
    let course = course_value().to_string();
    let mut bytes = zip_of(&[
        ("theme.json", THEME),
        ("course.json", course.as_bytes()),
        ("media/a.png", b"1"),
        ("media/b.png", b"2"),
    ]);
    // Rename the second entry to the first, in both of the zip's name records.
    let mut at = 0;
    while let Some(found) = bytes[at..].windows(11).position(|w| w == b"media/b.png") {
        bytes[at + found + 6] = b'a';
        at += found + 11;
    }
    assert!(matches!(
        refused(&bytes),
        PackError::Format(FormatError::DuplicateEntry(_))
    ));
}

/// Build an RFC 1952 single-member gzip byte stream using `zip`'s deflate writer.
fn gzip_bytes(plain: &[u8]) -> Vec<u8> {
    let mut zbuf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(Cursor::new(&mut zbuf));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("x", opts).expect("start");
        w.write_all(plain).expect("write");
        w.finish().expect("finish");
    }
    let crc = &zbuf[14..18];
    let comp_len = u32::from_le_bytes([zbuf[18], zbuf[19], zbuf[20], zbuf[21]]) as usize;
    let name_len = u16::from_le_bytes([zbuf[26], zbuf[27]]) as usize;
    let extra_len = u16::from_le_bytes([zbuf[28], zbuf[29]]) as usize;
    let data_start = 30 + name_len + extra_len;
    let deflate = &zbuf[data_start..data_start + comp_len];
    let mut gz = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
    gz.extend_from_slice(deflate);
    gz.extend_from_slice(crc);
    gz.extend_from_slice(&(plain.len() as u32).to_le_bytes());
    gz
}

fn pack_with_media(media_name: &str, media_bytes: Vec<u8>) -> ThemePack {
    let mut cv = course_value();
    cv["masters"][0]["objects"][1]["kind"]["src"] = json!(media_name);
    ThemePack {
        description: description(),
        course: Course::from_json(&cv.to_string()).expect("course"),
        media: vec![(media_name.to_owned(), media_bytes)],
    }
}

fn errors_of(pack: &ThemePack) -> Vec<String> {
    check_theme_pack(pack)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

#[test]
fn m110_s6_svg_media_with_scripts_or_external_urls_is_an_error() {
    // Two realistic drawing-program exports that MUST pass with 0 errors:
    // 1. Inkscape-style export (editor namespaces, metadata/RDF with http:// URIs, empty/hash <a>).
    let inkscape_svg = br##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<svg xmlns="http://www.w3.org/2000/svg"
     xmlns:svg="http://www.w3.org/2000/svg"
     xmlns:xlink="http://www.w3.org/1999/xlink"
     xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
     xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
     xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:cc="http://creativecommons.org/ns#"
     xmlns:dc="http://purl.org/dc/elements/1.1/"
     width="120" height="80" viewBox="0 0 120 80">
  <sodipodi:namedview pagecolor="#ffffff" bordercolor="#666666"/>
  <defs>
    <linearGradient id="g1" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" style="stop-color:#2F6FEB;stop-opacity:1"/>
      <stop offset="100%" style="stop-color:#7A1F5C;stop-opacity:1"/>
    </linearGradient>
  </defs>
  <metadata>
    <rdf:RDF>
      <cc:Work rdf:about="">
        <dc:format>image/svg+xml</dc:format>
        <cc:license rdf:resource="http://creativecommons.org/licenses/publicdomain/"/>
      </cc:Work>
    </rdf:RDF>
  </metadata>
  <g inkscape:label="Layer 1">
    <a href=""><rect x="4" y="4" width="112" height="72" style="fill:url(#g1);stroke:#111111"/></a>
    <a href="#g1"><circle cx="60" cy="40" r="20" fill="#ffffff"/></a>
  </g>
</svg>"##;
    assert_eq!(
        errors_of(&pack_with_media("inkscape.svg", inkscape_svg.to_vec())),
        Vec::<String>::new()
    );

    // 2. Illustrator/Figma-style export (SVG 1.1 DOCTYPE text, <style>, embedded PNG data URI, hash <a>).
    let illustrator_svg = br##"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg version="1.1" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
     viewBox="0 0 100 100">
  <style type="text/css">
    .st0 { fill: #1a2b3c; }
    .st1 { fill: url(#grad1); }
  </style>
  <defs>
    <linearGradient id="grad1"><stop offset="0%" stop-color="#fff"/></linearGradient>
    <g id="badge"><rect width="20" height="20" class="st0"/></g>
  </defs>
  <use xlink:href="#badge" x="10" y="10"/>
  <image xlink:href="data:image/png;base64,iVBORw0KGgo=" width="10" height="10"/>
  <a xlink:href="#"><path class="st1" d="M0 0 H50 V50 Z"/></a>
</svg>"##;
    assert_eq!(
        errors_of(&pack_with_media(
            "illustrator.svg",
            illustrator_svg.to_vec()
        )),
        Vec::<String>::new()
    );
    // Clean .svgz passes too.
    assert_eq!(
        errors_of(&pack_with_media("clean.svgz", gzip_bytes(illustrator_svg))),
        Vec::<String>::new()
    );

    // Hostile SVGs MUST be refused with Severity::Error (and write_theme_pack refuses, never rewrites).
    let hostile_cases: &[(&str, &str, &[u8])] = &[
        (
            "script tag",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
        ),
        (
            "onload handler",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" onload="fetch('https://example.com')"/>"#,
        ),
        (
            "foreignObject",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject><div xmlns="http://www.w3.org/1999/xhtml"/></foreignObject></svg>"#,
        ),
        (
            "external image href",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/p.png"/></svg>"#,
        ),
        (
            "external xlink:href",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:href="//example.com/s.svg#x"/></svg>"#,
        ),
        (
            "javascript href",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="javascript:alert(1)"><rect width="10" height="10"/></a></svg>"#,
        ),
        (
            "data text/html",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="data:text/html,<script>alert(1)</script>"><rect/></a></svg>"#,
        ),
        (
            "style external url",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="background:url(https://example.com/a.png)"/></svg>"#,
        ),
        (
            "style element @import",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><style>@import url("https://example.com/x.css");</style></svg>"#,
        ),
        (
            "css backslash obfuscated url",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><style>.a{fill:\75\72\6c(https://example.com/x.png);}</style></svg>"#,
        ),
        (
            "xml-stylesheet PI",
            "a.svg",
            br#"<?xml-stylesheet type="text/css" href="https://example.com/x.css"?><svg xmlns="http://www.w3.org/2000/svg"/>"#,
        ),
        (
            "entity-hidden script in DOCTYPE",
            "a.svg",
            br#"<!DOCTYPE svg [<!ENTITY x "<script>alert(1)</script>">]><svg xmlns="http://www.w3.org/2000/svg">&x;</svg>"#,
        ),
        (
            "numeric char-ref javascript href",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="&#106;avascript:alert(1)"><rect/></a></svg>"#,
        ),
        (
            "numeric char-ref external href",
            "a.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="&#x68;ttps://example.com/p.png"/></svg>"#,
        ),
        (
            "animation targeting href",
            "a.svg",
            br##"<svg xmlns="http://www.w3.org/2000/svg"><a href="#"><set attributeName="href" to="javascript:alert(1)"/></a></svg>"##,
        ),
        (
            "svg sniffed under non-svg extension",
            "logo.xml",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
        ),
    ];
    for &(label, name, bytes) in hostile_cases {
        let p = pack_with_media(name, bytes.to_vec());
        let errs = errors_of(&p);
        assert!(!errs.is_empty(), "expected error for {label}");
        assert!(
            matches!(write_theme_pack(&p), Err(PackError::Refused(_))),
            "write_theme_pack must refuse {label}"
        );
    }

    // Hostile .svgz is refused.
    let hostile_svgz =
        gzip_bytes(br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#);
    assert!(!errors_of(&pack_with_media("evil.svgz", hostile_svgz)).is_empty());

    // .svgz decompression bomb (> 5 MiB uncompressed from tiny compressed payload) is refused.
    let bomb_plain = vec![b' '; crate::pack_svg::MAX_PACK_SVGZ_BYTES + 1024];
    let bomb_svgz = gzip_bytes(&bomb_plain);
    assert!(bomb_svgz.len() < 32 * 1024);
    let bomb_errs = errors_of(&pack_with_media("bomb.svgz", bomb_svgz));
    assert!(
        bomb_errs.iter().any(|e| e.contains("limit")),
        "expected size-limit error for svgz bomb, got {bomb_errs:?}"
    );
}

#[test]
fn m110_s6_cyclic_masters_course_template_triggers_and_case_dup_media_are_errors() {
    // 1. Cyclic-only masters pack (no top-level master) -> errors.
    let cyclic_course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "cyc", "title": "Cyclic", "scenes": [],
            "masters": [
                { "id": "a", "title": "A", "master": "b" },
                { "id": "b", "title": "B", "master": "a" }
            ]
        })
        .to_string(),
    )
    .expect("course");
    let cyclic_pack = ThemePack {
        description: description(),
        course: cyclic_course,
        media: Vec::new(),
    };
    let errs = errors_of(&cyclic_pack);
    assert!(
        errs.iter().any(|e| e.contains("needs a slide master")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("cyclic or broken parent")),
        "{errs:?}"
    );

    // 2. Template triggers: in-slide & plain next/previous navigation pass;
    //    course-ending actions and dangling targets are errors.
    let mut good_cv = course_value();
    good_cv["templates"] = json!([{
        "id": "t_ok", "title": "Interactive Template",
        "objects": [
            { "id": "next_btn", "kind": { "type": "button", "label": "Next" },
              "frame": { "x": 10, "y": 10, "w": 80, "h": 30 } },
            { "id": "prev_btn", "kind": { "type": "button", "label": "Back" },
              "frame": { "x": 100, "y": 10, "w": 80, "h": 30 } },
            { "id": "tab_btn", "kind": { "type": "button", "label": "More" },
              "frame": { "x": 190, "y": 10, "w": 80, "h": 30 } }
        ],
        "layers": [{ "id": "detail", "name": "Detail", "objects": [] }],
        "triggers": [
            { "when": { "event": "click", "object": "next_btn" },
              "action": { "action": "jump_to_slide", "target": "next" } },
            { "when": { "event": "click", "object": "prev_btn" },
              "action": { "action": "jump_to_slide", "target": "previous" } },
            { "when": { "event": "click", "object": "tab_btn" },
              "action": { "action": "show_layer", "layer": "detail" } }
        ]
    }]);
    let good_pack = ThemePack {
        description: description(),
        course: Course::from_json(&good_cv.to_string()).expect("course"),
        media: vec![("a.png".to_owned(), b"picture".to_vec())],
    };
    assert_eq!(errors_of(&good_pack), Vec::<String>::new());

    // Hostile/dangling template triggers & slide links.
    let bad_actions: &[Value] = &[
        json!({ "action": "complete_course", "status": "passed" }),
        json!({ "action": "exit_course" }),
        json!({ "action": "restart_course" }),
        json!({ "action": "submit_results" }),
        json!({ "action": "jump_to_slide", "target": { "id": "nonexistent" } }),
        json!({ "action": "lightbox_slide", "slide": "nonexistent" }),
        json!({ "action": "set_variable", "variable": "v", "op": "toggle" }),
        json!({ "action": "show_layer", "layer": "missing_layer" }),
    ];
    for action in bad_actions {
        let mut bad_cv = course_value();
        bad_cv["templates"] = json!([{
            "id": "t_bad", "title": "Bad",
            "objects": [{ "id": "btn", "kind": { "type": "button", "label": "Go" },
                "frame": { "x": 10, "y": 10, "w": 80, "h": 30 } }],
            "triggers": [{ "when": { "event": "click", "object": "btn" }, "action": action }]
        }]);
        let bad_pack = ThemePack {
            description: description(),
            course: Course::from_json(&bad_cv.to_string()).expect("course"),
            media: vec![("a.png".to_owned(), b"picture".to_vec())],
        };
        let errs = errors_of(&bad_pack);
        assert!(
            !errs.is_empty(),
            "expected error for template action {action}"
        );
    }
    // Dangling trigger event object + dangling Link::Slide in template.
    let mut bad_ref_cv = course_value();
    bad_ref_cv["templates"] = json!([{
        "id": "t_ref", "title": "Bad Ref",
        "objects": [{ "id": "txt", "kind": { "type": "text", "text": "Go", "runs": [
            { "text": "Go", "link": { "type": "slide", "slide": "gone" } }] },
            "frame": { "x": 10, "y": 10, "w": 80, "h": 30 } }],
        "triggers": [{ "when": { "event": "click", "object": "gone_btn" },
            "action": { "action": "pause_timeline" } }]
    }]);
    let bad_ref_pack = ThemePack {
        description: description(),
        course: Course::from_json(&bad_ref_cv.to_string()).expect("course"),
        media: vec![("a.png".to_owned(), b"picture".to_vec())],
    };
    let errs = errors_of(&bad_ref_pack);
    assert!(errs.len() >= 2, "expected link + trigger errors: {errs:?}");

    // 3. Case-differing duplicate media names ("Logo.png" and "logo.png") -> error.
    let mut dup_cv = course_value();
    dup_cv["masters"][0]["objects"] = json!([
        { "id": "title", "placeholder": "title",
          "kind": { "type": "text", "text": "" },
          "frame": { "x": 10, "y": 10, "w": 300, "h": 40 } },
        { "id": "i1", "kind": { "type": "image", "src": "Logo.png", "alt": "A" },
          "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } },
        { "id": "i2", "kind": { "type": "image", "src": "logo.png", "alt": "B" },
          "frame": { "x": 50, "y": 0, "w": 40, "h": 40 } }
    ]);
    let dup_pack = ThemePack {
        description: description(),
        course: Course::from_json(&dup_cv.to_string()).expect("course"),
        media: vec![
            ("Logo.png".to_owned(), b"IMG1".to_vec()),
            ("logo.png".to_owned(), b"IMG2".to_vec()),
        ],
    };
    let errs = errors_of(&dup_pack);
    assert!(
        errs.iter().any(|e| e.contains("repeated media name")),
        "{errs:?}"
    );
    assert!(matches!(
        write_theme_pack(&dup_pack),
        Err(PackError::Refused(_))
    ));
}
