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
        button_set: None,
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
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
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
        button_set: None,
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
