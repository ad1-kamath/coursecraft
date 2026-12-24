use super::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
use super::*;
use std::path::PathBuf;

fn intro_path() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../examples/showcase/media/intro.mp4");
    p
}

#[test]
fn scaled_size_keeps_aspect() {
    assert_eq!(scaled_size(1920, 1080, 1280), Ok((1280, 720)));
    assert_eq!(scaled_size(800, 600, 1280), Ok((800, 600)));
    assert!(scaled_size(0, 100, 1280).is_err());
    assert!(scaled_size(9000, 100, 1280).is_err());
    assert_eq!(scaled_size(1920, 1080, 0), Ok((1, 1)));
}

#[test]
fn open_info() {
    let file = VideoFile::open(&intro_path()).expect("intro.mp4 opens");
    assert!(file.width() > 0);
    assert!(file.height() > 0);
    assert!(file.width() <= MAX_DIMENSION);
    assert!(file.has_audio());
    assert!(
        file.duration_ms() >= 2500 && file.duration_ms() <= 4000,
        "duration {}",
        file.duration_ms()
    );
}

#[test]
fn frame_at_known_time_is_not_blank() {
    let mut file = VideoFile::open(&intro_path()).expect("opens");
    let frame = file.frame_at(1000).expect("frame").expect("some frame");
    assert!(frame.width > 0 && frame.height > 0);
    assert_eq!(
        frame.rgba.len(),
        (frame.width as usize) * (frame.height as usize) * 4
    );
    let first = &frame.rgba[0..4];
    let varied = frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .step_by(97)
        .any(|px| px != first);
    assert!(varied, "frame is blank");
    assert!(
        frame.rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
        "opaque"
    );
}

#[test]
fn frame_at_is_within_one_frame() {
    let mut file = VideoFile::open(&intro_path()).expect("opens");
    let frame = file.frame_at(1500).expect("frame").expect("some frame");
    let diff = frame.pts_ms.abs_diff(1500);
    assert!(diff <= 200, "pts {} too far from 1500", frame.pts_ms);
}

#[test]
fn sequential_frames_advance_to_the_end() {
    let mut file = VideoFile::open(&intro_path()).expect("opens");
    let mut last = None;
    let mut count = 0;
    while let Some(frame) = file.next_frame().expect("decodes") {
        if let Some(prev) = last {
            assert!(frame.pts_ms > prev, "pts goes forward");
        }
        last = Some(frame.pts_ms);
        count += 1;
    }
    assert!(count > 10, "{count} frames");
    assert!(last.unwrap_or(0) + 200 >= file.duration_ms());
}

#[test]
fn max_width_scales_frames_down() {
    let mut file = VideoFile::open(&intro_path()).expect("opens");
    let full = file.width();
    file.set_max_width(full / 2);
    let frame = file.frame_at(0).expect("frame").expect("some frame");
    assert_eq!(frame.width, full / 2);
    assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
}

#[test]
fn right_hand_bars_are_saturated_not_grey() {
    // intro.mp4 is a colour-bar pattern: the right-hand bars are saturated colours.
    let mut file = VideoFile::open(&intro_path()).expect("opens");
    let frame = file.frame_at(1000).expect("frame").expect("some frame");
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut saturated = 0usize;
    let mut sampled = 0usize;
    for y in (0..h).step_by(8) {
        for x in (w / 2..w).step_by(4) {
            let idx = (y * w + x) * 4;
            let (r, g, b) = (frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]);
            sampled += 1;
            if r.max(g).max(b) - r.min(g).min(b) > 80 {
                saturated += 1;
            }
        }
    }
    assert!(
        sampled > 0 && saturated * 5 > sampled,
        "{saturated}/{sampled} saturated"
    );
}

#[test]
fn garbage_and_truncated_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let garbage = dir.path().join("garbage.mp4");
    std::fs::write(&garbage, b"this is not a video file at all............").expect("write");
    assert!(VideoFile::open(&garbage).is_err());

    let real = std::fs::read(intro_path()).expect("read");
    let truncated = dir.path().join("trunc.mp4");
    std::fs::write(&truncated, &real[..64]).expect("write");
    assert!(VideoFile::open(&truncated).is_err());
    assert!(VideoFile::open(&dir.path().join("missing.mp4")).is_err());
}

