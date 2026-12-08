use crate::audio::{Pcm, decode_pcm};
use crate::edit::{AudioEditOp, apply_audio_edits, edit_audio_bytes, encode_pcm_wav};

fn mono_ramp_pcm(sample_rate: u32, duration_ms: u64, value: f32) -> Pcm {
    let frames = (u64::from(sample_rate) * duration_ms / 1000) as usize;
    Pcm {
        sample_rate,
        channels: 1,
        samples: vec![value; frames],
    }
}

#[test]
fn m85_s1_audio_keep_and_cut_range() {
    // 1000 Hz sample rate -> 1 frame per ms.
    let mut samples = Vec::with_capacity(1000);
    for i in 0..1000 {
        samples.push(i as f32 / 1000.0);
    }
    let pcm = Pcm {
        sample_rate: 1000,
        channels: 1,
        samples,
    };

    // Keep 100..900 (800 frames: 0.1..0.9), then cut 200..400 (removes 0.3..0.5 -> 600 frames).
    let edited = apply_audio_edits(
        &pcm,
        &[
            AudioEditOp::KeepRange {
                start_ms: 100,
                end_ms: 900,
            },
            AudioEditOp::CutRange {
                start_ms: 200,
                end_ms: 400,
            },
        ],
    )
    .expect("keep + cut");

    assert_eq!(edited.samples.len(), 600);
    assert!((edited.samples[0] - 0.1).abs() < 1e-6);
    assert!((edited.samples[199] - 0.299).abs() < 1e-6);
    assert!((edited.samples[200] - 0.5).abs() < 1e-6);
    assert!((edited.samples[599] - 0.899).abs() < 1e-6);
}

#[test]
fn m85_s1_audio_insert_silence() {
    let pcm = Pcm {
        sample_rate: 1000,
        channels: 2,
        samples: vec![0.5; 400], // 200 ms stereo
    };

    let edited = apply_audio_edits(
        &pcm,
        &[AudioEditOp::InsertSilence {
            at_ms: 100,
            duration_ms: 50,
        }],
    )
    .expect("insert silence");

    assert_eq!(edited.samples.len(), 500);
    assert!(
        edited.samples[..200]
            .iter()
            .all(|&s| (s - 0.5).abs() < 1e-6)
    );
    assert!(edited.samples[200..300].iter().all(|&s| s == 0.0));
    assert!(
        edited.samples[300..]
            .iter()
            .all(|&s| (s - 0.5).abs() < 1e-6)
    );
}

#[test]
fn m85_s1_audio_fade_in_out_and_volume() {
    let pcm = mono_ramp_pcm(1000, 1000, 0.5);
    let edited = apply_audio_edits(
        &pcm,
        &[
            AudioEditOp::FadeIn {
                start_ms: 0,
                end_ms: 200,
            },
            AudioEditOp::FadeOut {
                start_ms: 800,
                end_ms: 1000,
            },
            AudioEditOp::Volume {
                start_ms: Some(400),
                end_ms: Some(600),
                gain: 3.0,
            },
        ],
    )
    .expect("fade + volume");

    assert_eq!(edited.samples.len(), 1000);
    // FadeIn starts at 0 and reaches 0.5 at frame 199.
    assert!(edited.samples[0].abs() < 1e-6);
    assert!((edited.samples[199] - 0.5).abs() < 1e-3);
    // Untouched region stays 0.5.
    assert!((edited.samples[300] - 0.5).abs() < 1e-6);
    // Volume 3.0 * 0.5 = 1.5, clamped to 1.0.
    assert!((edited.samples[500] - 1.0).abs() < 1e-6);
    // FadeOut starts at 0.5 and ends at 0.0.
    assert!((edited.samples[800] - 0.5).abs() < 1e-3);
    assert!(edited.samples[999].abs() < 1e-6);
}

