use super::*;

#[test]
fn target_size_keeps_aspect_and_evens() {
    assert_eq!(target_size(320, 240, Some(120)), Ok((160, 120)));
    assert_eq!(target_size(320, 240, None), Ok((320, 240)));
    assert_eq!(
        target_size(320, 240, Some(1080)),
        Ok((320, 240)),
        "never upscaled"
    );
    assert_eq!(target_size(1920, 1080, Some(720)), Ok((1280, 720)));
    assert_eq!(target_size(321, 241, None), Ok((320, 240)));
    assert_eq!(target_size(8000, 4000, None), Ok((4096, 2048)));
    assert!(target_size(0, 10, None).is_err());
    assert!(target_size(8, 8, None).is_err());
}

#[test]
fn bitrates_follow_quality_and_codec() {
    let h = video_kbps(VideoTarget::H264Mp4, TranscodeQuality::High, 1920, 1080);
    let m = video_kbps(VideoTarget::H264Mp4, TranscodeQuality::Medium, 1280, 720);
    let l = video_kbps(VideoTarget::H264Mp4, TranscodeQuality::Low, 960, 540);
    assert_eq!((h, m, l), (5000, 2000, 900));
    let v = video_kbps(VideoTarget::Vp9Webm, TranscodeQuality::Medium, 1280, 720);
    assert_eq!(v, 1400);
}

#[test]
fn planar_chunk_downmixes_and_resamples() {
    let pcm = Pcm {
        sample_rate: 24_000,
        channels: 2,
        samples: vec![16384, 0, 16384, 0, 16384, 0, 16384, 0],
    };
    let out = planar_chunk(&pcm, 1, 48_000, 0, 8);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].len(), 8);
    assert!(out[0].iter().all(|s| (s - 0.25).abs() < 1e-3));
}

// ---- end to end, on fixtures written with `Mp4Writer` ----

use crate::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
use std::cell::Cell;
use std::path::PathBuf;
use std::time::Instant;

const FPS: u32 = 25;
const FRAMES: u32 = 64;

/// A moving pattern (`noise`: a fresh random picture every frame).
fn picture(width: u32, height: u32, i: u32, noise: bool, seed: &mut u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let px = if noise {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let r = seed.to_le_bytes();
                [r[1], r[2], r[3], 255]
            } else {
                let xs = x + i * 4;
                [
                    (xs % 256) as u8,
                    (y * 255 / height) as u8,
                    ((xs ^ y) & 255) as u8,
                    255,
                ]
            };
            rgba.extend_from_slice(&px);
        }
    }
    rgba
}

/// A 2.56 s 320x240 clip at 25 fps, with a 440 Hz stereo tone when `audio`.
fn fixture(dir: &Path, name: &str, audio: bool, noise: bool) -> PathBuf {
    let path = dir.join(name);
    let (width, height) = (320, 240);
    let settings = Mp4Settings {
        width,
        height,
        fps: FPS,
        audio: audio.then_some(AudioSettings {
            sample_rate: 48_000,
            channels: 2,
        }),
        video_bitrate_bps: 2_000_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create fixture");
    let mut seed = 7u32;
    for i in 0..FRAMES {
        let pts_ms = u64::from(i) * 1000 / u64::from(FPS);
        if audio {
            // 40 ms of tone per frame.
            let samples: Vec<i16> = (0..1920)
                .flat_map(|k| {
                    let t = f64::from(i * 1920 + k) / 48_000.0;
                    let s = ((std::f64::consts::TAU * 440.0 * t).sin() * 8000.0) as i16;
                    [s, s]
                })
                .collect();
            writer.write_audio(&samples, pts_ms).expect("audio");
        }
        let rgba = picture(width, height, i, noise, &mut seed);
        writer.write_frame(&rgba, pts_ms).expect("frame");
    }
    writer.finish().expect("finish fixture");
    path
}

fn options(
    target: VideoTarget,
    quality: TranscodeQuality,
    max_height: Option<u32>,
) -> TranscodeOptions {
    TranscodeOptions {
        target,
        quality,
        max_height,
        audio_bitrate_bps: 64_000,
        audio_mono: false,
        kept_parts: Vec::new(),
    }
}

fn run(input: &Path, opts: &TranscodeOptions) -> Option<Transcoded> {
    let started = Instant::now();
    let out = transcode(input, opts, &|_| {}, &|| false).expect("transcode");
    eprintln!("{:?} took {:?}", opts.target, started.elapsed());
    out
}

fn save(dir: &Path, out: &Transcoded) -> PathBuf {
    let path = dir.join(format!("out.{}", out.ext));
    std::fs::write(&path, &out.bytes).expect("write output");
    path
}

/// Decode every frame; returns (frames, width, height).
fn play(path: &Path) -> (usize, u32, u32) {
    let mut file = VideoFile::open(path).expect("output opens");
    file.set_max_width(MAX_DIMENSION);
    let (w, h) = (file.width(), file.height());
    let mut frames = 0;
    while let Some(frame) = file.next_frame().expect("output decodes") {
        assert_eq!((frame.width, frame.height), (w, h));
        frames += 1;
    }
    (frames, w, h)
}

#[test]
fn h264_downscales_to_max_height() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", false, false);
    let opts = options(VideoTarget::H264Mp4, TranscodeQuality::Medium, Some(120));
    let out = run(&input, &opts).expect("smaller");
    assert_eq!(out.ext, "mp4");
    let path = save(dir.path(), &out);
    let (frames, w, h) = play(&path);
    assert_eq!((w, h), (160, 120), "aspect kept");
    assert_eq!(frames, FRAMES as usize);
    let file = VideoFile::open(&path).expect("opens");
    assert!(
        file.duration_ms().abs_diff(2560) <= 80,
        "{}",
        file.duration_ms()
    );
}

#[test]
fn vp9_webm_plays_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", false, false);
    let opts = options(VideoTarget::Vp9Webm, TranscodeQuality::Low, Some(120));
    let out = run(&input, &opts).expect("smaller");
    assert_eq!(out.ext, "webm");
    assert!(out.bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]), "EBML");
    let (frames, w, h) = play(&save(dir.path(), &out));
    assert_eq!((w, h, frames), (160, 120, FRAMES as usize));
}

#[test]
fn av1_mp4_plays_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", false, false);
    let opts = options(VideoTarget::Av1Mp4, TranscodeQuality::Low, Some(120));
    let out = run(&input, &opts).expect("smaller");
    assert_eq!(out.ext, "mp4");
    let (frames, w, h) = play(&save(dir.path(), &out));
    assert_eq!((w, h, frames), (160, 120, FRAMES as usize));
}

