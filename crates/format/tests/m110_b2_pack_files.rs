//! M110: hostile theme pack files and the SVG safety rules.

use std::io::{Cursor, Write as _};

use coursecraft_course::{Course, PackDescription, Severity};
use coursecraft_format::{
    FormatError, MAX_PACK_COURSE_BYTES, MAX_PACK_DESCRIPTION_BYTES, PACK_LIMITS, PackError,
    ThemePack, check_theme_pack, open_project, read_theme_pack, save_project, write_theme_pack,
    zip_options_for,
};
use serde_json::{Value, json};

fn base_course_value() -> Value {
    json!({
        "schema_version": 1, "id": "pack", "title": "Pack", "scenes": [],
        "masters": [
            { "id": "m1", "title": "Master", "objects": [
                { "id": "title", "placeholder": "title",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 10, "y": 10, "w": 300, "h": 40 } },
                { "id": "p", "kind": { "type": "image", "src": "a.svg", "alt": "A" },
                  "frame": { "x": 0, "y": 0, "w": 80, "h": 30 } }
            ] },
            { "id": "l1", "title": "Title", "master": "m1" }
        ]
    })
}

fn desc() -> PackDescription {
    serde_json::from_value(json!({ "format_version": 1, "id": "pack-1", "name": "Plain" }))
        .expect("description")
}

