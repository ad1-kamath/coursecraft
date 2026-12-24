//! M110 s6: reading and writing theme packs, hostile files included.

use std::io::Cursor;

use coursecraft_course::{Course, PackDescription};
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
