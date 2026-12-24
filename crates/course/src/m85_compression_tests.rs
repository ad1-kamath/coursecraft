#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_codecs::Preset;

use crate::{Course, MediaCompression, ObjectKind};

#[test]
fn m85_s5_compression_serde_roundtrip_and_omitted_when_none() {
    assert_eq!(MediaCompression::Original.to_preset(), Preset::Original);
    assert_eq!(MediaCompression::High.to_preset(), Preset::High);
    assert_eq!(MediaCompression::Standard.to_preset(), Preset::Standard);
    assert_eq!(MediaCompression::Light.to_preset(), Preset::Light);

    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course parses");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(crate::Object {
        id: "aud_comp".into(),
        name: "Audio".into(),
        kind: ObjectKind::Audio {
            src: "voice.wav".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
        },
        frame: crate::Rect {
            x: 0.0,
            y: 0.0,
            w: 40.0,
            h: 40.0,
        },
        timing: crate::Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        former_group: None,
        place: None,
        button_set: None,
        stretch: false,
    });
    slide.objects.push(crate::Object {
        id: "vid_comp".into(),
        name: "Video".into(),
        kind: ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            controls: crate::VideoControls::None,
        },
        frame: crate::Rect {
            x: 60.0,
            y: 0.0,
            w: 160.0,
            h: 90.0,
        },
        timing: crate::Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        former_group: None,
        place: None,
        button_set: None,
        stretch: false,
    });

    // When unset (None), "compression" must be omitted from JSON.
    let json = course.to_json().expect("serialize");
    assert!(!json.contains("\"compression\""));
    let restored = Course::from_json(&json).expect("roundtrip none");
    assert_eq!(restored, course);

    // Every MediaCompression variant round-trips on both Audio and Video.
    for (variant, expected_str) in [
        (MediaCompression::Original, "\"original\""),
        (MediaCompression::High, "\"high\""),
        (MediaCompression::Standard, "\"standard\""),
        (MediaCompression::Light, "\"light\""),
    ] {
        let slide = &mut course.scenes[0].slides[0];
        for obj in &mut slide.objects {
            match &mut obj.kind {
                ObjectKind::Audio { compression, .. } | ObjectKind::Video { compression, .. } => {
                    *compression = Some(variant);
                }
                _ => {}
            }
        }
        let json = course.to_json().expect("serialize variant");
        assert!(json.contains("\"compression\""), "{expected_str}");
        assert!(json.contains(expected_str), "{json}");
        let restored = Course::from_json(&json).expect("roundtrip variant");
        assert_eq!(restored, course);
    }
}

#[test]
fn m92_t2_image_compression_round_trip_and_default_omission() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course parses");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(crate::Object {
        id: "img_comp".into(),
        name: "Image".into(),
        kind: ObjectKind::Image {
            src: "photo.png".into(),
            alt: "Photo".into(),
            crop: None,
            outline: None,
            shape: None,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            zoomable: false,
            frame: None,
            compression: None,
        },
        frame: crate::Rect {
            x: 0.0,
            y: 0.0,
            w: 120.0,
            h: 80.0,
        },
        timing: crate::Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        former_group: None,
        place: None,
        button_set: None,
        stretch: false,
    });

    // Default None must be omitted from JSON.
    let json = course.to_json().expect("serialize none");
    assert!(!json.contains("\"compression\""));
    let restored = Course::from_json(&json).expect("roundtrip none");
    assert_eq!(restored, course);

    // Old image JSON without `compression` loads as `None`.
    let legacy: crate::Object = serde_json::from_value(serde_json::json!({
        "id": "legacy_img",
        "kind": { "type": "image", "src": "legacy.png", "alt": "" },
        "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }
    }))
    .expect("legacy image parses");
    assert!(matches!(
        legacy.kind,
        ObjectKind::Image {
            compression: None,
            ..
        }
    ));

    // All four MediaCompression variants round-trip on Image.
    for (variant, expected_str) in [
        (MediaCompression::Original, "\"original\""),
        (MediaCompression::High, "\"high\""),
        (MediaCompression::Standard, "\"standard\""),
        (MediaCompression::Light, "\"light\""),
    ] {
        let slide = &mut course.scenes[0].slides[0];
        for obj in &mut slide.objects {
            if let ObjectKind::Image { compression, .. } = &mut obj.kind {
                *compression = Some(variant);
            }
        }
        let json = course.to_json().expect("serialize variant");
        assert!(json.contains("\"compression\""), "{expected_str}");
        assert!(json.contains(expected_str), "{json}");
        let restored = Course::from_json(&json).expect("roundtrip variant");
        assert_eq!(restored, course);
    }

    // Unknown compression string is rejected.
    let bad = serde_json::from_value::<crate::Object>(serde_json::json!({
        "id": "bad_img",
        "kind": { "type": "image", "src": "bad.png", "alt": "", "compression": "ultra" },
        "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }
    }));
    assert!(bad.is_err());
}
