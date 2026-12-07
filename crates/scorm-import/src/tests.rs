#![allow(clippy::unwrap_used, clippy::expect_used)]

use craft_zip::{Compression, Writer};

use crate::package::{Package, resolve};
use crate::{ImportKind, Limits, ScormImportError, import_scorm, looks_like_scorm};
use coursecraft_course::media_references;

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
const REFERENCE: &str = include_str!("../../../examples/reference-course/course.json");

pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = Writer::new();
    for (name, data) in files {
        w.add(name, data, Compression::Deflated).unwrap();
    }
    w.finish().unwrap()
}

#[test]
fn not_a_zip_is_refused() {
    assert_eq!(
        import_scorm(b"hello", "T").unwrap_err(),
        ScormImportError::NotAZip
    );
}

#[test]
fn zip_without_manifest_is_refused() {
    let bytes = zip(&[("index.html", b"<p>x</p>")]);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::NoManifest
    );
}

#[test]
fn manifest_only_package_is_empty_for_now() {
    let bytes = zip(&[("imsmanifest.xml", b"<manifest/>")]);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::Empty
    );
}

#[test]
fn looks_like_scorm_needs_a_root_manifest() {
    assert!(looks_like_scorm(&zip(&[(
        "imsmanifest.xml",
        b"<manifest/>"
    )])));
    assert!(!looks_like_scorm(&zip(&[(
        "sub/imsmanifest.xml",
        b"<manifest/>"
    )])));
    assert!(!looks_like_scorm(b"hello"));
}

#[test]
fn highly_compressible_package_is_refused() {
    let zeros = vec![0u8; 40 * 1024 * 1024];
    let bytes = zip(&[("imsmanifest.xml", b"<manifest/>"), ("big.bin", &zeros)]);
    assert!(bytes.len() < 1024 * 1024);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::Limit("expansion ratio")
    );
}

#[test]
fn part_and_entry_limits_are_enforced() {
    let bytes = zip(&[("a.txt", &[1u8; 5000]), ("b.txt", b"x")]);
    let small_part = Limits {
        max_part_bytes: 100,
        ..Limits::default()
    };
    assert!(matches!(
        Package::open(&bytes, &small_part),
        Err(ScormImportError::Limit("part size"))
    ));
    let few = Limits {
        max_entries: 1,
        ..Limits::default()
    };
    assert!(matches!(
        Package::open(&bytes, &few),
        Err(ScormImportError::Limit("entry count"))
    ));
}

#[test]
fn package_reads_entries() {
    let bytes = zip(&[("a/b.txt", b"hi")]);
    let p = Package::open(&bytes, &Limits::default()).unwrap();
    assert_eq!(p.get("a/b.txt"), Some(&b"hi"[..]));
    assert_eq!(p.get("a/c.txt"), None);
    assert_eq!(p.paths().collect::<Vec<_>>(), vec!["a/b.txt"]);
}

#[test]
fn resolve_stays_inside_the_package() {
    assert_eq!(resolve("a/b.html", "../c.png").as_deref(), Some("c.png"));
    assert_eq!(resolve("a/b.html", "../../c.png"), None);
    assert_eq!(
        resolve("a/b.html", "d/e.png?x=1#y").as_deref(),
        Some("a/d/e.png")
    );
    assert_eq!(resolve("b.html", "./c.png").as_deref(), Some("c.png"));
    assert_eq!(resolve("a/b.html", "https://x/y.png"), None);
    assert_eq!(resolve("a/b.html", "C:/x"), None);
    assert_eq!(resolve("a/b.html", "/x.png"), None);
    assert_eq!(resolve("a/b.html", "a\\b.png"), None);
    assert_eq!(resolve("a/b.html", "a\u{0}b.png"), None);
    assert_eq!(resolve("a/b.html", ""), None);
}

#[test]
fn find_falls_back_to_case_insensitive() {
    let bytes = zip(&[("Index.HTML", b"x")]);
    let p = Package::open(&bytes, &Limits::default()).unwrap();
    assert_eq!(p.find("index.html?x=1"), Some("Index.HTML"));
    assert_eq!(p.find("Index.HTML#top"), Some("Index.HTML"));
    assert_eq!(p.find("other.html"), None);
}

/// A published package, built by hand: manifest, `course.json`, and every media file.
fn published(course_json: &str) -> Vec<u8> {
    let course = coursecraft_course::Course::from_json(course_json).unwrap();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            "imsmanifest.xml".into(),
            b"<manifest><schemaversion>1.2</schemaversion></manifest>".to_vec(),
        ),
        ("course.json".into(), course_json.as_bytes().to_vec()),
    ];
    for r in media_references(&course) {
        if r.src.ends_with('/') {
            files.push((format!("media/{}index.html", r.src), b"<p>w</p>".to_vec()));
        } else if !files.iter().any(|(n, _)| *n == format!("media/{}", r.src)) {
            files.push((format!("media/{}", r.src), r.src.as_bytes().to_vec()));
        }
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    zip(&refs)
}

#[test]
fn published_package_is_restored_exactly() {
    let imported = import_scorm(&published(HELLO), "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Restored);
    assert_eq!(
        imported.report.scorm_version,
        Some(crate::ScormVersion::V12)
    );
    let source = coursecraft_course::Course::from_json(HELLO).unwrap();
    assert_eq!(
        serde_json::to_value(&imported.course).unwrap(),
        serde_json::to_value(&source).unwrap()
    );
    assert!(imported.report.notes.is_empty());
}

#[test]
fn published_media_comes_back_under_the_course_names() {
    let imported = import_scorm(&published(REFERENCE), "T").unwrap();
    let course = coursecraft_course::Course::from_json(REFERENCE).unwrap();
    let mut want: Vec<String> = media_references(&course)
        .into_iter()
        .filter(|r| !r.src.ends_with('/'))
        .map(|r| r.src)
        .collect();
    want.sort();
    want.dedup();
    assert!(!want.is_empty());
    let mut got: Vec<String> = imported
        .media
        .iter()
        .filter(|(k, _)| !k.starts_with("web/"))
        .map(|(k, _)| k.clone())
        .collect();
    got.sort();
    assert_eq!(got, want);
    assert!(
        imported.report.notes.is_empty(),
        "{:?}",
        imported.report.notes
    );
    for (k, bytes) in &imported.media {
        if !k.starts_with("web/") {
            assert_eq!(bytes, k.as_bytes());
        }
    }
    assert_eq!(imported.report.media, imported.media.len());
}

#[test]
fn restore_uses_the_names_the_package_course_names() {
    let renamed = REFERENCE.replace("logo.png", "logo-720.png");
    let imported = import_scorm(&published(&renamed), "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Restored);
    assert!(imported.media.iter().any(|(k, _)| k == "logo-720.png"));
    assert!(!imported.media.iter().any(|(k, _)| k == "logo.png"));
    assert!(imported.report.notes.is_empty());
}

#[test]
fn missing_media_is_a_note_and_the_reference_stays() {
    let course = coursecraft_course::Course::from_json(REFERENCE).unwrap();
    let bytes = zip(&[
        ("imsmanifest.xml", b"<manifest/>"),
        ("course.json", REFERENCE.as_bytes()),
    ]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Restored);
    assert!(imported.media.is_empty());
    assert!(!imported.report.notes.is_empty());
    assert_eq!(
        serde_json::to_value(&imported.course).unwrap(),
        serde_json::to_value(&course).unwrap()
    );
}

#[test]
fn broken_course_json_falls_back_to_conversion() {
    let bytes = zip(&[
        (
            "imsmanifest.xml",
            br#"<manifest><organizations default="o"><organization identifier="o"><title>T</title>
<item identifier="i" identifierref="r"><title>Page</title></item></organization></organizations>
<resources><resource identifier="r" type="webcontent" href="sco.html"/></resources></manifest>"#,
        ),
        ("course.json", b"{}"),
        ("sco.html", b"<p>x</p>"),
    ]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Converted);
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("course.json"))
    );
}

fn with_course(course: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut files: Vec<(&str, &[u8])> = vec![
        ("imsmanifest.xml", b"<manifest/>"),
        ("course.json", course.as_bytes()),
    ];
    files.extend_from_slice(extra);
    zip(&files)
}

