#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use coursecraft_codecs::{
    AudioCodec, AudioSettings, Channels, MaxSide, OutputQuality, PictureCodec, PictureSettings,
    Preset, VideoQuality,
};
use coursecraft_course::{Course, MediaCompression, Object, ObjectKind, PublishSettings};

use crate::tests::{fake_player, minimal_course};
use crate::{
    Encoded, MediaTranscoder, PackageFile, PackageInput, PublishError, TranscodeJob, build_package,
    estimate_package,
};

fn tone_wav(secs: u32) -> Vec<u8> {
    let rate: u32 = 44_100;
    let frames = (rate * secs) as usize;
    let mut data = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let t = i as f32 / rate as f32;
        let s = ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

fn audio_obj(id: &str, src: &str, compression: Option<MediaCompression>) -> Object {
    let mut obj: Object = serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": { "type": "audio", "src": src },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    }))
    .expect("audio object");
    if let ObjectKind::Audio { compression: c, .. } = &mut obj.kind {
        *c = compression;
    }
    obj
}

fn video_obj(id: &str, src: &str, compression: Option<MediaCompression>) -> Object {
    let mut obj: Object = serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": { "type": "video", "src": src },
        "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
    }))
    .expect("video object");
    if let ObjectKind::Video { compression: c, .. } = &mut obj.kind {
        *c = compression;
    }
    obj
}

fn with_output(course: &mut Course, preset: Preset) {
    course.editor.last_publish = Some(PublishSettings {
        output: Some(OutputQuality::preset(preset)),
        ..PublishSettings::default()
    });
}

fn build(
    course: &Course,
    media: &HashMap<String, Arc<[u8]>>,
    transcoder: Option<&dyn MediaTranscoder>,
) -> Vec<PackageFile> {
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let input = PackageInput {
        course,
        course_json: &json,
        player_files: &player,
        media: &resolve,
        transcoder,
        progress: None,
        cancel: None,
    };
    build_package(&input).expect("build package")
}

fn has_file(files: &[PackageFile], path: &str) -> bool {
    files.iter().any(|f| f.path == path)
}

struct RecordingTranscoder {
    seen: Mutex<Vec<(String, OutputQuality)>>,
}

impl MediaTranscoder for RecordingTranscoder {
    fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
        self.seen
            .lock()
            .unwrap()
            .push((job.src.to_owned(), *job.quality));
        if job.src.ends_with(".mp4") {
            return Ok(Some(Encoded {
                bytes: vec![1, 2, 3, 4],
                ext: "mp4",
            }));
        }
        crate::DefaultTranscoder.transcode(job)
    }
}

