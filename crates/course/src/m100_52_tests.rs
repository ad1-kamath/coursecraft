//! M100 s5: theme colour slots, derived values, validation and contrast audit.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use crate::{
    ALL_THEME_COLOR_SLOTS, Color, Course, OPTIONAL_THEME_COLOR_SLOTS, Severity, Theme,
    ThemeColorSlot,
};

fn minimal_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "slots",
            "title": "Slots",
            "scenes": [{
                "id": "scene",
                "title": "Scene",
                "slides": [{ "id": "slide", "title": "Slide" }]
            }]
        })
        .to_string(),
    )
    .expect("minimal course parses")
}

fn contrast_messages(course: &Course) -> Vec<String> {
    course
        .audit()
        .findings
        .into_iter()
        .filter(|f| f.check == "contrast" && f.slide.is_none())
        .map(|f| f.message)
        .collect()
}

#[test]
fn m100_52_theme_slots_roundtrip_derived_and_validation() {
    let slots = [
        ("text_2", ThemeColorSlot::Text2, "#102030"),
        ("background_2", ThemeColorSlot::Background2, "#F0F1F2"),
        ("accent_2", ThemeColorSlot::Accent2, "#22AA44"),
        ("accent_3", ThemeColorSlot::Accent3, "#CC5500"),
        ("accent_4", ThemeColorSlot::Accent4, "#8844CC"),
        ("accent_5", ThemeColorSlot::Accent5, "#00AACC"),
        ("accent_6", ThemeColorSlot::Accent6, "#AA2266"),
        ("link", ThemeColorSlot::Link, "#0055AA"),
        ("visited_link", ThemeColorSlot::VisitedLink, "#6600AA"),
    ];
    let mut theme_json = json!({});
    for (key, _, color) in slots {
        theme_json[key] = json!(color);
    }
    let theme: Theme = serde_json::from_value(theme_json).expect("theme slots parse");
    for (_, slot, color) in slots {
        assert_eq!(theme.slot(slot), Some(&Color(color.to_owned())), "{slot:?}");
        assert_eq!(theme.effective_slot(slot), Color(color.to_owned()));
    }
    let serialized = serde_json::to_string(&theme).expect("theme serialises");
    let back: Theme = serde_json::from_str(&serialized).expect("theme roundtrips");
    assert_eq!(theme, back);
    for (key, slot, color) in slots {
        assert!(
            serialized.contains(&format!("\"{key}\":\"{color}\"")),
            "{key}"
        );
        assert_eq!(back.slot(slot), Some(&Color(color.to_owned())));
    }

    // Old JSON without slots stays without optional slot keys and keeps default behaviour.
    let mut old = minimal_course();
    old.theme = Theme::default();
    let old_json = old.to_json().expect("old course serialises");
    for slot in OPTIONAL_THEME_COLOR_SLOTS {
        assert!(
            !old_json.contains(&format!("\"{}\"", slot.key())),
            "unset {} must be omitted: {old_json}",
            slot.key()
        );
    }
    let old_back = Course::from_json(&old_json).expect("old course parses");
    assert_eq!(old_back.theme.slot(ThemeColorSlot::Text2), None);

    // Every unset optional slot has a valid derived colour; hostile base colours do not panic.
    let default = Theme::default();
    for slot in OPTIONAL_THEME_COLOR_SLOTS {
        assert_eq!(default.slot(slot), None);
        let derived = default.effective_slot(slot);
        assert!(derived.is_valid(), "{slot:?} derived {:?}", derived.0);
    }
    assert_eq!(
        default.effective_slot(ThemeColorSlot::Link),
        default.accent.clone(),
        "unset link derives from the accent"
    );
    assert_ne!(
        default.effective_slot(ThemeColorSlot::Accent2),
        default.accent,
        "derived accent 2 differs from accent 1"
    );
    let hostile = Theme {
        accent: Color("not-a-colour".into()),
        background: Color("#12".into()),
        text: Color("#GGGGGG".into()),
        ..Theme::default()
    };
    for slot in ALL_THEME_COLOR_SLOTS {
        let derived = hostile.effective_slot(slot);
        assert!(
            derived.is_valid(),
            "{slot:?} hostile derived {:?}",
            derived.0
        );
    }

    // Validation reports invalid slot values at their theme path.
    let bad = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "bad",
            "title": "Bad",
            "theme": { "accent_2": "nope", "visited_link": "#12345" },
            "scenes": [{
                "id": "scene",
                "title": "Scene",
                "slides": [{ "id": "slide", "title": "Slide" }]
            }]
        })
        .to_string(),
    )
    .expect("bad-colour course parses so validation can report it");
    let paths: Vec<String> = bad
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.path)
        .collect();
    assert!(paths.iter().any(|p| p == "/theme/accent_2"), "{paths:?}");
    assert!(
        paths.iter().any(|p| p == "/theme/visited_link"),
        "{paths:?}"
    );
}