#[test]
fn unsafe_media_paths_are_not_restored() {
    // craft_zip refuses to write `..` entry names, so the hostile entry cannot be
    // built here; the course path alone must be rejected and noted.
    let evil = REFERENCE.replace("alt-state.png", "../x");
    let bytes = with_course(&evil, &[]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert!(imported.media.iter().all(|(k, _)| !k.contains("..")));
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("../x"))
    );

    // An unsafe web folder is a validation error: the course is not restored.
    let evil = REFERENCE.replace("web/mini", "web/../y");
    let bytes = with_course(&evil, &[]);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::Empty
    );
}

#[test]
fn web_folder_files_come_back_with_bytes() {
    let imported = import_scorm(&published(REFERENCE), "T").unwrap();
    let page = imported
        .media
        .iter()
        .find(|(k, _)| k == "web/mini/index.html");
    assert_eq!(page.map(|(_, b)| b.as_slice()), Some(&b"<p>w</p>"[..]));
}

#[test]
fn case_variant_references_copy_one_entry_once() {
    let letters: Vec<char> = "abcdefghij".chars().collect();
    let states: Vec<String> = (0..1000u32)
        .map(|i| {
            let stem: String = letters
                .iter()
                .enumerate()
                .map(|(j, c)| {
                    if i >> j & 1 == 1 {
                        c.to_ascii_uppercase()
                    } else {
                        *c
                    }
                })
                .collect();
            let name = if i == 0 {
                "alt".to_owned()
            } else {
                format!("v{i}")
            };
            format!(r#"{{ "name": "{name}", "src": "{stem}.png" }}"#)
        })
        .collect();
    let course = REFERENCE.replace(
        r#"{ "name": "alt", "src": "alt-state.png" }"#,
        &states.join(","),
    );
    let big = vec![7u8; 900 * 1024];
    let bytes = with_course(&course, &[("media/abcdefghij.png", &big)]);
    let imported = import_scorm(&bytes, "T").unwrap_or_else(|e| panic!("{e}"));
    let total: usize = imported
        .media
        .iter()
        .filter(|(k, _)| k.to_lowercase() == "abcdefghij.png")
        .map(|(_, b)| b.len())
        .sum();
    assert!(total <= 900 * 1024, "{total}");
}

#[test]
fn query_in_a_media_path_is_missing() {
    let course = REFERENCE.replace("alt-state.png", "alt-state.png?x=1");
    let bytes = with_course(&course, &[("media/alt-state.png", b"x")]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert!(imported.media.iter().all(|(k, _)| !k.contains('?')));
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("x=1"))
    );
}

// ---- conversion: scenes, slides, media

const SAMPLE_12: &str = r#"<?xml version="1.0"?>
<manifest identifier="m" xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <metadata><schema>ADL SCORM</schema><schemaversion>1.2</schemaversion></metadata>
  <organizations default="org1">
    <organization identifier="org1">
      <title>Safety</title>
      <item identifier="a"><title>Safety 101</title>
        <item identifier="a1" identifierref="r1"><title>Lesson</title></item>
      </item>
      <item identifier="b"><title>Module A</title>
        <item identifier="b1" identifierref="r2"><title>Part 1</title></item>
        <item identifier="b2" identifierref="r3"><title>Part 2</title></item>
      </item>
    </organization>
  </organizations>
  <resources>
    <resource identifier="r1" type="webcontent" adlcp:scormType="sco" href="l.html"/>
    <resource identifier="r2" type="webcontent" adlcp:scormType="sco" href="p1.html"/>
    <resource identifier="r3" type="webcontent" adlcp:scormType="sco" href="p2.html"/>
  </resources>
</manifest>"#;

pub(crate) fn manifest_with(items: &str, resources: &str) -> String {
    format!(
        r#"<manifest xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
<organizations default="o"><organization identifier="o"><title>Course</title>{items}</organization></organizations>
<resources>{resources}</resources></manifest>"#
    )
}

pub(crate) fn assert_valid(course: &coursecraft_course::Course) {
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn items_become_scenes_and_slides() {
    let bytes = zip(&[
        ("imsmanifest.xml", SAMPLE_12.as_bytes()),
        ("l.html", b"<h1>L</h1>"),
        ("p1.html", b"<h1>1</h1>"),
        ("p2.html", b"<h1>2</h1>"),
    ]);
    let imported = import_scorm(&bytes, "File").unwrap();
    let c = &imported.course;
    assert_eq!(imported.report.kind, ImportKind::Converted);
    assert_eq!(c.title, "Safety");
    assert_eq!(c.scenes.len(), 2);
    assert_eq!(c.scenes[0].title, "Safety 101");
    assert_eq!(c.scenes[0].slides.len(), 1);
    assert_eq!(c.scenes[1].title, "Module A");
    assert_eq!(c.scenes[1].slides.len(), 2);
    assert_eq!(imported.report.slides, 3);
    assert_eq!(imported.report.scenes, 2);
    assert_valid(c);
}

#[test]
fn flat_items_share_one_scene_named_after_the_course() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>One</title></item>
<item identifier="b" identifierref="r"><title>Two</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="a.html"/>"#,
    );
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("a.html", b"<p>x</p>")]);
    let c = import_scorm(&bytes, "File").unwrap().course;
    assert_eq!(c.scenes.len(), 1);
    assert_eq!(c.scenes[0].title, "Course");
    assert_eq!(c.scenes[0].slides.len(), 2);
    assert_valid(&c);
}

#[test]
fn missing_resource_gives_a_title_slide() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="nope"><title>Ghost</title></item>"#,
        "",
    );
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes())]);
    let c = import_scorm(&bytes, "File").unwrap().course;
    let slide = &c.scenes[0].slides[0];
    assert_eq!(slide.title, "Ghost");
    assert_eq!(slide.objects.len(), 1);
    assert!(matches!(
        &slide.objects[0].kind,
        coursecraft_course::ObjectKind::Text { text, .. } if text == "Ghost"
    ));
    assert_valid(&c);
}

fn png() -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend_from_slice(&[0, 0, 0, 13]);
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&[0u8; 32]);
    v
}

#[test]
fn picture_launch_becomes_a_picture_slide() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>Pic</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="pic.html"/>"#,
    );
    let data = png();
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("pic.html", &data)]);
    let imported = import_scorm(&bytes, "File").unwrap();
    let slide = &imported.course.scenes[0].slides[0];
    assert!(matches!(
        &slide.objects[0].kind,
        coursecraft_course::ObjectKind::Image { src, .. } if src == "pic.html"
    ));
    assert_eq!(imported.media.len(), 1);
    assert_eq!(imported.media[0].0, "pic.html");
    assert_eq!(imported.media[0].1, data);
    assert_valid(&imported.course);
}

#[test]
fn unknown_file_is_kept_with_a_slide_that_says_so() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>Flash</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="b.swf"/>"#,
    );
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("b.swf", b"FWS\x09data")]);
    let imported = import_scorm(&bytes, "File").unwrap();
    assert!(imported.media.iter().any(|(k, _)| k == "b.swf"));
    let notes: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("b.swf"))
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].slide, Some(1));
    let slide = &imported.course.scenes[0].slides[0];
    let text = slide.objects.iter().any(|o| {
        matches!(&o.kind, coursecraft_course::ObjectKind::Text { text, .. } if text.contains("b.swf"))
    });
    assert!(text);
    assert_valid(&imported.course);
}

#[test]
fn slide_cap_stops_at_the_limit() {
    let mut items = String::new();
    for i in 0..5000 {
        items.push_str(&format!(
            r#"<item identifier="i{i}"><title>Item {i}</title></item>"#
        ));
    }
    let m = manifest_with(&items, "");
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes())]);
    let start = std::time::Instant::now();
    let imported = import_scorm(&bytes, "File").unwrap();
    assert!(start.elapsed().as_secs() < 120);
    assert_eq!(imported.course.slides().count(), 1000);
    let caps: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("Only the first 1000 slides"))
        .collect();
    assert_eq!(caps.len(), 1);
    assert_valid(&imported.course);
}

#[test]
fn mastery_without_questions_is_noted() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>P</title>
<adlcp:masteryscore>80</adlcp:masteryscore></item>"#,
        r#"<resource identifier="r" type="webcontent" href="a.html"/>"#,
    );
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("a.html", b"<p>x</p>")]);
    let imported = import_scorm(&bytes, "File").unwrap();
    assert!(imported.course.quiz.is_none());
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("pass mark") && n.detail.contains("80"))
    );
    assert_valid(&imported.course);
}

#[test]
fn manifest_notes_and_carried_notes_reach_the_report() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>P</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="../escape.html"/>"#,
    );
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes())]);
    let imported = import_scorm(&bytes, "File").unwrap();
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("outside the package"))
    );
}

