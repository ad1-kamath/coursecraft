use coursecraft_course::{Course, ObjectKind, TextRun};

use super::*;

const SHOWCASE_JSON: &str = include_str!("../../../../examples/showcase/course.json");

fn showcase() -> Course {
    Course::from_json(SHOWCASE_JSON).expect("valid showcase")
}

fn export_doc(course: &Course, target: &str) -> XliffDocument {
    let text = export_xliff(course, target).expect("export");
    parse_xliff(text.as_bytes()).expect("parse exported xliff")
}

fn copy_targets(doc: &XliffDocument) -> XliffDocument {
    let mut out = doc.clone();
    for unit in &mut out.units {
        unit.target = Some(unit.source.clone());
    }
    out
}

fn pseudo(text: &str) -> String {
    format!("[xx]{text}[/xx]")
}

fn pseudo_doc(doc: &XliffDocument) -> XliffDocument {
    let mut out = doc.clone();
    for unit in &mut out.units {
        unit.target = Some(ParsedText {
            segments: unit
                .source
                .segments
                .iter()
                .map(|segment| TextSegment {
                    text: pseudo(&segment.text),
                    run: segment.run,
                })
                .collect(),
        });
    }
    out
}

fn run_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "runs",
        "title": "Runs",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "t1",
                    "kind": {
                        "type": "text",
                        "text": "Hello world",
                        "runs": [
                            { "text": "Hello ", "bold": true },
                            { "text": "world", "italic": true }
                        ]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 50.0 }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid runs course")
}

fn table_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "table",
        "title": "Table",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "table1",
                    "kind": {
                        "type": "table",
                        "columns": [0.5, 0.5],
                        "rows": [{
                            "height": 1.0,
                            "cells": [
                                { "text": "First cell" },
                                { "text": "Second cell" }
                            ]
                        }]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 80.0 }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid table course")
}

#[test]
fn xliff_exports_and_imports_every_table_cell() {
    let course = table_course();
    let doc = export_doc(&course, "fr");
    let ids: Vec<&str> = doc.units.iter().map(|unit| unit.id.as_str()).collect();
    assert!(
        ids.contains(&"slide/s1/object/table1/table/0/0/text"),
        "{ids:?}"
    );
    assert!(
        ids.contains(&"slide/s1/object/table1/table/0/1/text"),
        "{ids:?}"
    );

    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    let ObjectKind::Table { rows, .. } = &translated.scenes[0].slides[0].objects[0].kind else {
        panic!("table");
    };
    assert_eq!(rows[0].cells[0].text, "[xx]First cell[/xx]");
    assert_eq!(rows[0].cells[1].text, "[xx]Second cell[/xx]");
}

#[test]
fn choice_picture_alt_text_exports_and_imports() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "cp-alt",
        "title": "Pictures",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Which?",
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true,
                          "picture": { "src": "apple.png", "alt": "A red apple" } },
                        { "id": "b", "text": "Beta" }
                    ]
                }
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let doc = export_doc(&course, "fr");
    let ids: Vec<&str> = doc.units.iter().map(|unit| unit.id.as_str()).collect();
    assert!(
        ids.contains(&"slide/s1/question/choice/a/picture/alt"),
        "{ids:?}"
    );
    let copied = copy_targets(&doc);
    let (translated, report) = apply_xliff(&course, &copied);
    assert_eq!(report.applied, doc.units.len(), "{report:?}");
    assert_eq!(translated, course);
    // A translated target lands on the picture's alt, not the choice text.
    let mut doc = export_doc(&course, "fr");
    for unit in &mut doc.units {
        if unit.id == "slide/s1/question/choice/a/picture/alt" {
            unit.target = Some(unit.source.clone());
        }
    }
    let (translated, report) = apply_xliff(&course, &doc);
    assert_eq!(report.applied, 1, "{report:?}");
    let q = translated
        .slide("s1")
        .expect("slide")
        .question
        .as_ref()
        .expect("question");
    assert_eq!(q.choices[0].text, "Alpha");
    assert_eq!(
        q.choices[0].picture.as_ref().expect("picture").alt,
        "A red apple"
    );
}

#[test]
fn round_trip_source_to_target_preserves_course() {
    let course = showcase();
    let doc = export_doc(&course, "fr");
    let copied = copy_targets(&doc);
    let (translated, report) = apply_xliff(&course, &copied);
    assert_eq!(report.applied, doc.units.len());
    assert!(report.source_changed.is_empty());
    assert!(report.unknown_ids.is_empty());
    assert!(report.placeholder_mismatch.is_empty());
    assert_eq!(translated, course);
}

#[test]
fn export_uses_the_documented_stable_ids() {
    let doc = export_doc(&showcase(), "fr");
    let ids: Vec<&str> = doc.units.iter().map(|unit| unit.id.as_str()).collect();
    for expected in [
        "course/title",
        "scene/sc-tour/title",
        "slide/s-welcome/title",
        "slide/s-welcome/object/obj-welcome-title/text",
        "slide/s-welcome/object/btn-welcome-start/label",
        "slide/s-q-mc/question/prompt",
        "slide/s-q-mc/question/choice/mc-a",
        "chrome/courseComplete",
        "chrome/answerRequired",
    ] {
        assert!(ids.contains(&expected), "missing {expected} in {ids:?}");
    }
}