#[test]
fn keeps_original_when_not_smaller() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", false, true);
    // Noise at Low and 120 lines: a small file …
    let low = run(
        &input,
        &options(VideoTarget::H264Mp4, TranscodeQuality::Low, Some(120)),
    )
    .expect("smaller");
    let small = save(dir.path(), &low);
    // … that High at the same size can only make bigger.
    let again = run(
        &small,
        &options(VideoTarget::H264Mp4, TranscodeQuality::High, None),
    );
    assert!(again.is_none(), "kept the original");
}

#[test]
fn audio_track_survives() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", true, false);
    let source = VideoFile::decode_audio(&input)
        .expect("decodes")
        .expect("audio");
    let source_ms = source.samples.len() as u64 * 1000
        / u64::from(source.channels)
        / u64::from(source.sample_rate);
    for (target, mono) in [(VideoTarget::H264Mp4, false), (VideoTarget::Vp9Webm, true)] {
        let mut opts = options(target, TranscodeQuality::Low, Some(120));
        opts.audio_mono = mono;
        let out = run(&input, &opts).expect("smaller");
        let path = save(dir.path(), &out);
        assert!(VideoFile::open(&path).expect("opens").has_audio());
        let pcm = VideoFile::decode_audio(&path)
            .expect("decodes")
            .expect("audio");
        assert_eq!(pcm.channels, if mono { 1 } else { 2 }, "{target:?}");
        let ms =
            pcm.samples.len() as u64 * 1000 / u64::from(pcm.channels) / u64::from(pcm.sample_rate);
        assert!(
            ms.abs_diff(source_ms) <= 60,
            "{target:?}: {ms} ms vs {source_ms} ms"
        );
        let loud = pcm
            .samples
            .iter()
            .filter(|s| s.unsigned_abs() > 2000)
            .count();
        assert!(
            loud > pcm.samples.len() / 4,
            "{target:?}: the tone survives"
        );
    }
}

#[test]
fn cancel_stops_early() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "in.mp4", false, false);
    let polls = Cell::new(0u32);
    let last = Cell::new(0.0f32);
    let opts = options(VideoTarget::H264Mp4, TranscodeQuality::Low, Some(120));
    let result = transcode(&input, &opts, &|p| last.set(p), &|| {
        polls.set(polls.get() + 1);
        polls.get() > 5
    });
    let e = result.expect_err("cancelled");
    assert!(e.is_cancelled(), "{e}");
    assert_eq!(polls.get(), 6, "stopped at the first poll that asked");
    assert!(last.get() < 0.5, "progress {}", last.get());
}

// ---- cuts (M109 s5): a different colour and tone per second ----

/// Six palette colours, one per second.
const SEC_COLOURS: [(u8, u8, u8); 6] = [
    (220, 20, 20),
    (20, 200, 20),
    (20, 20, 220),
    (220, 200, 20),
    (20, 200, 200),
    (200, 20, 200),
];
const SEC_TONES: [f64; 6] = [300.0, 500.0, 700.0, 900.0, 1100.0, 1300.0];

fn solid(width: u32, height: u32, rgb: (u8, u8, u8)) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        rgba.extend_from_slice(&[rgb.0, rgb.1, rgb.2, 255]);
    }
    rgba
}

/// Write a clip of `units` seconds-long segments at `fps`: segment `i`
/// is `SEC_COLOURS[i]` (when matched) or a shade derived from `i`, with
/// tone `SEC_TONES[i]` (300 + 200i Hz) when `audio`.
#[allow(clippy::too_many_arguments)]
fn segment_fixture(
    dir: &Path,
    name: &str,
    width: u32,
    height: u32,
    fps: u32,
    units: usize,
    audio: bool,
    bitrate: u32,
) -> PathBuf {
    let path = dir.join(name);
    let settings = Mp4Settings {
        width,
        height,
        fps,
        audio: audio.then_some(AudioSettings {
            sample_rate: 48_000,
            channels: 2,
        }),
        video_bitrate_bps: bitrate,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create fixture");
    let frames = fps as usize * units;
    let per_frame = 48_000 / fps as usize;
    for i in 0..frames {
        let pts_ms = i as u64 * 1000 / u64::from(fps);
        let seg = i / fps as usize;
        if audio {
            let freq = SEC_TONES[seg.min(5)];
            let samples: Vec<i16> = (0..per_frame)
                .flat_map(|k| {
                    let t = (i * per_frame + k) as f64 / 48_000.0;
                    let s = ((std::f64::consts::TAU * freq * t).sin() * 8000.0) as i16;
                    [s, s]
                })
                .collect();
            writer.write_audio(&samples, pts_ms).expect("audio");
        }
        let colour = SEC_COLOURS.get(seg).copied().unwrap_or_else(|| {
            (
                (seg as u8).wrapping_mul(37).wrapping_add(40),
                (seg as u8).wrapping_mul(91).wrapping_add(80),
                (seg as u8).wrapping_mul(53).wrapping_add(120),
            )
        });
        writer
            .write_frame(&solid(width, height, colour), pts_ms)
            .expect("frame");
    }
    writer.finish().expect("finish fixture");
    path
}

/// Decode every frame as (pts_ms, nearest palette second -1 if none).
fn decoded_seconds(path: &Path) -> Vec<(u64, i64)> {
    let mut file = VideoFile::open(path).expect("output opens");
    file.set_max_width(MAX_DIMENSION);
    let mut out = Vec::new();
    while let Some(frame) = file.next_frame().expect("output decodes") {
        let mut sums = [0f64; 3];
        let mut count = 0f64;
        for px in frame.rgba.as_chunks::<4>().0 {
            sums[0] += f64::from(px[0]);
            sums[1] += f64::from(px[1]);
            sums[2] += f64::from(px[2]);
            count += 1.0;
        }
        let avg = (sums[0] / count, sums[1] / count, sums[2] / count);
        let mut best: i64 = -1;
        let mut best_dist = f64::INFINITY;
        for (i, c) in SEC_COLOURS.iter().enumerate() {
            let d = (avg.0 - f64::from(c.0)).powi(2)
                + (avg.1 - f64::from(c.1)).powi(2)
                + (avg.2 - f64::from(c.2)).powi(2);
            if d < best_dist {
                best_dist = d;
                best = i as i64;
            }
        }
        if best_dist.sqrt() > 90.0 {
            best = -1;
        }
        out.push((frame.pts_ms, best));
    }
    out
}

fn seconds_present(frames: &[(u64, i64)]) -> Vec<i64> {
    let mut seen: Vec<i64> = Vec::new();
    for &(_, sec) in frames {
        if sec >= 0 && !seen.contains(&sec) {
            seen.push(sec);
        }
    }
    seen
}

/// The dominant tone (Hz) near `centre_ms`, by positive zero crossings.
fn clip_tone(samples: &[i16], pcm: &Pcm, centre_ms: u64) -> f64 {
    let rate = u64::from(pcm.sample_rate.max(1));
    let channels = usize::from(pcm.channels.max(1));
    let from = ((centre_ms.saturating_sub(200) * rate / 1000) as usize) * channels;
    let to = (((centre_ms + 200) * rate / 1000) as usize * channels).min(samples.len());
    let window = &samples[from.min(samples.len())..to];
    let mono: Vec<i16> = window
        .chunks_exact(channels)
        .map(|f| f.iter().map(|s| i32::from(*s)).sum::<i32>() / channels as i32)
        .map(|s| s as i16)
        .collect();
    let crossings = mono.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f64;
    crossings / (mono.len() as f64 / rate as f64)
}

fn cut_options(target: VideoTarget, kept: Vec<(u64, Option<u64>)>) -> TranscodeOptions {
    let mut opts = options(target, TranscodeQuality::Low, Some(96));
    opts.kept_parts = kept;
    opts
}

fn run_cut(input: &Path, opts: &TranscodeOptions) -> Transcoded {
    transcode(input, opts, &|_| {}, &|| false)
        .expect("transcode with cuts")
        .expect("a result even when not smaller")
}

#[test]
fn m109_s5_h264_mp4_one_cut_joins_colour_and_tone_without_the_removed_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = segment_fixture(dir.path(), "in.mp4", 128, 96, 10, 6, true, 2_000_000);
    let out = run_cut(
        &input,
        &cut_options(VideoTarget::H264Mp4, vec![(0, Some(2000)), (3000, None)]),
    );
    let path = save(dir.path(), &out);
    let frames = decoded_seconds(&path);
    assert_eq!(seconds_present(&frames), vec![0, 1, 3, 4, 5], "{frames:?}");
    assert!(
        frames.iter().all(|&(_, s)| s != 2),
        "removed second remains"
    );
    let file = VideoFile::open(&path).expect("opens");
    assert!(
        file.duration_ms().abs_diff(5000) <= 150,
        "{}",
        file.duration_ms()
    );
    let pcm = VideoFile::decode_audio(&path)
        .expect("decodes")
        .expect("audio");
    for (centre, want) in [(500, 0), (1500, 1), (2500, 3), (3500, 4), (4500, 5)] {
        let got = clip_tone(&pcm.samples, &pcm, centre);
        assert!(
            (got - SEC_TONES[want]).abs() < 80.0,
            "at {centre} ms: {got} Hz, want {}",
            SEC_TONES[want]
        );
    }
}