#[test]
fn metadata_title_names_the_course_when_the_organization_has_none() {
    let m = r#"<manifest xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  xmlns:lom="http://ltsc.ieee.org/xsd/LOM">
<metadata><lom:lom><lom:general><lom:title><lom:string language="en"> Fire Drill </lom:string></lom:title></lom:general></lom:lom></metadata>
<organizations default="o"><organization identifier="o">
<item identifier="a" identifierref="r"><title>P</title></item></organization></organizations>
<resources><resource identifier="r" type="webcontent" href="a.html"/></resources></manifest>"#;
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("a.html", b"<p>x</p>")]);
    let c = import_scorm(&bytes, "File").unwrap().course;
    assert_eq!(c.title, "Fire Drill");
    assert_valid(&c);
}

#[test]
fn file_name_is_the_last_title_resort() {
    let m = manifest_with(r#"<item identifier="a"><title>P</title></item>"#, "")
        .replace("<title>Course</title>", "");
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes())]);
    assert_eq!(import_scorm(&bytes, "File").unwrap().course.title, "File");
}

#[test]
fn one_file_launched_three_times_is_one_media_entry() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>A</title></item>
<item identifier="b" identifierref="r"><title>B</title></item>
<item identifier="c" identifierref="r"><title>C</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="pic.png"/>"#,
    );
    let data = png();
    let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("pic.png", &data)]);
    let imported = import_scorm(&bytes, "File").unwrap();
    assert_eq!(imported.course.slides().count(), 3);
    assert_eq!(imported.media.len(), 1);
    assert_eq!(imported.report.media, 1);
    assert_valid(&imported.course);
}

#[test]
fn paths_that_sanitise_alike_get_distinct_safe_keys() {
    let mut sink = crate::build::MediaSink::new(u64::MAX);
    let a = sink.add("a:b.png", 1).unwrap();
    let b = sink.add("a_b.png", 1).unwrap();
    let c = sink.add("web/x.png", 1).unwrap();
    let d = sink.add("WEB/y.png", 1).unwrap();
    let e = sink.add("q?x#y.png", 1).unwrap();
    assert_ne!(a, b);
    let keys = [&a, &b, &c, &d, &e];
    let unique: std::collections::HashSet<&str> = keys.iter().map(|s| s.as_str()).collect();
    assert_eq!(unique.len(), 5);
    for k in keys {
        assert!(coursecraft_course::is_safe_media_path(k), "{k}");
        assert!(!k.contains(['?', '#']), "{k}");
        assert!(!k.to_ascii_lowercase().starts_with("web/"), "{k}");
    }
    assert_eq!(e, "q_x_y.png");
    assert_eq!(sink.add("a:b.png", 1), Some(a));
}

#[test]
fn media_sink_keeps_to_its_budget() {
    let mut pkg = Package::open(
        &zip(&[("a.png", &[0; 6]), ("b.png", &[0; 6]), ("c.png", &[0; 4])]),
        &Limits::default(),
    )
    .unwrap();
    let mut sink = crate::build::MediaSink::new(10);
    assert!(sink.add("a.png", 6).is_some());
    assert!(sink.add("b.png", 6).is_none());
    assert!(sink.add("c.png", 4).is_some());
    assert_eq!(sink.room(), 0);
    assert_eq!(sink.into_files(&mut pkg).len(), 2);
}

/// A zip whose entries are stored, so a big plain file is not refused for its expansion ratio.
fn stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = Writer::new();
    for (name, data) in files {
        w.add(name, data, Compression::Stored).unwrap();
    }
    w.finish().unwrap()
}

#[test]
fn huge_titles_are_cut_on_every_slide() {
    let huge = "x".repeat(3 * 1024 * 1024);
    let m = format!(
        r#"<manifest><organizations default="o"><organization identifier="o"><title>{huge}</title>
<item identifier="a"><title>{huge}</title></item>
<item identifier="b" identifierref="r"><title>{huge}</title></item>
<item identifier="c" identifierref="q"><title>{huge}</title></item>
</organization></organizations><resources>
<resource identifier="r" type="webcontent" href="page.html"/>
<resource identifier="q" type="imsqti_item_xmlv2p1" href="q.xml"/>
</resources></manifest>"#
    );
    let page = "<p>one</p>".to_owned() + &"<p>word word word word word</p>".repeat(400);
    let q = r#"<assessmentItem><responseDeclaration identifier="R"><correctResponse><value>A</value></correctResponse></responseDeclaration>
<itemBody><choiceInteraction responseIdentifier="R" maxChoices="1"><simpleChoice identifier="A">x</simpleChoice><simpleChoice identifier="B">y</simpleChoice></choiceInteraction></itemBody></assessmentItem>"#;
    let bytes = stored(&[
        ("imsmanifest.xml", m.as_bytes()),
        ("page.html", page.as_bytes()),
        ("q.xml", q.as_bytes()),
    ]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    assert!(imported.course.title.chars().count() <= 200);
    let slides: Vec<_> = imported.course.slides().collect();
    assert!(slides.len() > 3, "{}", slides.len());
    for slide in slides {
        // A continuation title adds " (n)" to the cut title.
        assert!(slide.title.chars().count() <= 210, "{}", slide.title.len());
        let json = serde_json::to_string(slide).unwrap();
        assert!(json.len() < 64 * 1024, "{}", json.len());
    }
}

#[test]
fn notes_are_capped_and_cut_on_the_restore_path() {
    let size = coursecraft_course::Size::default();
    let long = "a".repeat(180);
    let slides: Vec<serde_json::Value> = (0..150)
        .map(|i| {
            let mut s = crate::slides::slide(
                "S",
                vec![crate::slides::picture_object(
                    size,
                    &format!("p{i}/{long}/{long}/{long}.png"),
                    "",
                )],
            );
            s["id"] = serde_json::Value::from(format!("slide-{i}"));
            s
        })
        .collect();
    let doc = serde_json::json!({
        "schema_version": 1,
        "id": "c",
        "title": "C",
        "slide_size": { "w": size.w, "h": size.h },
        "scenes": [{ "id": "scene-1", "title": "S", "slides": slides }],
    });
    let bytes = with_course(&doc.to_string(), &[]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Restored);
    let notes = &imported.report.notes;
    assert_eq!(notes.len(), 101, "{}", notes.len());
    assert_eq!(notes[100].detail, "…and 50 more.");
    for n in notes {
        assert!(n.detail.chars().count() <= 501, "{}", n.detail.len());
    }
    assert!(notes[0].detail.ends_with('…'));
}

#[test]
fn rotating_static_pages_stop_at_the_reading_limit() {
    let page = "<p>".to_owned() + &"word ".repeat(2000) + "</p>";
    let mut items = String::new();
    let mut resources = String::new();
    for i in 0..5 {
        resources.push_str(&format!(
            r#"<resource identifier="r{i}" type="webcontent" href="p{i}.html"/>"#
        ));
    }
    for i in 0..1000 {
        let r = i % 5;
        items.push_str(&format!(
            r#"<item identifier="i{i}" identifierref="r{r}"><title>Item {i}</title></item>"#
        ));
    }
    let m = manifest_with(&items, &resources);
    let names: Vec<String> = (0..5).map(|i| format!("p{i}.html")).collect();
    let mut files: Vec<(&str, &[u8])> = vec![("imsmanifest.xml", m.as_bytes())];
    for n in &names {
        files.push((n, page.as_bytes()));
    }
    let bytes = zip(&files);
    let limits = Limits {
        max_html_bytes: 10 * page.len() as u64,
        ..Limits::default()
    };
    let imported = crate::import_scorm_with_limits(&bytes, "T", limits).unwrap();
    assert_valid(&imported.course);
    assert_eq!(imported.course.slides().count(), 1000);
    let reading: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("reading limit"))
        .collect();
    assert_eq!(reading.len(), 1, "{:?}", imported.report.notes);
}

#[test]
fn rotating_pages_parse_within_the_work_ceiling() {
    let page = "<p>".to_owned() + &"word ".repeat(2000) + "</p>";
    let mut resources = String::new();
    for i in 0..5 {
        resources.push_str(&format!(
            r#"<resource identifier="r{i}" type="webcontent" href="p{i}.html"/>"#
        ));
    }
    let m = manifest_with("", &resources);
    let names: Vec<String> = (0..5).map(|i| format!("p{i}.html")).collect();
    let mut files: Vec<(&str, &[u8])> = vec![("imsmanifest.xml", m.as_bytes())];
    for n in &names {
        files.push((n, page.as_bytes()));
    }
    let limits = Limits {
        max_html_bytes: 10 * page.len() as u64,
        ..Limits::default()
    };
    let pkg = Package::open(&zip(&files), &limits).unwrap();
    let manifest = crate::manifest::read(&pkg, &limits).unwrap();
    let mut cx = crate::build::Ctx::new(&pkg, &manifest, &limits, Vec::new());
    for i in 0..1000 {
        let res = manifest.resource(&format!("r{}", i % 5)).unwrap();
        cx.resource_slides("T", res);
    }
    assert!(
        cx.pages.work <= 4 * limits.max_html_bytes,
        "{}",
        cx.pages.work
    );
}