#[test]
fn every_prefix_of_a_real_file_errors_or_decodes_without_panicking() {
    let real = std::fs::read(intro_path()).expect("read");
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cut.mp4");
    for len in [real.len() / 4, real.len() / 2, real.len() - 100] {
        std::fs::write(&path, &real[..len]).expect("write");
        if let Ok(mut file) = VideoFile::open(&path) {
            let _ = file.frame_at(1000);
            while let Ok(Some(_)) = file.next_frame() {}
        }
    }
}

#[test]
fn decode_audio_returns_pcm() {
    // intro.mp4 is 3 s of H.264 with an AAC track.
    let pcm = VideoFile::decode_audio(&intro_path())
        .expect("decode audio")
        .expect("intro.mp4 has an AAC track");
    assert!(pcm.sample_rate > 0);
    assert!(pcm.channels > 0 && pcm.channels <= 8);
    let expected = (u64::from(pcm.sample_rate) * 3 * u64::from(pcm.channels)) as usize;
    let (low, high) = (expected * 9 / 10, expected * 11 / 10);
    assert!(
        (low..=high).contains(&pcm.samples.len()),
        "samples {} not within 10% of {expected}",
        pcm.samples.len()
    );
    assert!(pcm.samples.iter().any(|s| *s != 0), "silent");
}

fn solid_rgba(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    [rgb[0], rgb[1], rgb[2], 255].repeat((width as usize) * (height as usize))
}

fn centre_pixel(frame: &VideoFrame) -> [u8; 3] {
    let x = (frame.width as usize) / 2;
    let y = (frame.height as usize) / 2;
    let i = (y * (frame.width as usize) + x) * 4;
    [frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]]
}

fn sine_samples(frames: usize, rate: u32) -> Vec<i16> {
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f64 / f64::from(rate);
        let sample = ((std::f64::consts::TAU * 440.0 * t).sin() * 0.25 * 32767.0) as i16;
        samples.push(sample);
        samples.push(sample);
    }
    samples
}

fn settings(width: u32, height: u32, audio: bool) -> Mp4Settings {
    Mp4Settings {
        width,
        height,
        fps: 30,
        audio: audio.then_some(AudioSettings {
            sample_rate: 48_000,
            channels: 2,
        }),
        video_bitrate_bps: 0,
    }
}

#[test]
fn mp4_writes_a_readable_clip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("clip.mp4");
    let (width, height, fps): (u32, u32, u32) = (320, 180, 30);
    let mut writer = Mp4Writer::create(&path, settings(width, height, true)).expect("create");
    let rate = 48_000;
    let audio = sine_samples(rate as usize * 2, rate);
    let block = rate as usize / 10 * 2;
    let red = solid_rgba(width, height, [255, 0, 0]);
    let blue = solid_rgba(width, height, [0, 0, 255]);
    for i in 0..(fps * 2) {
        if i % 3 == 0 {
            let b = (i / 3) as usize;
            writer
                .write_audio(&audio[b * block..(b + 1) * block], b as u64 * 100)
                .expect("write audio");
        }
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        let frame = if i < fps { &red } else { &blue };
        writer.write_frame(frame, pts_ms).expect("write frame");
    }
    writer.finish().expect("finish");

    let mut file = VideoFile::open(&path).expect("open written clip");
    assert!(
        (1900..=2100).contains(&file.duration_ms()),
        "duration {}",
        file.duration_ms()
    );
    assert!(file.has_audio());
    let [r, g, b] = centre_pixel(&file.frame_at(500).expect("seek").expect("red"));
    assert!(r >= 215 && g <= 40 && b <= 40, "red: ({r},{g},{b})");
    let [r, g, b] = centre_pixel(&file.frame_at(1500).expect("seek").expect("blue"));
    assert!(b >= 215 && r <= 40 && g <= 40, "blue: ({r},{g},{b})");

    let pcm = VideoFile::decode_audio(&path)
        .expect("decode audio")
        .expect("the clip has audio");
    assert_eq!(pcm.channels, 2);
    let per_channel = pcm.samples.len() / 2;
    assert!(
        per_channel.abs_diff(96_000) <= 9_600,
        "per-channel samples {per_channel}"
    );
    assert!(
        pcm.samples.iter().any(|s| s.unsigned_abs() > 1000),
        "not silent"
    );
}