fn pack_with_media(media_name: &str, media_bytes: Vec<u8>) -> ThemePack {
    let mut cv = base_course_value();
    cv["masters"][0]["objects"][1]["kind"]["src"] = json!(media_name);
    ThemePack {
        description: desc(),
        course: Course::from_json(&cv.to_string()).expect("course"),
        media: vec![(media_name.to_owned(), media_bytes)],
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

fn has_error(pack: &ThemePack) -> bool {
    check_theme_pack(pack)
        .iter()
        .any(|i| i.severity == Severity::Error)
}

#[test]
fn m110_b2_svg_animation_url_bypass() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"><set attributeName="fill" to="url(https://example.invalid/p.svg#g)"/></rect></svg>"#;
    let pack = pack_with_media("a.svg", svg.to_vec());
    assert!(
        has_error(&pack),
        "pack checker accepted <set attributeName=\"fill\" to=\"url(https://...)\">: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_svg_animation_filter_values_bypass() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"><animate attributeName="filter" values="none;url(https://example.invalid/f.svg#x)"/></rect></svg>"#;
    let pack = pack_with_media("a.svg", svg.to_vec());
    assert!(
        has_error(&pack),
        "pack checker accepted <animate attributeName=\"filter\" values=\"url(https://...)\">: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_svg_sniff_bypass_after_4kb_comment() {
    let mut payload = b"<!-- ".to_vec();
    payload.extend(std::iter::repeat_n(b' ', 4200));
    payload.extend_from_slice(
        br#" --><svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
    );
    let pack = pack_with_media("a.xml", payload);
    assert!(
        has_error(&pack),
        "pack checker accepted SVG with <script> hidden past 4096-byte comment in non-.svg entry: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_svg_css_image_set_external_url() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect { background-image: image-set("https://example.invalid/p.png" 1x); }</style><rect width="10" height="10"/></svg>"#;
    let pack = pack_with_media("a.svg", svg.to_vec());
    assert!(
        has_error(&pack),
        "pack checker accepted CSS image-set() with external URL: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_svg_style_nested_and_cdata_script() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><style><![CDATA[rect { fill: url("https://example.invalid/x.svg#p"); }]]></style><rect width="10" height="10"/></svg>"#;
    let pack = pack_with_media("a.svg", svg.to_vec());
    assert!(has_error(&pack), "CDATA url() should be rejected");
}

#[test]
fn m110_b2_svg_foreign_object_and_data_html() {
    let svg1 = br#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject><div xmlns="http://www.w3.org/1999/xhtml">hi</div></foreignObject></svg>"#;
    assert!(has_error(&pack_with_media("a.svg", svg1.to_vec())));
    let svg2 = br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="data:text/html,<script>1</script>"/></svg>"#;
    assert!(has_error(&pack_with_media("a.svg", svg2.to_vec())));
}

#[test]
fn m110_b2_zip_unicode_case_duplicate_media() {
    let mut cv = base_course_value();
    cv["masters"][0]["objects"][1]["kind"]["src"] = json!("caf\u{00e9}.png");
    let pack = ThemePack {
        description: desc(),
        course: Course::from_json(&cv.to_string()).expect("course"),
        media: vec![
            ("caf\u{00e9}.png".to_owned(), b"one".to_vec()),
            ("CAF\u{00c9}.png".to_owned(), b"two".to_vec()),
        ],
    };
    assert!(
        has_error(&pack),
        "pack checker accepted Unicode case-duplicate media names (café.png / CAFÉ.png): {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_zip_file_and_dir_collision_media() {
    let cv = base_course_value().to_string();
    let theme = br#"{ "format_version": 1, "id": "pack-1", "name": "Plain" }"#;
    let bytes = zip_of(&[
        ("theme.json", theme),
        ("course.json", cv.as_bytes()),
        (
            "media/a.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        ),
        ("media/a.svg/nested.png", b"collide"),
    ]);
    match read_theme_pack(&bytes) {
        Err(_) => {}
        Ok(pack) => assert!(
            has_error(&pack),
            "read_theme_pack and check_theme_pack accepted file/directory collision media/a.svg and media/a.svg/nested.png"
        ),
    }
}

#[test]
fn m110_b2_zip_unicode_nfc_nfd_duplicate_media() {
    let mut cv = base_course_value();
    let nfc = "caf\u{00e9}.png";
    let nfd = "cafe\u{0301}.png";
    cv["masters"][0]["objects"][1]["kind"]["src"] = json!(nfc);
    let pack = ThemePack {
        description: desc(),
        course: Course::from_json(&cv.to_string()).expect("course"),
        media: vec![
            (nfc.to_owned(), b"one".to_vec()),
            (nfd.to_owned(), b"two".to_vec()),
        ],
    };
    assert!(
        has_error(&pack),
        "pack checker accepted NFC/NFD-equivalent media names: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_zip_case_duplicate_theme_json() {
    let cv = base_course_value().to_string();
    let theme = br#"{ "format_version": 1, "id": "pack-1", "name": "Plain" }"#;
    let other = br#"{ "format_version": 1, "id": "pack-2", "name": "Evil" }"#;
    let bytes = zip_of(&[
        ("theme.json", theme),
        ("THEME.JSON", other),
        ("course.json", cv.as_bytes()),
        (
            "media/a.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        ),
    ]);
    assert!(
        read_theme_pack(&bytes).is_err(),
        "read_theme_pack accepted both theme.json and THEME.JSON"
    );
}

#[test]
fn m110_b2_zip_case_duplicate_course_json() {
    let cv = base_course_value().to_string();
    let theme = br#"{ "format_version": 1, "id": "pack-1", "name": "Plain" }"#;
    let bytes = zip_of(&[
        ("theme.json", theme),
        ("course.json", cv.as_bytes()),
        ("COURSE.JSON", b"{}"),
        (
            "media/a.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        ),
    ]);
    assert!(
        read_theme_pack(&bytes).is_err(),
        "read_theme_pack accepted both course.json and COURSE.JSON"
    );
}

#[test]
fn m110_b2_zip_unix_symlink_entry_refused() {
    let cv = base_course_value().to_string();
    let theme = br#"{ "format_version": 1, "id": "pack-1", "name": "Plain" }"#;
    let mut out = Vec::new();
    {
        let mut w = zip::ZipWriter::new(Cursor::new(&mut out));
        w.start_file("theme.json", zip_options_for("theme.json"))
            .expect("start");
        w.write_all(theme).expect("write");
        w.start_file("course.json", zip_options_for("course.json"))
            .expect("start");
        w.write_all(cv.as_bytes()).expect("write");
        w.add_symlink(
            "media/a.svg",
            "/etc/passwd",
            zip::write::SimpleFileOptions::default(),
        )
        .expect("link");
        w.finish().expect("finish");
    }
    match read_theme_pack(&out) {
        Err(_) => {}
        Ok(pack) => assert!(
            has_error(&pack),
            "read_theme_pack and check_theme_pack accepted a zip entry with Unix symlink mode 0o120777"
        ),
    }
}

#[test]
fn m110_b2_zip_bidi_in_media_name() {
    let name = "safe\u{202e}gnp.svg";
    let pack = pack_with_media(
        name,
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
    );
    assert!(
        has_error(&pack),
        "pack checker accepted media filename containing RTL override U+202E: {:?}",
        check_theme_pack(&pack)
    );
}

#[test]
fn m110_b2_zip_hostile_numbers_and_nesting_hold_up() {
    let theme = br#"{ "format_version": 1, "id": "pack-1", "name": "Plain" }"#;
    // 1e309 (overflows f64 -> rejected by serde_json), NaN, Infinity
    for bad_json in [
        r#"{"format_version":1,"id":"p","name":"N","x":1e309}"#,
        r#"{"format_version":NaN,"id":"p","name":"N"}"#,
        r#"{"format_version":Infinity,"id":"p","name":"N"}"#,
        r#"{"format_version":-1,"id":"p","name":"N"}"#,
        r#"{"format_version":0,"id":"p","name":"N"}"#,
        r#"{"format_version":1.5,"id":"p","name":"N"}"#,
        r#"{"format_version":18446744073709551615,"id":"p","name":"N"}"#,
    ] {
        let b = zip_of(&[("theme.json", bad_json.as_bytes()), ("course.json", b"{}")]);
        assert!(read_theme_pack(&b).is_err(), "accepted {bad_json}");
    }

    // Deep nesting in course.json
    let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
    let b = zip_of(&[("theme.json", theme), ("course.json", deep.as_bytes())]);
    assert!(matches!(
        read_theme_pack(&b),
        Err(PackError::Format(FormatError::CourseJson(_)))
    ));

    // Oversized course.json
    let mut big = b" ".repeat(MAX_PACK_COURSE_BYTES + 1);
    big.extend_from_slice(b"{}");
    let b = zip_of(&[("theme.json", theme), ("course.json", &big)]);
    assert!(matches!(
        read_theme_pack(&b),
        Err(PackError::Format(FormatError::EntryTooLarge(_)))
    ));

    // Oversized theme.json
    let mut big_t = b" ".repeat(MAX_PACK_DESCRIPTION_BYTES + 1);
    big_t.extend_from_slice(b"{}");
    let b = zip_of(&[("theme.json", &big_t), ("course.json", b"{}")]);
    assert!(matches!(
        read_theme_pack(&b),
        Err(PackError::Format(FormatError::EntryTooLarge(_)))
    ));

    // Course renamed to .cctheme and pack renamed to .ccraft
    let course = Course::from_json(&base_course_value().to_string()).expect("course");
    let ccraft = save_project::<Vec<u8>>(&course, &[]).expect("save");
    assert!(matches!(
        read_theme_pack(&ccraft),
        Err(PackError::NotAThemePack)
    ));
    let valid_pack = pack_with_media(
        "a.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
    );
    let pack_bytes = write_theme_pack(&valid_pack).expect("write");
    assert_eq!(open_project(&pack_bytes), Err(FormatError::ThemePack));

    // Exact limits: 500 entries OK vs 501 refused
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("theme.json".to_owned(), theme.to_vec()),
        (
            "course.json".to_owned(),
            base_course_value().to_string().into_bytes(),
        ),
    ];
    for i in 0..(PACK_LIMITS.max_entries - 2) {
        entries.push((format!("media/f{i}.bin"), vec![0]));
    }
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    assert!(read_theme_pack(&zip_of(&refs)).is_ok());
    entries.push(("media/overflow.bin".to_owned(), vec![0]));
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    assert!(matches!(
        read_theme_pack(&zip_of(&refs)),
        Err(PackError::Format(FormatError::TooManyEntries))
    ));
}

#[test]
fn m110_b2_zip_non_svgz_deflate_bomb_in_svgz_extension() {
    let mut zbuf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(Cursor::new(&mut zbuf));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("x", opts).expect("start");
        let bomb = vec![b' '; 6 * 1024 * 1024];
        w.write_all(&bomb).expect("write");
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
    gz.extend_from_slice(&((6 * 1024 * 1024_u32).to_le_bytes()));

    let pack = pack_with_media("a.svgz", gz);
    assert!(has_error(&pack), "6 MiB svgz bomb should be refused");
}

#[test]
fn m110_b2_truncated_zip_and_wrong_types() {
    let valid_pack = pack_with_media(
        "a.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
    );
    let pack_bytes = write_theme_pack(&valid_pack).expect("write");
    for cut in [0, 1, 10, pack_bytes.len() / 2, pack_bytes.len() - 1] {
        assert!(read_theme_pack(&pack_bytes[..cut]).is_err());
    }
    // Wrong types in theme.json
    let cv = base_course_value().to_string();
    for bad in [
        br#"{ "format_version": 1, "id": 123, "name": "Plain" }"#.as_slice(),
        br#"{ "format_version": 1, "id": "p", "name": true }"#,
        br#"{ "format_version": 1, "id": "p", "name": "Plain", "author": [] }"#,
        br#"{ "format_version": 1, "id": "p", "name": "Plain", "credits": null }"#,
        br#"{ "format_version": 1, "id": "p", "name": "Plain", "variants": null }"#,
        br#"{ "format_version": "1", "id": "p", "name": "Plain" }"#,
        br#"{ "format_version": true, "id": "p", "name": "Plain" }"#,
        br#"{ "format_version": null, "id": "p", "name": "Plain" }"#,
    ] {
        let b = zip_of(&[("theme.json", bad), ("course.json", cv.as_bytes())]);
        assert!(
            read_theme_pack(&b).is_err(),
            "accepted {}",
            String::from_utf8_lossy(bad)
        );
    }
}

fn svg_pack(body: &str) -> ThemePack {
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{body}</svg>"#);
    pack_with_media("a.svg", svg.into_bytes())
}

#[test]
fn m110_b2_svg_comment_marks_in_a_string_or_url_hide_nothing() {
    for body in [
        r#"<style>a{content:"/*"} b{fill:url(https://example.invalid/x)} c{content:"*/"}</style>"#,
        r#"<style>a{fill:url(#a/*)} b{fill:url(https://example.invalid/x)} c{fill:url(#*/)}</style>"#,
        r#"<rect style="fill:u/**/rl(#a); mask:url(/*#*/https://example.invalid/x)"/>"#,
    ] {
        assert!(has_error(&svg_pack(body)), "{body}");
    }
}

#[test]
fn m110_b2_svg_fetches_are_refused_wherever_they_are_written() {
    for body in [
        r#"<rect xml:base="https://example.invalid/" fill="url(#g)"/>"#,
        r#"<rect color="url(https://example.invalid/x)"/>"#,
        r#"<rect style="background:src('https://example.invalid/x')"/>"#,
        r#"<rect style="background:image('https://example.invalid/x')"/>"#,
        r#"<rect><set attributeName="fill" to="\75rl(https://example.invalid/x)"/></rect>"#,
    ] {
        assert!(has_error(&svg_pack(body)), "{body}");
    }
}

#[test]
fn m110_b2_svg_fragments_and_embedded_pictures_are_still_allowed() {
    let pack = svg_pack(concat!(
        r##"<rect fill="url(#g)" style="mask:url('#m'); background:url(data:image/png;base64,AA==)">"##,
        r##"<animate attributeName="fill" values="red;url(#g);blue"/></rect>"##,
    ));
    assert!(!has_error(&pack), "{:?}", check_theme_pack(&pack));
}

#[test]
fn m110_b2_renamed_svg_is_found_with_any_prefix_and_when_it_cannot_be_unpacked() {
    let prefixed = br#"<s:svg xmlns:s="http://www.w3.org/2000/svg"><s:script/></s:svg>"#;
    assert!(has_error(&pack_with_media("a.xml", prefixed.to_vec())));
    let damaged = [
        0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0xff, 1, 2, 3, 4, 5, 6, 7, 8,
    ];
    assert!(has_error(&pack_with_media("a.bin", damaged.to_vec())));
}

#[test]
fn m110_b2_course_is_never_written_under_a_pack_name() {
    let dir = std::env::temp_dir().join(format!("m110-b2-names-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("dir");
    let target = dir.join("look.CCTHEME");
    let course = Course::from_json(&base_course_value().to_string()).expect("course");
    let none: [(String, Vec<u8>); 0] = [];
    assert!(coursecraft_format::save_ccraft_atomic(&target, &course, &none).is_err());
    assert!(coursecraft_format::write_course_json_atomic(&target, &course, &none).is_err());
    let mut record = coursecraft_format::FolderRecord::new();
    assert!(coursecraft_format::save_project_folder(&target, &course, &none, &mut record).is_err());
    assert!(!target.exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn m110_b2_course_with_a_link_or_twin_names_still_opens() {
    let cv = base_course_value().to_string();
    let bytes = zip_of(&[
        ("course.json", cv.as_bytes()),
        ("COURSE.JSON", b"{}"),
        ("media/a\u{202e}.png", b"x"),
    ]);
    assert!(open_project(&bytes).is_ok());
}