#[test]
fn m85_s5_publish_honours_object_compression_over_course_quality() {
    let wav = tone_wav(1);
    let raw_video = vec![0u8; 256];
    let media: HashMap<String, Arc<[u8]>> = [
        ("aud_orig.wav".into(), Arc::from(wav.clone())),
        ("aud_course.wav".into(), Arc::from(wav.clone())),
        ("aud_light.wav".into(), Arc::from(wav.clone())),
        ("aud_shared.wav".into(), Arc::from(wav)),
        ("vid_orig.mp4".into(), Arc::from(raw_video.clone())),
        ("vid_course.mp4".into(), Arc::from(raw_video.clone())),
        ("vid_light.mp4".into(), Arc::from(raw_video)),
    ]
    .into();

    // Direction 1: Course is Light, but object Original keeps raw audio and skips video transcode.
    let mut course_light = minimal_course("Light Course");
    let objs = &mut course_light.scenes[0].slides[0].objects;
    objs.push(audio_obj(
        "a1",
        "aud_orig.wav",
        Some(MediaCompression::Original),
    ));
    objs.push(audio_obj("a2", "aud_course.wav", None));
    objs.push(video_obj(
        "v1",
        "vid_orig.mp4",
        Some(MediaCompression::Original),
    ));
    objs.push(video_obj("v2", "vid_course.mp4", None));
    with_output(&mut course_light, Preset::Light);

    let recorder = RecordingTranscoder {
        seen: Mutex::new(Vec::new()),
    };
    let files = build(&course_light, &media, Some(&recorder));
    assert!(
        has_file(&files, "media/aud_orig.wav"),
        "Original audio kept raw"
    );
    assert!(!has_file(&files, "media/aud_orig.m4a"));
    assert!(
        has_file(&files, "media/aud_course.m4a"),
        "Course audio transcoded"
    );
    assert!(!has_file(&files, "media/aud_course.wav"));
    let vid_orig_file = files
        .iter()
        .find(|f| f.path == "media/vid_orig.mp4")
        .unwrap();
    assert_eq!(vid_orig_file.bytes.len(), 256, "Original video kept raw");
    let vid_course_file = files
        .iter()
        .find(|f| f.path == "media/vid_course.mp4")
        .unwrap();
    assert_eq!(vid_course_file.bytes.len(), 4, "Course video transcoded");
    let seen = recorder.seen.lock().unwrap();
    assert!(
        !seen
            .iter()
            .any(|(s, _)| s == "aud_orig.wav" || s == "vid_orig.mp4")
    );
    assert!(
        seen.iter()
            .any(|(s, q)| s == "vid_course.mp4" && q.video.quality == VideoQuality::Low)
    );

    // Direction 2: Course is Original, but object Light re-encodes both audio and video at Light.
    let mut course_orig = minimal_course("Original Course");
    let objs = &mut course_orig.scenes[0].slides[0].objects;
    objs.push(audio_obj(
        "a1",
        "aud_light.wav",
        Some(MediaCompression::Light),
    ));
    objs.push(audio_obj("a2", "aud_course.wav", None));
    objs.push(video_obj(
        "v1",
        "vid_light.mp4",
        Some(MediaCompression::Light),
    ));
    objs.push(video_obj("v2", "vid_course.mp4", None));
    with_output(&mut course_orig, Preset::Original);

    let recorder2 = RecordingTranscoder {
        seen: Mutex::new(Vec::new()),
    };
    let files2 = build(&course_orig, &media, Some(&recorder2));
    assert!(
        has_file(&files2, "media/aud_light.m4a"),
        "Light audio transcoded"
    );
    assert!(!has_file(&files2, "media/aud_light.wav"));
    assert!(
        has_file(&files2, "media/aud_course.wav"),
        "Course audio kept raw"
    );
    let vid_light_file = files2
        .iter()
        .find(|f| f.path == "media/vid_light.mp4")
        .unwrap();
    assert_eq!(vid_light_file.bytes.len(), 4, "Light video transcoded");
    let vid_course_file2 = files2
        .iter()
        .find(|f| f.path == "media/vid_course.mp4")
        .unwrap();
    assert_eq!(vid_course_file2.bytes.len(), 256, "Course video kept raw");
    let seen2 = recorder2.seen.lock().unwrap();
    let (_, vq) = seen2
        .iter()
        .find(|(s, _)| s == "vid_light.mp4")
        .expect("vid_light transcoded");
    assert_eq!(vq.video, OutputQuality::preset(Preset::Light).video);
    assert_eq!(vq.audio, OutputQuality::preset(Preset::Light).audio);

    // Shared src with conflicting overrides picks higher quality (Original > Light).
    let mut course_shared = minimal_course("Shared");
    let objs = &mut course_shared.scenes[0].slides[0].objects;
    objs.push(audio_obj(
        "a1",
        "aud_shared.wav",
        Some(MediaCompression::Light),
    ));
    objs.push(audio_obj(
        "a2",
        "aud_shared.wav",
        Some(MediaCompression::Original),
    ));
    with_output(&mut course_shared, Preset::Light);
    let files_shared = build(&course_shared, &media, None);
    assert!(has_file(&files_shared, "media/aud_shared.wav"));
    assert!(!has_file(&files_shared, "media/aud_shared.m4a"));
}

