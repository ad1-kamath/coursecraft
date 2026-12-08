use crate::{
    CropRect, MAX_GAIN, MAX_MEDIA_EDIT_DURATION_MS, MAX_MEDIA_EDITS, MAX_SILENCE_MS, MediaEdit,
    validate_media_edits,
};

#[test]
fn m85_s1_media_edit_serde_roundtrip() {
    let ops = vec![
        MediaEdit::KeepRange {
            start_ms: 500,
            end_ms: 4500,
        },
        MediaEdit::CutRange {
            start_ms: 1000,
            end_ms: 1500,
        },
        MediaEdit::InsertSilence {
            at_ms: 500,
            duration_ms: 250,
        },
        MediaEdit::FadeIn {
            start_ms: 0,
            end_ms: 300,
        },
        MediaEdit::FadeOut {
            start_ms: 3000,
            end_ms: 3750,
        },
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 1.5,
        },
        MediaEdit::Volume {
            start_ms: Some(100),
            end_ms: Some(900),
            gain: 0.5,
        },
        MediaEdit::Crop {
            rect: CropRect {
                x: 0.1,
                y: 0.2,
                w: 0.5,
                h: 0.6,
            },
        },
    ];

    let json = serde_json::to_string(&ops).expect("serialize media edits");
    assert!(json.contains("\"op\":\"keep_range\""));
    assert!(json.contains("\"op\":\"crop\""));
    let decoded: Vec<MediaEdit> = serde_json::from_str(&json).expect("deserialize media edits");
    assert_eq!(decoded, ops);

    // Unknown fields must be rejected.
    let bad = r#"[{"op":"keep_range","start_ms":0,"end_ms":100,"extra":1}]"#;
    assert!(serde_json::from_str::<Vec<MediaEdit>>(bad).is_err());
}

#[test]
fn m85_s1_validate_media_edits_valid_and_hostile() {
    // Valid audio sequence tracking running duration:
    // 5000 -> keep 1000..4000 (3000) -> cut 500..1000 (2500) -> +500 silence (3000) -> fade_out 2500..3000.
    let valid_audio = vec![
        MediaEdit::KeepRange {
            start_ms: 1000,
            end_ms: 4000,
        },
        MediaEdit::CutRange {
            start_ms: 500,
            end_ms: 1000,
        },
        MediaEdit::InsertSilence {
            at_ms: 1000,
            duration_ms: 500,
        },
        MediaEdit::FadeIn {
            start_ms: 0,
            end_ms: 300,
        },
        MediaEdit::FadeOut {
            start_ms: 2500,
            end_ms: 3000,
        },
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 2.0,
        },
    ];
    assert_eq!(
        validate_media_edits(&valid_audio, Some(5000), false),
        Ok(())
    );
    assert_eq!(validate_media_edits(&valid_audio, None, false), Ok(()));

    // Valid video sequence with crop.
    let valid_video = vec![
        MediaEdit::KeepRange {
            start_ms: 0,
            end_ms: 2000,
        },
        MediaEdit::Crop {
            rect: CropRect {
                x: 0.25,
                y: 0.25,
                w: 0.5,
                h: 0.5,
            },
        },
    ];
    assert_eq!(validate_media_edits(&valid_video, Some(3000), true), Ok(()));

    // Empty list.
    assert!(validate_media_edits(&[], Some(1000), false).is_err());

    // More than MAX_MEDIA_EDITS ops.
    let too_many = vec![
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 1.0,
        };
        MAX_MEDIA_EDITS + 1
    ];
    assert!(validate_media_edits(&too_many, Some(1000), false).is_err());

    // Range past running duration (after KeepRange shrinks 5000 -> 1000).
    let past_duration = vec![
        MediaEdit::KeepRange {
            start_ms: 0,
            end_ms: 1000,
        },
        MediaEdit::FadeOut {
            start_ms: 500,
            end_ms: 1500,
        },
    ];
    assert!(validate_media_edits(&past_duration, Some(5000), false).is_err());

    // Cut entire clip.
    let empty_cut = vec![MediaEdit::CutRange {
        start_ms: 0,
        end_ms: 2000,
    }];
    assert!(validate_media_edits(&empty_cut, Some(2000), false).is_err());

    // Crop on audio is rejected.
    let crop_audio = vec![MediaEdit::Crop {
        rect: CropRect::FULL,
    }];
    assert!(validate_media_edits(&crop_audio, Some(2000), false).is_err());

    // InsertSilence on video is rejected.
    let silence_video = vec![MediaEdit::InsertSilence {
        at_ms: 0,
        duration_ms: 500,
    }];
    assert!(validate_media_edits(&silence_video, Some(2000), true).is_err());

    // Silence exceeding MAX_SILENCE_MS.
    let long_silence = vec![MediaEdit::InsertSilence {
        at_ms: 0,
        duration_ms: MAX_SILENCE_MS + 1,
    }];
    assert!(validate_media_edits(&long_silence, Some(1000), false).is_err());

    // NaN gain and out-of-range gain.
    let nan_gain = vec![MediaEdit::Volume {
        start_ms: None,
        end_ms: None,
        gain: f32::NAN,
    }];
    assert!(validate_media_edits(&nan_gain, Some(1000), false).is_err());
    assert!(validate_media_edits(&nan_gain, None, false).is_err());

    let high_gain = vec![MediaEdit::Volume {
        start_ms: None,
        end_ms: None,
        gain: MAX_GAIN + 0.1,
    }];
    assert!(validate_media_edits(&high_gain, Some(1000), false).is_err());

    // Mismatched Volume range (one Some, one None).
    let half_volume_range = vec![MediaEdit::Volume {
        start_ms: Some(0),
        end_ms: None,
        gain: 1.0,
    }];
    assert!(validate_media_edits(&half_volume_range, Some(1000), false).is_err());

    // Duration > MAX_MEDIA_EDIT_DURATION_MS.
    assert!(
        validate_media_edits(
            &[MediaEdit::Volume {
                start_ms: None,
                end_ms: None,
                gain: 0.5,
            }],
            Some(MAX_MEDIA_EDIT_DURATION_MS + 1),
            false,
        )
        .is_err()
    );

    // Invalid crop bounds.
    let bad_crop = vec![MediaEdit::Crop {
        rect: CropRect {
            x: 0.6,
            y: 0.0,
            w: 0.5,
            h: 0.5,
        },
    }];
    assert!(validate_media_edits(&bad_crop, Some(1000), true).is_err());
}