#[test]
fn interactive_pages_are_read_once_however_often_they_rotate() {
    let page = b"<p>x</p><script>go()</script>";
    let mut resources = String::new();
    for i in 0..50 {
        let p = i % 5;
        resources.push_str(&format!(
            r#"<resource identifier="r{i}" type="webcontent" href="p{p}.html"/>"#
        ));
    }
    let m = manifest_with("", &resources);
    let names: Vec<String> = (0..5).map(|i| format!("p{i}.html")).collect();
    let mut files: Vec<(&str, &[u8])> = vec![("imsmanifest.xml", m.as_bytes())];
    for n in &names {
        files.push((n, page));
    }
    let limits = Limits::default();
    let pkg = Package::open(&zip(&files), &limits).unwrap();
    let manifest = crate::manifest::read(&pkg, &limits).unwrap();
    let mut cx = crate::build::Ctx::new(&pkg, &manifest, &limits, Vec::new());
    for round in 0..20 {
        for i in 0..50 {
            let res = manifest.resource(&format!("r{i}")).unwrap();
            let made = cx.resource_slides("T", res);
            assert_eq!(made.len(), 1, "round {round}, r{i}");
        }
    }
    assert_eq!(cx.pages.work, 5 * page.len() as u64);
}

#[test]
fn a_shared_dependency_is_scanned_once() {
    let mut resources = String::from(
        r#"<resource identifier="shared" type="webcontent" adlcp:scormtype="asset"><file href="shared/lib.html"/></resource>"#,
    );
    for i in 0..50 {
        resources.push_str(&format!(
            r#"<resource identifier="r{i}" type="webcontent" adlcp:scormtype="sco" href="p{i}.html"><dependency identifierref="shared"/></resource>"#
        ));
    }
    let m = manifest_with("", &resources);
    let names: Vec<String> = (0..50).map(|i| format!("p{i}.html")).collect();
    let page = b"<p>x</p><script>go()</script>";
    let mut files: Vec<(&str, &[u8])> = vec![
        ("imsmanifest.xml", m.as_bytes()),
        (
            "shared/lib.html",
            b"<link rel=stylesheet href=\"a.css\"><p>lib</p>",
        ),
        ("shared/a.css", b"body{background:url(bg.png)}"),
        ("shared/bg.png", b"png"),
    ];
    for n in &names {
        files.push((n, page));
    }
    let limits = Limits::default();
    let mut pkg = Package::open(&zip(&files), &limits).unwrap();
    let manifest = crate::manifest::read(&pkg, &limits).unwrap();
    let mut cx = crate::build::Ctx::new(&pkg, &manifest, &limits, Vec::new());
    for i in 0..50 {
        let res = manifest.resource(&format!("r{i}")).unwrap();
        cx.resource_slides("T", res);
    }
    // Each launch page once, then lib.html and a.css once for all 50 resources.
    assert_eq!(cx.web.scans, 52);
    let media = cx.media.into_files(&mut pkg);
    assert!(media.iter().any(|(k, _)| k == "web/sco-r49/shared/bg.png"));
}

#[test]
fn media_and_web_copies_share_one_output_budget() {
    let mut big = png();
    big.resize(1024 * 1024, 0);
    let m = manifest_with(
        r#"<item identifier="a" identifierref="pic"><title>Picture</title></item>
<item identifier="b" identifierref="web"><title>Page</title></item>"#,
        r#"<resource identifier="pic" type="webcontent" adlcp:scormtype="asset" href="big.png"/>
<resource identifier="web" type="webcontent" adlcp:scormtype="sco" href="page.html"/>"#,
    );
    let page = b"<img src=\"big.png\"><script>go()</script>";
    let bytes = stored(&[
        ("imsmanifest.xml", m.as_bytes()),
        ("big.png", &big),
        ("page.html", page),
    ]);
    let budget = big.len() as u64 + 200 * 1024;
    let limits = Limits {
        max_total_bytes: budget,
        ..Limits::default()
    };
    let imported = crate::import_scorm_with_limits(&bytes, "T", limits).unwrap();
    assert_valid(&imported.course);
    let kept: u64 = imported.media.iter().map(|(_, b)| b.len() as u64).sum();
    assert!(kept <= budget, "{kept} > {budget}");
    assert!(imported.media.iter().any(|(k, _)| k == "big.png"));
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("import limit")),
        "{:?}",
        imported.report.notes
    );
}

#[test]
fn page_media_whose_bytes_are_another_kind_is_left_out() {
    let wav = {
        let mut w = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
        w.resize(64, 0);
        w
    };
    let html = b"<p>x</p><img src=\"sound.png\" alt=\"s\"><audio src=\"pic.mp3\"></audio><img src=\"ok.png\">";
    let bytes = one_page(
        html,
        &[("sound.png", &wav), ("pic.mp3", &png()), ("ok.png", &png())],
        "page.html",
    );
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let keys: Vec<&str> = imported.media.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, vec!["ok.png"]);
    let other: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("another kind of file"))
        .collect();
    assert_eq!(other.len(), 2, "{:?}", imported.report.notes);
}

#[test]
fn manifest_language_sets_the_course_language_when_valid() {
    let ok = manifest_with(r#"<item identifier="a"><title>P</title></item>"#, "")
        .replace("<manifest ", r#"<manifest xml:lang="fr-CA" "#);
    let bad = ok.replace("fr-CA", "not a tag!");
    let c = import_scorm(&zip(&[("imsmanifest.xml", ok.as_bytes())]), "F")
        .unwrap()
        .course;
    assert_eq!(c.language.as_deref(), Some("fr-CA"));
    let c = import_scorm(&zip(&[("imsmanifest.xml", bad.as_bytes())]), "F")
        .unwrap()
        .course;
    assert_eq!(c.language, None);
}

// ---- static HTML pages

fn one_page(html: &[u8], extra: &[(&str, &[u8])], href: &str) -> Vec<u8> {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>Page</title></item>"#,
        &format!(r#"<resource identifier="r" type="webcontent" href="{href}"/>"#),
    );
    let mut files: Vec<(&str, &[u8])> = vec![("imsmanifest.xml", m.as_bytes()), (href, html)];
    files.extend_from_slice(extra);
    zip(&files)
}

#[test]
fn page_text_becomes_a_heading_and_a_body() {
    let bytes = one_page(
        b"<h1>Hi</h1><p>A <b>b</b> <a href=\"https://x.org\">go</a></p><ul><li>x</li></ul>",
        &[],
        "p.html",
    );
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let slide = &imported.course.scenes[0].slides[0];
    assert_eq!(slide.title, "Page");
    assert_eq!(slide.objects.len(), 2);
    let coursecraft_course::ObjectKind::Text {
        text, text_style, ..
    } = &slide.objects[0].kind
    else {
        panic!()
    };
    assert_eq!(text, "Hi");
    assert_eq!(text_style.as_deref(), Some("h1"));
    let coursecraft_course::ObjectKind::Text {
        text,
        runs,
        paragraphs,
        ..
    } = &slide.objects[1].kind
    else {
        panic!()
    };
    assert_eq!(text, "A b go\nx");
    assert!(runs.iter().any(|r| r.bold == Some(true) && r.text == "b"));
    assert!(runs.iter().any(|r| r.link.is_some()));
    assert_eq!(paragraphs.len(), 2);
}

#[test]
fn pictures_resolve_inside_the_package() {
    let data = png();
    let bytes = one_page(
        b"<p>x</p><img src=\"../img/a.png\" alt=\"A\"><img src=\"https://x/y.png\"><img src=\"missing.png\">",
        &[("img/a.png", &data)],
        "sco/p.html",
    );
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    assert_eq!(imported.media.len(), 1);
    assert_eq!(imported.media[0].0, "img/a.png");
    let slides: Vec<_> = imported.course.slides().collect();
    assert_eq!(slides.len(), 2);
    assert!(matches!(
        &slides[1].objects[1].kind,
        coursecraft_course::ObjectKind::Image { src, alt, .. } if src == "img/a.png" && alt == "A"
    ));
    let notes: Vec<_> = imported
        .report
        .notes
        .iter()
        .map(|n| n.detail.as_str())
        .collect();
    assert!(
        notes.iter().any(|n| n.contains("https://x/y.png")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("missing.png")), "{notes:?}");
}

#[test]
fn long_page_becomes_several_valid_slides() {
    let html = format!(
        "<h1>Long</h1>{}",
        "<p>word word word word word word word word word word word word word word word word</p>"
            .repeat(300)
    );
    let bytes = one_page(html.as_bytes(), &[], "p.html");
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let titles: Vec<_> = imported.course.slides().map(|s| s.title.clone()).collect();
    assert!(titles.len() > 3);
    assert_eq!(titles[0], "Page");
    assert_eq!(titles[1], "Page (2)");
}

#[test]
fn html_past_the_budget_keeps_titles_and_one_note() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r1"><title>One</title></item>
<item identifier="b" identifierref="r2"><title>Two</title></item>
<item identifier="c" identifierref="r3"><title>Three</title></item>"#,
        r#"<resource identifier="r1" type="webcontent" href="1.html"/>
<resource identifier="r2" type="webcontent" href="2.html"/>
<resource identifier="r3" type="webcontent" href="3.html"/>"#,
    );
    let bytes = zip(&[
        ("imsmanifest.xml", m.as_bytes()),
        ("1.html", b"<p>aaaaaaaaaa</p>"),
        ("2.html", b"<p>bbbbbbbbbb</p>"),
        ("3.html", b"<p>cccccccccc</p>"),
    ]);
    let limits = Limits {
        max_html_bytes: 30,
        ..Limits::default()
    };
    let imported = crate::import_scorm_with_limits(&bytes, "T", limits).unwrap();
    assert_valid(&imported.course);
    assert_eq!(imported.course.slides().count(), 3);
    let notes: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("import limit"))
        .collect();
    assert_eq!(notes.len(), 1);
}