#[test]
fn m85_s5_estimate_package_reflects_object_compression() {
    let wav = tone_wav(2);
    let len = wav.len() as u64;
    let media: HashMap<String, Arc<[u8]>> = [("voice.wav".into(), Arc::from(wav))].into();
    let resolve = |src: &str| media.get(src).cloned();

    // Course Original + object Light -> estimated smaller than original.
    let mut c1 = minimal_course("Est Light");
    c1.scenes[0].slides[0].objects.push(audio_obj(
        "a1",
        "voice.wav",
        Some(MediaCompression::Light),
    ));
    let (orig1, est1) = estimate_package(&c1, &resolve, &OutputQuality::preset(Preset::Original));
    assert_eq!(orig1, len);
    assert!(
        est1 < orig1 / 4,
        "expected shrunk estimate, got {est1} of {orig1}"
    );

    // Course Light + object Original -> estimated equals original.
    let mut c2 = minimal_course("Est Original");
    c2.scenes[0].slides[0].objects.push(audio_obj(
        "a1",
        "voice.wav",
        Some(MediaCompression::Original),
    ));
    let (orig2, est2) = estimate_package(&c2, &resolve, &OutputQuality::preset(Preset::Light));
    assert_eq!(orig2, len);
    assert_eq!(est2, orig2);
}

#[test]
fn m85_s5_shared_audio_original_beats_custom_signal_and_stale_preset() {
    let wav = tone_wav(1);
    let m4a = coursecraft_codecs::reencode_audio(
        &wav,
        Some("wav"),
        &OutputQuality::preset(Preset::High).audio,
    )
    .expect("encode high-quality m4a")
    .bytes;
    let media: HashMap<String, Arc<[u8]>> = [
        ("shared.wav".into(), Arc::from(wav.clone())),
        ("shared.m4a".into(), Arc::from(m4a.clone())),
        ("course_only.wav".into(), Arc::from(wav.clone())),
        ("course_only.m4a".into(), Arc::from(m4a.clone())),
        ("stale_shared.wav".into(), Arc::from(wav.clone())),
        ("stale_course.wav".into(), Arc::from(wav.clone())),
    ]
    .into();

    // Case 1: Custom course setting with AudioCodec::Original + Mono + 32 kHz (as produced when
    // starting from Light and changing Audio codec to Original). Shared audio where one object
    // requests Original must ship untouched and not be transcoded.
    let mut custom_q = OutputQuality::preset(Preset::Light);
    custom_q.preset = Preset::Custom;
    custom_q.audio = AudioSettings {
        codec: AudioCodec::Original,
        bitrate_kbps: 64,
        channels: Channels::Mono,
        sample_rate: Some(32_000),
    };
    let mut course_custom = minimal_course("Custom Original Codec");
    course_custom.editor.last_publish = Some(PublishSettings {
        output: Some(custom_q),
        ..PublishSettings::default()
    });
    let objs = &mut course_custom.scenes[0].slides[0].objects;
    objs.push(audio_obj("a1", "shared.wav", None));
    objs.push(audio_obj(
        "a2",
        "shared.wav",
        Some(MediaCompression::Original),
    ));
    objs.push(audio_obj("a3", "shared.m4a", None));
    objs.push(audio_obj(
        "a4",
        "shared.m4a",
        Some(MediaCompression::Original),
    ));
    objs.push(audio_obj("a5", "course_only.wav", None));
    objs.push(audio_obj("a6", "course_only.m4a", None));

    let recorder = RecordingTranscoder {
        seen: Mutex::new(Vec::new()),
    };
    let files = build(&course_custom, &media, Some(&recorder));
    let seen = recorder.seen.lock().unwrap();
    assert!(
        !seen
            .iter()
            .any(|(s, _)| s == "shared.wav" || s == "shared.m4a"),
        "Original override must suppress transcode_role for shared audio"
    );
    assert!(
        seen.iter().any(|(s, _)| s == "course_only.wav"),
        "course-only audio with Mono/32kHz still runs through transcoder"
    );
    assert!(
        seen.iter().any(|(s, _)| s == "course_only.m4a"),
        "course-only m4a with Mono/32kHz still runs through transcoder"
    );
    let shared_wav = files
        .iter()
        .find(|f| f.path == "media/shared.wav")
        .expect("media/shared.wav present");
    assert_eq!(shared_wav.bytes.as_ref(), wav.as_slice());
    let shared_m4a = files
        .iter()
        .find(|f| f.path == "media/shared.m4a")
        .expect("media/shared.m4a present");
    assert_eq!(shared_m4a.bytes.as_ref(), m4a.as_slice());
    let course_only_m4a = files
        .iter()
        .find(|f| f.path == "media/course_only.m4a")
        .expect("media/course_only.m4a present");
    assert!(
        course_only_m4a.bytes.len() < m4a.len(),
        "course-only m4a should be downmixed/re-encoded to a smaller file"
    );

    // Case 2: Stale preset: Preset::Original paired with lossy Light audio fields must not stop
    // a MediaCompression::Original override from beating the course setting.
    for stale_q in [
        OutputQuality {
            preset: Preset::Original,
            ..OutputQuality::preset(Preset::Light)
        },
        OutputQuality {
            preset: Preset::Original,
            audio: OutputQuality::preset(Preset::Light).audio,
            ..OutputQuality::preset(Preset::Original)
        },
    ] {
        let mut course_stale = minimal_course("Stale Preset");
        course_stale.editor.last_publish = Some(PublishSettings {
            output: Some(stale_q),
            ..PublishSettings::default()
        });
        let objs = &mut course_stale.scenes[0].slides[0].objects;
        objs.push(audio_obj("a1", "stale_shared.wav", None));
        objs.push(audio_obj(
            "a2",
            "stale_shared.wav",
            Some(MediaCompression::Original),
        ));
        objs.push(audio_obj("a3", "stale_course.wav", None));

        let rec = RecordingTranscoder {
            seen: Mutex::new(Vec::new()),
        };
        let files_stale = build(&course_stale, &media, Some(&rec));
        let seen_stale = rec.seen.lock().unwrap();
        assert!(
            !seen_stale.iter().any(|(s, _)| s == "stale_shared.wav"),
            "Original override must beat stale Preset::Original with lossy audio"
        );
        let stale_shared = files_stale
            .iter()
            .find(|f| f.path == "media/stale_shared.wav")
            .expect("media/stale_shared.wav kept raw");
        assert_eq!(stale_shared.bytes.as_ref(), wav.as_slice());
        assert!(!has_file(&files_stale, "media/stale_shared.m4a"));
        assert!(
            has_file(&files_stale, "media/stale_course.m4a"),
            "course-only audio under stale Preset::Original still re-encodes"
        );
    }
}