#[test]
fn a_video_without_audio_has_no_pcm() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("silent.mp4");
    let mut writer = Mp4Writer::create(&path, settings(64, 64, false)).expect("create");
    writer
        .write_frame(&solid_rgba(64, 64, [0, 255, 0]), 0)
        .expect("frame");
    writer.finish().expect("finish");
    let file = VideoFile::open(&path).expect("open");
    assert!(!file.has_audio());
    assert!(VideoFile::decode_audio(&path).expect("decode").is_none());
}

#[test]
fn mp4_rejects_bad_frames_and_pts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("errors.mp4");
    let mut writer = Mp4Writer::create(&path, settings(64, 64, false)).expect("create");
    let frame = solid_rgba(64, 64, [0, 255, 0]);
    assert!(writer.write_frame(&frame[..frame.len() - 4], 0).is_err());
    writer.write_frame(&frame, 0).expect("first frame");
    assert!(writer.write_frame(&frame, 0).is_err());
    assert!(writer.write_audio(&[0, 0], 0).is_err(), "no audio track");
}

#[test]
fn mp4_rejects_bad_settings_and_paths() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("missing").join("clip.mp4");
    assert!(Mp4Writer::create(&missing, settings(64, 64, false)).is_err());
    let path = dir.path().join("odd.mp4");
    assert!(Mp4Writer::create(&path, settings(65, 64, false)).is_err());
    assert!(!path.exists());
    std::fs::write(&path, b"x").expect("write");
    assert!(
        Mp4Writer::create(&path, settings(64, 64, false)).is_err(),
        "an existing file is not overwritten"
    );
    assert_eq!(std::fs::read(&path).expect("read"), b"x");
}

#[test]
fn mp4_drop_without_finish_removes_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cancel.mp4");
    {
        let mut writer = Mp4Writer::create(&path, settings(64, 64, false)).expect("create");
        writer
            .write_frame(&solid_rgba(64, 64, [10, 20, 30]), 0)
            .expect("write frame");
    }
    assert!(!path.exists(), "cancelled output must not leave a file");
}

/// An external decoder reads the written file without warnings. Skipped where ffmpeg is absent.
#[test]
fn mp4_output_decodes_cleanly_in_ffmpeg_when_present() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("check.mp4");
    let mut writer = Mp4Writer::create(&path, settings(160, 90, true)).expect("create");
    let audio = sine_samples(48_000, 48_000);
    writer.write_audio(&audio, 0).expect("audio");
    for i in 0..30u32 {
        let shade = (i * 8) as u8;
        let frame = solid_rgba(160, 90, [shade, 255 - shade, 128]);
        writer
            .write_frame(&frame, u64::from(i) * 1000 / 30)
            .expect("frame");
    }
    writer.finish().expect("finish");
    let Ok(out) = std::process::Command::new("ffmpeg")
        .args(["-v", "warning", "-xerror", "-i"])
        .arg(&path)
        .args(["-f", "null", "-"])
        .output()
    else {
        return;
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.trim().is_empty(), "{stderr}");
}

#[test]
fn m90_t1_frame_at_forward_walk_matches_fresh_seeks() {
    let path = intro_path();
    let mut reused = VideoFile::open(&path).expect("open reused");
    let mut prev_next = 0usize;
    let mut intra_gop_steps = 0usize;
    for ms in (0..=2000).step_by(100) {
        let seeks_before = reused.seeks;
        let got = reused
            .frame_at(ms)
            .expect("reused frame_at")
            .expect("reused frame");
        assert!(
            reused.next >= prev_next,
            "stream position went backward at {ms}ms: {} < {prev_next}",
            reused.next
        );
        if ms > 0 && reused.seeks == seeks_before {
            intra_gop_steps += 1;
        }
        prev_next = reused.next;

        // Identical timestamp repeat must hit Case A without seeking or feeding samples.
        let seeks_at = reused.seeks;
        let fed_at = reused.samples_fed;
        let next_at = reused.next;
        let repeat = reused
            .frame_at(ms)
            .expect("repeat frame_at")
            .expect("repeat frame");
        assert_eq!(reused.seeks, seeks_at, "repeat should not seek at {ms}ms");
        assert_eq!(
            reused.samples_fed, fed_at,
            "repeat should not feed samples at {ms}ms"
        );
        assert_eq!(
            reused.next, next_at,
            "repeat should not move stream at {ms}ms"
        );
        assert_eq!(repeat.pts_ms, got.pts_ms);
        assert_eq!(repeat.rgba, got.rgba);

        let mut fresh = VideoFile::open(&path).expect("open fresh");
        let expected = fresh
            .frame_at(ms)
            .expect("fresh frame_at")
            .expect("fresh frame");
        assert_eq!(got.width, expected.width, "width at {ms}ms");
        assert_eq!(got.height, expected.height, "height at {ms}ms");
        assert_eq!(got.pts_ms, expected.pts_ms, "pts_ms at {ms}ms");
        assert_eq!(got.rgba, expected.rgba, "rgba at {ms}ms");
    }
    assert!(
        intra_gop_steps >= 10,
        "expected intra-GOP stream reuse across forward walk, got {intra_gop_steps} reused steps"
    );
}

