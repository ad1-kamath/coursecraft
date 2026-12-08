#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use coursecraft_codecs::{
    AudioCodec, AudioSettings, Channels, OutputQuality, Preset, VideoQuality,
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