fn gradient_png(w: u32, h: u32) -> Vec<u8> {
    let mut seed: u32 = 0x9e37_79b9;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 24) as u8;
            rgba.extend_from_slice(&[
                ((x as u8).wrapping_mul(4)) ^ noise,
                (y as u8).wrapping_mul(4),
                noise,
                255,
            ]);
        }
    }
    coursecraft_media::encode_png_rgba(w, h, &rgba).expect("encode png")
}

fn image_obj(id: &str, src: &str, compression: Option<MediaCompression>) -> Object {
    let mut obj: Object = serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": { "type": "image", "src": src, "alt": "" },
        "frame": { "x": 0, "y": 0, "w": 200, "h": 200 }
    }))
    .expect("image object");
    if let ObjectKind::Image { compression: c, .. } = &mut obj.kind {
        *c = compression;
    }
    obj
}

#[test]
fn m92_t2_publish_picture_override_vs_course_setting() {
    let png = gradient_png(256, 256);
    let mut media: HashMap<String, Arc<[u8]>> = HashMap::new();
    media.insert("keep.png".into(), Arc::from(png.as_slice()));
    media.insert("compress.png".into(), Arc::from(png.as_slice()));

    // Light course + Original override keeps bytes untouched; no override re-encodes smaller.
    let mut c_light = minimal_course("PicLightCourse");
    with_output(&mut c_light, Preset::Light);
    c_light.scenes[0].slides[0].objects.push(image_obj(
        "img_orig",
        "keep.png",
        Some(MediaCompression::Original),
    ));
    c_light.scenes[0].slides[0]
        .objects
        .push(image_obj("img_course", "compress.png", None));

    let files = build(&c_light, &media, Some(&crate::DefaultTranscoder));
    let kept = files
        .iter()
        .find(|f| f.path == "media/keep.png")
        .expect("keep.png untouched");
    assert_eq!(kept.bytes.as_ref(), png.as_slice());
    let reencoded = files
        .iter()
        .find(|f| f.path == "media/compress.webp")
        .expect("compress.png re-encoded to webp under Light");
    assert!(reencoded.bytes.len() < png.len());

    let (orig_est, light_est) = estimate_package(
        &c_light,
        &|s| media.get(s).cloned(),
        &OutputQuality::preset(Preset::Light),
    );
    assert_eq!(orig_est, (png.len() as u64) * 2);
    assert!(
        light_est < orig_est,
        "estimate should reflect Light re-encode for course-default picture"
    );

    let mut c_all_light = minimal_course("PicAllLight");
    with_output(&mut c_all_light, Preset::Light);
    c_all_light.scenes[0].slides[0]
        .objects
        .push(image_obj("img_a", "keep.png", None));
    c_all_light.scenes[0].slides[0]
        .objects
        .push(image_obj("img_b", "compress.png", None));
    let (_, all_light_est) = estimate_package(
        &c_all_light,
        &|s| media.get(s).cloned(),
        &OutputQuality::preset(Preset::Light),
    );
    assert!(
        light_est > png.len() as u64 && light_est > all_light_est,
        "estimate should keep Original-overridden picture at full size under Light course"
    );

    // Original course + Light override re-encodes that picture smaller.
    let mut c_orig = minimal_course("PicOrigCourse");
    with_output(&mut c_orig, Preset::Original);
    c_orig.scenes[0].slides[0]
        .objects
        .push(image_obj("img_keep", "keep.png", None));
    c_orig.scenes[0].slides[0].objects.push(image_obj(
        "img_light",
        "compress.png",
        Some(MediaCompression::Light),
    ));

    let files = build(&c_orig, &media, Some(&crate::DefaultTranscoder));
    let kept = files
        .iter()
        .find(|f| f.path == "media/keep.png")
        .expect("keep.png untouched under Original");
    assert_eq!(kept.bytes.as_ref(), png.as_slice());
    let reencoded = files
        .iter()
        .find(|f| f.path == "media/compress.webp")
        .expect("compress.png with Light override re-encoded to webp");
    assert!(reencoded.bytes.len() < png.len());

    let (orig_est2, override_est) = estimate_package(
        &c_orig,
        &|s| media.get(s).cloned(),
        &OutputQuality::preset(Preset::Original),
    );
    assert_eq!(orig_est2, (png.len() as u64) * 2);
    assert!(
        override_est < orig_est2,
        "estimate should reflect Light override under Original course"
    );
    assert_eq!(
        light_est, override_est,
        "Light course + Original override and Original course + Light override should estimate identically"
    );
}