#[test]
fn runs_export_as_groups_and_keep_their_formatting() {
    let course = run_course();
    let text = export_xliff(&course, "fr").expect("export");
    assert!(text.contains(r#"<trans-unit id="slide/s1/object/t1/text" xml:space="preserve">"#));
    assert!(text.contains(r#"<g id="r0">Hello </g>"#));
    assert!(text.contains(r#"<g id="r1">world</g>"#));

    let doc = parse_xliff(text.as_bytes()).expect("parse");
    let unit = doc
        .units
        .iter()
        .find(|unit| unit.id == "slide/s1/object/t1/text")
        .expect("run unit");
    assert_eq!(unit.source.segments.len(), 2);
    assert_eq!(unit.source.text(), "Hello world");
}

#[test]
fn reordered_groups_keep_each_runs_formatting() {
    let course = run_course();
    let mut doc = export_doc(&course, "fr");
    let unit = doc
        .units
        .iter_mut()
        .find(|unit| unit.id == "slide/s1/object/t1/text")
        .expect("run unit");
    unit.target = Some(ParsedText {
        segments: vec![
            TextSegment {
                text: "world".to_owned(),
                run: Some(1),
            },
            TextSegment {
                text: "Hello ".to_owned(),
                run: Some(0),
            },
        ],
    });
    let (translated, report) = apply_xliff(&course, &doc);
    assert_eq!(report.applied, 1);
    let object = translated
        .slide("s1")
        .and_then(|slide| slide.objects.first())
        .expect("object");
    let ObjectKind::Text { text, runs, .. } = &object.kind else {
        panic!("expected text object");
    };
    assert_eq!(text, "worldHello ");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "world");
    assert_eq!(runs[0].italic, Some(true));
    assert_eq!(runs[1].text, "Hello ");
    assert_eq!(runs[1].bold, Some(true));
}

#[test]
fn paragraphs_and_links_survive_xliff_round_trip() {
    let mut course = run_course();
    let object = course.scenes[0].slides[0]
        .objects
        .first_mut()
        .expect("text object");
    let ObjectKind::Text {
        paragraphs, runs, ..
    } = &mut object.kind
    else {
        panic!("not text");
    };
    *paragraphs = vec![coursecraft_course::Paragraph {
        list: coursecraft_course::ListKind::Bullet,
        level: 1,
        line_spacing: 1.5,
        space_before: 4.0,
        space_after: 6.0,
        ..Default::default()
    }];
    let expected_paragraphs = paragraphs.clone();
    if let Some(run) = runs.first_mut() {
        run.link = Some(coursecraft_course::Link::Url {
            url: "https://example.com".into(),
        });
    }

    let doc = export_doc(&course, "fr");
    let copied = copy_targets(&doc);
    let (translated, report) = apply_xliff(&course, &copied);
    assert!(report.applied > 0);
    let object = translated.scenes[0].slides[0]
        .objects
        .first()
        .expect("text object");
    let ObjectKind::Text {
        paragraphs, runs, ..
    } = &object.kind
    else {
        panic!("not text");
    };
    assert_eq!(paragraphs, &expected_paragraphs);
    assert_eq!(
        runs.first().and_then(|run| run.link.clone()),
        Some(coursecraft_course::Link::Url {
            url: "https://example.com".into()
        })
    );
}

#[test]
fn pseudo_translation_changes_every_exported_string_and_validates() {
    let course = showcase();
    let original = export_doc(&course, "fr");
    let translated_doc = pseudo_doc(&original);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, original.units.len());
    assert!(
        translated
            .validate()
            .iter()
            .all(|issue| issue.severity != coursecraft_course::Severity::Error)
    );
    let after = export_doc(&translated, "fr");
    for before in &original.units {
        let Some(changed) = after.units.iter().find(|unit| unit.id == before.id) else {
            panic!("unit {} disappeared", before.id);
        };
        assert_ne!(
            before.source.text(),
            changed.source.text(),
            "unit {} was not translated",
            before.id
        );
    }
}

#[test]
fn missing_target_is_reported() {
    let course = showcase();
    let original = export_doc(&course, "fr");
    let mut doc = original.clone();
    doc.units.truncate(1);
    doc.units[0].target = None;
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.missing_target, vec![doc.units[0].id.clone()]);
    assert_eq!(report.applied, 0);
}

#[test]
fn empty_target_counts_as_missing() {
    let course = showcase();
    let original = export_doc(&course, "fr");
    let mut doc = original.clone();
    doc.units.truncate(1);
    doc.units[0].target = Some(ParsedText::default());
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.missing_target, vec![doc.units[0].id.clone()]);
}

#[test]
fn changed_source_is_not_applied() {
    let course = showcase();
    let original = export_doc(&course, "fr");
    let mut doc = original.clone();
    doc.units.truncate(1);
    doc.units[0].source = ParsedText {
        segments: vec![TextSegment {
            text: "Someone edited the source".to_owned(),
            run: None,
        }],
    };
    doc.units[0].target = Some(ParsedText {
        segments: vec![TextSegment {
            text: "Traduction".to_owned(),
            run: None,
        }],
    });
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.source_changed, vec![doc.units[0].id.clone()]);
    assert_eq!(report.applied, 0);
}

#[test]
fn unknown_id_is_reported() {
    let course = showcase();
    let doc = XliffDocument {
        source_language: "en".to_owned(),
        target_language: "fr".to_owned(),
        units: vec![XliffUnit {
            id: "slide/nope/title".to_owned(),
            source: ParsedText {
                segments: vec![TextSegment {
                    text: "Nope".to_owned(),
                    run: None,
                }],
            },
            target: Some(ParsedText {
                segments: vec![TextSegment {
                    text: "Introuvable".to_owned(),
                    run: None,
                }],
            }),
        }],
    };
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.unknown_ids, vec!["slide/nope/title"]);
}

#[test]
fn lost_percent_reference_is_refused() {
    let course = showcase();
    let doc = XliffDocument {
        source_language: "en".to_owned(),
        target_language: "fr".to_owned(),
        units: vec![XliffUnit {
            id: "course/title".to_owned(),
            source: ParsedText {
                segments: vec![TextSegment {
                    text: "Hello %learner%".to_owned(),
                    run: None,
                }],
            },
            target: Some(ParsedText {
                segments: vec![TextSegment {
                    text: "Bonjour".to_owned(),
                    run: None,
                }],
            }),
        }],
    };
    // Make the source equal to the course only after adding a reference, so the
    // test exercises the placeholder rule rather than source_changed.
    let mut course = course;
    course.title = "Hello %learner%".to_owned();
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.placeholder_mismatch, vec!["course/title"]);
    assert_eq!(report.applied, 0);
}