#[test]
fn m100_52_theme_slots_include_base_and_normalize_short_hex() {
    assert_eq!(ALL_THEME_COLOR_SLOTS.len(), 12);
    assert_eq!(OPTIONAL_THEME_COLOR_SLOTS.len(), 9);
    for slot in ALL_THEME_COLOR_SLOTS {
        assert_eq!(ThemeColorSlot::parse(slot.key()), Some(slot));
        let wire = serde_json::to_string(&slot).expect("slot serialises");
        assert_eq!(wire, format!("\"{}\"", slot.key()));
        let back_slot: ThemeColorSlot = serde_json::from_str(&wire).expect("slot parses");
        assert_eq!(back_slot, slot);
        assert_eq!(
            slot.is_required(),
            matches!(
                slot,
                ThemeColorSlot::Text | ThemeColorSlot::Background | ThemeColorSlot::Accent
            )
        );
    }

    let mut theme = Theme::default();
    assert_eq!(theme.slot(ThemeColorSlot::Text), Some(&theme.text));
    assert_eq!(
        theme.slot(ThemeColorSlot::Background),
        Some(&theme.background)
    );
    assert_eq!(theme.slot(ThemeColorSlot::Accent), Some(&theme.accent));
    for slot in [
        ThemeColorSlot::Text,
        ThemeColorSlot::Background,
        ThemeColorSlot::Accent,
    ] {
        let before = theme.slot(slot).cloned();
        assert!(!theme.set_slot(slot, None));
        assert_eq!(theme.slot(slot), before.as_ref());
    }

    // Short hex base colours always produce valid normalised effective colours,
    // including Link and achromatic hue-rotated accents.
    let short_hex = Theme {
        accent: Color("#888".into()),
        background: Color("#fff".into()),
        text: Color("#111".into()),
        ..Theme::default()
    };
    for slot in ALL_THEME_COLOR_SLOTS {
        let derived = short_hex.effective_slot(slot);
        assert!(
            derived.is_valid(),
            "{slot:?} short-hex derived {:?}",
            derived.0
        );
    }
    assert_eq!(
        short_hex.effective_slot(ThemeColorSlot::Accent),
        Color("#888888".into())
    );
    assert_eq!(
        short_hex.effective_slot(ThemeColorSlot::Link),
        Color("#888888".into())
    );
    assert_eq!(
        short_hex.effective_slot(ThemeColorSlot::Accent2),
        Color("#888888".into())
    );
}

#[test]
fn m100_52_contrast_audit_checks_secondary_pair_and_links() {
    let mut course = minimal_course();
    assert!(
        contrast_messages(&course).is_empty(),
        "default theme passes"
    );

    // A low-contrast secondary pair is reported; a readable pair is not.
    course.theme.text_2 = Some(Color("#CCCCCC".into()));
    course.theme.background_2 = Some(Color("#FFFFFF".into()));
    let messages = contrast_messages(&course);
    assert!(
        messages.iter().any(|m| m.contains("Secondary text")),
        "{messages:?}"
    );
    course.theme.text_2 = Some(Color("#1F1F1F".into()));
    assert!(contrast_messages(&course).is_empty());

    // Link and explicit visited-link slots are checked against the background.
    course.theme.link = Some(Color("#DDDDDD".into()));
    let messages = contrast_messages(&course);
    assert!(
        messages.iter().any(|m| m.contains("Link colour")),
        "{messages:?}"
    );
    course.theme.link = Some(Color("#1F1F1F".into()));
    assert!(contrast_messages(&course).is_empty());
    course.theme.visited_link = Some(Color("#EEEEEE".into()));
    let messages = contrast_messages(&course);
    assert!(
        messages.iter().any(|m| m.contains("Visited link")),
        "{messages:?}"
    );
    course.theme.visited_link = Some(Color("#1F1F1F".into()));
    assert!(contrast_messages(&course).is_empty());

    // A link run without its own colour follows the link slot.
    course.theme.link = Some(Color("#CCCCCC".into()));
    let mut slide = course.scenes[0].slides[0].clone();
    slide.objects = vec![serde_json::from_value(json!({
        "id": "linked",
        "kind": {
            "type": "text",
            "text": "Open",
            "style": { "size": 20, "color": "#1F1F1F" },
            "runs": [{ "text": "Open", "link": { "type": "url", "url": "https://example.com" } }]
        },
        "frame": { "x": 0, "y": 0, "w": 300, "h": 60 }
    }))
    .expect("linked text parses")];
    course.scenes[0].slides[0] = slide;
    let findings = course.audit().findings;
    assert!(
        findings
            .iter()
            .any(|f| f.check == "contrast" && f.object.as_deref() == Some("linked")),
        "{findings:?}"
    );
}
