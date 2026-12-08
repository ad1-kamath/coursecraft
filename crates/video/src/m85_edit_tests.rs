use std::cell::Cell;
use std::path::Path;

use crate::VideoFile;
use crate::edit::{VideoCrop, VideoEditOp, apply_video_edits};
use crate::mp4::{AudioSettings, Mp4Settings, Mp4Writer};

fn build_synthetic_mp4(
    path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    secs: u32,
) -> Result<(), crate::VideoError> {
    let settings = Mp4Settings {
        width,
        height,
        fps,
        audio: Some(AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        }),
        video_bitrate_bps: 1_500_000,
    };
    let mut writer = Mp4Writer::create(path, settings)?;
    let total_frames = fps * secs;
    let samples_per_frame = 48_000 / fps as usize;
    for i in 0..total_frames {
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        let audio: Vec<i16> = (0..samples_per_frame)
            .map(|k| {
                let idx = i as usize * samples_per_frame + k;
                let t = idx as f64 / 48_000.0;
                ((std::f64::consts::TAU * 1000.0 * t).sin() * 12_000.0) as i16
            })
            .collect();
        writer.write_audio(&audio, pts_ms)?;

        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let r = if x < width / 2 { 220 } else { 30 };
                let g = if y < height / 2 { 200 } else { 40 };
                let b = ((i * 5) % 255) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        writer.write_frame(&rgba, pts_ms)?;
    }
    writer.finish()
}

#[test]
fn m85_s1_video_edit_keep_cut_crop_audio() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("input.mp4");
    build_synthetic_mp4(&input, 160, 120, 25, 2).expect("build synthetic mp4");

    let last_progress = Cell::new(0.0_f32);
    let ops = vec![
        VideoEditOp::KeepRange {
            start_ms: 200,
            end_ms: 1600,
        },
        VideoEditOp::CutRange {
            start_ms: 400,
            end_ms: 800,
        },
        VideoEditOp::Crop(VideoCrop {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 0.5,
        }),
        VideoEditOp::Volume {
            start_ms: None,
            end_ms: None,
            gain: 0.75,
        },
        VideoEditOp::FadeIn {
            start_ms: 0,
            end_ms: 200,
        },
        VideoEditOp::FadeOut {
            start_ms: 800,
            end_ms: 1000,
        },
    ];

    let bytes = apply_video_edits(&input, &ops, &|p| last_progress.set(p), &|| false)
        .expect("apply_video_edits");
    assert_eq!(last_progress.get(), 1.0);

    let output = dir.path().join("edited.mp4");
    std::fs::write(&output, &bytes).expect("write edited mp4");

    let file = VideoFile::open(&output).expect("reopen edited mp4");
    assert_eq!(file.width(), 80);
    assert_eq!(file.height(), 60);
    assert!(file.has_audio());
    assert!(
        (800..=1200).contains(&file.duration_ms()),
        "expected ~1000 ms duration, got {} ms",
        file.duration_ms()
    );

    let pcm = VideoFile::decode_audio(&output)
        .expect("decode edited audio")
        .expect("audio present");
    assert!(!pcm.samples.is_empty());
}

#[test]
fn m85_s1_video_edit_hostile_and_corrupt_input_errors() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corrupt = dir.path().join("corrupt.mp4");
    std::fs::write(&corrupt, b"not an mp4 file").expect("write corrupt");

    assert!(
        apply_video_edits(
            &corrupt,
            &[VideoEditOp::KeepRange {
                start_ms: 0,
                end_ms: 500,
            }],
            &|_| {},
            &|| false,
        )
        .is_err()
    );

    let input = dir.path().join("valid.mp4");
    build_synthetic_mp4(&input, 64, 64, 20, 1).expect("build synthetic mp4");

    // Empty ops.
    assert!(apply_video_edits(&input, &[], &|_| {}, &|| false).is_err());

    // Range past duration.
    assert!(
        apply_video_edits(
            &input,
            &[VideoEditOp::KeepRange {
                start_ms: 0,
                end_ms: 5000,
            }],
            &|_| {},
            &|| false,
        )
        .is_err()
    );

    // Cut entire clip.
    assert!(
        apply_video_edits(
            &input,
            &[VideoEditOp::CutRange {
                start_ms: 0,
                end_ms: 1000,
            }],
            &|_| {},
            &|| false,
        )
        .is_err()
    );

    // Invalid crop.
    assert!(
        apply_video_edits(
            &input,
            &[VideoEditOp::Crop(VideoCrop {
                x: 0.7,
                y: 0.0,
                w: 0.5,
                h: 0.5,
            })],
            &|_| {},
            &|| false,
        )
        .is_err()
    );

    // NaN gain.
    assert!(
        apply_video_edits(
            &input,
            &[VideoEditOp::Volume {
                start_ms: None,
                end_ms: None,
                gain: f32::NAN,
            }],
            &|_| {},
            &|| false,
        )
        .is_err()
    );
}

