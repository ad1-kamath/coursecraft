//! M83 B: the bullet fields of `text.set_paragraphs`.

use coursecraft_course::{BulletIcon, ListKind, ObjectKind, Paragraph};
use serde_json::{Value as Json, json};

use crate::Session;

fn setup() -> (Session, String) {
    let mut s = Session::blank("T");
    let id = s
        .execute(
            "object.add",
            &json!({ "slide": "slide1", "kind": { "type": "text", "text": "a\nb\nc" },
                     "frame": { "x": 10, "y": 10, "w": 300, "h": 60 } }),
        )
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (s, id)
}

fn set(s: &mut Session, id: &str, extra: Json) -> crate::Result<Json> {
    let mut p = json!({ "slide": "slide1", "object": id });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    s.execute("text.set_paragraphs", &p)
}

fn paragraphs(s: &Session, id: &str) -> Vec<Paragraph> {
    let obj = s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs.clone(),
        other => panic!("{other:?}"),
    }
}

fn icon() -> Json {
    json!({ "name": "check", "path": "M2 2h20v20H2z" })
}

#[test]
fn bullet_fields_are_set_in_one_undo_step_and_cleared_with_null() {
    let (mut s, id) = setup();
    let before = s.undo_len();
    set(
        &mut s,
        &id,
        json!({ "start": 0, "end": 2, "list": "bullet", "bullet": "\u{2756}",
                "bullet_scale": 1.5, "bullet_color": "#E67E22",
                "margin_left": 60.0, "indent": -30.0 }),
    )
    .unwrap();
    assert_eq!(s.undo_len(), before + 1);
    let p = paragraphs(&s, &id);
    assert_eq!(p[0].list, ListKind::Bullet);
    assert_eq!(p[0].bullet.as_deref(), Some("\u{2756}"));
    assert_eq!(p[0].bullet_scale, Some(1.5));
    assert_eq!(
        p[0].bullet_color.as_ref().map(|c| c.0.as_str()),
        Some("#E67E22")
    );
    assert_eq!((p[0].margin_left, p[0].indent), (Some(60.0), Some(-30.0)));
    assert_eq!(p[1].bullet.as_deref(), Some("\u{2756}"));
    assert_eq!(
        p.get(2).and_then(|p| p.bullet.as_deref()),
        None,
        "range end is exclusive"
    );

    set(
        &mut s,
        &id,
        json!({ "bullet": null, "bullet_scale": null, "bullet_color": null,
                "margin_left": null, "indent": null }),
    )
    .unwrap();
    let p = paragraphs(&s, &id);
    assert!(p.iter().all(|p| p.bullet.is_none()
        && p.bullet_scale.is_none()
        && p.bullet_color.is_none()
        && p.margin_left.is_none()
        && p.indent.is_none()));
}

#[test]
fn a_glyph_and_an_icon_exclude_each_other() {
    let (mut s, id) = setup();
    assert!(
        set(&mut s, &id, json!({ "bullet": "★", "bullet_icon": icon() })).is_err(),
        "both in one call is refused"
    );
    set(&mut s, &id, json!({ "list": "bullet", "bullet": "★" })).unwrap();
    set(&mut s, &id, json!({ "bullet_icon": icon() })).unwrap();
    let p = paragraphs(&s, &id);
    assert_eq!(
        p[0].bullet_icon,
        Some(BulletIcon {
            name: "check".into(),
            style: coursecraft_course::IconStyle::Filled,
            path: "M2 2h20v20H2z".into(),
            even_odd: false
        })
    );
    assert!(p[0].bullet.is_none(), "setting the icon cleared the glyph");
    set(&mut s, &id, json!({ "bullet": "–" })).unwrap();
    let p = paragraphs(&s, &id);
    assert!(p[0].bullet_icon.is_none() && p[0].bullet.as_deref() == Some("–"));
}

#[test]
fn the_relative_size_clears_the_absolute_one() {
    let (mut s, id) = setup();
    set(&mut s, &id, json!({ "list": "bullet" })).unwrap();
    set(&mut s, &id, json!({ "bullet_scale": 2.0 })).unwrap();
    let p = paragraphs(&s, &id);
    assert!(
        p.iter()
            .all(|p| p.bullet_scale == Some(2.0) && p.bullet_size.is_none())
    );
}

#[test]
fn out_of_range_or_hostile_values_are_refused() {
    let (mut s, id) = setup();
    let long = "x".repeat(9);
    let bad = [
        json!({ "bullet": "" }),
        json!({ "bullet": long }),
        json!({ "bullet": "\n" }),
        json!({ "bullet_scale": 0.1 }),
        json!({ "bullet_scale": 4.5 }),
        json!({ "bullet_scale": "big" }),
        json!({ "bullet_color": "red" }),
        json!({ "margin_left": -1.0 }),
        json!({ "margin_left": 2001.0 }),
        json!({ "indent": -2001.0 }),
        json!({ "indent": 2001.0 }),
        json!({ "bullet_icon": { "name": "Bad Name", "path": "M0 0" } }),
        json!({ "bullet_icon": { "name": "ok", "path": "" } }),
        json!({ "bullet_icon": { "name": "ok", "path": "M0 0 <script>" } }),
        json!({ "bullet_icon": { "name": "ok", "path": "M".repeat(70_000) } }),
        json!({ "bullet_icon": { "name": "ok", "path": "M0 0", "extra": 1 } }),
    ];
    for params in bad {
        let before = paragraphs(&s, &id);
        assert!(set(&mut s, &id, params.clone()).is_err(), "{params}");
        assert_eq!(
            paragraphs(&s, &id),
            before,
            "a refused call changes nothing"
        );
    }
}

#[test]
fn changing_the_slide_size_scales_margins_but_not_the_relative_size() {
    let (mut s, id) = setup();
    set(
        &mut s,
        &id,
        json!({ "list": "bullet", "bullet_scale": 1.5, "margin_left": 40.0, "indent": -20.0 }),
    )
    .unwrap();
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 2560, "h": 1440, "mode": "scale" }),
    )
    .unwrap();
    let p = paragraphs(&s, &id);
    assert_eq!(p[0].bullet_scale, Some(1.5));
    assert_eq!(p[0].margin_left, Some(80.0));
    assert_eq!(p[0].indent, Some(-40.0));
}