#[test]
fn page_shared_by_two_items_counts_once() {
    let m = manifest_with(
        r#"<item identifier="a" identifierref="r"><title>One</title></item>
<item identifier="b" identifierref="r"><title>Two</title></item>"#,
        r#"<resource identifier="r" type="webcontent" href="1.html"/>"#,
    );
    let bytes = zip(&[
        ("imsmanifest.xml", m.as_bytes()),
        ("1.html", b"<p>aaaaaaaaaa</p>"),
    ]);
    let limits = Limits {
        max_html_bytes: 20,
        ..Limits::default()
    };
    let imported = crate::import_scorm_with_limits(&bytes, "T", limits).unwrap();
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("import limit"))
    );
}

#[test]
fn shift_jis_page_gets_one_note() {
    let bytes = one_page(b"<meta charset=\"shift_jis\"><p>x</p>", &[], "p.html");
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let notes: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("declares the character set shift_jis"))
        .collect();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].detail.ends_with("so it was read as Windows-1252."));
}

#[test]
fn many_items_sharing_one_big_page_stay_fast() {
    let mut items = String::new();
    for i in 0..300 {
        items.push_str(&format!(
            r#"<item identifier="i{i}" identifierref="r"><title>Item {i}</title></item>"#
        ));
    }
    let m = manifest_with(
        &items,
        r#"<resource identifier="r" type="webcontent" href="big.html"/>"#,
    );
    let html: String = (0..20_000)
        .map(|i| format!("<p>paragraph {i} with words {}</p>", i * 7919 % 10007))
        .collect();
    let bytes = zip(&[
        ("imsmanifest.xml", m.as_bytes()),
        ("big.html", html.as_bytes()),
    ]);
    let start = std::time::Instant::now();
    let imported = import_scorm(&bytes, "T").unwrap();
    assert!(start.elapsed().as_secs() < 120, "{:?}", start.elapsed());
    assert_eq!(imported.course.slides().count(), 1000);
    assert_valid(&imported.course);
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("slide limit"))
    );
}

#[test]
fn many_dropped_pictures_give_five_notes_and_a_count() {
    let html = "<p>x</p>".to_owned() + &"<img src=\"gone.png\">".repeat(40);
    let bytes = one_page(html.as_bytes(), &[], "p.html");
    let imported = import_scorm(&bytes, "T").unwrap();
    let left_out = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("was left out") || n.detail.contains("more pictures"))
        .count();
    assert_eq!(left_out, 6);
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("…and 35 more"))
    );
}

mod web {
    use super::*;
    use serde_json::Value;

    const PAGE: &[u8] = b"<html><head><title>x</title></head><body><script src=\"../shared/api.js\"></script><button onclick=\"go()\">go</button></body></html>";

    fn course_json(imported: &crate::Imported) -> Value {
        serde_json::from_str(&imported.course.to_json().unwrap()).unwrap()
    }

    fn web_objects(v: &Value) -> Vec<Value> {
        let mut out = Vec::new();
        for scene in v["scenes"].as_array().unwrap() {
            for slide in scene["slides"].as_array().unwrap() {
                for o in slide["objects"].as_array().unwrap() {
                    if o["kind"]["type"] == "web" {
                        out.push(o["kind"].clone());
                    }
                }
            }
        }
        out
    }

    fn sco_package(href: &str, launch_name: &str) -> Vec<u8> {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>Page</title></item>"#,
            &format!(
                r#"<resource identifier="r1" type="webcontent" adlcp:scormtype="sco" href="{href}"><file href="{launch_name}"/></resource>"#
            ),
        );
        zip(&[
            ("imsmanifest.xml", m.as_bytes()),
            (launch_name, PAGE),
            ("shared/api.js", b"var a=1;"),
        ])
    }

    #[test]
    fn interactive_sco_becomes_a_web_folder_object() {
        let bytes = sco_package("sco1/index.html", "sco1/index.html");
        let imported = import_scorm(&bytes, "T").unwrap();
        assert_valid(&imported.course);
        let v = course_json(&imported);
        let webs = web_objects(&v);
        assert_eq!(webs.len(), 1);
        assert_eq!(
            webs[0]["source"],
            serde_json::json!({"type": "folder", "path": "web/sco-r1", "entry": "sco1/index.html"})
        );
        assert!(webs[0].get("trusted").is_none());
        let html = imported
            .media
            .iter()
            .find(|(k, _)| k == "web/sco-r1/sco1/index.html")
            .unwrap();
        assert!(String::from_utf8_lossy(&html.1).contains("API_1484_11"));
        assert!(String::from_utf8_lossy(&html.1).contains("<head><script>"));
    }

    #[test]
    fn files_outside_the_sco_folder_are_copied() {
        let bytes = sco_package("sco1/index.html", "sco1/index.html");
        let imported = import_scorm(&bytes, "T").unwrap();
        assert!(
            imported
                .media
                .iter()
                .any(|(k, _)| k == "web/sco-r1/shared/api.js")
        );
        for (k, _) in &imported.media {
            assert!(coursecraft_course::is_safe_media_path(k), "{k}");
        }
    }

    #[test]
    fn launch_query_goes_through_a_redirect_page() {
        let bytes = sco_package("index.html?lesson=2", "index.html");
        let imported = import_scorm(&bytes, "T").unwrap();
        assert_valid(&imported.course);
        let webs = web_objects(&course_json(&imported));
        assert_eq!(webs[0]["source"]["entry"], "coursecraft-launch.html");
        let launch = imported
            .media
            .iter()
            .find(|(k, _)| k == "web/sco-r1/coursecraft-launch.html")
            .unwrap();
        assert!(String::from_utf8_lossy(&launch.1).contains("url=index.html?lesson=2"));
        assert!(
            imported
                .media
                .iter()
                .any(|(k, _)| k == "web/sco-r1/index.html")
        );
    }

    #[test]
    fn two_items_share_one_folder() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>One</title></item>