#[test]
fn m90_t1_frame_at_backward_jump_repeat_and_keyframe_jump_match_fresh_seeks() {
    let path = intro_path();
    let mut reused = VideoFile::open(&path).expect("open reused");
    let steps: &[(u64, Option<u32>)] = &[
        (0, None),
        (500, None),
        (500, None),       // identical timestamp repeat
        (200, None),       // backward jump
        (1800, None),      // forward jump
        (1800, Some(320)), // identical timestamp with changed max_width
        (1900, None),      // forward with new max_width
        (100, None),       // backward with new max_width
    ];
    let mut cur_mw = DEFAULT_MAX_WIDTH;
    for &(ms, new_mw) in steps {
        if let Some(mw) = new_mw {
            cur_mw = mw;
            reused.set_max_width(mw);
        }
        let got = reused
            .frame_at(ms)
            .expect("reused frame_at")
            .expect("reused frame");
        let mut fresh = VideoFile::open(&path).expect("open fresh");
        fresh.set_max_width(cur_mw);
        let expected = fresh
            .frame_at(ms)
            .expect("fresh frame_at")
            .expect("fresh frame");
        assert_eq!(got.width, expected.width, "width at {ms}ms");
        assert_eq!(got.height, expected.height, "height at {ms}ms");
        assert_eq!(got.pts_ms, expected.pts_ms, "pts_ms at {ms}ms");
        assert_eq!(got.rgba, expected.rgba, "rgba at {ms}ms");
    }

    // Build a multi-GOP MP4 (fps = 5 -> keyint = 10, 35 frames -> multiple GOPs beyond decoder
    // reorder buffering) to guarantee the `has_closer_sync` forward keyframe-jump branch executes.
    let dir = tempfile::tempdir().expect("tempdir");
    let gop_path = dir.path().join("multi_gop.mp4");
    let gop_settings = Mp4Settings {
        width: 64,
        height: 64,
        fps: 5,
        audio: None,
        video_bitrate_bps: 0,
    };
    let mut writer = Mp4Writer::create(&gop_path, gop_settings).expect("create multi_gop");
    for i in 0..35u32 {
        let r = (i * 7) as u8;
        let g = (255 - i * 7) as u8;
        let b = (40 + i * 5) as u8;
        writer
            .write_frame(&solid_rgba(64, 64, [r, g, b]), u64::from(i) * 200)
            .expect("write gop frame");
    }
    writer.finish().expect("finish multi_gop");

    let mut gop = VideoFile::open(&gop_path).expect("open multi_gop");
    let sync_indices: Vec<usize> = gop
        .track
        .samples
        .iter()
        .enumerate()
        .filter_map(|(i, &(_, sync))| sync.then_some(i))
        .collect();
    assert!(
        sync_indices.len() >= 3,
        "expected >= 3 sync samples, got {sync_indices:?}"
    );

    let assert_matches_fresh = |got: &VideoFrame, ms: u64, label: &str| {
        let mut fresh = VideoFile::open(&gop_path).expect("open fresh multi_gop");
        let expected = fresh
            .frame_at(ms)
            .expect("fresh multi_gop frame_at")
            .expect("fresh multi_gop frame");
        assert_eq!(got.width, expected.width, "{label}: width at {ms}ms");
        assert_eq!(got.height, expected.height, "{label}: height at {ms}ms");
        assert_eq!(got.pts_ms, expected.pts_ms, "{label}: pts_ms at {ms}ms");
        assert_eq!(got.rgba, expected.rgba, "{label}: rgba at {ms}ms");
    };

    // Frame 0: initial seek.
    let f0 = gop.frame_at(0).expect("f0").expect("frame 0");
    assert_eq!(gop.seeks, 1);
    assert_matches_fresh(&f0, 0, "initial");

    // Intra-GOP forward step (no seek).
    let f2 = gop.frame_at(400).expect("f2").expect("frame 2");
    assert_eq!(gop.seeks, 1, "intra-GOP forward step should not seek");
    assert_matches_fresh(&f2, 400, "intra-gop");

    // Identical timestamp repeat (no seek, no samples fed).
    let fed_before_repeat = gop.samples_fed;
    let f2_rep = gop.frame_at(400).expect("f2 repeat").expect("frame 2 rep");
    assert_eq!(gop.seeks, 1);
    assert_eq!(gop.samples_fed, fed_before_repeat);
    assert_eq!(f2_rep.rgba, f2.rgba);

    // Forward jump past a sync sample strictly ahead of `gop.next`: must seek to that keyframe
    // instead of decoding all intermediate samples.
    let next_before_jump = gop.next;
    let ahead_sync_idx = sync_indices
        .iter()
        .copied()
        .find(|&i| i > next_before_jump)
        .expect("a sync sample ahead of current decode cursor");
    let ahead_sync_ms = gop.track.ms(gop.track.samples[ahead_sync_idx].0);
    let jump_ms = ahead_sync_ms + 400;
    let fed_before_jump = gop.samples_fed;
    let fj = gop.frame_at(jump_ms).expect("fj").expect("jumped frame");
    assert_eq!(
        gop.seeks, 2,
        "forward jump past ahead sync sample {ahead_sync_idx} should seek"
    );
    assert!(
        gop.next > ahead_sync_idx,
        "expected stream past ahead sync sample {ahead_sync_idx}, got {}",
        gop.next
    );
    assert!(
        gop.samples_fed - fed_before_jump < gop.next - next_before_jump,
        "expected keyframe jump to skip samples before {ahead_sync_idx} (fed {}, span {})",
        gop.samples_fed - fed_before_jump,
        gop.next - next_before_jump
    );
    assert_matches_fresh(&fj, jump_ms, "keyframe-jump");

    // Backward jump: must seek again.
    let fb = gop.frame_at(200).expect("fb").expect("backward frame");
    assert_eq!(gop.seeks, 3, "backward jump should seek");
    assert_matches_fresh(&fb, 200, "backward");
}