#[test]
fn lost_chrome_brace_placeholder_is_refused() {
    let mut course = showcase();
    course.strings.clear();
    let source = course.chrome_string("markersPlaced").to_owned();
    let doc = XliffDocument {
        source_language: "en".to_owned(),
        target_language: "fr".to_owned(),
        units: vec![XliffUnit {
            id: "chrome/markersPlaced".to_owned(),
            source: ParsedText {
                segments: vec![TextSegment {
                    text: source,
                    run: None,
                }],
            },
            target: Some(ParsedText {
                segments: vec![TextSegment {
                    text: "placé".to_owned(),
                    run: None,
                }],
            }),
        }],
    };
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.placeholder_mismatch, vec!["chrome/markersPlaced"]);
}

#[test]
fn m104_s7_japanese_target_is_applied_without_script_report() {
    let course = showcase();
    let doc = XliffDocument {
        source_language: "en".to_owned(),
        target_language: "ja".to_owned(),
        units: vec![XliffUnit {
            id: "course/title".to_owned(),
            source: ParsedText {
                segments: vec![TextSegment {
                    text: course.title.clone(),
                    run: None,
                }],
            },
            target: Some(ParsedText {
                segments: vec![TextSegment {
                    text: "コース".to_owned(),
                    run: None,
                }],
            }),
        }],
    };
    let (translated, report) = apply_xliff(&course, &doc);
    assert_eq!(report.applied, 1);
    assert!(report.unsupported_script.is_empty());
    assert_eq!(translated.title, "コース");
    assert_eq!(translated.language, course.language);
}

#[test]
fn chrome_defaults_round_trip_without_adding_overrides() {
    let course = showcase();
    let doc = copy_targets(&export_doc(&course, "fr"));
    let (translated, _) = apply_xliff(&course, &doc);
    assert!(translated.strings.is_empty());
}

fn document_with(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="course.json" datatype="plaintext" source-language="en" target-language="fr">
    <body>{body}</body>
  </file>
</xliff>"#
    )
}

#[test]
fn doctype_entity_bomb_is_refused() {
    let xml = r#"<?xml version="1.0"?>
<!DOCTYPE lolz [
  <!ENTITY lol "lol">
  <!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">
]>
<xliff version="1.2"><file source-language="en" target-language="fr"><body/></file></xliff>"#;
    assert_eq!(parse_xliff(xml.as_bytes()), Err(XliffError::Doctype));
}

#[test]
fn unknown_entity_is_refused() {
    let xml = document_with(
        r#"<trans-unit id="course/title"><source>Hi</source><target>&bogus;</target></trans-unit>"#,
    );
    assert!(matches!(
        parse_xliff(xml.as_bytes()),
        Err(XliffError::Xml(_))
    ));
}

#[test]
fn oversized_file_is_refused() {
    let bytes = vec![b' '; MAX_XLIFF_BYTES + 1];
    assert_eq!(parse_xliff(&bytes), Err(XliffError::TooLarge));
}

#[test]
fn too_many_units_are_refused() {
    let mut body = String::new();
    for i in 0..=MAX_UNITS {
        body.push_str(&format!(
            r#"<trans-unit id="u{i}"><source>x</source></trans-unit>"#
        ));
    }
    let xml = document_with(&body);
    assert_eq!(parse_xliff(xml.as_bytes()), Err(XliffError::TooManyUnits));
}

#[test]
fn too_deep_nesting_is_refused() {
    let mut body = String::new();
    for _ in 0..MAX_DEPTH {
        body.push_str("<g>");
    }
    body.push('x');
    for _ in 0..MAX_DEPTH {
        body.push_str("</g>");
    }
    let xml = document_with(&format!(
        r#"<trans-unit id="course/title"><source>{body}</source></trans-unit>"#
    ));
    assert_eq!(parse_xliff(xml.as_bytes()), Err(XliffError::TooDeep));
}

#[test]
fn oversized_unit_is_refused() {
    let huge = "x".repeat(MAX_UNIT_BYTES + 1);
    let xml = document_with(&format!(
        r#"<trans-unit id="course/title"><source>{huge}</source></trans-unit>"#
    ));
    assert_eq!(parse_xliff(xml.as_bytes()), Err(XliffError::UnitTooLarge));
}

#[test]
fn truncated_xml_is_refused() {
    let text = export_xliff(&showcase(), "fr").expect("export");
    // Cut inside a tag near the middle. A cut at exactly half the text can land
    // between two units, which stays well-formed enough to parse, so it moved
    // whenever the chrome string table grew.
    let half = text.get(..text.len() / 2).unwrap_or_default();
    let tag = half.rfind('<').unwrap_or_default();
    let truncated = text.get(..tag + 3).unwrap_or_default();
    assert!(matches!(
        parse_xliff(truncated.as_bytes()),
        Err(XliffError::Xml(_))
    ));
}

#[test]
fn invalid_utf8_is_refused() {
    assert!(matches!(
        parse_xliff(&[0xFF, 0xFE, 0x00]),
        Err(XliffError::InvalidUtf8(_))
    ));
}

#[test]
fn wrong_version_is_refused() {
    let xml = document_with("").replace("version=\"1.2\"", "version=\"2.0\"");
    assert_eq!(
        parse_xliff(xml.as_bytes()),
        Err(XliffError::UnsupportedVersion("2.0".to_owned()))
    );
}

#[test]
fn target_with_markup_keeps_the_text() {
    let xml = document_with(
        r#"<trans-unit id="course/title"><source>Hi</source><target>Bonjour <b>monde</b></target></trans-unit>"#,
    );
    let doc = parse_xliff(xml.as_bytes()).expect("parse");
    assert_eq!(
        doc.units[0].target.as_ref().map(ParsedText::text),
        Some("Bonjour monde".to_owned())
    );
}

#[test]
fn raw_cdata_end_in_text_is_refused() {
    let xml = document_with(
        r#"<trans-unit id="course/title"><source>Hi</source><target>bad ]]&gt; text</target></trans-unit>"#,
    );
    // An escaped `]]>` is valid character data; a raw one is not. Both must
    // parse without panicking, and the escaped one keeps its text.
    let doc = parse_xliff(xml.as_bytes()).expect("escaped cdata end is text");
    assert_eq!(
        doc.units[0].target.as_ref().map(ParsedText::text),
        Some("bad ]]> text".to_owned())
    );

    let raw = document_with(
        r#"<trans-unit id="course/title"><source>Hi</source><target>bad ]]> text</target></trans-unit>"#,
    );
    assert!(parse_xliff(raw.as_bytes()).is_err());
}