<item identifier="b" identifierref="r1"><title>Two</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html"/>"#,
        );
        let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("index.html", PAGE)]);
        let imported = import_scorm(&bytes, "T").unwrap();
        assert_valid(&imported.course);
        assert_eq!(imported.course.slides().count(), 2);
        let webs = web_objects(&course_json(&imported));
        assert_eq!(webs.len(), 2);
        assert_eq!(webs[0]["source"]["path"], webs[1]["source"]["path"]);
        let copies = imported
            .media
            .iter()
            .filter(|(k, _)| k.ends_with("index.html"))
            .count();
        assert_eq!(copies, 1);
    }

    #[test]
    fn folder_over_the_caps_is_a_title_slide() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>Big</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html"/>"#,
        );
        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("imsmanifest.xml".into(), m.into_bytes()),
            ("index.html".into(), PAGE.to_vec()),
        ];
        let mut refs = String::new();
        for i in 0..500 {
            refs.push_str(&format!("<img src=\"f{i}.png\">"));
            files.push((format!("f{i}.png"), vec![1u8; 4]));
        }
        files[1].1 = format!("<head></head><script>x()</script>{refs}").into_bytes();
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        let imported = import_scorm(&zip(&refs), "T").unwrap();
        assert_valid(&imported.course);
        assert!(web_objects(&course_json(&imported)).is_empty());
        assert_eq!(imported.course.slides().count(), 1);
        assert!(imported.media.is_empty());
        assert_eq!(
            imported
                .report
                .notes
                .iter()
                .filter(|n| n.detail.contains("limit"))
                .count(),
            1
        );
    }

    #[test]
    fn desktop_placeholder_is_noted_once() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>One</title></item>
<item identifier="b" identifierref="r2"><title>Two</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="a.html"/>
<resource identifier="r2" type="webcontent" href="b.html"/>"#,
        );
        let bytes = zip(&[
            ("imsmanifest.xml", m.as_bytes()),
            ("a.html", PAGE),
            ("b.html", PAGE),
        ]);
        let imported = import_scorm(&bytes, "T").unwrap();
        let n = imported
            .report
            .notes
            .iter()
            .filter(|n| n.detail.contains("desktop editor shows a placeholder"))
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn css_urls_and_dependencies_are_followed() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>One</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html"><dependency identifierref="d"/></resource>
<resource identifier="d" type="webcontent"><file href="lib/dep.js"/></resource>"#,
        );
        let bytes = zip(&[
            ("imsmanifest.xml", m.as_bytes()),
            (
                "index.html",
                b"<link rel=stylesheet href=\"css/a.css\"><script>x()</script><a href=\"https://x.org/y\">z</a>",
            ),
            ("css/a.css", b"@import 'b.css'; p{background:url( \"../img/x.png?v=1\" )} q{background:url(data:image/png;base64,AA==)}"),
            ("css/b.css", b"a{}"),
            ("img/x.png", b"png"),
            ("lib/dep.js", b"d"),
        ]);
        let imported = import_scorm(&bytes, "T").unwrap();
        let keys: Vec<&str> = imported.media.iter().map(|(k, _)| k.as_str()).collect();
        for want in [
            "web/sco-r1/css/a.css",
            "web/sco-r1/css/b.css",
            "web/sco-r1/img/x.png",
            "web/sco-r1/lib/dep.js",
        ] {
            assert!(keys.contains(&want), "{want} in {keys:?}");
        }
    }

    #[test]
    fn package_file_named_like_the_launch_page_does_not_replace_it() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>P</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html?x=1"><file href="Coursecraft-Launch.html"/><file href="coursecraft-launch-2.html"/></resource>"#,
        );
        let bytes = zip(&[
            ("imsmanifest.xml", m.as_bytes()),
            ("index.html", PAGE),
            ("Coursecraft-Launch.html", b"mine"),
            ("coursecraft-launch-2.html", b"mine2"),
        ]);
        let imported = import_scorm(&bytes, "T").unwrap();
        assert_valid(&imported.course);
        let webs = web_objects(&course_json(&imported));
        assert_eq!(webs[0]["source"]["entry"], "coursecraft-launch-3.html");
        let page = imported
            .media
            .iter()
            .find(|(k, _)| k == "web/sco-r1/coursecraft-launch-3.html")
            .unwrap();
        assert!(String::from_utf8_lossy(&page.1).contains("url=index.html?x=1"));
    }

    #[test]
    fn hostile_launch_suffix_is_escaped() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>P</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html?a=&quot;&gt;&lt;script&gt;x&lt;/script&gt;"/>"#,
        );
        let bytes = zip(&[("imsmanifest.xml", m.as_bytes()), ("index.html", PAGE)]);
        let imported = import_scorm(&bytes, "T").unwrap();
        let page = imported
            .media
            .iter()
            .find(|(k, _)| k == "web/sco-r1/coursecraft-launch.html")
            .unwrap();
        let text = String::from_utf8_lossy(&page.1);
        assert!(!text.contains("\"><script>"), "{text}");
        assert!(!text.contains("<script>"), "{text}");
    }

    #[test]
    fn page_cycle_copies_each_file_once() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>P</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="a.html"/>"#,
        );
        let bytes = zip(&[
            ("imsmanifest.xml", m.as_bytes()),
            (
                "a.html",
                b"<head></head><script>x()</script><a href=\"b.html\">b</a>",
            ),
            ("b.html", b"<head></head><a href=\"a.html\">a</a>"),
        ]);
        let imported = import_scorm(&bytes, "T").unwrap();
        let keys: Vec<&str> = imported.media.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
    }

    #[test]
    fn redirect_slot_is_reserved_under_the_file_cap() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r1"><title>Big</title></item>"#,
            r#"<resource identifier="r1" type="webcontent" href="index.html?q=1"/>"#,
        );
        let mut refs = String::new();
        let mut files: Vec<(String, Vec<u8>)> = vec![("imsmanifest.xml".into(), m.into_bytes())];
        for i in 0..499 {
            refs.push_str(&format!("<img src=\"f{i}.png\">"));
            files.push((format!("f{i}.png"), vec![1u8; 4]));
        }
        files.push((
            "index.html".into(),
            format!("<head></head><script>x()</script>{refs}").into_bytes(),
        ));
        let r: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        let imported = import_scorm(&zip(&r), "T").unwrap();
        assert!(web_objects(&course_json(&imported)).is_empty());
    }

    #[test]
    fn folder_names_are_cleaned_and_unique() {
        let mut taken = std::collections::BTreeSet::new();
        assert_eq!(crate::web::folder_name("r 1", &mut taken), "sco-r-1");
        assert_eq!(crate::web::folder_name("r-1", &mut taken), "sco-r-1-2");
        assert_eq!(crate::web::folder_name("r.1", &mut taken), "sco-r-1-3");
    }

    #[test]
    fn api_goes_after_head_or_at_the_start() {
        let a = crate::web::inject_api("<HTML><HEAD lang=x><title>é</title>");
        assert!(a.starts_with("<HTML><HEAD lang=x><script>"));
        assert!(a.contains("</script><title>é</title>"));
        let b = crate::web::inject_api("<p>hi</p>");
        assert!(b.starts_with("<script>") && b.ends_with("<p>hi</p>"));
        let c = crate::web::inject_api("<header>x</header>");
        assert!(c.starts_with("<script>"));
        let d = crate::web::inject_api("<!DOCTYPE html>\n<p>hi</p>");
        assert!(d.starts_with("<!DOCTYPE html><script>"), "{}", &d[..40]);
        assert!(d.ends_with("</script>\n<p>hi</p>"));
        let e = crate::web::inject_api("  <!doctype html><html lang=en><body>x</body></html>");
        assert!(e.starts_with("  <!doctype html><html lang=en><script>"));
        let f = crate::web::inject_api("<html><body>x</body></html>");
        assert!(f.starts_with("<html><script>"));
    }

    #[test]
    fn non_utf8_page_keeps_its_bytes() {
        let raw: &[u8] = b"<head><title>caf\xe9</title></head>";
        let out = crate::web::inject_api_bytes(raw);
        assert!(out.windows(5).any(|w| w == b"caf\xe9<"));
    }
}

fn qti_package(item_extra: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let manifest = format!(
        r#"<manifest xmlns="http://www.imsglobal.org/xsd/imscp_v1p1" xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
<metadata><schemaversion>1.2</schemaversion></metadata>
<organizations default="o"><organization identifier="o"><title>Quiz</title>
<item identifier="i1" identifierref="r1"><title>Q1</title>{item_extra}</item></organization></organizations>
<resources><resource identifier="r1" type="imsqti_item_xmlv2p1" href="q.xml"><file href="q.xml"/></resource></resources></manifest>"#
    );
    let mut all: Vec<(&str, &[u8])> = vec![("imsmanifest.xml", manifest.as_bytes())];
    all.extend_from_slice(files);
    zip(&all)
}