#[test]
fn m92_t2_shared_picture_highest_compression_wins() {
    let png = gradient_png(256, 256);
    let mut media: HashMap<String, Arc<[u8]>> = HashMap::new();
    media.insert("shared.png".into(), Arc::from(png.as_slice()));
    media.insert("fill_shared.png".into(), Arc::from(png.as_slice()));

    // Two Image objects sharing `shared.png` with Light and High -> High wins.
    let mut c = minimal_course("SharedPic");
    with_output(&mut c, Preset::Standard);
    c.scenes[0].slides[0].objects.push(image_obj(
        "i1",
        "shared.png",
        Some(MediaCompression::Light),
    ));
    c.scenes[0].slides[0]
        .objects
        .push(image_obj("i2", "shared.png", Some(MediaCompression::High)));

    // An Image with Light sharing `fill_shared.png` with a Shape PictureFill (course default High) -> High wins.
    c.scenes[0].slides[0].objects.push(image_obj(
        "i3",
        "fill_shared.png",
        Some(MediaCompression::Light),
    ));
    let fill_shape: Object = serde_json::from_value(serde_json::json!({
        "id": "sh_fill",
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#ffffff",
            "fill_style": { "type": "picture", "src": "fill_shared.png" }
        },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
    }))
    .expect("shape with picture fill");
    c.scenes[0].slides[0].objects.push(fill_shape);

    let rec = RecordingTranscoder {
        seen: Mutex::new(Vec::new()),
    };
    let _files = build(&c, &media, Some(&rec));
    let seen = rec.seen.lock().unwrap();
    let shared_q = seen
        .iter()
        .find(|(s, _)| s == "shared.png")
        .map(|(_, q)| *q)
        .expect("shared.png transcoded");
    assert_eq!(
        shared_q.pictures,
        OutputQuality::preset(Preset::High).pictures
    );

    let fill_q = seen
        .iter()
        .find(|(s, _)| s == "fill_shared.png")
        .map(|(_, q)| *q)
        .expect("fill_shared.png transcoded");
    assert_eq!(
        fill_q.pictures,
        OutputQuality::preset(Preset::Standard).pictures,
        "course-default PictureFill at Standard must beat Light override"
    );

    // Same test with course at High: High beats Light override.
    with_output(&mut c, Preset::High);
    let rec2 = RecordingTranscoder {
        seen: Mutex::new(Vec::new()),
    };
    let _files2 = build(&c, &media, Some(&rec2));
    let seen2 = rec2.seen.lock().unwrap();
    let fill_q2 = seen2
        .iter()
        .find(|(s, _)| s == "fill_shared.png")
        .map(|(_, q)| *q)
        .expect("fill_shared.png transcoded under High");
    assert_eq!(
        fill_q2.pictures,
        OutputQuality::preset(Preset::High).pictures
    );
}

