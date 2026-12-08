//! M83 B: the paragraph bullet fields in the model: round trip, validation, named styles.

use crate::{
    BulletIcon, Course, IconStyle, ListKind, NamedTextStyle, NumberScheme, ObjectKind, Paragraph,
};

fn course_with(paragraph_json: &str) -> String {
    format!(
        r#"{{"schema_version":1,"id":"c","title":"T","slide_size":{{"w":1280,"h":720}},"scenes":[{{"id":"sc0","title":"S","slides":[{{"id":"s0","title":"Slide","objects":[{{"id":"t","frame":{{"x":0,"y":0,"w":300,"h":100}},"kind":{{"type":"text","text":"Item","paragraphs":[{paragraph_json}]}}}}]}}]}}]}}"#
    )
}

fn paragraphs(course: &Course) -> &[Paragraph] {
    match &course.scenes[0].slides[0].objects[0].kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_new_fields_round_trip_and_default_fields_stay_out_of_the_file() {
    let json = course_with(
        r##"{"list":"bullet","bullet_icon":{"name":"check","path":"M2 2h20v20H2z","even_odd":true},"bullet_scale":1.5,"margin_left":60,"indent":-30}"##,
    );
    let course = Course::from_json(&json).expect("parses");
    let p = &paragraphs(&course)[0];
    assert_eq!(
        p.bullet_icon,
        Some(BulletIcon {
            name: "check".into(),
            style: IconStyle::Filled,
            path: "M2 2h20v20H2z".into(),
            even_odd: true,
        })
    );
    assert_eq!(
        (p.bullet_scale, p.margin_left, p.indent),
        (Some(1.5), Some(60.0), Some(-30.0))
    );
    let again = Course::from_json(&course.to_json().expect("writes")).expect("parses again");
    assert_eq!(paragraphs(&again)[0], *p);

    // A plain paragraph writes none of them.
    let text = serde_json::to_string(&Paragraph::default()).unwrap();
    assert!(!text.contains("bullet_") && !text.contains("margin_left") && !text.contains("indent"));
}

#[test]
fn old_files_with_the_old_fields_open_unchanged() {
    let json = course_with(
        r##"{"list":"number","number_scheme":"roman_uc_period","start_at":3,"bullet":"★","bullet_size":30}"##,
    );
    let course = Course::from_json(&json).expect("parses");
    let p = &paragraphs(&course)[0];
    assert_eq!(p.number_scheme, Some(NumberScheme::RomanUcPeriod));
    assert_eq!(p.bullet_size, Some(30.0));
    assert!(
        course
            .validate()
            .iter()
            .all(|i| i.severity != crate::Severity::Error)
    );
}

#[test]
fn every_new_number_scheme_name_parses() {
    for name in [
        "arabic_plain",
        "arabic_paren_both",
        "alpha_lc_paren_both",
        "alpha_uc_paren_r",
        "alpha_uc_paren_both",
        "roman_lc_paren_r",
        "roman_lc_paren_both",
        "roman_uc_paren_r",
        "roman_uc_paren_both",
    ] {
        let p: Paragraph =
            serde_json::from_str(&format!(r#"{{"list":"number","number_scheme":"{name}"}}"#))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(p.number_scheme.is_some());
    }
    assert_eq!(NumberScheme::ALL.len(), 16);
}

fn errors(course: &Course) -> Vec<String> {
    course
        .validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Error)
        .map(|i| i.message)
        .collect()
}

#[test]
fn validation_checks_each_new_field() {
    let bad = [
        (r#"{"list":"bullet","bullet_scale":0.1}"#, "bullet_scale"),
        (r#"{"list":"bullet","bullet_scale":4.5}"#, "bullet_scale"),
        (r#"{"list":"bullet","margin_left":-1}"#, "margin_left"),
        (r#"{"list":"bullet","margin_left":2001}"#, "margin_left"),
        (r#"{"list":"bullet","indent":-2001}"#, "indent"),
        (r#"{"list":"bullet","indent":2001}"#, "indent"),
        (
            r#"{"list":"bullet","bullet_icon":{"name":"A B","path":"M0 0"}}"#,
            "icon name",
        ),
        (
            r#"{"list":"bullet","bullet_icon":{"name":"ok","path":""}}"#,
            "icon path",
        ),
        (
            r#"{"list":"bullet","bullet_icon":{"name":"ok","path":"M0 0<"}}"#,
            "icon path",
        ),
    ];
    for (paragraph, needle) in bad {
        let course = Course::from_json(&course_with(paragraph)).expect("parses");
        let found = errors(&course);
        assert!(
            found.iter().any(|m| m.contains(needle)),
            "{paragraph}: {found:?}"
        );
    }
    let ok = Course::from_json(&course_with(
        r#"{"list":"bullet","bullet_scale":4,"margin_left":2000,"indent":-2000,"bullet_icon":{"name":"ok","path":"M0 0h4v4z"}}"#,
    ))
    .expect("parses");
    assert!(errors(&ok).is_empty(), "{:?}", errors(&ok));
}

#[test]
fn a_long_bullet_glyph_is_a_warning_not_an_error() {
    let course = Course::from_json(&course_with(r#"{"list":"bullet","bullet":"123456789"}"#))
        .expect("parses");
    assert!(errors(&course).is_empty());
    assert!(
        course
            .validate()
            .iter()
            .any(|i| i.severity == crate::Severity::Warning && i.message.contains("bullet glyph"))
    );
}

#[test]
fn a_named_style_carries_the_new_fields() {
    let mut kind: ObjectKind = serde_json::from_value(serde_json::json!({
        "type": "text", "text": "a\nb"
    }))
    .expect("kind");
    let named: NamedTextStyle = serde_json::from_value(serde_json::json!({
        "id": "list1", "name": "List", "style": {},
        "paragraphs": { "list": "bullet", "bullet": "\u{2756}", "bullet_scale": 1.5,
                        "margin_left": 60, "indent": -30 }
    }))
    .expect("named");
    assert!(crate::apply_named_style(&mut kind, &named, false));
    let ObjectKind::Text { paragraphs, .. } = &kind else {
        panic!("text");
    };
    assert_eq!(paragraphs.len(), 2);
    for p in paragraphs {
        assert_eq!(p.list, ListKind::Bullet);
        assert_eq!(p.bullet_scale, Some(1.5));
        assert_eq!((p.margin_left, p.indent), (Some(60.0), Some(-30.0)));
    }
    // An icon bullet in a style travels too.
    let named: NamedTextStyle = serde_json::from_value(serde_json::json!({
        "id": "list2", "name": "Icons", "style": {},
        "paragraphs": { "list": "bullet", "bullet_icon": { "name": "check", "path": "M0 0h4v4z" } }
    }))
    .expect("named");
    assert!(crate::apply_named_style(&mut kind, &named, false));
    let ObjectKind::Text { paragraphs, .. } = &kind else {
        panic!("text");
    };
    assert!(
        paragraphs
            .iter()
            .all(|p| p.bullet_icon.is_some() && p.margin_left.is_none())
    );
}