const QTI_ITEM: &str = r#"<assessmentItem title="Pick"><responseDeclaration identifier="R" cardinality="single" baseType="identifier"><correctResponse><value>A</value></correctResponse></responseDeclaration>
<itemBody><choiceInteraction responseIdentifier="R" maxChoices="1"><prompt>Which?</prompt><simpleChoice identifier="A">One</simpleChoice><simpleChoice identifier="B">Two</simpleChoice></choiceInteraction></itemBody></assessmentItem>"#;

#[test]
fn quiz_mastery_applies() {
    let bytes = qti_package(
        "<adlcp:masteryscore>70</adlcp:masteryscore>",
        &[("q.xml", QTI_ITEM.as_bytes())],
    );
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_eq!(
        imported.course.quiz.as_ref().map(|q| q.passing_percent),
        Some(70)
    );
    let slide = imported.course.slides().next().unwrap();
    let q = slide.question.as_ref().unwrap();
    assert_eq!(q.points, 10);
    assert_eq!(q.choices.len(), 2);
}

#[test]
fn non_qti_xml_falls_back_to_a_kept_file() {
    let bytes = qti_package("", &[("q.xml", b"<other/>")]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert!(imported.course.slides().all(|s| s.question.is_none()));
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("kept as media"))
    );
    assert_eq!(imported.report.media, 1);
}

#[test]
fn qti_without_a_usable_item_falls_back() {
    let order = r#"<assessmentItem title="O"><itemBody><orderInteraction responseIdentifier="R"/></itemBody></assessmentItem>"#;
    let bytes = qti_package("", &[("q.xml", order.as_bytes())]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert!(imported.course.slides().all(|s| s.question.is_none()));
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("orderInteraction"))
    );
}

#[test]
fn every_question_kind_imports_valid() {
    let test = r#"<assessmentTest><testPart><assessmentSection>
<assessmentItemRef href="tf.xml"/><assessmentItemRef href="fill.xml"/><assessmentItemRef href="match.xml"/><assessmentItemRef href="big.xml"/>
</assessmentSection></testPart></assessmentTest>"#;
    let tf = r#"<assessmentItem title="TF"><responseDeclaration identifier="R"><correctResponse><value>B</value></correctResponse></responseDeclaration><itemBody><choiceInteraction responseIdentifier="R" maxChoices="1"><prompt>Sky is blue?</prompt><simpleChoice identifier="A">False</simpleChoice><simpleChoice identifier="B">True</simpleChoice></choiceInteraction></itemBody></assessmentItem>"#;
    let fill = r#"<assessmentItem title="Fill"><responseDeclaration identifier="R"><correctResponse><value>Rome</value></correctResponse></responseDeclaration><itemBody><p>Capital: <textEntryInteraction responseIdentifier="R"/></p></itemBody></assessmentItem>"#;
    let matching = r#"<assessmentItem title="M"><responseDeclaration identifier="R"><correctResponse><value>a1 b1</value><value>a2 b2</value></correctResponse></responseDeclaration><itemBody><matchInteraction responseIdentifier="R"><simpleMatchSet><simpleAssociableChoice identifier="a1">R</simpleAssociableChoice><simpleAssociableChoice identifier="a2">P</simpleAssociableChoice></simpleMatchSet><simpleMatchSet><simpleAssociableChoice identifier="b1">I</simpleAssociableChoice><simpleAssociableChoice identifier="b2">F</simpleAssociableChoice></simpleMatchSet></matchInteraction></itemBody></assessmentItem>"#;
    let choices: String = (0..20)
        .map(|i| format!(r#"<simpleChoice identifier="c{i}">Option {i}</simpleChoice>"#))
        .collect();
    let big = format!(
        r#"<assessmentItem title="Big"><responseDeclaration identifier="R"><correctResponse><value>c7</value></correctResponse></responseDeclaration><itemBody><choiceInteraction responseIdentifier="R" maxChoices="1">{choices}</choiceInteraction></itemBody></assessmentItem>"#
    );
    let bytes = qti_package(
        "",
        &[
            ("q.xml", test.as_bytes()),
            ("tf.xml", tf.as_bytes()),
            ("fill.xml", fill.as_bytes()),
            ("match.xml", matching.as_bytes()),
            ("big.xml", big.as_bytes()),
        ],
    );
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let kinds: Vec<_> = imported
        .course
        .slides()
        .filter_map(|s| s.question.as_ref().map(|q| q.kind))
        .collect();
    use coursecraft_course::QuestionKind::*;
    assert_eq!(kinds, vec![TrueFalse, FillIn, Matching, MultipleChoice]);
}

#[test]
fn two_items_sharing_one_qti_resource_both_get_questions() {
    let manifest = r#"<manifest xmlns="http://www.imsglobal.org/xsd/imscp_v1p1"><organizations default="o"><organization identifier="o"><title>Quiz</title>
<item identifier="i1" identifierref="r1"><title>First</title></item><item identifier="i2" identifierref="r1"><title>Second</title></item></organization></organizations>
<resources><resource identifier="r1" type="imsqti_item_xmlv2p1" href="q.xml"><file href="q.xml"/></resource></resources></manifest>"#;
    let bytes = zip(&[
        ("imsmanifest.xml", manifest.as_bytes()),
        ("q.xml", QTI_ITEM.as_bytes()),
    ]);
    let imported = import_scorm(&bytes, "T").unwrap();
    assert_valid(&imported.course);
    let questions = imported
        .course
        .slides()
        .filter(|s| s.question.is_some())
        .count();
    assert_eq!(questions, 2);
}

/// M79-1: percent-encoded hrefs resolve to their decoded package entry and import cleanly.
#[test]
fn m79_percent_encoded_href_resolves() {
    assert_eq!(
        resolve("imsmanifest.xml", "My%20Page.html").as_deref(),
        Some("My Page.html")
    );
    let bytes = zip(&[("My Page.html", b"<h1>Hello</h1><p>World</p>")]);
    let pkg = Package::open(&bytes, &Limits::default()).unwrap();
    assert_eq!(pkg.find("My%20Page.html?x=1"), Some("My Page.html"));

    let manifest = r#"<manifest xmlns="http://www.imsglobal.org/xsd/imscp_v1p1">
<organizations default="o"><organization identifier="o"><title>T</title>
<item identifier="i1" identifierref="r1"><title>Intro</title></item>
</organization></organizations>
<resources><resource identifier="r1" href="My%20Page.html"><file href="My%20Page.html"/></resource></resources>
</manifest>"#;
    let scorm = zip(&[
        ("imsmanifest.xml", manifest.as_bytes()),
        ("My Page.html", b"<h1>Hello</h1><p>World</p>"),
    ]);
    let imported = import_scorm(&scorm, "T").unwrap();
    assert_valid(&imported.course);
    let slide = imported.course.slides().next().unwrap();
    let texts: Vec<_> = slide
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t.contains("World")), "{texts:?}");
}

/// M79-1: percent-encoded traversal, separators, null bytes, and invalid UTF-8 are refused.
#[test]
fn m79_percent_encoded_unsafe_hrefs_are_refused() {
    let bad_names = [
        "%2e%2e/secret",
        "a%5cb",
        "a%2fb",
        "a%00b",
        "%ff.html",
        "C%3a/x",
    ];
    let entries: Vec<(&str, &[u8])> = std::iter::once(("a.html", b"<p>ok</p>".as_slice()))
        .chain(bad_names.iter().map(|&n| (n, b"<p>bad</p>".as_slice())))
        .collect();
    let bytes = zip(&entries);
    let pkg = Package::open(&bytes, &Limits::default()).unwrap();
    assert_eq!(pkg.find("a.html"), Some("a.html"));
    for bad in bad_names {
        assert_eq!(resolve("imsmanifest.xml", bad), None, "resolve {bad}");
        assert_eq!(pkg.find(bad), None, "find {bad}");
    }

    let manifest = r#"<manifest xmlns="http://www.imsglobal.org/xsd/imscp_v1p1">
<organizations default="o"><organization identifier="o"><title>T</title>
<item identifier="i1" identifierref="r1"><title>Bad1</title></item>
<item identifier="i2" identifierref="r2"><title>Bad2</title></item>
</organization></organizations>
<resources>
<resource identifier="r1" href="%2e%2e/secret"/>
<resource identifier="r2" href="a%5cb"/>
</resources>
</manifest>"#;
    let scorm = zip(&[
        ("imsmanifest.xml", manifest.as_bytes()),
        ("%2e%2e/secret", b"<p>secret</p>"),
        ("a%5cb", b"<p>backslash</p>"),
    ]);
    let imported = import_scorm(&scorm, "T").unwrap();
    let outside: Vec<_> = imported
        .report
        .notes
        .iter()
        .filter(|n| n.detail.contains("outside the package"))
        .collect();
    assert_eq!(outside.len(), 2, "{:?}", imported.report.notes);
    assert!(
        outside.iter().any(|n| n.detail.contains("%2e%2e/secret")),
        "{outside:?}"
    );
    assert!(
        outside.iter().any(|n| n.detail.contains("a%5cb")),
        "{outside:?}"
    );
}