#[test]
fn m85_s1_audio_hostile_ranges_and_bad_bytes_error() {
    let pcm = mono_ramp_pcm(1000, 500, 0.25);

    // Empty ops.
    assert!(apply_audio_edits(&pcm, &[]).is_err());
    // Range past end.
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::KeepRange {
                start_ms: 0,
                end_ms: 600,
            }]
        )
        .is_err()
    );
    // Cut entire clip.
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::CutRange {
                start_ms: 0,
                end_ms: 500,
            }]
        )
        .is_err()
    );
    // NaN gain.
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::Volume {
                start_ms: None,
                end_ms: None,
                gain: f32::NAN,
            }]
        )
        .is_err()
    );
    // Too many ops.
    let many = vec![
        AudioEditOp::Volume {
            start_ms: None,
            end_ms: None,
            gain: 1.0,
        };
        65
    ];
    assert!(apply_audio_edits(&pcm, &many).is_err());

    // Corrupt bytes fail cleanly.
    assert!(
        edit_audio_bytes(
            b"not valid audio",
            Some("wav"),
            &[AudioEditOp::Volume {
                start_ms: None,
                end_ms: None,
                gain: 0.5,
            }]
        )
        .is_err()
    );

    // Hostile InsertSilence: overflow timestamp, zero duration, > 5 min duration.
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::InsertSilence {
                at_ms: u64::MAX,
                duration_ms: 100,
            }]
        )
        .is_err()
    );
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::InsertSilence {
                at_ms: 0,
                duration_ms: 0,
            }]
        )
        .is_err()
    );
    assert!(
        apply_audio_edits(
            &pcm,
            &[AudioEditOp::InsertSilence {
                at_ms: 0,
                duration_ms: 5 * 60 * 1000 + 1,
            }]
        )
        .is_err()
    );

    // Repeated InsertSilence pushing past MAX_DECODE_SECS (60 min) fails cleanly.
    let low_rate = mono_ramp_pcm(100, 1000, 0.25);
    let thirteen_silences = vec![
        AudioEditOp::InsertSilence {
            at_ms: 0,
            duration_ms: 5 * 60 * 1000,
        };
        13
    ];
    assert!(apply_audio_edits(&low_rate, &thirteen_silences).is_err());

    // 32-bit wasm buffer-capacity guard: 5 min of 384 kHz 8-ch f32 exceeds i32::MAX bytes.
    let wasm_max_bytes = i32::MAX as usize;
    assert!(
        crate::edit::check_sample_buffer_bytes(384_000 * 300, 8, wasm_max_bytes).is_err(),
        "5 min @ 384 kHz 8-ch f32 must exceed 32-bit isize::MAX"
    );
    assert!(crate::edit::check_sample_buffer_bytes(usize::MAX, 2, wasm_max_bytes).is_err());
    assert!(crate::edit::check_sample_buffer_bytes(48_000 * 60, 2, wasm_max_bytes).is_ok());
}

#[test]
fn m85_s1_edit_audio_bytes_roundtrip_m4a() {
    let rate = 44_100_u32;
    let frames = rate as usize * 2; // 2 seconds
    let samples: Vec<f32> = (0..frames)
        .map(|i| 0.4 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin())
        .collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: rate,
        channels: 1,
        samples,
    })
    .expect("encode wav");

    let encoded = edit_audio_bytes(
        &wav,
        Some("wav"),
        &[
            AudioEditOp::KeepRange {
                start_ms: 250,
                end_ms: 1250,
            },
            AudioEditOp::FadeIn {
                start_ms: 0,
                end_ms: 100,
            },
            AudioEditOp::FadeOut {
                start_ms: 900,
                end_ms: 1000,
            },
        ],
    )
    .expect("edit_audio_bytes");

    assert_eq!(encoded.ext, "m4a");
    let decoded = decode_pcm(&encoded.bytes, Some("m4a")).expect("decode m4a");
    assert_eq!(decoded.sample_rate, 44_100);
    assert_eq!(decoded.channels, 1);
    let out_frames = decoded.samples.len() / usize::from(decoded.channels);
    let out_ms = (out_frames as u64 * 1000) / u64::from(decoded.sample_rate);
    assert!(
        (900..=1150).contains(&out_ms),
        "expected ~1000 ms, got {out_ms} ms"
    );
}