#[test]
fn m109_s5_vp9_webm_one_cut_joins_without_the_removed_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = segment_fixture(dir.path(), "in.mp4", 128, 96, 10, 6, true, 2_000_000);
    let out = run_cut(
        &input,
        &cut_options(VideoTarget::Vp9Webm, vec![(0, Some(2000)), (3000, None)]),
    );
    assert_eq!(out.ext, "webm");
    let frames = decoded_seconds(&save(dir.path(), &out));
    assert_eq!(seconds_present(&frames), vec![0, 1, 3, 4, 5], "{frames:?}");
    let file = VideoFile::open(&save(dir.path(), &out)).expect("opens");
    assert!(
        file.duration_ms().abs_diff(5000) <= 200,
        "{}",
        file.duration_ms()
    );
}

#[test]
fn m109_s5_av1_mp4_one_cut_joins_without_the_removed_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = segment_fixture(dir.path(), "in.mp4", 128, 96, 10, 6, false, 2_000_000);
    let out = run_cut(
        &input,
        &cut_options(VideoTarget::Av1Mp4, vec![(0, Some(2000)), (3000, None)]),
    );
    let path = save(dir.path(), &out);
    assert!(
        !VideoFile::open(&path).expect("opens").has_audio(),
        "no audio track in, none out"
    );
    let frames = decoded_seconds(&path);
    assert_eq!(seconds_present(&frames), vec![0, 1, 3, 4, 5], "{frames:?}");
}

#[test]
fn m109_s5_cuts_at_start_and_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = segment_fixture(dir.path(), "in.mp4", 128, 96, 10, 6, false, 2_000_000);
    // Cut at the start: the first kept frame is at clip time 0.
    let out = run_cut(
        &input,
        &cut_options(VideoTarget::H264Mp4, vec![(1000, None)]),
    );
    let frames = decoded_seconds(&save(dir.path(), &out));
    assert_eq!(frames.first().map(|f| f.0), Some(0), "{frames:?}");
    assert_eq!(seconds_present(&frames), vec![1, 2, 3, 4, 5], "{frames:?}");
    // Cut at the end.
    let out = run_cut(
        &input,
        &cut_options(VideoTarget::H264Mp4, vec![(0, Some(5000))]),
    );
    let path = save(dir.path(), &out);
    let frames = decoded_seconds(&path);
    assert_eq!(seconds_present(&frames), vec![0, 1, 2, 3, 4], "{frames:?}");
    let file = VideoFile::open(&path).expect("opens");
    assert!(
        file.duration_ms().abs_diff(5000) <= 150,
        "{}",
        file.duration_ms()
    );
}