/// M79-2: default limits are 1 GiB total, 256 MiB per part, and 100x expansion ratio.
#[test]
fn m79_default_limits_are_1gib_total_256mib_part_and_100x_ratio() {
    let defaults = Limits::default();
    assert_eq!(defaults.max_total_bytes, 1024 * 1024 * 1024);
    assert_eq!(defaults.max_part_bytes, 256 * 1024 * 1024);

    // ~20 KiB of incompressible noise keeps the zip around ~20-24 KiB while ~3 MiB of zeros
    // inflates past 100x (and above the 1 MiB floor) without reaching the old 200x cap.
    let mut state: u32 = 0x1234_5678;
    let noise: Vec<u8> = (0..20 * 1024)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let zeros = vec![0u8; 3 * 1024 * 1024];
    let bytes = zip(&[
        ("imsmanifest.xml", b"<manifest/>"),
        ("noise.bin", &noise),
        ("zeros.bin", &zeros),
    ]);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::Limit("expansion ratio")
    );
}

/// M79-2: a part whose declared uncompressed size exceeds 256 MiB is refused before inflating.
#[test]
fn m79_part_over_256_mib_declared_size_is_refused_before_inflating() {
    let mut bytes = zip(&[("imsmanifest.xml", b"<manifest/>"), ("huge.bin", b"tiny")]);
    let over = (257u32 * 1024 * 1024).to_le_bytes();
    let name = b"huge.bin";
    let mut patched_local = false;
    let mut patched_cd = false;
    for i in 0..bytes.len().saturating_sub(46 + name.len()) {
        if bytes.get(i..i + 4) == Some(b"PK\x03\x04")
            && bytes.get(i + 30..i + 30 + name.len()) == Some(name.as_slice())
        {
            bytes[i + 22..i + 26].copy_from_slice(&over);
            patched_local = true;
        }
        if bytes.get(i..i + 4) == Some(b"PK\x01\x02")
            && bytes.get(i + 46..i + 46 + name.len()) == Some(name.as_slice())
        {
            bytes[i + 24..i + 28].copy_from_slice(&over);
            patched_cd = true;
        }
    }
    assert!(patched_local && patched_cd);
    assert_eq!(
        import_scorm(&bytes, "T").unwrap_err(),
        ScormImportError::Limit("part size")
    );
}

/// M79-2: media bytes are moved without copying for single-use and restored entries, and shared
/// web files are preserved identically across all SCO folders.
#[test]
fn m79_media_bytes_moved_zero_copy_for_single_and_shared_entries() {
    let pic_bytes = png();
    let shared_js = b"window.sharedSco = function() { return 42; };";
    let sco1 = b"<script src=\"shared.js\"></script><p>SCO 1</p>";
    let sco2 = b"<script src=\"shared.js\"></script><p>SCO 2</p>";
    let manifest = manifest_with(
        r#"<item identifier="i1" identifierref="r1"><title>Pic</title></item>
<item identifier="i2" identifierref="r2"><title>One</title></item>
<item identifier="i3" identifierref="r3"><title>Two</title></item>"#,
        r#"<resource identifier="r1" type="webcontent" adlcp:scormtype="asset" href="pic.png"/>
<resource identifier="r2" type="webcontent" adlcp:scormtype="sco" href="sco1.html"/>
<resource identifier="r3" type="webcontent" adlcp:scormtype="sco" href="sco2.html"/>"#,
    );
    let converted = import_scorm(
        &zip(&[
            ("imsmanifest.xml", manifest.as_bytes()),
            ("pic.png", &pic_bytes),
            ("shared.js", shared_js),
            ("sco1.html", sco1),
            ("sco2.html", sco2),
        ]),
        "T",
    )
    .unwrap();
    assert_eq!(converted.report.kind, ImportKind::Converted);
    let find_media = |key: &str| {
        converted
            .media
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, b)| b.as_slice())
    };
    assert_eq!(find_media("pic.png"), Some(pic_bytes.as_slice()));
    assert_eq!(
        find_media("web/sco-r2/shared.js"),
        Some(shared_js.as_slice())
    );
    assert_eq!(
        find_media("web/sco-r3/shared.js"),
        Some(shared_js.as_slice())
    );

    // Restored package: media bytes match exactly for both regular files and web folders.
    let course = coursecraft_course::Course::from_json(REFERENCE).unwrap();
    let mut restored_files: Vec<(String, Vec<u8>)> = vec![
        (
            "imsmanifest.xml".into(),
            b"<manifest><schemaversion>1.2</schemaversion></manifest>".to_vec(),
        ),
        ("course.json".into(), REFERENCE.as_bytes().to_vec()),
    ];
    let mut added = std::collections::HashSet::new();
    for r in media_references(&course) {
        let (path, data) = if r.src.ends_with('/') {
            (format!("media/{}index.html", r.src), b"<p>w</p>".to_vec())
        } else {
            (
                format!("media/{}", r.src),
                format!("bytes:{}", r.src).into_bytes(),
            )
        };
        if added.insert(path.clone()) {
            restored_files.push((path, data));
        }
    }
    let refs: Vec<(&str, &[u8])> = restored_files
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let restored = import_scorm(&zip(&refs), "T").unwrap();
    assert_eq!(restored.report.kind, ImportKind::Restored);
    assert!(
        restored.report.notes.is_empty(),
        "{:?}",
        restored.report.notes
    );
    assert!(!restored.media.is_empty());
    let mut saw_file = false;
    let mut saw_folder = false;
    for r in media_references(&course) {
        let (key, expected) = if r.src.ends_with('/') {
            saw_folder = true;
            (format!("{}index.html", r.src), b"<p>w</p>".to_vec())
        } else {
            saw_file = true;
            (r.src.clone(), format!("bytes:{}", r.src).into_bytes())
        };
        let got = restored
            .media
            .iter()
            .find(|(k, _)| k == &key)
            .map(|(_, b)| b.as_slice());
        assert_eq!(
            got,
            Some(expected.as_slice()),
            "missing or mismatched {key}"
        );
    }
    assert!(saw_file && saw_folder);
}

/// M79-2: restoring a course with case-variant references to the same package entry copies it once
/// and notes the duplicate instead of reporting the entry as missing after `pkg.take()`.
#[test]
fn m79_restore_case_variant_reference_notes_duplicate_not_missing() {
    let variant_json = REFERENCE.replace(
        r#"{ "name": "alt", "src": "alt-state.png" }"#,
        r#"{ "name": "alt", "src": "ALT-STATE.PNG" }"#,
    );
    assert_ne!(variant_json, REFERENCE);
    let base = coursecraft_course::Course::from_json(REFERENCE).unwrap();
    let expected = b"exact-alt-state-bytes";
    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            "imsmanifest.xml".into(),
            b"<manifest><schemaversion>1.2</schemaversion></manifest>".to_vec(),
        ),
        ("course.json".into(), variant_json.into_bytes()),
    ];
    let mut added = std::collections::HashSet::new();
    for r in media_references(&base) {
        let (path, data) = if r.src.ends_with('/') {
            (format!("media/{}index.html", r.src), b"<p>w</p>".to_vec())
        } else if r.src == "alt-state.png" {
            (format!("media/{}", r.src), expected.to_vec())
        } else {
            (format!("media/{}", r.src), r.src.as_bytes().to_vec())
        };
        if added.insert(path.clone()) {
            files.push((path, data));
        }
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let imported = import_scorm(&zip(&refs), "T").unwrap();
    assert_eq!(imported.report.kind, ImportKind::Restored);
    let matching: Vec<_> = imported
        .media
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("alt-state.png"))
        .collect();
    assert_eq!(matching.len(), 1, "{matching:?}");
    assert_eq!(matching[0].0, "alt-state.png");
    assert_eq!(matching[0].1.as_slice(), expected);
    assert!(
        imported.report.notes.iter().any(|n| {
            n.detail.contains("ALT-STATE.PNG")
                && n.detail
                    .contains("is the same package file as an earlier media path")
        }),
        "{:?}",
        imported.report.notes
    );
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("is missing from the package")),
        "{:?}",
        imported.report.notes
    );
}