#[test]
fn control_characters_are_refused() {
    let xml = document_with(
        "<trans-unit id=\"course/title\"><source>Hi</source><target>bad\u{1}text</target></trans-unit>",
    );
    assert!(parse_xliff(xml.as_bytes()).is_err());
}

fn prefixed_targets(course: &Course) -> std::collections::BTreeMap<String, String> {
    translation_units(course, "fr")
        .into_iter()
        .map(|unit| (unit.id, format!("[fr] {}", unit.source)))
        .collect()
}

#[test]
fn fill_xliff_then_import_round_trips_the_showcase() {
    let course = showcase();
    let before = translation_units(&course, "fr");
    assert_eq!(before.len(), export_doc(&course, "fr").units.len());
    let xml = fill_xliff(&course, "fr", &prefixed_targets(&course)).expect("fill");
    let doc = parse_xliff(xml.as_bytes()).expect("parse filled");
    let (translated, report) = apply_xliff(&course, &doc);

    assert_eq!(report.applied, before.len());
    assert!(report.missing_target.is_empty());
    assert!(report.source_changed.is_empty());
    assert!(report.unknown_ids.is_empty());
    assert!(report.placeholder_mismatch.is_empty());
    assert_eq!(translated.language, course.language);
    assert!(
        translated
            .validate()
            .iter()
            .all(|issue| issue.severity != coursecraft_course::Severity::Error)
    );

    let after = translation_units(&translated, "fr");
    assert_eq!(before.len(), after.len());
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(old.id, new.id, "ids stay stable");
        assert_ne!(old.source, new.source, "{} was not translated", old.id);
    }
}

#[test]
fn fill_xliff_keeps_master_text_rich_runs_and_references() {
    let mut course = run_course();
    course.title = "Hello %learner%".to_owned();
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Master title".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    if let Some(object) = master.objects.first_mut() {
        object.id = "master-text".to_owned();
        object.kind = ObjectKind::Text {
            fill: None,
            text: "Master body".to_owned(),
            style: Default::default(),
            runs: vec![
                TextRun {
                    weight: None,
                    text: "Master ".to_owned(),
                    bold: Some(true),
                    italic: None,
                    underline: None,
                    size: None,
                    color: None,
                    link: None,
                    font: None,
                    strikethrough: None,
                    baseline: None,
                    letter_spacing: None,
                    highlight: None,
                    shadow: None,
                    caps: None,
                    underline_style: None,
                    underline_color: None,
                },
                TextRun {
                    weight: None,
                    text: "body".to_owned(),
                    bold: None,
                    italic: Some(true),
                    underline: None,
                    size: None,
                    color: None,
                    link: None,
                    font: None,
                    strikethrough: None,
                    baseline: None,
                    letter_spacing: None,
                    highlight: None,
                    shadow: None,
                    caps: None,
                    underline_style: None,
                    underline_color: None,
                },
            ],
            paragraphs: Vec::new(),
            autofit: coursecraft_course::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        };
    }
    course.masters.push(master);

    let before = translation_units(&course, "fr");
    assert!(before.iter().any(|unit| unit.id == "course/title"));
    assert!(
        before
            .iter()
            .any(|unit| unit.id == "master/m1/object/master-text/text")
    );
    assert!(
        before
            .iter()
            .any(|unit| unit.id == "slide/s1/object/t1/text")
    );
    let targets = prefixed_targets(&course);
    let xml = fill_xliff(&course, "fr", &targets).expect("fill");
    let doc = parse_xliff(xml.as_bytes()).expect("parse filled");
    let (translated, report) = apply_xliff(&course, &doc);
    assert_eq!(report.applied, before.len());
    assert!(report.placeholder_mismatch.is_empty());

    assert!(translated.title.starts_with("[fr] Hello %learner%"));
    let run_unit = doc
        .units
        .iter()
        .find(|unit| unit.id == "slide/s1/object/t1/text")
        .expect("run unit");
    let target = run_unit.target.as_ref().expect("target");
    assert_eq!(target.text(), "[fr] Hello world");
    assert!(target.segments.iter().any(|segment| segment.run == Some(0)));
    assert!(target.segments.iter().any(|segment| segment.run == Some(1)));

    let slide_object = translated
        .slide("s1")
        .and_then(|slide| slide.objects.first())
        .expect("object");
    let ObjectKind::Text { text, runs, .. } = &slide_object.kind else {
        panic!("expected text object");
    };
    assert_eq!(text, "[fr] Hello world");
    let run = |index: usize| runs.get(index).expect("run");
    assert_eq!(run(1).text, "Hello ");
    assert_eq!(run(1).bold, Some(true));
    assert_eq!(run(2).text, "world");
    assert_eq!(run(2).italic, Some(true));

    let master_object = translated.masters[0]
        .object("master-text")
        .map(|(object, _)| object)
        .expect("master object");
    let ObjectKind::Text { text, runs, .. } = &master_object.kind else {
        panic!("expected master text object");
    };
    assert_eq!(text, "[fr] Master body");
    assert_eq!(runs.get(1).map(|run| run.bold), Some(Some(true)));
    assert_eq!(runs.get(2).map(|run| run.italic), Some(Some(true)));
}

#[test]
fn fill_xliff_round_trips_ampersands_and_angle_brackets() {
    let mut course = run_course();
    course.title = "A & B < C".to_owned();
    let units = translation_units(&course, "fr");
    let title = units
        .iter()
        .find(|unit| unit.id == "course/title")
        .expect("title unit");
    assert_eq!(title.source, "A &amp; B &lt; C");

    let xml = fill_xliff(&course, "fr", &prefixed_targets(&course)).expect("fill");
    let doc = parse_xliff(xml.as_bytes()).expect("parse filled");
    let (translated, report) = apply_xliff(&course, &doc);
    assert!(report.placeholder_mismatch.is_empty());
    assert_eq!(translated.title, "[fr] A & B < C");
}