#[test]
fn m109_s5_twenty_cuts_join_without_gaps_or_removed_pieces() {
    let dir = tempfile::tempdir().expect("tempdir");
    // 4.1 s in 100 ms units at 20 fps (2 frames per unit), 20 cuts
    // removing every odd unit. Colours derive from the unit index.
    let (width, height, fps) = (128, 96, 20u32);
    let path = dir.path().join("in.mp4");
    let settings = Mp4Settings {
        width,
        height,
        fps,
        audio: None,
        video_bitrate_bps: 2_000_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create");
    for i in 0..(fps * 41) {
        let unit = (i / 2) as usize;
        let colour = (
            (unit as u8).wrapping_mul(37).wrapping_add(40),
            (unit as u8).wrapping_mul(91).wrapping_add(80),
            (unit as u8).wrapping_mul(53).wrapping_add(120),
        );
        writer
            .write_frame(&solid(width, height, colour), u64::from(i) * 50)
            .expect("frame");
    }
    writer.finish().expect("finish");
    let kept: Vec<(u64, Option<u64>)> = (0..21).map(|i| (i * 200, Some(i * 200 + 100))).collect();
    let out = run_cut(&path, &cut_options(VideoTarget::H264Mp4, kept));
    let out_path = save(dir.path(), &out);
    let file = VideoFile::open(&out_path).expect("opens");
    assert!(
        file.duration_ms().abs_diff(2100) <= 150,
        "{}",
        file.duration_ms()
    );
    // Every decoded frame is close to a kept (even) unit colour and far
    // from every removed (odd) unit colour.
    let mut vfile = VideoFile::open(&out_path).expect("opens");
    vfile.set_max_width(MAX_DIMENSION);
    let mut frames = 0usize;
    while let Some(frame) = vfile.next_frame().expect("decodes") {
        frames += 1;
        let mut sums = [0f64; 3];
        let mut count = 0f64;
        for px in frame.rgba.as_chunks::<4>().0 {
            sums[0] += f64::from(px[0]);
            sums[1] += f64::from(px[1]);
            sums[2] += f64::from(px[2]);
            count += 1.0;
        }
        let avg = (sums[0] / count, sums[1] / count, sums[2] / count);
        let dist_to = |unit: usize| {
            let c = (
                f64::from((unit as u8).wrapping_mul(37).wrapping_add(40)),
                f64::from((unit as u8).wrapping_mul(91).wrapping_add(80)),
                f64::from((unit as u8).wrapping_mul(53).wrapping_add(120)),
            );
            ((avg.0 - c.0).powi(2) + (avg.1 - c.1).powi(2) + (avg.2 - c.2).powi(2)).sqrt()
        };
        let best_even = (0..21)
            .map(|i| dist_to(i * 2))
            .fold(f64::INFINITY, f64::min);
        let best_odd = (0..20)
            .map(|i| dist_to(i * 2 + 1))
            .fold(f64::INFINITY, f64::min);
        assert!(
            best_even < best_odd && best_even < 90.0,
            "frame {frames} at {} ms looks removed (even {best_even}, odd {best_odd})",
            frame.pts_ms
        );
    }
    assert!(frames >= 38, "{frames} frames for 2.1 s at 20 fps");
}

#[test]
fn m109_s5_variable_frame_rate_cut_keeps_show_times() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("vfr.mp4");
    let (width, height) = (128, 96);
    let settings = Mp4Settings {
        width,
        height,
        fps: 30,
        audio: None,
        video_bitrate_bps: 2_000_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create");
    // Irregular times: long holds and bursts, colour changes each second.
    let times: [u64; 10] = [0, 90, 250, 260, 700, 1000, 1050, 1900, 2000, 2900];
    for &pts in &times {
        let sec = (pts / 1000) as usize;
        writer
            .write_frame(&solid(width, height, SEC_COLOURS[sec]), pts)
            .expect("frame");
    }
    writer.finish().expect("finish");
    // Remove second 1 entirely.
    let out = run_cut(
        &path,
        &cut_options(VideoTarget::H264Mp4, vec![(0, Some(1000)), (2000, None)]),
    );
    let frames = decoded_seconds(&save(dir.path(), &out));
    assert_eq!(seconds_present(&frames), vec![0, 2], "{frames:?}");
    assert!(
        frames.windows(2).all(|w| w[1].0 > w[0].0),
        "times strictly increase: {frames:?}"
    );
    // Second 2 starts at clip time 1000 ms.
    let first_two = frames.iter().find(|f| f.1 == 2).expect("second 2");
    assert!(
        first_two.0.abs_diff(1000) <= 120,
        "second 2 at {} ms",
        first_two.0
    );
}

#[test]
fn m109_s5_hostile_kept_parts_never_panic_and_empty_keeps_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = segment_fixture(dir.path(), "in.mp4", 128, 96, 10, 6, false, 2_000_000);
    // Unsorted, overlapping, reversed and past the end: merges into
    // [0, 2500) and [3000, 4000).
    let out = run_cut(
        &input,
        &cut_options(
            VideoTarget::H264Mp4,
            vec![
                (3000, Some(4000)),
                (u64::MAX, Some(u64::MAX)),
                (0, Some(2500)),
                (1500, Some(2500)),
                (5000, Some(1000)),
                (4000, Some(u64::MAX)),
            ],
        ),
    );
    let frames = decoded_seconds(&save(dir.path(), &out));
    // The past-the-end part extends the second part to the file end.
    assert_eq!(
        seconds_present(&frames),
        vec![0, 1, 2, 3, 4, 5],
        "{frames:?}"
    );
    // Nothing kept is an error.
    let err = transcode(
        &input,
        &cut_options(VideoTarget::H264Mp4, vec![(0, Some(0)), (9000, Some(1000))]),
        &|_| {},
        &|| false,
    )
    .expect_err("nothing kept");
    assert!(!err.is_cancelled(), "{err}");
    // A whole-file kept range behaves like no cuts.
    let whole = transcode(
        &input,
        &cut_options(VideoTarget::H264Mp4, vec![(0, None)]),
        &|_| {},
        &|| false,
    )
    .expect("whole file");
    assert!(whole.is_some(), "smaller, so kept: {whole:?}");
}

#[test]
fn m109_s5_cut_result_is_returned_for_a_tiny_clip() {
    let dir = tempfile::tempdir().expect("tempdir");
    // A tiny, very-low-bitrate source re-encoded at High.
    let input = segment_fixture(dir.path(), "tiny.mp4", 64, 48, 10, 1, false, 5_000);
    let mut opts = options(VideoTarget::Vp9Webm, TranscodeQuality::High, None);
    opts.kept_parts = vec![(0, Some(500))];
    // The cut encode is returned (its size versus the source is
    // overruled for cuts; that rule is exercised with a fake encoder
    // that returns a larger file at the publish level).
    let out = run_cut(&input, &opts);
    assert!(!out.bytes.is_empty());
    assert!(
        !decoded_seconds(&save(dir.path(), &out)).is_empty(),
        "the cut clip still decodes"
    );
}