#[test]
fn m109_b5v_leading_empty_edit_ms_bounds_hostile_delays() {
    use craft_media::isobmff::Edit;
    let edit = |segment_duration, media_time| Edit {
        segment_duration,
        media_time,
        media_rate: 0x1_0000,
    };
    // An empty edit before a media edit is a real delay, in movie timescale.
    assert_eq!(
        decode::leading_empty_edit_ms(&[edit(1500, -1), edit(4000, 1024)], 1000),
        1500
    );
    // Several leading empty edits add up.
    assert_eq!(
        decode::leading_empty_edit_ms(&[edit(500, -1), edit(250, -1), edit(4000, 0)], 1000),
        750
    );
    // The ordinary encoder-delay edit (media starting at the priming sample) is no delay.
    assert_eq!(decode::leading_empty_edit_ms(&[edit(4000, 1024)], 1000), 0);
    assert_eq!(decode::leading_empty_edit_ms(&[], 1000), 0);
    // An empty edit with no media edit after it presents no media to delay.
    assert_eq!(decode::leading_empty_edit_ms(&[edit(1500, -1)], 1000), 0);
    // Hostile durations saturate and clamp to the audio cap instead of overflowing.
    assert_eq!(
        decode::leading_empty_edit_ms(&[edit(u64::MAX, -1), edit(4000, 0)], 1000),
        MAX_AUDIO_MS
    );
    assert_eq!(
        decode::leading_empty_edit_ms(&[edit(u64::MAX, -1), edit(u64::MAX, -1), edit(0, 0)], 1),
        MAX_AUDIO_MS
    );
    // A zero movie timescale cannot divide by zero (it reads as 1 tick per second).
    assert_eq!(
        decode::leading_empty_edit_ms(&[edit(1500, -1), edit(4000, 0)], 0),
        1_500_000
    );
}

