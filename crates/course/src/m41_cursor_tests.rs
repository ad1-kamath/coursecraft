//! M41 task 6: per-slide custom mouse cursor model, validation and media.

use crate::{BuiltinCursor, Course, Severity, SlideCursor};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn hello() -> Course {
    Course::from_json(HELLO).expect("hello course")
}

fn errors(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

#[test]
fn cursor_defaults_to_none_and_is_omitted() {
    let c = hello();
    let slide = &c.scenes[0].slides[0];
    assert!(slide.cursor.is_none());
    let value = serde_json::to_value(slide).expect("slide json");
    assert!(value.get("cursor").is_none());
}

#[test]
fn builtin_cursor_round_trips() {
    let mut c = hello();
    c.scenes[0].slides[0].cursor = Some(SlideCursor::Builtin {
        kind: BuiltinCursor::Crosshair,
    });
    let saved = c.to_json().expect("course json");
    let back = Course::from_json(&saved).expect("course round-trips");
    assert_eq!(
        back.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::Crosshair
        })
    );
    assert!(saved.contains("\"kind\": \"crosshair\""));
    assert_eq!(errors(&back), Vec::<String>::new());

    // Every built-in kind parses and keeps its CSS keyword.
    for (json, kind, css) in [
        ("pointer", BuiltinCursor::Pointer, "default"),
        ("hand", BuiltinCursor::Hand, "pointer"),
        ("crosshair", BuiltinCursor::Crosshair, "crosshair"),
        ("text", BuiltinCursor::Text, "text"),
        ("help", BuiltinCursor::Help, "help"),
        ("wait", BuiltinCursor::Wait, "wait"),
        ("not_allowed", BuiltinCursor::NotAllowed, "not-allowed"),
        ("none", BuiltinCursor::None, "none"),
    ] {
        let parsed: SlideCursor = serde_json::from_value(serde_json::json!({
            "type": "builtin", "kind": json
        }))
        .expect("builtin cursor parses");
        assert_eq!(parsed, SlideCursor::Builtin { kind });
        assert_eq!(kind.css_keyword(), css);
    }
    assert!(
        serde_json::from_value::<SlideCursor>(serde_json::json!({
            "type": "builtin", "kind": "banana"
        }))
        .is_err()
    );
}

#[test]
fn picture_cursor_round_trips_and_clamps_hotspot() {
    let cursor = SlideCursor::Picture {
        src: "cursors/pointer.png".into(),
        hotspot_x: 200,
        hotspot_y: 3,
    };
    assert_eq!(cursor.picture_src(), Some("cursors/pointer.png"));
    assert_eq!(cursor.clamped_hotspot(32, 16), (31, 3));
    assert_eq!(cursor.clamped_hotspot(0, 0), (0, 0));

    let mut c = hello();
    c.scenes[0].slides[0].cursor = Some(SlideCursor::Picture {
        src: "cursors/pointer.png".into(),
        hotspot_x: 4,
        hotspot_y: 2,
    });
    assert_eq!(errors(&c), Vec::<String>::new());
    let saved = c.to_json().expect("course json");
    let back = Course::from_json(&saved).expect("course round-trips");
    assert_eq!(
        back.scenes[0].slides[0].cursor,
        c.scenes[0].slides[0].cursor
    );
}

#[test]
fn picture_cursor_validation_rejects_bad_paths_and_extensions() {
    for (src, needle) in [
        ("../evil.png", "not a safe relative media path"),
        ("/abs.png", "not a safe relative media path"),
        ("cursor.jpg", "must be a PNG or SVG"),
        ("cursor.gif", "must be a PNG or SVG"),
        ("", "path is empty"),
    ] {
        let mut c = hello();
        c.scenes[0].slides[0].cursor = Some(SlideCursor::Picture {
            src: src.into(),
            hotspot_x: 0,
            hotspot_y: 0,
        });
        let errs = errors(&c);
        assert!(
            errs.iter()
                .any(|e| e.contains("cursor") && e.contains(needle)),
            "{src:?} should error ({needle:?}); got {errs:?}"
        );
    }
    // An SVG (any case) is fine.
    let mut c = hello();
    c.scenes[0].slides[0].cursor = Some(SlideCursor::Picture {
        src: "Cursors/Pointer.SVG".into(),
        hotspot_x: 0,
        hotspot_y: 0,
    });
    assert_eq!(errors(&c), Vec::<String>::new());
}

#[test]
fn picture_cursor_is_a_media_reference() {
    let mut c = hello();
    c.scenes[0].slides[0].cursor = Some(SlideCursor::Picture {
        src: "cursors/pointer.png".into(),
        hotspot_x: 1,
        hotspot_y: 1,
    });
    let refs = crate::media_references(&c);
    let found = refs
        .iter()
        .find(|r| r.src == "cursors/pointer.png")
        .expect("cursor picture is a media reference");
    assert!(found.place.contains("Mouse cursor"), "{}", found.place);
    assert_eq!(
        found.slide.as_deref(),
        Some(c.scenes[0].slides[0].id.as_str())
    );
    assert!(found.object.is_none());

    let (files, _) = crate::referenced_media_keys(&c);
    assert!(files.contains("cursors/pointer.png"));
}