#[test]
fn m109_s5_cut_at_video_end_still_cuts_longer_audio_and_returns_larger_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Build an MP4 with a 2 s video track (10 fps, low bitrate so High
    // re-encoding is larger than input) and a 4 s audio track.
    let (width, height, fps) = (64u32, 48u32, 10u32);
    let pcm_4s = Pcm {
        sample_rate: 48_000,
        channels: 1,
        samples: (0..48_000 * 4)
            .map(|i| {
                let t = i as f64 / 48_000.0;
                ((std::f64::consts::TAU * 440.0 * t).sin() * 8000.0) as i16
            })
            .collect(),
    };
    let enc_opts = TranscodeOptions {
        target: VideoTarget::H264Mp4,
        quality: TranscodeQuality::Low,
        max_height: None,
        audio_bitrate_bps: 32_000,
        audio_mono: true,
        kept_parts: Vec::new(),
    };
    let audio = encode_audio(&pcm_4s, &enc_opts, &|| false).expect("encode 4s audio");
    let mut v_enc = VideoEncoder::new(VideoTarget::H264Mp4, width, height, f64::from(fps), 50)
        .expect("video encoder");
    let mut mux = Muxing::new(
        VideoTarget::H264Mp4,
        &v_enc,
        width,
        height,
        f64::from(fps),
        Some(audio),
        false,
        2000,
    )
    .expect("mux");
    let rgba = solid(width, height, SEC_COLOURS[0]);
    let (y, u, v) = rgba_to_i420(&rgba, width as usize, height as usize);
    for i in 0..(fps * 2) {
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        for pkt in v_enc.encode(&y, &u, &v, pts_ms, i == 0).expect("encode") {
            mux.video(pkt).expect("mux video");
        }
    }
    for pkt in v_enc.flush() {
        mux.video(pkt).expect("mux flush");
    }
    let input = dir.path().join("short_video_long_audio.mp4");
    std::fs::write(&input, mux.finish().expect("finish")).expect("write");
    assert_eq!(VideoFile::open(&input).expect("open").duration_ms(), 2000);
    let in_pcm = VideoFile::decode_audio(&input)
        .expect("decode")
        .expect("audio");
    let in_audio_ms = in_pcm.samples.len() as u64 * 1000
        / u64::from(in_pcm.channels)
        / u64::from(in_pcm.sample_rate);
    assert!(
        in_audio_ms.abs_diff(4000) <= 100,
        "input audio {in_audio_ms} ms"
    );

    // Cut [2000, 4000) -> kept [(0, Some(2000))] at High quality:
    // kept covers the entire video track (2000 ms), yet must still cut
    // the 4 s audio to ~2000 ms and return Ok(Some(_)) even when larger.
    let mut opts = options(VideoTarget::H264Mp4, TranscodeQuality::High, None);
    opts.audio_bitrate_bps = 192_000;
    opts.kept_parts = vec![(0, Some(2000))];
    let out = transcode(&input, &opts, &|_| {}, &|| false)
        .expect("transcode succeeds")
        .expect("cut render must always return Some even when larger");
    let out_path = save(dir.path(), &out);
    let out_pcm = VideoFile::decode_audio(&out_path)
        .expect("decode out")
        .expect("out audio");
    let out_audio_ms = out_pcm.samples.len() as u64 * 1000
        / u64::from(out_pcm.channels)
        / u64::from(out_pcm.sample_rate);
    assert!(
        out_audio_ms.abs_diff(2000) <= 100,
        "removed tail audio leaked: got {out_audio_ms} ms, expected ~2000 ms"
    );
}

#[test]
fn m109_s5_mp4_last_frame_duration_matches_cut_clip_length_for_low_fps_and_vfr() {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. 1 fps 4 s MP4 cut to [(0, Some(1500))]: duration must be 1500 ms.
    let low_fps = segment_fixture(dir.path(), "1fps.mp4", 64, 48, 1, 4, false, 500_000);
    let mut opts = options(VideoTarget::H264Mp4, TranscodeQuality::Low, None);
    opts.kept_parts = vec![(0, Some(1500))];
    let out = run_cut(&low_fps, &opts);
    let out_path = save(dir.path(), &out);
    let file = VideoFile::open(&out_path).expect("open 1fps cut");
    assert_eq!(file.duration_ms(), 1500, "1 fps cut duration");

    // 2. VFR MP4 with frames at 0, 100, 200 ms held to 4000 ms, cut to [(0, Some(3000))].
    let (width, height) = (64u32, 48u32);
    let mut v_enc =
        VideoEncoder::new(VideoTarget::H264Mp4, width, height, 30.0, 200).expect("vfr encoder");
    let mut mux = Muxing::new(
        VideoTarget::H264Mp4,
        &v_enc,
        width,
        height,
        30.0,
        None,
        true,
        4000,
    )
    .expect("vfr mux");
    for (idx, pts_ms) in [0u64, 100, 200].into_iter().enumerate() {
        let rgba = solid(width, height, SEC_COLOURS[idx]);
        let (y, u, v) = rgba_to_i420(&rgba, width as usize, height as usize);
        for pkt in v_enc.encode(&y, &u, &v, pts_ms, idx == 0).expect("encode") {
            mux.video(pkt).expect("mux");
        }
    }
    for pkt in v_enc.flush() {
        mux.video(pkt).expect("flush");
    }
    let vfr_path = dir.path().join("vfr_hold.mp4");
    std::fs::write(&vfr_path, mux.finish().expect("finish vfr")).expect("write vfr");
    assert_eq!(
        VideoFile::open(&vfr_path).expect("open vfr").duration_ms(),
        4000
    );

    let mut vfr_opts = options(VideoTarget::H264Mp4, TranscodeQuality::Low, None);
    vfr_opts.kept_parts = vec![(0, Some(3000))];
    let vfr_out = run_cut(&vfr_path, &vfr_opts);
    let vfr_out_path = dir.path().join("vfr_cut.mp4");
    std::fs::write(&vfr_out_path, &vfr_out.bytes).expect("write vfr cut");
    assert_eq!(
        VideoFile::open(&vfr_out_path)
            .expect("open vfr cut")
            .duration_ms(),
        3000,
        "VFR held-frame cut duration"
    );

    // 3. cut_pcm cumulative timing stays within 1 sample over 50 fractional-boundary parts.
    let rate = 44_100u32;
    let pcm = Pcm {
        sample_rate: rate,
        channels: 1,
        samples: vec![1000i16; rate as usize * 51],
    };
    let parts: Vec<(u64, Option<u64>)> = (0..50u64)
        .map(|i| (1000 * i + 9, Some(1000 * i + 510)))
        .collect();
    let cut = cut_pcm(&pcm, &parts);
    let expected_frames = 50u64 * 501 * u64::from(rate) / 1000;
    assert!(
        (cut.samples.len() as u64).abs_diff(expected_frames) <= 1,
        "cut_pcm drifted: got {} frames, expected {expected_frames}",
        cut.samples.len()
    );
}