#[test]
fn m92_t2_shared_picture_custom_course_ranking() {
    let png = gradient_png(256, 256);
    let media: HashMap<String, Arc<[u8]>> = [("pic.png".into(), Arc::from(png.as_slice()))].into();

    let run = |custom_pics: PictureSettings, override_c: MediaCompression| -> PictureSettings {
        let mut custom_q = OutputQuality::preset(Preset::Light);
        custom_q.preset = Preset::Custom;
        custom_q.pictures = custom_pics;

        let mut c = minimal_course("CustomPicRank");
        c.editor.last_publish = Some(PublishSettings {
            output: Some(custom_q),
            ..PublishSettings::default()
        });
        c.scenes[0].slides[0]
            .objects
            .push(image_obj("course_owner", "pic.png", None));
        c.scenes[0].slides[0].objects.push(image_obj(
            "override_owner",
            "pic.png",
            Some(override_c),
        ));

        let rec = RecordingTranscoder {
            seen: Mutex::new(Vec::new()),
        };
        let _files = build(&c, &media, Some(&rec));
        let seen = rec.seen.lock().unwrap();
        seen.iter()
            .find(|(s, _)| s == "pic.png")
            .map(|(_, q)| q.pictures)
            .expect("pic.png transcoded")
    };

    // Custom lossless PNG with stale quality 70 and full resolution must not be downgraded by
    // Standard or High lossy presets.
    let custom_png = PictureSettings {
        codec: PictureCodec::Png,
        quality: 70,
        max_side: MaxSide::Original,
    };
    assert_eq!(run(custom_png, MediaCompression::Standard), custom_png);
    assert_eq!(run(custom_png, MediaCompression::High), custom_png);

    // Custom Original-format with SlideTimes(1) and stale quality 70 must not be converted to
    // lossy JPEG by High.
    let custom_orig_resized = PictureSettings {
        codec: PictureCodec::Original,
        quality: 70,
        max_side: MaxSide::SlideTimes(1),
    };
    assert_eq!(
        run(custom_orig_resized, MediaCompression::High),
        custom_orig_resized
    );

    // Custom full-resolution JPEG (quality 75) must not be downscaled to 2x by Standard (quality 80).
    let custom_full_res_jpg = PictureSettings {
        codec: PictureCodec::Jpeg,
        quality: 75,
        max_side: MaxSide::Original,
    };
    assert_eq!(
        run(custom_full_res_jpg, MediaCompression::Standard),
        custom_full_res_jpg
    );

    // Custom WebP at quality 60 and SlideTimes(1) IS beaten by Light (WebP, quality 70, SlideTimes(1)).
    let custom_low_webp = PictureSettings {
        codec: PictureCodec::Webp,
        quality: 60,
        max_side: MaxSide::SlideTimes(1),
    };
    assert_eq!(
        run(custom_low_webp, MediaCompression::Light),
        OutputQuality::preset(Preset::Light).pictures
    );
}