#[test]
fn m85_s1_video_edit_cancel_returns_cancelled() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("input.mp4");
    build_synthetic_mp4(&input, 64, 64, 20, 2).expect("build synthetic mp4");

    let calls = Cell::new(0_u32);
    let err = apply_video_edits(
        &input,
        &[VideoEditOp::KeepRange {
            start_ms: 0,
            end_ms: 1500,
        }],
        &|_| {},
        &|| {
            let n = calls.get() + 1;
            calls.set(n);
            n >= 4
        },
    )
    .expect_err("cancel should abort");

    assert!(err.is_cancelled(), "expected cancelled error, got {err}");
}

fn peak_abs_in_ms(pcm: &crate::Pcm, start_ms: u64, end_ms: u64) -> i32 {
    let ch = usize::from(pcm.channels.max(1));
    let total_frames = pcm.samples.len() / ch;
    let start = ((u128::from(start_ms) * u128::from(pcm.sample_rate)) / 1000) as usize;
    let end = ((u128::from(end_ms) * u128::from(pcm.sample_rate)) / 1000) as usize;
    let start = start.min(total_frames);
    let end = end.min(total_frames);
    pcm.samples[start * ch..end * ch]
        .iter()
        .map(|&s| i32::from(s).abs())
        .max()
        .unwrap_or(0)
}

#[test]
fn m85_s1_video_edit_audio_ops_sequential_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("input.mp4");
    build_synthetic_mp4(&input, 64, 64, 25, 2).expect("build synthetic mp4");

    // 1. Mute 0..500 ms, then keep 500..1500 ms: kept audio must NOT be muted.
    let muted_prefix_kept_mid = apply_video_edits(
        &input,
        &[
            VideoEditOp::Volume {
                start_ms: Some(0),
                end_ms: Some(500),
                gain: 0.0,
            },
            VideoEditOp::KeepRange {
                start_ms: 500,
                end_ms: 1500,
            },
        ],
        &|_| {},
        &|| false,
    )
    .expect("mute prefix then keep middle");
    let out1 = dir.path().join("out1.mp4");
    std::fs::write(&out1, &muted_prefix_kept_mid).expect("write out1");
    let pcm1 = VideoFile::decode_audio(&out1)
        .expect("decode out1")
        .expect("out1 audio");
    let first_half_peak = peak_abs_in_ms(&pcm1, 100, 400);
    assert!(
        first_half_peak > 3000,
        "kept audio after earlier muted prefix should not be muted (peak={first_half_peak})"
    );

    // 2. Fade out 1500..2000 ms, then cut 0..500 ms: fade-out shifts to 1000..1500 ms.
    let faded_tail_cut_head = apply_video_edits(
        &input,
        &[
            VideoEditOp::FadeOut {
                start_ms: 1500,
                end_ms: 2000,
            },
            VideoEditOp::CutRange {
                start_ms: 0,
                end_ms: 500,
            },
        ],
        &|_| {},
        &|| false,
    )
    .expect("fade out then cut head");
    let out2 = dir.path().join("out2.mp4");
    std::fs::write(&out2, &faded_tail_cut_head).expect("write out2");
    let pcm2 = VideoFile::decode_audio(&out2)
        .expect("decode out2")
        .expect("out2 audio");
    let mid_peak = peak_abs_in_ms(&pcm2, 500, 800);
    let tail_peak = peak_abs_in_ms(&pcm2, 1350, 1480);
    assert!(
        mid_peak > 3000 && tail_peak * 2 < mid_peak,
        "fade-out before cut should attenuate tail (mid_peak={mid_peak}, tail_peak={tail_peak})"
    );
}