/// Encoder speed at 720p and an ffmpeg decode of every target, when ffmpeg is installed:
/// `cargo test -p coursecraft-video --release transcode_speed -- --ignored --nocapture`.
#[test]
#[ignore = "slow: measures encoder speed"]
fn transcode_speed_720p() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("720.mp4");
    let (width, height) = (1280, 720);
    let settings = Mp4Settings {
        width,
        height,
        fps: FPS,
        audio: Some(AudioSettings {
            sample_rate: 48_000,
            channels: 2,
        }),
        video_bitrate_bps: 8_000_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create");
    let mut seed = 1;
    for i in 0..(FPS * 2) {
        let pts_ms = u64::from(i) * 1000 / u64::from(FPS);
        writer.write_audio(&[0i16; 3840], pts_ms).expect("audio");
        let rgba = picture(width, height, i, false, &mut seed);
        writer.write_frame(&rgba, pts_ms).expect("frame");
    }
    writer.finish().expect("finish");
    for target in [
        VideoTarget::H264Mp4,
        VideoTarget::Vp9Webm,
        VideoTarget::Av1Mp4,
    ] {
        let opts = options(target, TranscodeQuality::Medium, Some(720));
        let started = Instant::now();
        let out = transcode(&path, &opts, &|_| {}, &|| false).expect("transcode");
        let secs = started.elapsed().as_secs_f64() / 2.0;
        let Some(out) = out else {
            eprintln!("{target:?}: not smaller");
            continue;
        };
        eprintln!(
            "{target:?}: {secs:.2} s per second of 720p, {} bytes",
            out.bytes.len()
        );
        let file = save(dir.path(), &out);
        if let Ok(o) = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&file)
            .args(["-f", "null", "-"])
            .output()
        {
            let log = String::from_utf8_lossy(&o.stderr);
            assert!(
                o.status.success() && log.trim().is_empty(),
                "{target:?}: {log}"
            );
        }
    }
}

// ---- huntm109 area C: custom MP4 with edit lists, rotation metadata ----

use craft_audio::aac;
use craft_media::isobmff::{
    AvcConfig, Brand, Edit, Mp4Writer as Mux, SampleEntry, TrackConfig, WriteSample, WriterOptions,
};
use craft_video::h264;

/// Write an MP4 of solid-colour seconds with optional leading empty edits on the
/// video and/or audio tracks, for edit-list and rotation checks.
fn custom_mp4(
    dir: &Path,
    name: &str,
    frames: u32,
    fps: u32,
    colours: &[(u8, u8, u8)],
    video_empty_edit_ms: u64,
    audio: Option<(f64, u32, u64)>,
) -> PathBuf {
    let path = dir.join(name);
    let (w, h) = (160u32, 90u32);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("create custom mp4");
    let mut muxer = Mux::new(file, WriterOptions::new(Brand::Mp4)).expect("muxer");
    let mut config = h264::EncoderConfig::new(w, h, fps * 1000, 1000);
    config.profile = h264::Profile::High;
    config.preset = h264::Preset::Balanced;
    config.rate = h264::RateControl::Vbr {
        target_kbps: 300,
        max_kbps: 600,
    };
    config.bframes = 0;
    config.keyint = fps * 2;
    config.format = h264::PacketFormat::LengthPrefixed;
    config.color = h264::ColorConfig {
        primaries: 1,
        transfer: 1,
        matrix: 1,
        full_range: false,
    };
    config.writer = "hunt".to_string();
    let mut encoder = h264::Encoder::new(config).expect("h264 encoder");
    let mut vcfg = TrackConfig::new(
        SampleEntry::avc(
            AvcConfig::parse(&encoder.avcc()).expect("avcc"),
            w as u16,
            h as u16,
        ),
        1000,
    );
    if video_empty_edit_ms > 0 {
        let content_ms = u64::from(frames) * 1000 / u64::from(fps);
        vcfg.edits = vec![
            Edit {
                segment_duration: video_empty_edit_ms,
                media_time: -1,
                media_rate: 0x10000,
            },
            Edit {
                segment_duration: content_ms,
                media_time: 0,
                media_rate: 0x10000,
            },
        ];
    }
    let video_track = muxer.add_track(vcfg).expect("video track");

    let mut audio_state = audio.map(|(tone_hz, secs, delay_ms)| {
        let rate = 48_000u32;
        let cfg = aac::EncoderConfig::cbr(rate, 1, 64_000);
        let enc = aac::Encoder::new(cfg).expect("aac encoder");
        let priming = enc.priming_samples();
        let asc = enc.audio_specific_config();
        let mut acfg = TrackConfig::new(SampleEntry::aac(asc, 1, rate), rate);
        if delay_ms > 0 {
            acfg.edits = vec![
                Edit {
                    segment_duration: delay_ms,
                    media_time: -1,
                    media_rate: 0x10000,
                },
                Edit {
                    segment_duration: u64::from(secs) * 1000,
                    media_time: i64::from(priming),
                    media_rate: 0x10000,
                },
            ];
        } else {
            acfg.media_start = Some(i64::from(priming));
        }
        let track = muxer.add_track(acfg).expect("audio track");
        (enc, priming, rate, u64::from(secs), track, tone_hz)
    });

    let mut packets: Vec<(Vec<u8>, i64, bool)> = Vec::new();
    for i in 0..frames {
        let sec = (i / fps) as usize;
        let rgb = colours[sec % colours.len()];
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            rgba.extend_from_slice(&[rgb.0, rgb.1, rgb.2, 255]);
        }
        let (y, u, v) = rgba_to_i420(&rgba, w as usize, h as usize);
        let pts = i64::from(i) * 1000 / i64::from(fps);
        let frame = h264::YuvFrame {
            y: &y,
            u: &u,
            v: &v,
            y_stride: w as usize,
            uv_stride: w as usize / 2,
        };
        for p in encoder.encode(&frame, pts).expect("encode") {
            packets.push((p.data, p.pts, p.keyframe));
        }
    }
    for p in encoder.flush() {
        packets.push((p.data, p.pts, p.keyframe));
    }
    packets.sort_by_key(|p| p.1);
    let frame_ms = 1000 / i64::from(fps);
    for i in 0..packets.len() {
        let next = packets.get(i + 1).map_or(packets[i].1 + frame_ms, |p| p.1);
        let duration = u32::try_from((next - packets[i].1).max(1)).unwrap_or(1);
        muxer
            .write_sample(
                video_track,
                WriteSample {
                    data: &packets[i].0,
                    duration,
                    composition_offset: 0,
                    is_sync: packets[i].2,
                },
            )
            .expect("video sample");
    }

    if let Some((enc, priming, rate, secs, track, tone_hz)) = audio_state.as_mut() {
        let total = (*secs) * u64::from(*rate);
        let tone = |tone_hz: f64| -> Vec<f32> {
            (0..total)
                .map(|k| {
                    let t = k as f64 / f64::from(*rate);
                    (std::f64::consts::TAU * tone_hz * t).sin() as f32 * 0.4
                })
                .collect()
        };
        let samples = tone(*tone_hz);
        let mut units = enc.encode(&[samples.as_slice()]);
        units.extend(enc.flush());
        let count = units.len();
        let mut frames_out = 0u64;
        for (i, unit) in units.iter().enumerate() {
            let mut duration = 1024u64;
            if i + 1 == count {
                duration = (u64::from(*priming) + total)
                    .saturating_sub(frames_out)
                    .clamp(1, 1024);
            }
            frames_out += duration;
            muxer
                .write_sample(
                    *track,
                    WriteSample {
                        data: unit,
                        duration: duration as u32,
                        composition_offset: 0,
                        is_sync: true,
                    },
                )
                .expect("audio sample");
        }
    }
    muxer.finish_faststart().expect("finish custom mp4");
    path
}