#[test]
fn a_missing_target_is_left_untranslated() {
    let course = showcase();
    let before = translation_units(&course, "fr");
    let mut targets = prefixed_targets(&course);
    let missing = before.first().map(|unit| unit.id.clone()).expect("unit");
    targets.remove(&missing);
    let xml = fill_xliff(&course, "fr", &targets).expect("fill");
    let doc = parse_xliff(xml.as_bytes()).expect("parse filled");
    let (translated, report) = apply_xliff(&course, &doc);

    assert_eq!(report.missing_target, vec![missing.clone()]);
    assert_eq!(report.applied, before.len().saturating_sub(1));
    let old = before.first().expect("unit").source.clone();
    let unchanged = translation_units(&translated, "fr")
        .into_iter()
        .find(|unit| unit.id == missing)
        .map(|unit| unit.source);
    assert_eq!(unchanged, Some(old));
}

#[test]
fn masters_round_trip_through_xliff_and_templates_are_not_exported() {
    let mut course = run_course();
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Master title".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    if let Some(object) = master.objects.first_mut() {
        object.id = "master-text".to_owned();
        object.kind = ObjectKind::Text {
            fill: None,
            text: "Master body".to_owned(),
            style: Default::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: coursecraft_course::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        };
    }
    course.masters.push(master);

    let mut template = course.scenes[0].slides[0].clone();
    template.id = "template1".to_owned();
    template.title = "Template title".to_owned();
    template.triggers.clear();
    template.layers.clear();
    template.question = None;
    if let Some(object) = template.objects.first_mut() {
        object.kind = ObjectKind::Text {
            fill: None,
            text: "Template body".to_owned(),
            style: Default::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: coursecraft_course::Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        };
    }
    course.templates.push(template);

    let doc = export_doc(&course, "fr");
    assert!(doc.units.iter().any(|unit| unit.id == "master/m1/title"));
    assert!(
        doc.units
            .iter()
            .any(|unit| unit.id == "master/m1/object/master-text/text")
    );
    assert!(doc.units.iter().all(|unit| !unit.id.contains("template1")));

    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    assert!(translated.masters[0].title.starts_with("[xx]"));
    match &translated.masters[0].objects[0].kind {
        ObjectKind::Text { text, .. } => assert!(text.starts_with("[xx]")),
        other => panic!("unexpected master object {other:?}"),
    }
    assert_eq!(translated.templates[0].title, "Template title");
}

#[test]
fn bank_slide_text_exports_and_imports() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "bank-xliff",
        "title": "Bank Xliff",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s-draw",
                "title": "Draw",
                "draw": { "bank": "bank1", "count": 1 }
            }]
        }],
        "banks": [{
            "id": "bank1",
            "title": "Bank One",
            "slides": [{
                "id": "bq1",
                "title": "Bank question",
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Bank prompt",
                    "choices": [
                        { "id": "a", "text": "Choice A" },
                        { "id": "b", "text": "Choice B", "correct": true }
                    ],
                    "attempts": 1
                },
                "triggers": [{
                    "action": { "action": "submit_question" },
                    "when": { "event": "submit" }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid bank course");
    let doc = export_doc(&course, "fr");
    for id in [
        "slide/bq1/title",
        "slide/bq1/question/prompt",
        "slide/bq1/question/choice/a",
    ] {
        assert!(doc.units.iter().any(|unit| unit.id == id), "{id} exported");
    }
    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    assert!(translated.banks[0].slides[0].title.starts_with("[xx]"));
    assert!(
        translated.banks[0].slides[0]
            .question
            .as_ref()
            .unwrap()
            .prompt
            .starts_with("[xx]")
    );
}

#[test]
fn shape_text_exports_and_imports_like_text_object_text() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "shapes",
        "title": "Shapes",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "shape1",
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#D0D7DE",
                        "text": {
                            "text": "Hello %name%",
                            "runs": [
                                { "text": "Hello ", "bold": true },
                                { "text": "%name%", "italic": true }
                            ]
                        }
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 50.0 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid shape course");
    let doc = export_doc(&course, "fr");
    assert!(
        doc.units
            .iter()
            .any(|unit| unit.id == "slide/s1/object/shape1/text")
    );
    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    match &translated.scenes[0].slides[0].objects[0].kind {
        ObjectKind::Shape {
            text: Some(text), ..
        } => {
            assert!(text.text.starts_with("[xx]"));
            assert!(text.runs.iter().any(|run| run.bold == Some(true)));
        }
        other => panic!("unexpected shape {other:?}"),
    }
}

#[test]
fn glossary_entries_export_and_import() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "glossary-xliff",
        "title": "Glossary XLIFF",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": []
            }]
        }],
        "glossary": [{
            "id": "g1",
            "term": "Latency",
            "definition": "Time between request and response."
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid glossary course");
    let doc = export_doc(&course, "fr");
    assert!(doc.units.iter().any(|u| u.id == "glossary/g1/term"));
    assert!(doc.units.iter().any(|u| u.id == "glossary/g1/definition"));

    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    assert_eq!(translated.glossary[0].term, "[xx]Latency[/xx]");
    assert_eq!(
        translated.glossary[0].definition,
        "[xx]Time between request and response.[/xx]"
    );
}

fn placeholder_doc(source: &str, target: &str) -> (Course, XliffDocument) {
    let mut course = showcase();
    course.title = source.to_owned();
    let text = |t: &str| ParsedText {
        segments: vec![TextSegment {
            text: t.to_owned(),
            run: None,
        }],
    };
    let doc = XliffDocument {
        source_language: "en".to_owned(),
        target_language: "fr".to_owned(),
        units: vec![XliffUnit {
            id: "course/title".to_owned(),
            source: text(source),
            target: Some(text(target)),
        }],
    };
    (course, doc)
}

#[test]
fn a_repeated_placeholder_must_keep_its_count() {
    let (course, doc) = placeholder_doc("%a% and %a%", "%a% et rien");
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.placeholder_mismatch, vec!["course/title"]);
    let (course, doc) = placeholder_doc("%a% and %a%", "%a% et %a%");
    let (_, report) = apply_xliff(&course, &doc);
    assert!(report.placeholder_mismatch.is_empty());
}