#[test]
fn m109_b5v_matroska_audio_delay_ms_bounds_hostile_starts() {
    // Timebase (1, 1000): one tick is one millisecond.
    assert_eq!(decode::matroska_audio_delay_ms(1000, 0, (1, 1000)), 1000);
    // The codec delay cancels a negative first timestamp (ordinary Opus/AAC).
    assert_eq!(
        decode::matroska_audio_delay_ms(-21, 21_000_000, (1, 1000)),
        0
    );
    assert_eq!(decode::matroska_audio_delay_ms(0, 0, (1, 1_000_000)), 0);
    assert_eq!(decode::matroska_audio_delay_ms(i64::MIN, 0, (1, 1000)), 0);
    assert_eq!(
        decode::matroska_audio_delay_ms(i64::MAX, u64::MAX, (u64::MAX, u64::MAX)),
        MAX_AUDIO_MS
    );
    assert_eq!(
        decode::matroska_audio_delay_ms(i64::MAX, 0, (1, 0)),
        MAX_AUDIO_MS
    );
}

#[test]
fn m109_b5v_rotate_rgba_quarter_turns() {
    // 2x3 picture, each pixel its own red value (index+1)*10.
    let px: Vec<u8> = (1..=6u8).flat_map(|v| [v * 10, 0, 0, 255]).collect();
    let (w, h, out) = decode::rotate_rgba(px.clone(), 2, 3, 1);
    assert_eq!((w, h), (3, 2));
    let reds: Vec<u8> = out.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
    assert_eq!(reds, vec![50, 30, 10, 60, 40, 20], "90 degrees clockwise");
    let (w, h, out) = decode::rotate_rgba(px.clone(), 2, 3, 2);
    assert_eq!((w, h), (2, 3));
    let reds: Vec<u8> = out.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
    assert_eq!(reds, vec![60, 50, 40, 30, 20, 10], "180 degrees");
    let (w, h, out) = decode::rotate_rgba(px.clone(), 2, 3, 3);
    assert_eq!((w, h), (3, 2));
    let reds: Vec<u8> = out.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
    assert_eq!(reds, vec![20, 40, 60, 10, 30, 50], "270 degrees clockwise");
    let (w, h, out) = decode::rotate_rgba(px.clone(), 2, 3, 4);
    assert_eq!((w, h), (2, 3));
    assert_eq!(out, px, "four quarter turns is the identity");
    // A wrong-sized buffer passes through instead of panicking.
    let (w, h, out) = decode::rotate_rgba(vec![1, 2, 3], 2, 3, 1);
    assert_eq!((w, h), (2, 3));
    assert_eq!(out, vec![1, 2, 3]);
}

#[test]
fn m90_t1_next_frame_clears_cached_frame_without_breaking_frame_at() {
    let path = intro_path();
    let mut file = VideoFile::open(&path).expect("open");
    let first = file.frame_at(500).expect("frame_at").expect("frame");
    assert!(file.last_frame.is_some(), "frame_at caches last_frame");

    let next = file.next_frame().expect("next_frame").expect("next frame");
    assert!(
        file.last_frame.is_none(),
        "next_frame must not clone/retain last_frame"
    );
    assert!(next.pts_ms > first.pts_ms);

    // Querying the exact timestamp just returned by `next_frame()` (where `last_pts` matches
    // `want` but `last_frame` is `None`) must still return the exact matching frame.
    let query_ms = next.pts_ms + 1;
    let got = file
        .frame_at(query_ms)
        .expect("frame_at after next_frame")
        .expect("frame");
    assert!(file.last_frame.is_some());
    assert_eq!(got.pts_ms, next.pts_ms);
    assert_eq!(got.rgba, next.rgba);

    let mut fresh = VideoFile::open(&path).expect("open fresh");
    let expected = fresh
        .frame_at(query_ms)
        .expect("fresh frame_at")
        .expect("fresh frame");
    assert_eq!(got.width, expected.width);
    assert_eq!(got.height, expected.height);
    assert_eq!(got.pts_ms, expected.pts_ms);
    assert_eq!(got.rgba, expected.rgba);
}