#[test]
fn huntm109_c_audio_delayed_by_edit_list_is_cut_in_wrong_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Video 0..5 s; audio track has a 1 s empty edit followed by 4 s of tone, so
    // the presentation is 1 s silence + 4 s tone.
    let input = custom_mp4(
        dir.path(),
        "late_audio.mp4",
        150,
        30,
        &[
            (255, 0, 0),
            (0, 128, 0),
            (0, 0, 255),
            (255, 255, 0),
            (255, 0, 255),
        ],
        0,
        Some((440.0, 4, 1000)),
    );
    let opts = cut_options(
        VideoTarget::H264Mp4,
        vec![(0, Some(1500)), (2500, Some(5000))],
    );
    let out = run_cut(&input, &opts);
    let path = save(dir.path(), &out);
    let pcm = VideoFile::decode_audio(&path)
        .expect("decode output audio")
        .expect("output has audio");
    let channels = usize::from(pcm.channels.max(1));
    let rate = u64::from(pcm.sample_rate.max(1));
    let frames = pcm.samples.len() / channels;
    let ms = frames as u64 * 1000 / rate;
    assert!(
        (ms as i64 - 4000).abs() < 150,
        "cut audio should last 4 s (1 s silence + 3 s tone), got {ms} ms"
    );
    let n = ((800 * rate / 1000) as usize).min(frames);
    let mut sum = 0.0f64;
    for i in 0..n {
        for c in 0..channels {
            let s = f64::from(pcm.samples[i * channels + c]) / 32768.0;
            sum += s * s;
        }
    }
    let rms = (sum / (n * channels).max(1) as f64).sqrt();
    assert!(
        rms < 0.05,
        "the first 800 ms should be the edit list's silence, got rms {rms}"
    );
}

#[test]
fn m109_b5v_ordinary_aac_priming_edit_adds_no_silence() {
    // An ordinary AAC file records only the encoder delay in its edit list
    // (one media edit starting at the priming sample). That delay is not
    // presented sound, so decoding must give exactly the tone from the first
    // sample, with no leading silence added and no length change.
    let dir = tempfile::tempdir().expect("tempdir");
    let input = fixture(dir.path(), "ordinary.mp4", true, false);
    let pcm = VideoFile::decode_audio(&input)
        .expect("decode audio")
        .expect("ordinary fixture has audio");
    let channels = usize::from(pcm.channels.max(1));
    let rate = u64::from(pcm.sample_rate.max(1));
    let frames = pcm.samples.len() / channels;
    let ms = frames as u64 * 1000 / rate;
    assert!(
        (ms as i64 - 2560).abs() < 60,
        "ordinary AAC should decode to its 2.56 s, got {ms} ms"
    );
    let n = ((100 * rate / 1000) as usize).min(frames);
    let mut sum = 0.0f64;
    for i in 0..n {
        for c in 0..channels {
            let s = f64::from(pcm.samples[i * channels + c]) / 32768.0;
            sum += s * s;
        }
    }
    let rms = (sum / (n * channels).max(1) as f64).sqrt();
    assert!(
        rms > 0.05,
        "the first 100 ms should be tone, not added silence, got rms {rms}"
    );
}

#[test]
fn huntm109_c_video_empty_edit_list_keeps_colour_sync_after_cut() {
    let dir = tempfile::tempdir().expect("tempdir");
    // 3 s of pictures starting 1 s after the start of the file (an empty edit):
    // red 1..2 s, green 2..3 s, blue 3..4 s. Cut [2000, 3000) removes green.
    // A rendered file cannot show nothing during the leading second, so the
    // first picture (red) is held there; what matters is that every colour
    // after that starts at its right clip time: red runs to 2 s and blue
    // starts at 2 s in the 3 s clip, in step with the sound.
    let input = custom_mp4(
        dir.path(),
        "late_video.mp4",
        90,
        30,
        &[(255, 0, 0), (0, 128, 0), (0, 0, 255)],
        1000,
        None,
    );
    let opts = cut_options(
        VideoTarget::H264Mp4,
        vec![(0, Some(2000)), (3000, Some(4000))],
    );
    let out = run_cut(&input, &opts);
    let path = save(dir.path(), &out);
    let mut file = VideoFile::open(&path).expect("output opens");
    file.set_max_width(MAX_DIMENSION);
    // (pts, nearest of red/green/blue by average colour; -1 when none is close)
    let colours = [(255u8, 0u8, 0u8), (0, 128, 0), (0, 0, 255)];
    let mut frames: Vec<(u64, i64)> = Vec::new();
    while let Some(frame) = file.next_frame().expect("frame decodes") {
        let mut sums = [0f64; 3];
        let mut count = 0f64;
        for px in frame.rgba.as_chunks::<4>().0 {
            sums[0] += f64::from(px[0]);
            sums[1] += f64::from(px[1]);
            sums[2] += f64::from(px[2]);
            count += 1.0;
        }
        let avg = (sums[0] / count, sums[1] / count, sums[2] / count);
        let mut best = -1i64;
        let mut best_dist = f64::INFINITY;
        for (i, c) in colours.iter().enumerate() {
            let d = (avg.0 - f64::from(c.0)).powi(2)
                + (avg.1 - f64::from(c.1)).powi(2)
                + (avg.2 - f64::from(c.2)).powi(2);
            if d < best_dist {
                best_dist = d;
                best = i as i64;
            }
        }
        if best_dist.sqrt() > 90.0 {
            best = -1;
        }
        frames.push((frame.pts_ms, best));
    }
    assert!(frames.len() >= 50, "frames: {}", frames.len());
    assert_eq!(frames.first().map(|f| f.0), Some(0), "{frames:?}");
    // Past the held first frame, frames follow at the source cadence: no
    // second freeze hides a colour boundary.
    let mut max_gap = 0u64;
    for pair in frames.windows(2).skip(1) {
        max_gap = max_gap.max(pair[1].0 - pair[0].0);
    }
    assert!(
        max_gap <= 100,
        "a frame froze for {max_gap} ms after the held first frame; {frames:?}"
    );
    // Red (held through the empty second, then its own second) runs to 2 s,
    // blue starts at its clip time of 2 s, and green never appears.
    assert!(
        frames.iter().all(|&(_, c)| c != 1),
        "the removed green second is back: {frames:?}"
    );
    let first_blue = frames
        .iter()
        .find(|f| f.1 == 2)
        .expect("blue after the cut");
    assert!(
        first_blue.0.abs_diff(2000) <= 100,
        "blue starts at {} ms, want its clip time 2000: {frames:?}",
        first_blue.0
    );
    assert!(
        frames
            .iter()
            .filter(|&&(_, c)| c == 0)
            .all(|&(pts, _)| pts < 2000)
            && frames
                .iter()
                .filter(|&&(_, c)| c == 2)
                .all(|&(pts, _)| pts >= 2000),
        "a colour crossed its clip boundary: {frames:?}"
    );
}