#[test]
fn a_percent_sign_before_a_placeholder_does_not_hide_it() {
    // The old scan paired the sign in "100%" with the first `%` of `%name%`.
    let (course, doc) = placeholder_doc("100% of %name%", "100% de nada");
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.placeholder_mismatch, vec!["course/title"]);
    let (course, doc) = placeholder_doc("100% of %name%", "100% de %name%");
    let (_, report) = apply_xliff(&course, &doc);
    assert!(report.placeholder_mismatch.is_empty());
}

#[test]
fn m53_b31_xliff_allows_adjacent_percentages_like_comma_or_endash() {
    for (src, tgt) in [
        ("50%, 85%", "50 %, 85 %"),
        ("60%–85%", "60 %–85 %"),
        ("60%/85%", "60 % / 85 %"),
    ] {
        let (course, doc) = placeholder_doc(src, tgt);
        let (_, report) = apply_xliff(&course, &doc);
        assert!(
            report.placeholder_mismatch.is_empty(),
            "unexpected mismatch for {src:?} -> {tgt:?}"
        );
    }

    let (course, doc) = placeholder_doc("100% of %name%", "100% de nada");
    let (_, report) = apply_xliff(&course, &doc);
    assert_eq!(report.placeholder_mismatch, vec!["course/title"]);

    let (course, doc) = placeholder_doc("100% of %name%", "100% de %name%");
    let (_, report) = apply_xliff(&course, &doc);
    assert!(report.placeholder_mismatch.is_empty());
}

#[test]
fn m53_b32_xliff_ignores_alt_trans_source_and_target() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="course" source-language="en" target-language="fr" datatype="plaintext">
    <body>
      <trans-unit id="course/title">
        <source>Hello</source>
        <target>Bonjour</target>
        <alt-trans match-quality="80">
          <source>fuzzy <g id="r0">source</g></source>
          <target>fuzzy <g id="r0">suggestion</g></target>
        </alt-trans>
        <alt-trans />
      </trans-unit>
    </body>
  </file>
</xliff>"#;
    let doc = parse_xliff(xml.as_bytes()).expect("parse xliff with alt-trans");
    assert_eq!(doc.units.len(), 1);
    assert_eq!(doc.units[0].source.text(), "Hello");
    assert_eq!(
        doc.units[0].target.as_ref().map(ParsedText::text),
        Some("Bonjour".to_owned())
    );
}

#[test]
fn m53_b51_xliff_roundtrips_resource_titles() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "resources",
        "title": "Resources Course",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": []
            }]
        }],
        "resources": [{
            "id": "res1",
            "title": "CourseCraft Handbook",
            "target": { "kind": "url", "url": "https://example.com/handbook" }
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid resource course");
    let doc = export_doc(&course, "fr");
    assert!(doc.units.iter().any(|u| u.id == "resource/res1/title"));

    let translated_doc = pseudo_doc(&doc);
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());
    assert_eq!(
        translated.resources[0].title,
        "[xx]CourseCraft Handbook[/xx]"
    );
}