#[test]
fn huntm109_c_rotated_video_is_rendered_upright() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = fixture(dir.path(), "rot.mp4", false, false);
    let mut bytes = std::fs::read(&base).expect("read fixture");
    let pos = bytes
        .windows(4)
        .position(|w| w == b"tkhd")
        .expect("tkhd box");
    let start = pos - 4;
    let version = bytes[start + 8];
    let matrix_at = start + if version == 1 { 60 } else { 48 };
    let matrix: [i32; 9] = [0, 0x1_0000, 0, -0x1_0000, 0, 0, 0, 0, 0x4000_0000];
    for (i, v) in matrix.iter().enumerate() {
        bytes[matrix_at + i * 4..matrix_at + i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    let input = dir.path().join("rot_input.mp4");
    std::fs::write(&input, &bytes).expect("write rotated input");
    let parsed = craft_media::isobmff::open(bytes.as_slice()).expect("patched input opens");
    let video = parsed
        .tracks
        .iter()
        .find(|t| t.kind == craft_media::isobmff::TrackKind::Video)
        .expect("video track");
    assert_eq!(
        video.display_rotation(),
        Some(1),
        "fixture tkhd must encode a 90 degree rotation"
    );
    // The fixture is coded 320x240 with a pattern whose corners differ (red
    // growing rightward, green growing downward). Turned 90 degrees clockwise
    // for display it is 240x320: its top-left is the coded bottom-left
    // (green), top-right the coded top-left (dark), bottom-right the coded
    // top-right (red) and bottom-left the coded bottom-right (green and red).
    // Decoding the input already shows it upright.
    let mut decoded_input = VideoFile::open(&input).expect("rotated input opens");
    assert_eq!(
        (decoded_input.width(), decoded_input.height()),
        (240, 320),
        "the input's size is swapped for display"
    );
    decoded_input.set_max_width(MAX_DIMENSION);
    let upright = decoded_input
        .next_frame()
        .expect("input frame decodes")
        .expect("input has a frame");
    let mut opts = options(VideoTarget::H264Mp4, TranscodeQuality::Low, None);
    opts.kept_parts = vec![(0, Some(1000))];
    let out = run_cut(&input, &opts);
    let path = save(dir.path(), &out);
    let mut file = VideoFile::open(&path).expect("output opens");
    assert_eq!(
        (file.width(), file.height()),
        (240, 320),
        "the rendered clip's size is swapped, pixels upright"
    );
    file.set_max_width(MAX_DIMENSION);
    let frame = file.next_frame().expect("frame decodes").expect("a frame");
    let corner = |x0: usize, y0: usize| -> (f64, f64, f64) {
        let w = frame.width as usize;
        let mut sums = [0f64; 3];
        let mut count = 0f64;
        for y in y0..(y0 + 10).min(frame.height as usize) {
            for x in x0..(x0 + 10).min(frame.width as usize) {
                let i = (y * w + x) * 4;
                sums[0] += f64::from(frame.rgba[i]);
                sums[1] += f64::from(frame.rgba[i + 1]);
                sums[2] += f64::from(frame.rgba[i + 2]);
                count += 1.0;
            }
        }
        (sums[0] / count, sums[1] / count, sums[2] / count)
    };
    let (w, h) = (frame.width as usize, frame.height as usize);
    let top_left = corner(0, 0);
    let top_right = corner(w - 10, 0);
    let bottom_left = corner(0, h - 10);
    let bottom_right = corner(w - 10, h - 10);
    // Corner values follow the fixture pattern (red grows right and wraps at
    // 256, green grows downward), turned clockwise.
    assert!(
        top_left.1 > 150.0 && top_left.0 < 80.0,
        "top-left should be the coded bottom-left (green, little red), got {top_left:?}"
    );
    assert!(
        top_right.0 < 40.0 && top_right.1 < 80.0,
        "top-right should be the coded top-left (dark), got {top_right:?}"
    );
    assert!(
        bottom_right.1 < 80.0 && bottom_right.0 > 30.0 && bottom_right.0 > bottom_right.2,
        "bottom-right should be the coded top-right (red only), got {bottom_right:?}"
    );
    assert!(
        bottom_left.1 > 150.0 && bottom_left.0 > 30.0,
        "bottom-left should be the coded bottom-right (green and red), got {bottom_left:?}"
    );
    // The whole rendered frame matches the upright input frame closely, and
    // matches it turned 180 degrees far less well: the turn is in the pixels.
    let mean_diff = |a: &[u8], b: &[u8]| -> f64 {
        let n = a.len().min(b.len()).max(1) as f64;
        a.iter()
            .zip(b.iter())
            .map(|(&x, &y)| f64::from(x.abs_diff(y)))
            .sum::<f64>()
            / n
    };
    let upright_diff = mean_diff(&frame.rgba, &upright.rgba);
    let (_, _, turned) = crate::decode::rotate_rgba(upright.rgba.clone(), 240, 320, 2);
    let turned_diff = mean_diff(&frame.rgba, &turned);
    assert!(
        upright_diff < 30.0 && turned_diff > upright_diff * 2.0 + 20.0,
        "rendered pixels should match the upright input (diff {upright_diff}), \
         not it turned 180 degrees (diff {turned_diff})"
    );
    // The pixels carry the turn, so the rendered file needs no rotation metadata.
    let parsed_out = craft_media::isobmff::open(out.bytes.as_slice()).expect("output opens");
    let video_out = parsed_out
        .tracks
        .iter()
        .find(|t| t.kind == craft_media::isobmff::TrackKind::Video)
        .expect("video track in output");
    assert_eq!(
        video_out.display_rotation(),
        Some(0),
        "the rendered clip is upright in its pixels, with no turn left to apply"
    );
}