#[test]
fn m54_i13_runs_only_text_preserves_paragraph_styles_on_xliff_import() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "runs-only",
        "title": "Runs Only",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    {
                        "id": "t1",
                        "name": "Text 1",
                        "kind": {
                            "type": "text",
                            "text": "",
                            "runs": [
                                { "text": "First\nSecond" }
                            ],
                            "paragraphs": [
                                {},
                                { "list": "bullet" }
                            ]
                        },
                        "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 100.0 }
                    },
                    {
                        "id": "tbl1",
                        "name": "Table 1",
                        "kind": {
                            "type": "table",
                            "rows": [{
                                "cells": [{
                                    "text": "",
                                    "runs": [
                                        { "text": "Cell A\nCell B" }
                                    ],
                                    "paragraphs": [
                                        {},
                                        { "list": "bullet" }
                                    ]
                                }]
                            }]
                        },
                        "frame": { "x": 10.0, "y": 120.0, "w": 200.0, "h": 100.0 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid runs-only course");
    let doc = export_doc(&course, "fr");
    let mut translated_doc = copy_targets(&doc);
    for unit in &mut translated_doc.units {
        if unit.id == "slide/s1/object/t1/text" {
            unit.target = Some(ParsedText {
                segments: vec![TextSegment {
                    text: "First\nDeuxième".to_owned(),
                    run: Some(0),
                }],
            });
        } else if unit.id == "slide/s1/object/tbl1/table/0/0/text" {
            unit.target = Some(ParsedText {
                segments: vec![TextSegment {
                    text: "Cell A\nCellule B".to_owned(),
                    run: Some(0),
                }],
            });
        }
    }
    let (translated, report) = apply_xliff(&course, &translated_doc);
    assert_eq!(report.applied, doc.units.len());

    let objects = &translated.scenes[0].slides[0].objects;
    let ObjectKind::Text { paragraphs, .. } = &objects[0].kind else {
        panic!("expected text object");
    };
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(paragraphs[1].list, coursecraft_course::ListKind::Bullet);

    let ObjectKind::Table { rows, .. } = &objects[1].kind else {
        panic!("expected table object");
    };
    let cell_paragraphs = &rows[0].cells[0].paragraphs;
    assert_eq!(cell_paragraphs.len(), 2);
    assert_eq!(
        cell_paragraphs[1].list,
        coursecraft_course::ListKind::Bullet
    );
}

#[test]
fn m54_i13_untranslated_target_states_matching_source_are_skipped() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "target-states",
        "title": "Hello",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    {
                        "id": "t1",
                        "name": "T1",
                        "kind": {
                            "type": "text",
                            "text": "Draft"
                        },
                        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
                    },
                    {
                        "id": "t2",
                        "name": "T2",
                        "kind": {
                            "type": "text",
                            "text": "Done"
                        },
                        "frame": { "x": 10.0, "y": 60.0, "w": 100.0, "h": 40.0 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="course" source-language="en" target-language="fr" datatype="plaintext">
    <body>
      <trans-unit id="course/title">
        <source>Hello</source>
        <target state="new">Hello</target>
      </trans-unit>
      <trans-unit id="scene/sc/title">
        <source>Scene</source>
        <target state="needs-translation">Scene</target>
      </trans-unit>
      <trans-unit id="slide/s1/title">
        <source>Slide</source>
        <target state="needs-l10n">Slide</target>
      </trans-unit>
      <trans-unit id="slide/s1/object/t1/text">
        <source>Draft</source>
        <target state="needs-translation">Brouillon</target>
      </trans-unit>
      <trans-unit id="slide/s1/object/t2/text">
        <source>Done</source>
        <target state="translated">Fait</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
    let doc = parse_xliff(xml.as_bytes()).expect("parse xliff");
    let (translated, report) = apply_xliff(&course, &doc);
    assert_eq!(report.applied, 2);
    assert_eq!(
        report.missing_target,
        vec![
            "course/title".to_owned(),
            "scene/sc/title".to_owned(),
            "slide/s1/title".to_owned(),
        ]
    );
    assert_eq!(translated.title, "Hello");
    assert_eq!(translated.scenes[0].title, "Scene");
    assert_eq!(translated.scenes[0].slides[0].title, "Slide");

    let objects = &translated.scenes[0].slides[0].objects;
    let ObjectKind::Text { text: t1, .. } = &objects[0].kind else {
        panic!("expected text");
    };
    assert_eq!(t1, "Brouillon");
    let ObjectKind::Text { text: t2, .. } = &objects[1].kind else {
        panic!("expected text");
    };
    assert_eq!(t2, "Fait");
}

#[test]
fn m66_button_xliff_round_trip_preserves_style() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "xliff-btn",
            "title": "XLIFF Button",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "b1",
                        "name": "Button 1",
                        "kind": {
                            "type": "button",
                            "label": "Continue",
                            "fill": "#2F6FEB",
                            "style": {
                                "font": "Inter",
                                "size": 26.0,
                                "color": "#FFEE00",
                                "bold": true
                            }
                        },
                        "frame": { "x": 10.0, "y": 10.0, "w": 180.0, "h": 48.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    let xliff = export_xliff(&course, "fr").expect("export xliff");
    let replaced = xliff.replace(
        "<source>Continue</source>",
        "<source>Continue</source><target>Continuer</target>",
    );
    let doc = parse_xliff(replaced.as_bytes()).expect("parse xliff");
    let (translated, report) = apply_xliff(&course, &doc);
    assert!(report.applied >= 1, "{report:?}");
    let ObjectKind::Button { label, style, .. } = &translated.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected button");
    };
    assert_eq!(label, "Continuer");
    let st = style.as_ref().expect("style must survive XLIFF round-trip");
    assert_eq!(st.size, 26.0);
    assert_eq!(st.color.0, "#FFEE00");
    assert!(st.bold);
}

fn glossary_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "blank-target",
        "title": "Blank target",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{ "id": "s1", "title": "Slide", "objects": [] }]
        }],
        "glossary": [{ "id": "g1", "term": "Latency", "definition": "Delay." }],
        "resources": [{ "id": "r1", "title": "Guide", "target": { "kind": "url", "url": "https://example.com" } }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

#[test]
fn whitespace_only_targets_count_as_missing_and_keep_the_source() {
    let course = glossary_course();
    let mut doc = export_doc(&course, "fr");
    for unit in &mut doc.units {
        let blank = ParsedText {
            segments: vec![TextSegment {
                text: "   
	 "
                .to_owned(),
                run: None,
            }],
        };
        if unit.id == "glossary/g1/term" || unit.id == "slide/s1/title" {
            unit.target = Some(blank);
        }
    }
    let (translated, report) = apply_xliff(&course, &doc);
    assert!(
        report
            .missing_target
            .contains(&"glossary/g1/term".to_owned())
    );
    assert!(report.missing_target.contains(&"slide/s1/title".to_owned()));
    assert_eq!(translated.glossary[0].term, "Latency");
    assert_eq!(translated.scenes[0].slides[0].title, "Slide");
    assert!(
        translated
            .validate()
            .iter()
            .all(|i| i.severity != coursecraft_course::Severity::Error)
    );
}

#[test]
fn target_with_surrounding_spaces_still_applies_verbatim() {
    let course = glossary_course();
    let mut doc = export_doc(&course, "fr");
    for unit in &mut doc.units {
        if unit.id == "glossary/g1/term" {
            unit.target = Some(ParsedText {
                segments: vec![TextSegment {
                    text: "  Latence  ".to_owned(),
                    run: None,
                }],
            });
        }
    }
    let (translated, _) = apply_xliff(&course, &doc);
    assert_eq!(translated.glossary[0].term, "  Latence  ");
}

#[test]
fn unit_id_for_issue_path_maps_validation_paths_to_units() {
    let course = glossary_course();
    assert_eq!(
        unit_id_for_issue_path(&course, "/title").as_deref(),
        Some("course/title")
    );
    assert_eq!(
        unit_id_for_issue_path(&course, "/glossary/0").as_deref(),
        Some("glossary/g1/term")
    );
    assert_eq!(
        unit_id_for_issue_path(&course, "/resources/0").as_deref(),
        Some("resource/r1/title")
    );
    assert_eq!(unit_id_for_issue_path(&course, "/glossary/5"), None);
    assert_eq!(unit_id_for_issue_path(&course, "/language"), None);
    assert_eq!(unit_id_for_issue_path(&course, "glossary/0"), None);
    assert_eq!(unit_id_for_issue_path(&course, "/glossary/x"), None);
    assert_eq!(
        unit_id_for_issue_path(&course, "/scenes/0/slides/0/question/accepted/2").as_deref(),
        Some("slide/s1/question/accepted/2")
    );
    assert_eq!(
        unit_id_for_issue_path(&course, "/scenes/0/slides/9/question/accepted/2"),
        None
    );
    assert_eq!(
        unit_id_for_issue_path(&course, "/banks/0/slides/0/question/accepted/1"),
        None
    );
    // A word bank sentence issue is reported per blank, but the sentence
    // is a single unit.
    assert_eq!(
        unit_id_for_issue_path(&course, "/scenes/0/slides/0/question/word_bank_text/1").as_deref(),
        Some("slide/s1/question/word_bank_text")
    );
    assert_eq!(
        unit_id_for_issue_path(&course, "/scenes/0/slides/0/question/word_bank_text/x"),
        None
    );
}

#[test]
fn m91_t1_hotspot_xliff_round_trip() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hotspot-xliff",
        "title": "Hotspot",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "hs1",
                    "kind": {
                        "type": "hotspot",
                        "shape": "oval",
                        "label": "Open floor plan"
                    },
                    "frame": { "x": 10.0, "y": 20.0, "w": 120.0, "h": 80.0 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid hotspot course");
    let mut doc = export_doc(&course, "fr");
    let unit = doc
        .units
        .iter_mut()
        .find(|u| u.id == "slide/s1/object/hs1/label")
        .expect("exported hotspot label unit");
    assert_eq!(unit.source.text(), "Open floor plan");
    unit.target = Some(ParsedText {
        segments: vec![TextSegment {
            text: "Ouvrir le plan".to_owned(),
            run: None,
        }],
    });

    let (translated, report) = apply_xliff(&course, &doc);
    assert!(
        report.unknown_ids.is_empty(),
        "unexpected unknown_ids: {:?}",
        report.unknown_ids
    );
    assert!(
        report.applied >= 1,
        "expected hotspot label to be applied: {report:?}"
    );
    let ObjectKind::Hotspot { label, .. } = &translated.scenes[0].slides[0].objects[0].kind else {
        panic!("expected Hotspot object");
    };
    assert_eq!(label, "Ouvrir le plan");
}

#[test]
fn m104_s7_xliff_round_trip_per_script_is_lossless() {
    let cases: [(&str, &str); 7] = [
        ("ar", "مرحبا بالعالم"),
        ("he", "שלום עולם"),
        ("hi", "नमस्ते दुनिया"),
        ("ja", "こんにちは世界。"),
        ("zh", "你好，世界。"),
        ("ko", "안녕하세요 세계"),
        ("th", "สวัสดีชาวโลก"),
    ];
    for (language, target) in cases {
        let mut course = run_course();
        course.language = Some("de-AT".into());
        let exported = export_xliff(&course, language).expect("export");
        let parsed = parse_xliff(exported.as_bytes()).expect("parse export");
        assert_eq!(parsed.source_language, "de-AT");
        let mut targets = std::collections::BTreeMap::new();
        targets.insert("course/title".to_owned(), target.to_owned());
        let xml = fill_xliff(&course, language, &targets).expect("fill xliff");
        assert!(
            xml.contains("source-language=\"de-AT\""),
            "export must write the course language: {xml}"
        );
        let doc = parse_xliff(xml.as_bytes()).expect("parse filled xliff");
        assert_eq!(doc.target_language, language);
        let unit = doc
            .units
            .iter()
            .find(|unit| unit.id == "course/title")
            .expect("title unit");
        assert_eq!(
            unit.target.as_ref().map(ParsedText::text),
            Some(target.to_owned()),
            "target text must survive the XML round trip byte for byte"
        );
        let (translated, report) = apply_xliff(&course, &doc);
        assert_eq!(report.applied, 1);
        assert!(report.unsupported_script.is_empty());
        assert_eq!(translated.title, target);
        assert_eq!(translated.language, course.language);
    }
}

#[test]
fn m104_s7_xliff_import_keeps_decomposed_combining_marks() {
    // e + combining acute must not be normalised into a single code point.
    let decomposed = "Cafe\u{301} مرحبا";
    let course = run_course();
    let mut targets = std::collections::BTreeMap::new();
    targets.insert("course/title".to_owned(), decomposed.to_owned());
    let xml = fill_xliff(&course, "ar", &targets).expect("fill xliff");
    let doc = parse_xliff(xml.as_bytes()).expect("parse filled xliff");
    let (translated, _) = apply_xliff(&course, &doc);
    assert_eq!(translated.title, decomposed);
    assert_eq!(translated.language, course.language);
}

#[test]
fn m104_s7_rtl_target_is_metadata_even_for_empty_imports() {
    for source in [None, Some("fr".to_owned())] {
        let mut course = run_course();
        course.language = source;
        for target in ["ar", "he"] {
            let mut doc = copy_targets(&export_doc(&course, target));
            assert_eq!(doc.target_language, target);
            let (translated, report) = apply_xliff(&course, &doc);
            assert!(report.applied > 0);
            assert_eq!(translated.language, course.language);
            doc.units.clear();
            assert_eq!(apply_xliff(&course, &doc).0, course);
        }
    }
}

#[test]
fn hunt0180_d_export_never_writes_xml_invalid_control_characters() {
    let mut course = run_course();
    course.title = "Hello\u{0}World".to_owned();
    let xml = export_xliff(&course, "ar").expect("export succeeds");
    let parsed = parse_xliff(xml.as_bytes());
    assert!(
        parsed.is_ok(),
        "exported XLIFF must be valid XML that parses again, got: {parsed:?}"
    );
    let doc = parsed.expect("valid XML");
    let title = doc
        .units
        .iter()
        .find(|unit| unit.id == "course/title")
        .expect("title unit");
    // The NUL is dropped on export (XML cannot carry it), so the exported
    // source is the title without it, not the title byte for byte.
    assert_eq!(title.source.text(), "HelloWorld");
    let filled = xml.replace(
        "HelloWorld</source>",
        "HelloWorld</source><target>Bonjour</target>",
    );
    let doc = parse_xliff(filled.as_bytes()).unwrap();
    assert_eq!(apply_xliff(&course, &doc).0.title, "Bonjour");
    course.title.push('!');
    let (unchanged, report) = apply_xliff(&course, &doc);
    assert_eq!(unchanged.title, course.title);
    assert!(report.source_changed.iter().any(|id| id == "course/title"));
}

#[test]
fn m106_s7_export_refuses_a_unit_over_the_import_limit_naming_it() {
    let mut course = run_course();
    course.title = "x".repeat(MAX_UNIT_BYTES + 1);
    let err = export_xliff(&course, "ar").expect_err("oversized unit must be refused");
    assert_eq!(
        err,
        XliffError::ExportUnitTooLarge("course/title".to_owned())
    );
    assert!(
        err.to_string().contains("course/title"),
        "the error names the unit: {err}"
    );
}
